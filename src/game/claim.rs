//! A claim: check, record, then hand out, all in one step of the player's owner, so that two
//! ways of claiming can never both succeed.

use std::sync::Arc;

use soulshale_plugin::prelude::*;
use soulshale_plugin::{Player, Uuid, World};

use crate::game::deliver::{self, Left};
use crate::game::{effects, items, join, profile};
use crate::lang::Lang;
use crate::logic::claim::{self, Denied, Facts};
use crate::logic::reward::{ALL, Reward};
use crate::logic::state::{Owed, State};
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
    if catalog.settings.disabled_worlds.is_empty() || has(player, "soulrewards.bypass.disabledworlds") {
        return false;
    }
    let Ok(at) = ctx.entity(player).location() else {
        return false;
    };
    catalog.settings.disabled_worlds.iter().any(|name| {
        World::find(name).is_ok_and(|w| (w.0.index, w.0.generation) == (at.world.index, at.world.generation))
    })
}

/// What is looked up about a player once for all rewards, and only when a reward needs it.
#[derive(Default)]
pub struct Seen {
    world: Option<bool>,
    minutes: Option<u64>,
    alive: Option<bool>,
    plain_name: Option<bool>,
    free: Option<u32>,
}

impl Seen {
    fn minutes_missing(&mut self, catalog: &Catalog, ctx: &Ctx<'_>, player: Uuid) -> Result<u64> {
        if let Some(missing) = self.minutes {
            return Ok(missing);
        }
        let needed = catalog.settings.play_minutes;
        let mut missing = 0;
        if needed > 0 && !has(player, "soulrewards.bypass.playtime") {
            let ticks = ctx.player(player).statistic("minecraft.custom:minecraft.play_time")?;
            let played = u64::try_from(ticks).unwrap_or(0) / TICKS_PER_MINUTE;
            missing = needed.saturating_sub(played);
        }
        self.minutes = Some(missing);
        Ok(missing)
    }

    /// The free slots these items need beyond the ones there are.
    fn slots_missing(&mut self, catalog: &Catalog, ctx: &Ctx<'_>, player: Uuid, owed: &Owed) -> Result<u32> {
        if owed.items.is_empty()
            || !catalog.settings.check_room
            || has(player, "soulrewards.bypass.freeslots")
        {
            return Ok(0);
        }
        let free = match self.free {
            Some(free) => free,
            None => *self.free.insert(items::free_slots(ctx, player)?),
        };
        Ok(items::slots_needed(catalog, &owed.items)?.saturating_sub(free))
    }
}

/// Whether the player may claim the reward now, and why not.
pub fn verdict(
    catalog: &Catalog,
    ctx: &Ctx<'_>,
    player: Uuid,
    seen: &mut Seen,
    reward: Reward,
    state: &State,
    reset: u64,
) -> Result<std::result::Result<(), Denied>> {
    let def = catalog.settings.reward(reward);
    let wait = claim::left(state, reward, reset, now());
    let mut facts = Facts {
        enabled: def.enabled,
        permitted: has(player, &permission(reward)),
        alive: true,
        world: true,
        minutes_missing: 0,
        slots_missing: 0,
        name_ok: true,
    };
    // Off, locked or cooling down: nothing else about the player matters.
    if let Err(why) = claim::check(facts, wait) {
        return Ok(Err(why));
    }
    let lines = def.lines(premium(player, reward));
    // What still waits needs its room as well.
    let mut owed = state.owed.clone();
    owed.add(claim::plan(lines, &[]));
    facts.alive =
        *seen.alive.get_or_insert_with(|| ctx.entity(player).health().is_ok_and(|health| health > 0.0));
    facts.world = !*seen.world.get_or_insert_with(|| world_closed(catalog, ctx, player));
    facts.minutes_missing = seen.minutes_missing(catalog, ctx, player)?;
    facts.slots_missing = seen.slots_missing(catalog, ctx, player, &owed)?;
    facts.name_ok = !claim::needs_name(lines)
        || *seen
            .plain_name
            .get_or_insert_with(|| Player::new(player).name().is_ok_and(|n| is_plain_name(&n)));
    Ok(claim::check(facts, 0))
}

/// Tells the others who can see the player, so that a vanished one stays unnamed.
fn announce(catalog: &Catalog, player: Uuid, reward: Reward, is_premium: bool) -> Result<()> {
    let name = escape(&Player::new(player).name()?);
    let key = if is_premium { "announce-premium" } else { "announce" };
    for viewer in Player::online()? {
        // The player has its own message.
        let other = viewer.uuid().to_u128() != player.to_u128();
        if other && viewer.can_see(player).unwrap_or(false) {
            // A viewer who just left misses it; the claim is done either way.
            // Each reads its own language; the message resolves placeholders for the viewer.
            let lang = catalog.lang.of(Some(viewer.uuid()));
            let word = join::reward_name(lang, reward);
            let text = lang.message(viewer.uuid(), key, &[("player", &name), ("reward", &word)]);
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
    if let Err(why) = verdict(&catalog, ctx, player, &mut Seen::default(), reward, &state, reset)? {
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
    // Also when nothing could be handed out: the claim itself.
    profile::save_later(core, player);
    // Before the messages, which may show the plugin's own placeholders.
    remember(core, ctx, player)?;
    // Messages may show the name; it is not markup.
    let safe = escape(&name);
    let shown = [("player", safe.as_str()), ("uuid", uuid.as_str()), ("type", reward.id())];
    effects::show(core, ctx, player, lines, &shown, source == Source::Auto);
    if source == Source::Asked {
        effects::sound(ctx, player, &catalog.settings.sound_claim);
        let lang = catalog.lang.of(Some(player));
        let word = join::reward_name(lang, reward);
        Player::new(player).send(lang.message(player, "claimed", &[("reward", &word)]))?;
        if catalog.settings.announce {
            announce(&catalog, player, reward, is_premium)?;
        }
    }
    Ok(Ok(left))
}

/// Why a claim was refused, as markup.
#[must_use]
pub fn reason(lang: &Lang, why: Denied) -> String {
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
    let mut seen = Seen::default();
    for reward in ALL {
        let reset = resets.get(reward.index()).copied().unwrap_or(0);
        if verdict(catalog, ctx, player, &mut seen, reward, &state, reset)?.is_ok() {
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
