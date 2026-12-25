//! A player's state in its own data, which the server saves together with the inventory: what
//! was claimed and what was given are always saved as one.

use std::sync::Arc;

use soulshale_plugin::nbt::{Compound, Nbt};
use soulshale_plugin::prelude::*;
use soulshale_plugin::{DataHolder, OfflinePlayer, Player, Uuid, raw, scheduler};

use crate::logic::claim;
use crate::logic::reward::ALL;
use crate::logic::state::State;
use crate::logic::text::uuid;
use crate::state::{Catalog, Core, id, lock, now};

const KEY: &str = "state";
/// The key in the saved file.
const SAVED_KEY: &str = "soulrewards:state";

/// The player's state. A state this version cannot read is an error, never a new one: that
/// would open every reward again.
pub fn load(ctx: &Ctx<'_>, player: Uuid) -> Result<State> {
    let Some(text) = ctx.entity(player).get_data::<String>(KEY)? else {
        return Ok(State::default());
    };
    State::decode(&text).ok_or_else(|| Error::msg("the player's reward data cannot be read"))
}

/// Whether the player's record can be read; tells the player and the server log when not.
pub fn usable(catalog: &Catalog, ctx: &Ctx<'_>, player: Uuid) -> Result<bool> {
    let Err(e) = load(ctx, player) else {
        return Ok(true);
    };
    soulshale_plugin::error!("player {}: {e}", uuid(player.to_u128()));
    Player::new(player).send(catalog.lang.message(player, "state-unreadable", &[]))?;
    Ok(false)
}

/// Writes it.
pub fn store(ctx: &Ctx<'_>, player: Uuid, state: &mut State) -> Result<()> {
    state.revision += 1;
    ctx.entity(player).put_data(KEY, state.encode())
}

/// Loads it, notes a new player's first visit and cuts waits that are too long.
pub fn open(catalog: &Catalog, ctx: &Ctx<'_>, player: Uuid) -> Result<State> {
    let mut state = load(ctx, player)?;
    let mut new = false;
    for reward in ALL {
        let def = catalog.settings.reward(reward);
        // Rewards that are off note nothing, or a broken config would open them for later.
        if !def.enabled {
            continue;
        }
        new |= claim::start(&mut state, reward, def.open_on_first_join, def.cooldown, now());
        if def.cooldown_sure {
            new |= claim::shorten(&mut state, reward, def.cooldown, now());
        }
    }
    if new {
        store(ctx, player, &mut state)?;
    }
    Ok(state)
}

/// Ticks before a save that was asked for.
pub const SAVE_TICKS: u32 = 4;

/// Asks the server to save the player a few ticks from now, after the last request: whatever
/// another plugin puts on the player right after a payment is then in the file too.
pub fn save_later(core: &Arc<Core>, player: Uuid) {
    let serial = core.serial();
    lock(&core.saves).insert(id(player), serial);
    let core = Arc::clone(core);
    let task = scheduler::run_on(Owner::of_entity(player), u64::from(SAVE_TICKS), move |ctx| {
        let latest = {
            let mut saves = lock(&core.saves);
            let latest = saves.get(&id(player)) == Some(&serial);
            if latest {
                saves.remove(&id(player));
            }
            latest
        };
        if latest && let Err(e) = raw::players::save_live(ctx, player) {
            soulshale_plugin::warn!("could not save a player: {e}");
        }
        Ok(())
    });
    if let Err(e) = task {
        soulshale_plugin::warn!("could not save a player: {e}");
    }
}

fn saved_revision(data: &[u8]) -> Option<u64> {
    let root = Compound::from_bytes(data).ok()?;
    let Some(Nbt::Compound(values)) = root.get("BukkitValues") else {
        return None;
    };
    let Some(Nbt::String(text)) = values.get(SAVED_KEY) else {
        return None;
    };
    State::decode(text).map(|state| state.revision)
}

/// Whether the player's file on disk holds this change or a newer one.
pub fn on_disk(player: Uuid, revision: u64) -> Result<bool> {
    let player = OfflinePlayer::of(player);
    // Asked first because it costs next to nothing: reading the whole file at every tick of a
    // save would not.
    if !player.data_on_disk()? {
        return Ok(false);
    }
    let shown = player.saved_data()?.is_some_and(|data| saved_revision(&data) >= Some(revision));
    // Asked after the read: what was read, or something newer, then survives a kill.
    Ok(shown && player.data_on_disk()?)
}
