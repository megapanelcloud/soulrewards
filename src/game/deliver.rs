//! Handing out what a player is owed. Items, levels and `SoulBasics` money are saved as one with
//! the record that they were given. Commands, and money of other economies, live outside the
//! player's data: they are struck from the record first and run only once that is on disk, so a
//! crash can at worst lose them and never runs them twice.

use std::sync::Arc;

use soulshale_plugin::prelude::*;
use soulshale_plugin::services::{Economy, Refusal};
use soulshale_plugin::{ErrorCode, ItemStack, Player, Sender, Uuid, scheduler};

use crate::game::{items, profile};
use crate::logic::money;
use crate::logic::state::{Command, Owed, State};
use crate::logic::text::uuid as uuid_text;
use crate::state::{Core, id, lock};

/// An economy that ties what it is given to the player's own save.
const TIED_ECONOMY: &str = "SoulBasics";
/// Ticks between two looks at the player's file, and looks before giving up (30 s).
const LOOK_TICKS: u64 = 2;
const LOOKS: u32 = 300;

/// What is left after a delivery.
#[derive(Clone, Copy, Debug, Default)]
pub struct Left {
    /// Something was handed out.
    pub gave: bool,
    /// Items wait for room.
    pub items: bool,
    /// Money waits for the economy.
    pub money: u64,
}

/// How a payment ended.
enum Paid {
    Done,
    /// Nothing was paid; to be tried again later.
    Waiting,
    /// It may have been paid: never tried again.
    Unknown,
}

fn pay(player: Uuid, cents: u64) -> Paid {
    let deposit = || Economy::deposit(player, "", money::to_service(cents));
    let done = deposit().and_then(|outcome| match outcome.refused {
        Some(Refusal::NoAccount) => Economy::create_account(player).and_then(|()| deposit()),
        _ => Ok(outcome),
    });
    match done {
        Ok(outcome) if outcome.refused.is_none() => Paid::Done,
        Ok(outcome) => {
            soulshale_plugin::warn!("the economy refused a reward: {:?}", outcome.refused);
            Paid::Waiting
        }
        Err(e) if e.code() == ErrorCode::NotFound => Paid::Waiting,
        Err(e) => {
            soulshale_plugin::error!(
                "paying {} to {} ended unclearly and is not repeated, please check: {e}",
                money::show(cents),
                uuid_text(player.to_u128())
            );
            Paid::Unknown
        }
    }
}

/// Whether money may be given in the same step as the record; `None` without an economy.
fn tied() -> Option<bool> {
    Economy::name().ok().map(|name| name == TIED_ECONOMY)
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

fn give_tied_money(ctx: &Ctx<'_>, player: Uuid, state: &mut State) -> Result<bool> {
    let cents = state.owed.money;
    if cents == 0 || tied() != Some(true) {
        return Ok(false);
    }
    state.owed.money = 0;
    profile::store(ctx, player, state)?;
    match pay(player, cents) {
        Paid::Done | Paid::Unknown => Ok(true),
        Paid::Waiting => {
            state.owed.money = cents;
            profile::store(ctx, player, state)?;
            Ok(false)
        }
    }
}

/// Hands out everything owed, as far as it goes. A dead player gets nothing yet: its items are
/// dropped already.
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
    left.gave |= give_items(ctx, player, &mut state)?;
    left.gave |= give_levels(ctx, player, &mut state)?;
    left.gave |= give_tied_money(ctx, player, &mut state)?;
    left.items = !state.owed.items.is_empty();
    if start_external(core, ctx, player, &mut state)? {
        left.gave = true;
    } else if left.gave {
        profile::save(ctx, player);
    }
    // Money on its way to another economy is no longer in the record.
    left.money = state.owed.money;
    Ok(left)
}

