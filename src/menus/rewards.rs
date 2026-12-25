//! The rewards menu: the three rewards, a summary and the settings button. It counts down
//! while it is open.

use std::sync::Arc;

use soulshale_plugin::prelude::*;
use soulshale_plugin::{ItemStack, Uuid, scheduler};

use super::{CLOSE_SLOT, Kind, SETTINGS_SLOT, frame, icon, owns, set};
use crate::config::{INFO_SLOT, RewardDef};
use crate::game::claim::{self, Source};
use crate::game::{effects, items, join, profile};
use crate::logic::action::Action;
use crate::logic::claim::Denied;
use crate::logic::reward::{ALL, Reward};
use crate::logic::state::State;
use crate::logic::text::{escape, time_left};
use crate::state::{Catalog, Core};

/// Ticks between two refreshes of an open menu.
const REFRESH: u64 = 20;

/// What the menu knows of one reward.
struct View {
    reward: Reward,
    /// `Ok` when it can be collected now.
    state: std::result::Result<(), Denied>,
    premium: bool,
}

fn view(catalog: &Catalog, core: &Core, ctx: &Ctx<'_>, player: Uuid, state: &State) -> Result<Vec<View>> {
    let resets = core.resets_of(player);
    let mut views = Vec::new();
    for reward in ALL {
        let reset = resets.get(reward.index()).copied().unwrap_or(0);
        let (facts, wait) = claim::facts(catalog, ctx, player, reward, state, reset)?;
        let premium = claim::premium(player, reward) && !catalog.settings.reward(reward).premium.is_empty();
        let state = crate::logic::claim::check(facts, wait);
        views.push(View { reward, state, premium });
    }
    Ok(views)
}

/// The lines that describe what a reward gives.
fn contents(catalog: &Catalog, def: &RewardDef, premium: bool) -> Vec<String> {
    let lang = &catalog.lang;
    let header = if premium { "contains-premium" } else { "contains" };
    let mut lore = vec![lang.raw(header, &[])];
    if !def.description.is_empty() {
        lore.extend(def.description.iter().map(|text| lang.raw("line-custom", &[("text", text)])));
        return lore;
    }
    for line in def.lines(premium) {
        lore.push(match line {
            Action::Item(id, count) => {
                let (count, name) = (count.to_string(), items::name(id));
                lang.raw("line-item", &[("count", &count), ("name", &name)])
            }
            Action::Money(cents) => lang.raw("line-money", &[("amount", &escape(&join::money_text(*cents)))]),
            Action::Levels(levels) => lang.raw("line-levels", &[("count", &levels.to_string())]),
            _ => continue,
        });
    }
    if lore.len() == 1 {
        lore.push(lang.raw("line-surprise", &[]));
    }
    lore
}

fn reward_item(catalog: &Catalog, player: Uuid, view: &View) -> Result<ItemStack> {
    let def = catalog.settings.reward(view.reward);
    let ready = view.state.is_ok();
    let name = join::reward_name(catalog, view.reward);
    let name = catalog.lang.raw(if ready { "name-ready" } else { "name-locked" }, &[("reward", &name)]);
    let mut lore = contents(catalog, def, view.premium);
    lore.push(String::new());
    lore.push(match view.state {
        Ok(()) => catalog.lang.raw("status-ready", &[]),
        Err(why) => claim::reason(catalog, why),
    });
    let item = if ready { &def.icon } else { &def.claimed_icon };
    icon(player, item, &name, &lore, ready)
}

fn info_item(catalog: &Catalog, player: Uuid, views: &[View], waiting: bool) -> Result<ItemStack> {
    let lang = &catalog.lang;
    let ready = views.iter().filter(|v| v.state.is_ok()).count();
    let next = views.iter().filter_map(|v| match v.state {
        Err(Denied::Waiting(left)) => Some(left),
        _ => None,
    });
    let mut lore = vec![match (ready, next.min()) {
        (0, Some(left)) => lang.raw("info-none", &[("time", &time_left(left))]),
        (0, None) => lang.raw("info-empty", &[]),
        _ => lang.raw("info-ready", &[("count", &ready.to_string())]),
    }];
    if waiting {
        lore.push(lang.raw("info-waiting", &[]));
    }
    icon(player, "minecraft:clock", &lang.raw("info-name", &[]), &lore, waiting)
}

