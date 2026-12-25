//! The plugin's menus. Every click in one of them is cancelled, so nothing shown can ever be
//! taken out.
//!
//! A write goes into whatever the player has open, so each menu carries the token of its
//! session in its first slot and nothing is written without finding it there.

use std::sync::Arc;

use soulshale_plugin::abi::events::{click, menu_flag};
use soulshale_plugin::event::{ClickEvent, DragEvent, MenuEvent};
use soulshale_plugin::prelude::*;
use soulshale_plugin::{ItemStack, Uuid, scheduler};

use crate::logic::text::fill_percent;
use crate::placeholders;
use crate::state::{Core, id, lock};

pub mod rewards;
pub mod settings;

/// Rows of every menu, so that the bar is always in the same place.
const ROWS: u32 = 5;
/// The bottom row: back on the left, close in the middle, settings on the right.
pub const BACK_SLOT: u32 = 36;
/// See [`BACK_SLOT`].
pub const CLOSE_SLOT: u32 = 40;
/// See [`BACK_SLOT`].
pub const SETTINGS_SLOT: u32 = 44;
/// The data key on every item a menu shows.
const MARK: &str = "menu";

/// Which menu is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// The rewards.
    Rewards,
    /// The player's two settings.
    Settings,
}

/// An open menu of the plugin.
#[derive(Clone, Copy, Debug)]
pub struct Session {
    /// Tells the menus of one player apart.
    pub serial: u64,
    /// What it shows.
    pub kind: Kind,
}

/// Lines of names and lore are upright unless they ask for italics.
fn upright(player: Uuid, markup: &str) -> Text {
    Text::mini(&format!("<!italic>{}", placeholders::shown(Some(player), markup.to_owned())))
}

fn marked(stack: ItemStack) -> Result<ItemStack> {
    stack.put_data(MARK, true)?;
    Ok(stack)
}

fn is_marked(stack: &ItemStack) -> bool {
    !stack.is_empty() && stack.has_data(MARK).unwrap_or(false)
}

/// A button or icon with a name and lore. `%player%` in its texts is left to other plugins'
/// placeholders.
pub fn icon(player: Uuid, item: &str, name: &str, lore: &[String], glint: bool) -> Result<ItemStack> {
    let mut meta = ItemMeta::new()
        .name(upright(player, &fill_percent(name, &[])))
        .lore(lore.iter().map(|line| upright(player, line)))
        .hide("minecraft:attribute_modifiers")
        .hide("minecraft:entity_data");
    if glint {
        meta = meta.glint(true);
    }
    marked(ItemStack::of(item, 1)?.with(&meta)?)
}

/// An empty menu with its frame.
pub fn frame(title: Text) -> Result<Menu> {
    let pane = marked(
        ItemStack::of("minecraft:black_stained_glass_pane", 1)?.with(&ItemMeta::new().hide_tooltip())?,
    )?;
    let mut menu = Menu::chest(ROWS, title);
    for slot in 0..ROWS * 9 {
        let (row, column) = (slot / 9, slot % 9);
        if row == 0 || row == ROWS - 1 || column == 0 || column == 8 {
            menu = menu.set(slot, pane.try_clone()?);
        }
    }
    Ok(menu)
}

/// Opens a menu and remembers it; returns its serial.
pub fn open(core: &Core, ctx: &Ctx<'_>, player: Uuid, menu: &Menu, kind: Kind) -> Result<u64> {
    let serial = core.serial();
    ctx.player(player).open(menu)?;
    // Set after opening: the close of a replaced menu has ended its session by then.
    lock(&core.sessions).insert(id(player), Session { serial, kind });
    let view = ctx.player(player).menu();
    let first = view.slot(0)?;
    first.put_data(MARK, core.token(serial))?;
    view.set_slot(0, &first)?;
    Ok(serial)
}

/// The player's session.
#[must_use]
pub fn session(core: &Core, player: Uuid) -> Option<Session> {
    lock(&core.sessions).get(&id(player)).copied()
}

/// Whether the player's open menu is the one of this session.
#[must_use]
pub fn owns(core: &Core, ctx: &Ctx<'_>, player: Uuid, serial: u64) -> bool {
    let token = core.token(serial);
    session(core, player).is_some_and(|s| s.serial == serial)
        && ctx.player(player).menu().slot(0).is_ok_and(|first| {
            first.get_data::<String>(MARK).ok().flatten().as_deref() == Some(token.as_str())
        })
}

/// Puts a stack into a slot of the session's menu; nothing if the player has something else
/// open. Nothing can change the menu between the two: both run in one step of its owner.
pub fn set(
    core: &Core,
    ctx: &Ctx<'_>,
    player: Uuid,
    serial: u64,
    slot: u32,
    stack: &ItemStack,
) -> Result<()> {
    if slot != 0 && owns(core, ctx, player, serial) {
        ctx.player(player).menu().set_slot(slot, stack)?;
    }
    Ok(())
}

/// Whether the open menu is one of the plugin's: its first slot carries the mark.
fn ours(ctx: &Ctx<'_>, player: Uuid) -> bool {
    ctx.player(player).menu().slot(0).is_ok_and(|first| is_marked(&first))
}

/// A click. In the plugin's menus nothing ever moves.
pub fn on_click(core: &Arc<Core>, ctx: &Ctx<'_>, e: &mut ClickEvent<'_>) -> Result<()> {
    if e.flags() & menu_flag::PLUGIN == 0 || !ours(ctx, e.player()) {
        return Ok(());
    }
    e.cancel();
    let player = e.player();
    let Some(open) = session(core, player).filter(|s| owns(core, ctx, player, s.serial)) else {
        return Ok(());
    };
    // Only plain clicks act; number keys, drops and double clicks do nothing.
    let mode = e.click();
    let Ok(slot) = u32::try_from(e.slot()) else {
        return Ok(());
    };
    if (mode != click::PICKUP && mode != click::QUICK_MOVE) || slot >= ROWS * 9 {
        return Ok(());
    }
    // Acting in the next step keeps the click itself quick and lets menus change.
    let core = Arc::clone(core);
    scheduler::run_on(Owner::of_entity(player), 0, move |ctx| {
        if !owns(&core, ctx, player, open.serial) {
            return Ok(());
        }
        if slot == CLOSE_SLOT {
            return ctx.player(player).close_menu();
        }
        match open.kind {
            Kind::Rewards => rewards::click(&core, ctx, player, open.serial, slot),
            Kind::Settings => settings::click(&core, ctx, player, slot),
        }
    })?;
    Ok(())
}

/// A drag over one of the plugin's menus is cancelled as well.
pub fn on_drag(ctx: &Ctx<'_>, e: &mut DragEvent<'_>) -> Result<()> {
    if ours(ctx, e.player()) {
        e.cancel();
    }
    Ok(())
}

/// A menu closed, or another one took its place.
pub fn on_close(core: &Core, e: &mut MenuEvent<'_>) {
    lock(&core.sessions).remove(&id(e.player()));
}

/// Closes the plugin's menus.
pub fn close_all(core: &Core, ctx: &Ctx<'_>) {
    let players: Vec<u128> = lock(&core.sessions).drain().map(|(player, _)| player).collect();
    for player in players {
        if let Err(e) = ctx.player(crate::state::uuid(player)).close_menu() {
            soulshale_plugin::debug!("could not close a menu: {e}");
        }
    }
}
