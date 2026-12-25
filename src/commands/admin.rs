//! Resetting and reloading.

use std::sync::Arc;

use soulshale_plugin::prelude::*;
use soulshale_plugin::{Invocation, OfflinePlayer, Player, scheduler};

use super::{Node, Replier, choice, literal, name_arg, player};
use crate::SoulRewards;
use crate::game::{claim, items, join};
use crate::logic::text::escape;
use crate::menus;
use crate::state::Catalog;

fn reset(this: &SoulRewards, _: &Ctx<'_>, inv: &Invocation<'_>) -> Result<i32> {
    let to = Replier::of(inv);
    let rewards = player::named(&this.core, to, inv.string("reward").unwrap_or_default())?;
    let wanted = inv.string("player").unwrap_or_default();
    let found = match Player::find(wanted) {
        Ok(online) => Some((online.uuid(), online.name()?)),
        Err(_) => OfflinePlayer::find(wanted).ok().map(|(p, name)| (p.uuid, name)),
    };
    let Some((uuid, name)) = found else {
        to.say(&this.core, "unknown-player", &[("player", &escape(wanted))])?;
        return Ok(0);
    };
    if rewards.is_empty() {
        return Ok(0);
    }
    this.core.reset(uuid, &rewards);
    let catalog = this.core.catalog();
    let lang = catalog.lang.of(to.player());
    let what = match rewards.as_slice() {
        [only] => join::reward_name(lang, *only),
        _ => lang.raw("reset-all", &[]),
    };
    to.say(&this.core, "reset-done", &[("reward", &what), ("player", &escape(&name))])?;
    // Placeholders of an online player follow at once; nothing to do for an offline one.
    let core = Arc::clone(&this.core);
    if Player::find(&name).is_ok() {
        scheduler::run_on(Owner::of_entity(uuid), 0, move |ctx| claim::remember(&core, ctx, uuid))?;
    }
    Ok(1)
}

fn reload(this: &SoulRewards, ctx: &Ctx<'_>, inv: &Invocation<'_>) -> Result<i32> {
    let to = Replier::of(inv);
    menus::close_all(&this.core, ctx);
    let mut problems = Vec::new();
    let mut catalog = match Catalog::read(&this.core.storage, &this.core.readers, &mut problems) {
        Ok(catalog) => catalog,
        Err(e) => {
            soulshale_plugin::error!("{e}; the previous settings stay");
            to.say(&this.core, "reload-failed", &[])?;
            return Ok(0);
        }
    };
    items::check(&mut catalog, &mut problems);
    for problem in &problems {
        soulshale_plugin::warn!("{problem}");
    }
    this.core.replace(catalog);
    if problems.is_empty() {
        to.say(&this.core, "reloaded", &[])?;
    } else {
        to.say(&this.core, "reload-problems", &[("count", &problems.len().to_string())])?;
    }
    Ok(1)
}

/// Adds the admin commands to `/reward`.
pub fn add(root: Node) -> Node {
    let what = choice("reward", &["daily", "weekly", "monthly", "all"]).executes(reset);
    root.then(literal("reset").requires("soulrewards.reset").then(name_arg().then(what)))
        .then(literal("reload").requires("soulrewards.reload").executes(reload))
}