/// The slots that change while the menu is open, with what they show.
fn changing(core: &Core, ctx: &Ctx<'_>, player: Uuid) -> Result<Vec<(u32, ItemStack)>> {
    let catalog = core.catalog();
    let state = profile::open(&catalog, ctx, player)?;
    let views = view(&catalog, core, ctx, player, &state)?;
    let mut out = vec![(INFO_SLOT, info_item(&catalog, player, &views, !state.owed.is_empty())?)];
    for view in &views {
        let def = catalog.settings.reward(view.reward);
        if def.enabled {
            out.push((def.slot, reward_item(&catalog, player, view)?));
        }
    }
    Ok(out)
}

/// Opens the menu.
pub fn show(core: &Arc<Core>, ctx: &Ctx<'_>, player: Uuid) -> Result<()> {
    let catalog = core.catalog();
    let lang = &catalog.lang;
    let mut menu = frame(Text::mini(&lang.raw("menu-title", &[])))?;
    for (slot, stack) in changing(core, ctx, player)? {
        menu = menu.set(slot, stack);
    }
    let close = icon(player, "minecraft:barrier", &lang.raw("close-name", &[]), &[], false)?;
    menu = menu.set(CLOSE_SLOT, close);
    if catalog.settings.settings_button {
        let lore = [lang.raw("settings-lore", &[])];
        let button = icon(player, "minecraft:comparator", &lang.raw("settings-name", &[]), &lore, false)?;
        menu = menu.set(SETTINGS_SLOT, button);
    }
    let serial = super::open(core, ctx, player, &menu, Kind::Rewards)?;
    refresh_later(core, player, serial)
}

fn refresh(core: &Core, ctx: &Ctx<'_>, player: Uuid, serial: u64) -> Result<()> {
    for (slot, stack) in changing(core, ctx, player)? {
        set(core, ctx, player, serial, slot, &stack)?;
    }
    Ok(())
}

fn refresh_later(core: &Arc<Core>, player: Uuid, serial: u64) -> Result<()> {
    let core = Arc::clone(core);
    scheduler::run_on(Owner::of_entity(player), REFRESH, move |ctx| {
        if !owns(&core, ctx, player, serial) {
            return Ok(());
        }
        refresh(&core, ctx, player, serial)?;
        refresh_later(&core, player, serial)
    })?;
    Ok(())
}

/// Collects the reward of a slot, or what still waits.
pub fn click(core: &Arc<Core>, ctx: &Ctx<'_>, player: Uuid, serial: u64, slot: u32) -> Result<()> {
    let catalog = core.catalog();
    if slot == SETTINGS_SLOT && catalog.settings.settings_button {
        return super::settings::show(core, ctx, player);
    }
    if slot == INFO_SLOT {
        let left = crate::game::deliver::deliver(core, ctx, player)?;
        join::tell_waiting(&catalog, player, left)?;
        return refresh(core, ctx, player, serial);
    }
    let found = ALL.into_iter().find(|r| {
        let def = catalog.settings.reward(*r);
        def.enabled && def.slot == slot
    });
    let Some(reward) = found else {
        return Ok(());
    };
    match claim::claim(core, ctx, player, reward, Source::Asked)? {
        Ok(left) => {
            join::tell_waiting(&catalog, player, left)?;
            if !catalog.settings.keep_menu {
                return ctx.player(player).close_menu();
            }
        }
        Err(why) => {
            effects::sound(ctx, player, &catalog.settings.sound_unavailable);
            let text = Text::mini(&claim::reason(&catalog, why));
            soulshale_plugin::Player::new(player).action_bar(text)?;
        }
    }
    // The click was cancelled; the same step sends what the menu shows now.
    refresh(core, ctx, player, serial)
}
