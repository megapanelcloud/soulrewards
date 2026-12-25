//! The menu, the help, claims and the two settings.

use std::sync::Arc;

use soulshale_plugin::prelude::*;
use soulshale_plugin::{Invocation, Player, Uuid, scheduler};

use super::{Node, Replier, choice, literal, name_arg};
use crate::SoulRewards;
use crate::game::claim::{self, Source};
use crate::game::{deliver, join, profile};
use crate::logic::reward::{ALL, Reward};
use crate::logic::text::escape;
use crate::menus::settings::{Setting, toggle as flip};
use crate::menus::{rewards, settings};
use crate::state::Core;

const CHOICES: &[&str] = &["daily", "weekly", "monthly", "all"];

/// Runs in the next step of the player's owner: a menu cannot open inside its command.
fn later(
    this: &SoulRewards,
    player: Uuid,
    f: impl FnOnce(&Arc<Core>, &Ctx<'_>) -> Result<()> + Send + 'static,
) -> Result<()> {
    let core = Arc::clone(&this.core);
    scheduler::run_on(Owner::of_entity(player), 0, move |ctx| f(&core, ctx))?;
    Ok(())
}

/// Whether the player may; tells it when not.
fn allowed(this: &SoulRewards, player: Uuid, node: &str) -> Result<bool> {
    let allowed = Player::new(player).has_permission(node)?;
    if !allowed {
        Replier(Some(player)).say(&this.core, "no-permission", &[])?;
    }
    Ok(allowed)
}

/// `/rewards`.
pub fn menu(this: &SoulRewards, ctx: &Ctx<'_>, inv: &Invocation<'_>) -> Result<i32> {
    let Some(player) = Replier::of(inv).player() else {
        return help(this, ctx, inv);
    };
    if !allowed(this, player, "soulrewards.use")? {
        return Ok(0);
    }
    later(this, player, move |core, ctx| {
        if !profile::usable(&core.catalog(), ctx, player)? {
            return Ok(());
        }
        // What still waits arrives first, so that the menu shows the truth.
        let left = deliver::deliver(core, ctx, player)?;
        join::tell_waiting(&core.catalog(), player, left)?;
        rewards::show(core, ctx, player)?;
        let catalog = core.catalog();
        crate::game::effects::sound(ctx, player, &catalog.settings.sound_menu);
        Ok(())
    })?;
    Ok(1)
}

/// Usage, the permission that shows it and the text's key.
const HELP: [(&str, &str, &str); 7] = [
    ("/rewards", "soulrewards.use", "help-menu"),
    ("/reward claim <daily|weekly|monthly|all>", "soulrewards.use", "help-claim"),
    ("/reward claim <reward> <player>", "soulrewards.claim.others", "help-claim-other"),
    ("/reward settings", "soulrewards.settings", "help-settings"),
    ("/reward toggle <joinNotification|autoClaim>", "soulrewards.settings", "help-toggle"),
    ("/reward reset <player> <daily|weekly|monthly|all>", "soulrewards.reset", "help-reset"),
    ("/reward reload", "soulrewards.reload", "help-reload"),
];

/// `/reward help`.
pub fn help(this: &SoulRewards, _: &Ctx<'_>, inv: &Invocation<'_>) -> Result<i32> {
    let to = Replier::of(inv);
    if let Some(player) = to.player()
        && !allowed(this, player, "soulrewards.help")?
    {
        return Ok(0);
    }
    let catalog = this.core.catalog();
    let lang = catalog.lang.of(to.player());
    to.line(&lang.raw("help-header", &[]))?;
    for (usage, node, key) in HELP {
        if let Some(player) = to.player()
            && !Player::new(player).has_permission(node)?
        {
            continue;
        }
        let suggest = usage.split('<').next().unwrap_or(usage);
        let text = lang.raw(key, &[]);
        let shown = escape(usage);
        let values = [("suggest", suggest), ("usage", shown.as_str()), ("text", text.as_str())];
        to.line(&lang.raw("help-line", &values))?;
    }
    Ok(1)
}

/// The rewards a word names: one, or all.
pub fn named(core: &Core, to: Replier, word: &str) -> Result<Vec<Reward>> {
    if word.eq_ignore_ascii_case("all") {
        return Ok(ALL.to_vec());
    }
    let found = Reward::parse(word);
    if found.is_none() {
        to.say(core, "unknown-reward", &[("reward", &escape(word))])?;
    }
    Ok(found.into_iter().collect())
}

/// Claims for a player, on its owner, and tells whoever asked. With `all` only what is due
/// is mentioned.
fn claim_for(core: &Arc<Core>, ctx: &Ctx<'_>, player: Uuid, rewards: &[Reward], to: Replier) -> Result<()> {
    let catalog = core.catalog();
    let subject = Replier(Some(player));
    let other = to.player().map(|p| p.to_u128()) != Some(player.to_u128());
    let name = escape(&Player::new(player).name()?);
    let asked = catalog.lang.of(to.player());
    let own = catalog.lang.of(Some(player));
    if !profile::usable(&catalog, ctx, player)? {
        if other {
            let reason = asked.raw("status-unreadable", &[]);
            let word = join::reward_name(asked, rewards.first().copied().unwrap_or(Reward::Daily));
            let values = [("player", name.as_str()), ("reward", &word), ("reason", &reason)];
            to.say(core, "claim-other-failed", &values)?;
        }
        return Ok(());
    }
    let mut left = deliver::deliver(core, ctx, player)?;
    // Something arrived or was said, so that "nothing to collect" would be wrong.
    let mut answered = left.gave();
    deliver::tell_arrived(core, player, left)?;
    for &reward in rewards {
        match claim::claim(core, ctx, player, reward, Source::Asked)? {
            Ok(rest) => {
                answered = true;
                left = rest;
                if other {
                    let word = join::reward_name(asked, reward);
                    to.say(core, "claimed-other", &[("reward", &word), ("player", &name)])?;
                }
            }
            Err(why) if rewards.len() == 1 || why.worth_telling() => {
                answered = true;
                let lang = if other { asked } else { own };
                let word = join::reward_name(lang, reward);
                let reason = claim::reason(lang, why);
                if other {
                    let values = [("player", name.as_str()), ("reward", &word), ("reason", &reason)];
                    to.say(core, "claim-other-failed", &values)?;
                } else {
                    subject.say(core, "denied", &[("reward", &word), ("reason", &reason)])?;
                }
            }
            Err(_) => {}
        }
    }
    if !answered && rewards.len() > 1 {
        to.say(core, "nothing-to-claim", &[])?;
    }
    join::tell_waiting(&catalog, player, left)
}

fn claim_own(this: &SoulRewards, _: &Ctx<'_>, inv: &Invocation<'_>) -> Result<i32> {
    let to = Replier::of(inv);
    let Some(player) = to.player() else {
        to.say(&this.core, "players-only", &[])?;
        return Ok(0);
    };
    if !allowed(this, player, "soulrewards.use")? {
        return Ok(0);
    }
    let rewards = named(&this.core, to, inv.string("reward").unwrap_or_default())?;
    if !rewards.is_empty() {
        later(this, player, move |core, ctx| claim_for(core, ctx, player, &rewards, to))?;
    }
    Ok(1)
}

fn claim_other(this: &SoulRewards, _: &Ctx<'_>, inv: &Invocation<'_>) -> Result<i32> {
    let to = Replier::of(inv);
    let rewards = named(&this.core, to, inv.string("reward").unwrap_or_default())?;
    let name = inv.string("player").unwrap_or_default();
    let Ok(target) = Player::find(name) else {
        to.say(&this.core, "player-offline", &[("player", &escape(name))])?;
        return Ok(0);
    };
    let target = target.uuid();
    if !rewards.is_empty() {
        later(this, target, move |core, ctx| claim_for(core, ctx, target, &rewards, to))?;
    }
    Ok(1)
}

fn settings_menu(this: &SoulRewards, _: &Ctx<'_>, inv: &Invocation<'_>) -> Result<i32> {
    let player = inv.player()?.uuid();
    later(this, player, move |core, ctx| {
        if !profile::usable(&core.catalog(), ctx, player)? {
            return Ok(());
        }
        settings::show(core, ctx, player)
    })?;
    Ok(1)
}

fn toggle(this: &SoulRewards, _: &Ctx<'_>, inv: &Invocation<'_>) -> Result<i32> {
    let player = inv.player()?.uuid();
    let Some(setting) = Setting::parse(inv.string("setting").unwrap_or_default()) else {
        Replier(Some(player)).say(&this.core, "unknown-setting", &[])?;
        return Ok(0);
    };
    later(this, player, move |core, ctx| {
        if !profile::usable(&core.catalog(), ctx, player)? {
            return Ok(());
        }
        flip(core, ctx, player, setting)
    })?;
    Ok(1)
}

/// Adds what players use to `/reward`.
pub fn add(root: Node) -> Node {
    let who = name_arg().requires("soulrewards.claim.others").executes(claim_other);
    root.then(literal("help").executes(help))
        .then(literal("claim").then(choice("reward", CHOICES).executes(claim_own).then(who)))
        .then(literal("settings").requires("soulrewards.settings").executes(settings_menu))
        .then(
            literal("toggle")
                .requires("soulrewards.settings")
                .then(choice("setting", &["joinNotification", "autoClaim"]).executes(toggle)),
        )
}
