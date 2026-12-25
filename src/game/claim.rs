//! A claim: check, record, then hand out, all in one step of the player's owner, so that two
//! ways of claiming can never both succeed.

use std::sync::Arc;

use soulshale_plugin::prelude::*;
use soulshale_plugin::{Player, Uuid, World};

use crate::game::deliver::{self, Left};
use crate::game::{effects, items, profile};
use crate::logic::claim::{self, Denied, Facts};
use crate::logic::reward::{ALL, Reward};
use crate::logic::state::State;
use crate::logic::text::{escape, is_plain_name, time_left, uuid};
use crate::state::{Catalog, Core, Snapshot, id, lock, now};

/// Ticks of play per minute.
const TICKS_PER_MINUTE: u64 = 1200;

/// Where a claim comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// The menu or a command.
    Asked,
    /// Collected on join: no sounds, no broadcast.
    Auto,
}

/// The permission to claim a reward.
#[must_use]
pub fn permission(reward: Reward) -> String {
    format!("soulrewards.{}", reward.id())
}

fn has(player: Uuid, node: &str) -> bool {
    Player::new(player).has_permission(node).unwrap_or(false)
}

/// Whether the player's lines are the premium ones.
#[must_use]
pub fn premium(player: Uuid, reward: Reward) -> bool {
    has(player, &format!("soulrewards.{}.premium", reward.id()))
}

/// Whether the player stands in a world without claims.
#[must_use]
pub fn world_closed(catalog: &Catalog, ctx: &Ctx<'_>, player: Uuid) -> bool {
    if has(player, "soulrewards.bypass.disabledworlds") {
        return false;
    }
    let Ok(at) = ctx.entity(player).location() else {
        return false;
    };
    catalog.settings.disabled_worlds.iter().any(|name| {
        World::find(name).is_ok_and(|w| (w.0.index, w.0.generation) == (at.world.index, at.world.generation))
    })
}

fn minutes_missing(catalog: &Catalog, ctx: &Ctx<'_>, player: Uuid) -> Result<u64> {
    let needed = catalog.settings.play_minutes;
    if needed == 0 || has(player, "soulrewards.bypass.playtime") {
        return Ok(0);
    }
    let ticks = ctx.player(player).statistic("minecraft.custom:minecraft.play_time")?;
    let played = u64::try_from(ticks).unwrap_or(0) / TICKS_PER_MINUTE;
    Ok(needed.saturating_sub(played))
}

/// What decides whether the player may claim, and how long it still waits.
pub fn facts(
    catalog: &Catalog,
    ctx: &Ctx<'_>,
    player: Uuid,
    reward: Reward,
    state: &State,
    reset: u64,
) -> Result<(Facts, u64)> {
    let def = catalog.settings.reward(reward);
    let lines = def.lines(premium(player, reward));
    let owed = claim::plan(lines, &[]);
    let room_checked = catalog.settings.check_room && !has(player, "soulrewards.bypass.freeslots");
    let slots_missing = if room_checked {
        // What still waits needs its room as well.
        let mut all = state.owed.clone();
        all.add(owed);
        items::slots_missing(ctx, player, &all.items)?
    } else {
        0
    };
    let facts = Facts {
        enabled: def.enabled,
        permitted: has(player, &permission(reward)),
        alive: ctx.entity(player).health().is_ok_and(|health| health > 0.0),
        world: !world_closed(catalog, ctx, player),
        minutes_missing: minutes_missing(catalog, ctx, player)?,
        slots_missing,
        name_ok: !claim::needs_name(lines) || Player::new(player).name().is_ok_and(|n| is_plain_name(&n)),
    };
    Ok((facts, claim::left(state, reward, reset, now())))
}

/// Tells everyone who can see the player, so that a vanished one stays unnamed.
fn announce(catalog: &Catalog, player: Uuid, reward: Reward, is_premium: bool) -> Result<()> {
    let name = escape(&Player::new(player).name()?);
    let reward = catalog.lang.raw(&format!("reward-{}", reward.id()), &[]);
    let key = if is_premium { "announce-premium" } else { "announce" };
    for viewer in Player::online()? {
        let own = viewer.uuid().to_u128() == player.to_u128();
        if own || viewer.can_see(player).unwrap_or(false) {
            // A viewer who just left misses it; the claim is done either way.
            let text = catalog.lang.message(player, key, &[("player", &name), ("reward", &reward)]);
            let _ = viewer.send(text);
        }
    }
    Ok(())
}

