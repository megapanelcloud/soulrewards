//! Commands, and money of economies other than `SoulBasics`, live outside the player's data.
//! They are struck from the record and run only once that is on disk, so a crash can at worst
//! lose them and never runs them twice.
//!
//! The strike itself waits until the file shows the record that still owes them: while the
//! player's data cannot be written, nothing is struck. A strike the file does not show in time
//! is undone.

use std::sync::Arc;

use soulshale_plugin::prelude::*;
use soulshale_plugin::services::{Economy, Refusal};
use soulshale_plugin::{ErrorCode, OfflinePlayer, Player, Sender, Uuid, scheduler};

use crate::game::deliver::{self, Left};
use crate::game::{disk, join, profile};
use crate::logic::money;
use crate::logic::state::{Command, Owed};
use crate::logic::text::uuid as uuid_text;
use crate::state::{Core, id, lock};

/// An economy that ties what it is given to the player's own save.
const TIED_ECONOMY: &str = "SoulBasics";
/// Looks at every tick before looking once a second.
const QUICK_LOOKS: u32 = 40;
const SLOW_TICKS: u64 = 20;
/// Slow looks between two requests to save again, and before the server log is told.
const RESAVE: u32 = 10;
const WARN: u32 = 30;
/// Ticks the file has to show a strike, doubled after each failure up to 32 times.
const STRUCK_LOOKS: u32 = 20;

/// What waits for the player's file.
#[derive(Debug, Default)]
pub struct Waiting {
    /// Tells this entry from an earlier one of the player, for an answer that comes late.
    serial: u64,
    /// The player was told nothing yet and hears when something has arrived.
    tell: bool,
    /// The change of the record the file has to show.
    revision: u64,
    /// The saved data shows it; it may still be on its way to the file.
    seen: bool,
    /// What has been struck; `None` while the record still owes it.
    taken: Option<Owed>,
    looks: u32,
    failures: u32,
}

/// Whether money may be given in the same step as the record; `None` without an economy.
pub fn tied() -> Option<bool> {
    Economy::name().ok().map(|name| name == TIED_ECONOMY)
}

/// How a payment ended.
pub enum Paid {
    Done,
    /// Nothing was paid; to be tried again later.
    Waiting,
    /// It may have been paid: never tried again.
    Unknown,
}

