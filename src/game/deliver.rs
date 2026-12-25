//! Handing out what a player is owed. Items, levels and `SoulBasics` money are saved as one
//! with the record that they were given; [`external`] sees to the rest.
//!
//! Nothing here saves in the step that pays: `SoulBasics` puts its number for the payment on
//! the player only a moment later, and a file written before that would lose the money in a
//! crash.

use std::sync::Arc;

use soulshale_plugin::prelude::*;
use soulshale_plugin::{ItemStack, Player, Uuid};

use crate::game::external::{self, Paid};
use crate::game::{items, profile};
use crate::logic::state::State;
use crate::state::Core;

/// What is left after a delivery.
#[derive(Clone, Copy, Debug, Default)]
pub struct Left {
    /// Something reached the player.
    pub arrived: bool,
    /// Commands or money of another economy are on their way.
    pub on_way: bool,
    /// Items wait for room.
    pub items: bool,
    /// Money waits for the economy.
    pub money: u64,
}

impl Left {
    /// Something was handed out or is on its way.
    #[must_use]
    pub fn gave(self) -> bool {
        self.arrived || self.on_way
    }
}

/// Stacks while there is a free slot. Each is struck off before it is given.
fn give_items(ctx: &Ctx<'_>, player: Uuid, state: &mut State) -> Result<bool> {
    let mut gave = false;
    while let Some((item, count)) = state.owed.items.first().cloned() {
        if items::free_slots(ctx, player)? == 0 {
            break;
        }
        let part = count.min(items::most_per_stack(&item)?);
        let stack = ItemStack::of(&item, part)?;
        match state.owed.items.first_mut() {
            Some((_, left)) if *left > part => *left -= part,
            _ => {
                state.owed.items.remove(0);
            }
        }
        profile::store(ctx, player, state)?;
        ctx.player(player).give(&stack)?;
        gave = true;
    }
    Ok(gave)
}

fn give_levels(ctx: &Ctx<'_>, player: Uuid, state: &mut State) -> Result<bool> {
    let levels = state.owed.levels;
    if levels == 0 {
        return Ok(false);
    }
    let subject = ctx.player(player);
    let before = subject.xp_level()?;
    state.owed.levels = 0;
    profile::store(ctx, player, state)?;
    subject.set_xp_level(before.saturating_add(i64::from(levels)))?;
    Ok(true)
}

fn give_tied_money(core: &Arc<Core>, ctx: &Ctx<'_>, player: Uuid, state: &mut State) -> Result<bool> {
    let cents = state.owed.money;
    if cents == 0 || external::tied() != Some(true) {
        return Ok(false);
    }
    state.owed.money = 0;
    profile::store(ctx, player, state)?;
    match external::pay(player, cents) {
        Paid::Done => Ok(true),
        // Never paid again, so the record without it has to get to the disk.
        Paid::Unknown => {
            profile::save_later(core, player);
            Ok(false)
        }
        Paid::Waiting => {
            state.owed.money = cents;
            profile::store(ctx, player, state)?;
            Ok(false)
        }
    }
}

/// Says "your waiting reward has arrived" after a delivery of what was waiting: now if something
/// reached the player, else once what is on its way has.
pub fn tell_arrived(core: &Core, player: Uuid, left: Left) -> Result<()> {
    if left.arrived {
        Player::new(player).send(core.catalog().lang.of(Some(player)).message(player, "delivered", &[]))?;
    } else if left.on_way {
        external::tell_when_done(core, player);
    }
    Ok(())
}

/// Hands out everything owed, as far as it goes, and saves a moment later. A dead player gets
/// nothing yet: its items are dropped already.
pub fn deliver(core: &Arc<Core>, ctx: &Ctx<'_>, player: Uuid) -> Result<Left> {
    let mut state = profile::load(ctx, player)?;
    let mut left = Left::default();
    if state.owed.is_empty() {
        return Ok(left);
    }
    if !ctx.entity(player).health().is_ok_and(|health| health > 0.0) {
        left.items = !state.owed.items.is_empty();
        return Ok(left);
    }
    left.arrived |= give_items(ctx, player, &mut state)?;
    left.arrived |= give_levels(ctx, player, &mut state)?;
    left.arrived |= give_tied_money(core, ctx, player, &mut state)?;
    left.items = !state.owed.items.is_empty();
    left.on_way = external::start(core, player, &state.owed, state.revision)?;
    if left.gave() {
        profile::save_later(core, player);
    }
    // Money on its way to another economy does not wait for the player.
    left.money = if external::pays(core, player, &state.owed) { 0 } else { state.owed.money };
    Ok(left)
}
