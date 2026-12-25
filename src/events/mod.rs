//! What the plugin listens to.

use std::sync::Arc;

use soulshale_plugin::prelude::*;
use soulshale_plugin::{Concurrent, Priority, event, scheduler};

use crate::SoulRewards;
use crate::game::{deliver, external, join};
use crate::menus;
use crate::state::{id, lock};

/// Registers every handler.
pub fn register(load: &mut Load<SoulRewards, Concurrent>) -> Result<()> {
    // Sent as a player joins and on every change of the client's options.
    load.on::<event::PlayerClientOptions>().handle(|this, _, e| {
        this.core.readers.set(e.player().to_u128(), e.locale());
        Ok(())
    })?;
    load.on::<event::PlayerJoin>().handle(|this, _, e| {
        let (core, player) = (Arc::clone(&this.core), e.player());
        // A moment later: the client has loaded the world and permissions are there.
        let delay = core.catalog().settings.join_delay.max(1);
        scheduler::run_on(Owner::of_entity(player), delay, move |ctx| join::welcome(&core, ctx, player))?;
        Ok(())
    })?;
    load.on::<event::PlayerRespawn>().handle(|this, _, e| {
        let (core, player) = (Arc::clone(&this.core), e.player());
        scheduler::run_on(Owner::of_entity(player), 10, move |ctx| {
            let left = deliver::deliver(&core, ctx, player)?;
            join::tell_waiting(&core.catalog(), player, left)
        })?;
        Ok(())
    })?;
    // First: what waits goes back into the player's data before that is saved.
    load.on::<event::PlayerLeave>().priority(Priority::LOWEST).handle(|this, ctx, e| {
        let restored = external::restore(&this.core, ctx, e.player());
        this.core.forget(e.player());
        restored
    })?;
    load.on::<event::InventoryClick>().handle(|this, ctx, e| menus::on_click(&this.core, ctx, e))?;
    load.on::<event::InventoryDrag>().handle(|_, ctx, e| menus::on_drag(ctx, e))?;
    // Nested: closing a menu from this plugin ends its session like any other close.
    load.on::<event::InventoryClose>().nested().handle(|this, _, e| {
        menus::on_close(&this.core, e);
        Ok(())
    })?;
    // The fireworks of rewards are for show and hurt nobody.
    load.on::<event::EntityDamage>().handle(|this, _, e| {
        let by = id(e.direct());
        if lock(&this.core.fireworks).iter().any(|(rocket, _)| *rocket == by) {
            e.cancel();
        }
        Ok(())
    })?;
    Ok(())
}