/// Strikes what lives outside the player's data, saves, and waits for the file.
fn start_external(core: &Arc<Core>, ctx: &Ctx<'_>, player: Uuid, state: &mut State) -> Result<bool> {
    let loose_money = state.owed.money > 0 && tied() == Some(false);
    if (state.owed.commands.is_empty() && !loose_money) || lock(&core.external).contains_key(&id(player)) {
        return Ok(false);
    }
    let taken = Owed {
        commands: std::mem::take(&mut state.owed.commands),
        money: if loose_money { std::mem::take(&mut state.owed.money) } else { 0 },
        ..Owed::default()
    };
    profile::store(ctx, player, state)?;
    lock(&core.external).insert(id(player), taken);
    profile::save(ctx, player);
    look_later(core, player, state.revision, 1)?;
    Ok(true)
}

fn look_later(core: &Arc<Core>, player: Uuid, revision: u64, look: u32) -> Result<()> {
    let core = Arc::clone(core);
    scheduler::run_on(Owner::of_entity(player), LOOK_TICKS, move |ctx| {
        look_at_file(&core, ctx, player, revision, look)
    })?;
    Ok(())
}

fn look_at_file(core: &Arc<Core>, ctx: &Ctx<'_>, player: Uuid, revision: u64, look: u32) -> Result<()> {
    if !lock(&core.external).contains_key(&id(player)) {
        return Ok(());
    }
    if profile::on_disk(player, revision)? {
        let taken = lock(&core.external).remove(&id(player));
        return match taken {
            Some(taken) => run(core, ctx, player, taken),
            None => Ok(()),
        };
    }
    if look >= LOOKS {
        soulshale_plugin::warn!(
            "the data of {} could not be saved; its reward commands and money wait",
            uuid_text(player.to_u128())
        );
        return restore(core, ctx, player);
    }
    // A save that failed is asked for again now and then.
    if look.is_multiple_of(50) {
        profile::save(ctx, player);
    }
    look_later(core, player, revision, look + 1)
}

fn run_command(ctx: &Ctx<'_>, player: Uuid, command: &Command) -> Result<()> {
    let world = ctx.entity(player).location()?.world;
    let sender = if command.as_player { Sender::Player(player) } else { Sender::Console };
    let result = ctx.world(world).run_command(sender, &command.line)?;
    if result.parsed == 0 {
        soulshale_plugin::warn!("a reward command is not a command: {}", command.line);
    }
    Ok(())
}

/// Runs what was struck and is now safely recorded.
fn run(core: &Arc<Core>, ctx: &Ctx<'_>, player: Uuid, taken: Owed) -> Result<()> {
    let paid_money = taken.money > 0;
    if paid_money && matches!(pay(player, taken.money), Paid::Waiting) {
        let mut state = profile::load(ctx, player)?;
        state.owed.money = state.owed.money.saturating_add(taken.money);
        profile::store(ctx, player, &mut state)?;
    }
    for command in &taken.commands {
        if let Err(e) = run_command(ctx, player, command) {
            soulshale_plugin::warn!("a reward command failed: {}: {e}", command.line);
        }
    }
    profile::save(ctx, player);
    // What was claimed in the meantime. Money is looked at only after a round without any, so
    // that a refusal is not tried again and again.
    let owed = profile::load(ctx, player)?.owed;
    if !owed.commands.is_empty() || (!paid_money && owed.money > 0 && tied() == Some(false)) {
        deliver(core, ctx, player)?;
    }
    Ok(())
}

/// Puts what still waits for the file back into the record: the player leaves or the server
/// stops. Nothing of it has run.
pub fn restore(core: &Core, ctx: &Ctx<'_>, player: Uuid) -> Result<()> {
    let Some(taken) = lock(&core.external).remove(&id(player)) else {
        return Ok(());
    };
    let mut state = profile::load(ctx, player)?;
    state.owed.add(taken);
    profile::store(ctx, player, &mut state)
}

/// [`restore`] for everyone, as the plugin stops.
pub fn restore_all(core: &Core, ctx: &Ctx<'_>) {
    let players: Vec<u128> = lock(&core.external).keys().copied().collect();
    for player in players {
        let player = crate::state::uuid(player);
        if let Err(e) = restore(core, ctx, player) {
            let name = Player::new(player).name().unwrap_or_default();
            soulshale_plugin::error!("reward commands of {name} could not be kept: {e}");
        }
    }
}
