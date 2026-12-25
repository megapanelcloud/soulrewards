//! `SoulRewards`: daily, weekly and monthly rewards, after the example of `DailyRewards`. This
//! file only starts the plugin and registers it.

mod commands;
mod config;
mod events;
mod game;
mod lang;
pub mod logic;
mod menus;
mod placeholders;
mod state;
mod storage;

use std::sync::Arc;

use soulshale_plugin::{
    Concurrent, ConcurrentPlugin, Ctx, Error, Load, Owner, Player, Result, data_dir, scheduler,
};

use crate::game::{disk, external, items, join};
use crate::state::{Catalog, Core};
use crate::storage::Storage;

struct SoulRewards {
    core: Arc<Core>,
}

impl ConcurrentPlugin for SoulRewards {
    fn load(load: &mut Load<Self, Concurrent>) -> Result<Self> {
        let storage = Storage::new(data_dir()?);
        storage
            .write_defaults()
            .map_err(|e| Error::msg(format!("the default files cannot be written: {e}")))?;
        let mut broken = Vec::new();
        let core = Core::new(storage, &mut broken)
            .map_err(|e| Error::msg(format!("the saved data cannot be read: {e}")))?;
        for line in broken {
            soulshale_plugin::warn!("{line}");
        }
        let core = Arc::new(core);
        commands::register(load)?;
        events::register(load)?;
        placeholders::register(Arc::clone(&core));
        Ok(SoulRewards { core })
    }

    /// Items and worlds exist only once the server has its data.
    fn enable(&self, _ctx: &Ctx<'_>) -> Result<()> {
        let mut problems = Vec::new();
        let readers = &self.core.readers;
        let mut catalog = Catalog::read(&self.core.storage, readers, &mut problems).unwrap_or_else(|e| {
            soulshale_plugin::error!("{e}; every reward is off until it is fixed and reloaded");
            Catalog::closed(&self.core.storage, readers, &mut problems)
        });
        if catalog.settings.old_language {
            soulshale_plugin::info!(
                "config.yml: `language: en_us` of version 1 is read as `auto`, each player reads \
                 its client's language. For English for all set config-version: 2"
            );
        }
        items::check(&mut catalog, &mut problems);
        for problem in problems {
            soulshale_plugin::warn!("{problem}");
        }
        self.core.replace(catalog);
        let core = Arc::clone(&self.core);
        scheduler::every(Owner::Global, 20, 20, move |_| {
            disk::watch(&core);
            Ok(())
        })?;
        // After a plugin reload players are online already.
        for player in Player::online()? {
            let (core, player) = (Arc::clone(&self.core), player.uuid());
            scheduler::run_on(Owner::of_entity(player), 1, move |ctx| {
                // What was open before the reload is unknown.
                if let Err(e) = ctx.player(player).close_menu() {
                    soulshale_plugin::debug!("could not close a menu: {e}");
                }
                join::welcome(&core, ctx, player)
            })?;
        }
        Ok(())
    }

    fn disable(&self, ctx: &Ctx<'_>) -> Result<()> {
        self.core.reads.stop();
        external::restore_all(&self.core, ctx);
        menus::close_all(&self.core, ctx);
        self.core.storage.flush();
        Ok(())
    }
}

soulshale_plugin::export_plugin!(concurrent SoulRewards);
