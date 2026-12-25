//! The two switches a player has.

use std::sync::Arc;

use soulshale_plugin::prelude::*;
use soulshale_plugin::{Player, Uuid};

use super::{BACK_SLOT, Button, CLOSE_SLOT, Kind, frame};
use crate::game::{effects, profile};
use crate::logic::state::State;
use crate::state::{Catalog, Core};

/// One switch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Setting {
    /// Told about open rewards on join.
    Notify,
    /// Open rewards are claimed on join.
    Auto,
}

/// Both, with their slot in the menu.
const SWITCHES: [(Setting, u32); 2] = [(Setting::Notify, 21), (Setting::Auto, 23)];

impl Setting {
    /// The name commands and permissions use.
    #[must_use]
    pub fn id(self) -> &'static str {
        match self {
            Setting::Notify => "joinNotification",
            Setting::Auto => "autoClaim",
        }
    }

    fn key(self) -> &'static str {
        match self {
            Setting::Notify => "notify",
            Setting::Auto => "auto",
        }
    }

    /// The setting with this name, whatever the case.
    #[must_use]
    pub fn parse(name: &str) -> Option<Setting> {
        [Setting::Notify, Setting::Auto].into_iter().find(|s| s.id().eq_ignore_ascii_case(name))
    }

    /// Whether the player may change it.
    pub fn allowed(self, player: Uuid) -> Result<bool> {
        let subject = Player::new(player);
        Ok(subject.has_permission("soulrewards.settings")?
            && subject.has_permission(&format!("soulrewards.settings.{}", self.id().to_ascii_lowercase()))?)
    }

    fn get(self, catalog: &Catalog, state: &State) -> bool {
        match self {
            Setting::Notify => state.notify.unwrap_or(catalog.settings.notify_default),
            Setting::Auto => state.auto.unwrap_or(catalog.settings.auto_default),
        }
    }
}

/// Flips a setting and says so.
pub fn toggle(core: &Core, ctx: &Ctx<'_>, player: Uuid, setting: Setting) -> Result<()> {
    let catalog = core.catalog();
    let lang = catalog.lang.of(Some(player));
    if !setting.allowed(player)? {
        return Player::new(player).send(lang.message(player, "no-permission", &[]));
    }
    let mut state = profile::open(&catalog, ctx, player)?;
    let on = !setting.get(&catalog, &state);
    match setting {
        Setting::Notify => state.notify = Some(on),
        Setting::Auto => state.auto = Some(on),
    }
    // The server saves it with the player; asking for that at every click would cost ticks.
    profile::store(ctx, player, &mut state)?;
    let name = lang.raw(&format!("setting-{}", setting.key()), &[]);
    let key = if on { "enabled" } else { "disabled" };
    Player::new(player).send(lang.message(player, key, &[("setting", &name)]))
}

/// The button of a setting as it stands.
fn switch(catalog: &Catalog, player: Uuid, setting: Setting, state: &State) -> Result<Button> {
    let lang = catalog.lang.of(Some(player));
    let on = setting.get(catalog, state);
    let allowed = setting.allowed(player)?;
    let item = match (allowed, on) {
        (false, _) => "minecraft:barrier",
        (true, true) => "minecraft:lime_dye",
        (true, false) => "minecraft:gray_dye",
    };
    let status = if !allowed {
        "setting-locked"
    } else if on {
        "setting-on"
    } else {
        "setting-off"
    };
    let key = setting.key();
    let lore = [
        lang.raw(&format!("{key}-lore-1"), &[]),
        lang.raw(&format!("{key}-lore-2"), &[]),
        String::new(),
        lang.raw(status, &[]),
    ];
    let name = lang.raw(&format!("{key}-name"), &[]);
    Ok(Button::new(player, item, &name, &lore, allowed && on))
}

/// Opens the settings.
pub fn show(core: &Arc<Core>, ctx: &Ctx<'_>, player: Uuid) -> Result<()> {
    let catalog = core.catalog();
    let lang = catalog.lang.of(Some(player));
    let state = profile::open(&catalog, ctx, player)?;
    let mut menu = frame(Text::mini(&lang.raw("settings-title", &[])))?;
    for (setting, slot) in SWITCHES {
        menu = menu.set(slot, switch(&catalog, player, setting, &state)?.stack()?);
    }
    let back = Button::new(player, "minecraft:arrow", &lang.raw("back-name", &[]), &[], false).stack()?;
    let close = Button::new(player, "minecraft:barrier", &lang.raw("close-name", &[]), &[], false).stack()?;
    let menu = menu.set(BACK_SLOT, back).set(CLOSE_SLOT, close);
    super::open(core, ctx, player, &menu, Kind::Settings)?;
    Ok(())
}

/// A click in the settings.
pub fn click(core: &Arc<Core>, ctx: &Ctx<'_>, player: Uuid, serial: u64, slot: u32) -> Result<()> {
    if slot == BACK_SLOT {
        return super::rewards::show(core, ctx, player);
    }
    let Some((setting, _)) = SWITCHES.into_iter().find(|(_, at)| *at == slot) else {
        return Ok(());
    };
    if !setting.allowed(player)? {
        effects::sound(ctx, player, &core.catalog().settings.sound_unavailable);
        return Ok(());
    }
    toggle(core, ctx, player, setting)?;
    // Only this button changed; opening the whole menu anew at every click would cost ticks.
    let catalog = core.catalog();
    let state = profile::load(ctx, player)?;
    let button = switch(&catalog, player, setting, &state)?;
    super::set(core, ctx, player, serial, slot, &button.stack()?)
}
