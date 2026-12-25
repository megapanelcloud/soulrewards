//! A player's state in its own data, which the server saves together with the inventory: what
//! was claimed and what was given are always saved as one.

use soulshale_plugin::nbt::{Compound, Nbt};
use soulshale_plugin::prelude::*;
use soulshale_plugin::{DataHolder, OfflinePlayer, Uuid, raw};

use crate::logic::claim;
use crate::logic::reward::ALL;
use crate::logic::state::State;
use crate::state::{Catalog, now};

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

/// Writes it.
pub fn store(ctx: &Ctx<'_>, player: Uuid, state: &mut State) -> Result<()> {
    state.revision += 1;
    ctx.entity(player).put_data(KEY, state.encode())
}

/// Loads it and notes a new player's first visit.
pub fn open(catalog: &Catalog, ctx: &Ctx<'_>, player: Uuid) -> Result<State> {
    let mut state = load(ctx, player)?;
    let mut new = false;
    for reward in ALL {
        let def = catalog.settings.reward(reward);
        new |= claim::start(&mut state, reward, def.open_on_first_join, def.cooldown, now());
    }
    if new {
        store(ctx, player, &mut state)?;
    }
    Ok(state)
}

/// Asks the server to save the player now.
pub fn save(ctx: &Ctx<'_>, player: Uuid) {
    if let Err(e) = raw::players::save_live(ctx, player) {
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
    let shown = player.saved_data()?.is_some_and(|data| saved_revision(&data) >= Some(revision));
    // Asked after the read: what was read, or something newer, then survives a kill.
    Ok(shown && player.data_on_disk()?)
}