/// Claims a reward. The record is written before anything is given.
pub fn claim(
    core: &Arc<Core>,
    ctx: &Ctx<'_>,
    player: Uuid,
    reward: Reward,
    source: Source,
) -> Result<std::result::Result<Left, Denied>> {
    let catalog = core.catalog();
    let mut state = profile::open(&catalog, ctx, player)?;
    let reset = core.resets_of(player).get(reward.index()).copied().unwrap_or(0);
    let (facts, wait) = facts(&catalog, ctx, player, reward, &state, reset)?;
    if let Err(why) = claim::check(facts, wait) {
        return Ok(Err(why));
    }
    let def = catalog.settings.reward(reward);
    let is_premium = premium(player, reward) && !def.premium.is_empty();
    let lines = def.lines(is_premium);
    let name = Player::new(player).name()?;
    let uuid = uuid(player.to_u128());
    let values = [("player", name.as_str()), ("uuid", uuid.as_str()), ("type", reward.id())];
    claim::claimed(&mut state, reward, reset, def.cooldown, now());
    state.owed.add(claim::plan(lines, &values));
    profile::store(ctx, player, &mut state)?;
    let left = deliver::deliver(core, ctx, player)?;
    // A delivery saves what it gave; the claim itself is saved in any case.
    if !left.gave {
        profile::save(ctx, player);
    }
    // Messages may show the name; it is not markup.
    let safe = escape(&name);
    let shown = [("player", safe.as_str()), ("uuid", uuid.as_str()), ("type", reward.id())];
    effects::show(core, ctx, player, lines, &shown, source == Source::Auto);
    if source == Source::Asked {
        effects::sound(ctx, player, &catalog.settings.sound_claim);
        if catalog.settings.announce {
            announce(&catalog, player, reward, is_premium)?;
        }
    }
    remember(core, ctx, player)?;
    Ok(Ok(left))
}

/// Why a claim was refused, as markup.
#[must_use]
pub fn reason(catalog: &Catalog, why: Denied) -> String {
    let lang = &catalog.lang;
    match why {
        Denied::Disabled => lang.raw("status-disabled", &[]),
        Denied::NoPermission => lang.raw("status-permission", &[]),
        Denied::Waiting(left) => lang.raw("status-wait", &[("time", &time_left(left))]),
        Denied::World => lang.raw("status-world", &[]),
        Denied::PlayTime(minutes) => lang.raw("status-playtime", &[("minutes", &minutes.to_string())]),
        Denied::Room(slots) => lang.raw("status-room", &[("slots", &slots.to_string())]),
        Denied::Dead => lang.raw("status-dead", &[]),
        Denied::Name => lang.raw("status-name", &[]),
    }
}

/// The rewards the player could claim right now.
pub fn available(catalog: &Catalog, core: &Core, ctx: &Ctx<'_>, player: Uuid) -> Result<Vec<Reward>> {
    let state = profile::open(catalog, ctx, player)?;
    let resets = core.resets_of(player);
    let mut open = Vec::new();
    for reward in ALL {
        let reset = resets.get(reward.index()).copied().unwrap_or(0);
        let (facts, wait) = facts(catalog, ctx, player, reward, &state, reset)?;
        if claim::check(facts, wait).is_ok() {
            open.push(reward);
        }
    }
    Ok(open)
}

/// Copies the player's numbers for the placeholders.
pub fn remember(core: &Core, ctx: &Ctx<'_>, player: Uuid) -> Result<()> {
    let catalog = core.catalog();
    let state = profile::load(ctx, player)?;
    let resets = core.resets_of(player);
    let mut snapshot = Snapshot::default();
    for (reward, entry) in ALL.into_iter().zip(snapshot.iter_mut()) {
        let permitted = catalog.settings.reward(reward).enabled && has(player, &permission(reward));
        let reset = resets.get(reward.index()).copied().unwrap_or(0);
        *entry = permitted.then(|| now().saturating_add(claim::left(&state, reward, reset, now())));
    }
    lock(&core.snapshots).insert(id(player), snapshot);
    Ok(())
}
