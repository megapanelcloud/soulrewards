//! What happens a moment after joining: waiting goods arrive, then the automatic claim or the
//! reminder. Also the messages about a claim.

use std::sync::Arc;

use soulshale_plugin::prelude::*;
use soulshale_plugin::services::Economy;
use soulshale_plugin::{Player, Uuid};

use crate::game::claim::{self, Source};
use crate::game::deliver::{self, Left};
use crate::game::{effects, profile};
use crate::logic::claim::Denied;
use crate::logic::money;
use crate::logic::reward::{ALL, Reward};
use crate::logic::text::escape;
use crate::state::{Catalog, Core};

/// An amount as players read it.
#[must_use]
pub fn money_text(cents: u64) -> String {
    Economy::format("", money::to_service(cents)).unwrap_or_else(|_| money::show(cents))
}

/// Says what of a delivery still waits.
pub fn tell_waiting(catalog: &Catalog, player: Uuid, left: Left) -> Result<()> {
    let subject = Player::new(player);
    if left.items {
        subject.send(catalog.lang.message(player, "waiting-items", &[]))?;
    }
    if left.money > 0 {
        let amount = escape(&money_text(left.money));
        subject.send(catalog.lang.message(player, "waiting-money", &[("amount", &amount)]))?;
    }
    Ok(())
}

/// The name of a reward in the configured language.
#[must_use]
pub fn reward_name(catalog: &Catalog, reward: Reward) -> String {
    catalog.lang.raw(&format!("reward-{}", reward.id()), &[])
}

/// Claims every open reward and tells the player what came of it.
fn auto_claim(core: &Arc<Core>, ctx: &Ctx<'_>, player: Uuid) -> Result<()> {
    let catalog = core.catalog();
    let subject = Player::new(player);
    let mut claimed = Vec::new();
    let mut left = Left::default();
    for reward in ALL {
        match claim::claim(core, ctx, player, reward, Source::Auto)? {
            Ok(rest) => {
                claimed.push(reward_name(&catalog, reward));
                left = rest;
            }
            // Nothing to tell about rewards that are not due or not for this player.
            Err(Denied::Waiting(_) | Denied::NoPermission | Denied::Disabled) => {}
            Err(why) => {
                let name = reward_name(&catalog, reward);
                let values = [("reward", name.as_str()), ("reason", &claim::reason(&catalog, why))];
                subject.send(catalog.lang.message(player, "auto-failed", &values))?;
            }
        }
    }
    if !claimed.is_empty() {
        let rewards = claimed.join(", ");
        subject.send(catalog.lang.message(player, "auto-claimed", &[("rewards", &rewards)]))?;
        effects::sound(ctx, player, &catalog.settings.sound_claim);
    }
    tell_waiting(&catalog, player, left)
}

fn remind(core: &Core, ctx: &Ctx<'_>, player: Uuid) -> Result<()> {
    let catalog = core.catalog();
    if claim::world_closed(&catalog, ctx, player) {
        return Ok(());
    }
    let open = claim::available(&catalog, core, ctx, player)?.len();
    if open == 0 || !Player::new(player).has_permission("soulrewards.use")? {
        return Ok(());
    }
    let name = escape(&Player::new(player).name()?);
    let values = [("player", name.as_str()), ("count", &open.to_string())];
    Player::new(player).send(catalog.lang.message(player, "reminder", &values))?;
    effects::sound(ctx, player, &catalog.settings.sound_reminder);
    Ok(())
}

/// Runs a moment after a join, on the player's owner.
pub fn welcome(core: &Arc<Core>, ctx: &Ctx<'_>, player: Uuid) -> Result<()> {
    let catalog = core.catalog();
    let state = profile::open(&catalog, ctx, player)?;
    let waiting = !state.owed.is_empty();
    let left = deliver::deliver(core, ctx, player)?;
    if waiting && left.gave {
        Player::new(player).send(catalog.lang.message(player, "delivered", &[]))?;
    }
    claim::remember(core, ctx, player)?;
    let settings = &catalog.settings;
    let may = |node: &str| Player::new(player).has_permission(node).unwrap_or(false);
    let auto = state.auto.unwrap_or(settings.auto_default) && may("soulrewards.settings.autoclaim");
    if auto {
        return auto_claim(core, ctx, player);
    }
    tell_waiting(&catalog, player, left)?;
    if state.notify.unwrap_or(settings.notify_default) && may("soulrewards.settings.joinnotification") {
        remind(core, ctx, player)?;
    }
    Ok(())
}