pub fn pay(player: Uuid, cents: u64) -> Paid {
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

fn loose_money(owed: &Owed) -> bool {
    owed.money > 0 && tied() == Some(false)
}

/// Whether money of this player is on its way through here.
pub fn pays(core: &Core, player: Uuid, owed: &Owed) -> bool {
    loose_money(owed) && lock(&core.external).contains_key(&id(player))
}

/// Begins with what the record of `revision` owes outside the player's data, if anything and
/// if nothing is on its way already.
pub fn start(core: &Arc<Core>, player: Uuid, owed: &Owed, revision: u64) -> Result<bool> {
    if owed.commands.is_empty() && !loose_money(owed) {
        return Ok(false);
    }
    let serial = core.serial();
    {
        let mut all = lock(&core.external);
        if all.contains_key(&id(player)) {
            return Ok(false);
        }
        all.insert(id(player), Waiting { serial, revision, ..Waiting::default() });
    }
    profile::save_later(core, player);
    look_later(core, player, serial, 1)?;
    Ok(true)
}

/// Says "arrived" once what is on its way has been paid or run: it was waiting and nothing of it
/// has reached the player yet.
pub fn tell_when_done(core: &Core, player: Uuid) {
    if let Some(waiting) = lock(&core.external).get_mut(&id(player)) {
        waiting.tell = true;
    }
}

/// Nothing keeps looking after an error: what was struck goes back, the next delivery starts
/// over.
fn kept(core: &Core, ctx: &Ctx<'_>, player: Uuid, done: Result<()>) -> Result<()> {
    if done.is_err() {
        restore(core, ctx, player)?;
    }
    done
}

fn look_later(core: &Arc<Core>, player: Uuid, serial: u64, ticks: u64) -> Result<()> {
    let core = Arc::clone(core);
    scheduler::run_on(Owner::of_entity(player), ticks, move |ctx| {
        kept(&core, ctx, player, look(&core, ctx, player, serial))
    })?;
    Ok(())
}

/// A copy of this entry; `None` once it is gone.
fn entry(core: &Core, player: Uuid, serial: u64) -> Option<Looking> {
    let all = lock(&core.external);
    let w = all.get(&id(player)).filter(|w| w.serial == serial)?;
    Some(Looking { revision: w.revision, seen: w.seen, struck: w.taken.is_some(), looks: w.looks })
}

struct Looking {
    revision: u64,
    seen: bool,
    struck: bool,
    looks: u32,
}

fn look(core: &Arc<Core>, ctx: &Ctx<'_>, player: Uuid, serial: u64) -> Result<()> {
    let Some(Looking { revision, seen, looks, .. }) = entry(core, player, serial) else {
        return Ok(());
    };
    // The save asked for cannot have run yet: not worth reading the file. [`saved`] reads right
    // after it; reading here makes up for a save that was put off.
    if !seen && looks + 1 < profile::SAVE_TICKS {
        return missing(core, ctx, player, serial);
    }
    if seen {
        return found(core, ctx, player, serial);
    }
    let asked = disk::ask(core, player, revision, move |core, ctx, shown| {
        // Meanwhile the player may have left or the entry may have changed.
        if entry(core, player, serial).is_none_or(|now| now.revision != revision) {
            return Ok(());
        }
        if let Some(waiting) = lock(&core.external).get_mut(&id(player)) {
            waiting.seen |= shown;
        }
        let done = if shown { found(core, ctx, player, serial) } else { missing(core, ctx, player, serial) };
        kept(core, ctx, player, done)
    })?;
    if asked {
        return Ok(());
    }
    // Others are being read: not counted as a look.
    look_later(core, player, serial, 1)
}

/// Called right after the player was saved: reads at once whether the record waited for is in
/// the saved data, and acts with the answer. A crash between the write and the act loses
/// commands, so no tick is to be wasted.
pub fn saved(core: &Arc<Core>, player: Uuid) {
    let waiting = lock(&core.external).get(&id(player)).filter(|w| !w.seen).map(|w| (w.serial, w.revision));
    let Some((serial, revision)) = waiting else {
        return;
    };
    let asked = disk::ask(core, player, revision, move |core, ctx, shown| {
        let taken = if shown { take_over(core, player, serial, revision) } else { None };
        match taken {
            Some(serial) => kept(core, ctx, player, found(core, ctx, player, serial)),
            None => Ok(()),
        }
    });
    if let Err(e) = asked {
        soulshale_plugin::warn!("a read of a player file is dropped: {e}");
    }
}

/// Gives the entry a new number, so that the looks under way end and only the caller goes on.
/// `None` when the entry is not the one asked about any more, or was seen meanwhile.
fn take_over(core: &Core, player: Uuid, serial: u64, revision: u64) -> Option<u64> {
    let new = core.serial();
    let mut all = lock(&core.external);
    let waiting = all.get_mut(&id(player))?;
    if waiting.serial != serial || waiting.revision != revision || waiting.seen {
        return None;
    }
    waiting.serial = new;
    waiting.seen = true;
    Some(new)
}

/// The saved data shows the record. Once that is on disk, strikes what it owes or runs what is
/// struck. Asking costs next to nothing, so this is done at once and at every look.
fn found(core: &Arc<Core>, ctx: &Ctx<'_>, player: Uuid, serial: u64) -> Result<()> {
    if !OfflinePlayer::of(player).data_on_disk().unwrap_or(false) {
        return missing(core, ctx, player, serial);
    }
    if entry(core, player, serial).is_some_and(|now| !now.struck) {
        return strike(core, ctx, player, serial);
    }
    let waited = lock(&core.external).remove(&id(player));
    match waited.map(|w| (w.taken, w.tell)) {
        Some((Some(taken), tell)) => run(core, ctx, player, taken, tell),
        _ => Ok(()),
    }
}

/// The record that owes is safely there: takes it out and saves that.
fn strike(core: &Arc<Core>, ctx: &Ctx<'_>, player: Uuid, serial: u64) -> Result<()> {
    let mut state = profile::load(ctx, player)?;
    let alive = ctx.entity(player).health().is_ok_and(|health| health > 0.0);
    let loose = loose_money(&state.owed);
    // Delivered meanwhile, or the player died: the next delivery takes care of it.
    if !alive || (state.owed.commands.is_empty() && !loose) {
        lock(&core.external).remove(&id(player));
        return Ok(());
    }
    let taken = Owed {
        commands: std::mem::take(&mut state.owed.commands),
        money: if loose { std::mem::take(&mut state.owed.money) } else { 0 },
        ..Owed::default()
    };
    profile::store(ctx, player, &mut state)?;
    if let Some(waiting) = lock(&core.external).get_mut(&id(player)) {
        waiting.revision = state.revision;
        waiting.seen = false;
        waiting.taken = Some(taken);
        waiting.looks = 0;
    }
    profile::save_later(core, player);
    look_later(core, player, serial, 1)
}

/// The file does not show the record yet.
fn missing(core: &Arc<Core>, ctx: &Ctx<'_>, player: Uuid, serial: u64) -> Result<()> {
    let (looks, limit, struck) = match lock(&core.external).get_mut(&id(player)) {
        Some(w) => {
            w.looks += 1;
            (w.looks, STRUCK_LOOKS << w.failures.min(5), w.taken.is_some())
        }
        None => return Ok(()),
    };
    if struck && looks >= limit {
        return put_back(core, ctx, player, serial);
    }
    if struck || looks < QUICK_LOOKS {
        return look_later(core, player, serial, 1);
    }
    // A save that failed is asked for again now and then.
    let slow = looks - QUICK_LOOKS;
    if slow == WARN {
        soulshale_plugin::warn!(
            "the data of {} cannot be saved; its reward commands and money wait",
            uuid_text(player.to_u128())
        );
    }
    if slow % RESAVE == RESAVE - 1 {
        profile::save_later(core, player);
    }
    look_later(core, player, serial, SLOW_TICKS)
}

/// A strike that does not reach the disk is undone before a crash could keep it, and tried
/// again once the record is on disk.
fn put_back(core: &Arc<Core>, ctx: &Ctx<'_>, player: Uuid, serial: u64) -> Result<()> {
    let taken = lock(&core.external).get_mut(&id(player)).and_then(|w| w.taken.take());
    let Some(taken) = taken else {
        return Ok(());
    };
    let mut state = profile::load(ctx, player)?;
    state.owed.add(taken);
    profile::store(ctx, player, &mut state)?;
    if let Some(waiting) = lock(&core.external).get_mut(&id(player)) {
        waiting.revision = state.revision;
        waiting.seen = false;
        waiting.looks = 0;
        waiting.failures += 1;
    }
    profile::save_later(core, player);
    look_later(core, player, serial, 1)
}

/// Whether the command did something.
fn run_command(ctx: &Ctx<'_>, player: Uuid, command: &Command) -> Result<bool> {
    let world = ctx.entity(player).location()?.world;
    let sender = if command.as_player { Sender::Player(player) } else { Sender::Console };
    let result = ctx.world(world).run_command(sender, &command.line)?;
    if result.parsed == 0 {
        soulshale_plugin::warn!(
            "a reward command did nothing, check it (vanilla commands take no UUID where they \
             want a player): {}",
            command.line
        );
    }
    Ok(result.parsed > 0)
}

/// Runs what was struck and is now safely recorded.
fn run(core: &Arc<Core>, ctx: &Ctx<'_>, player: Uuid, taken: Owed, tell: bool) -> Result<()> {
    let paid_money = taken.money > 0;
    let mut waits = 0;
    let mut arrived = false;
    if paid_money {
        match pay(player, taken.money) {
            Paid::Done => arrived = true,
            Paid::Unknown => {}
            Paid::Waiting => {
                let mut state = profile::load(ctx, player)?;
                state.owed.money = state.owed.money.saturating_add(taken.money);
                profile::store(ctx, player, &mut state)?;
                waits = state.owed.money;
            }
        }
    }
    for command in &taken.commands {
        match run_command(ctx, player, command) {
            Ok(ran) => arrived |= ran,
            Err(e) => soulshale_plugin::warn!("a reward command failed: {}: {e}", command.line),
        }
    }
    profile::save_later(core, player);
    // After the commands: a message that fails must not keep them from running.
    let left = Left { money: waits, ..Left::default() };
    // Not beside "your money waits": the two read as a contradiction.
    let told = if tell && arrived && waits == 0 {
        let text = core.catalog().lang.message(player, "delivered", &[]);
        Player::new(player).send(text)
    } else {
        join::tell_waiting(&core.catalog(), player, left)
    };
    if let Err(e) = told {
        soulshale_plugin::debug!("could not tell a player about waiting rewards: {e}");
    }
    // What was claimed in the meantime. Money is looked at only after a round without any, so
    // that a refusal is not tried again and again.
    let owed = profile::load(ctx, player)?.owed;
    if !owed.commands.is_empty() || (!paid_money && loose_money(&owed)) {
        deliver::deliver(core, ctx, player)?;
    }
    Ok(())
}

/// Puts what was struck and has not run back into the record: the player leaves or the server
/// stops.
pub fn restore(core: &Core, ctx: &Ctx<'_>, player: Uuid) -> Result<()> {
    let taken = lock(&core.external).remove(&id(player)).and_then(|w| w.taken);
    let Some(taken) = taken else {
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
