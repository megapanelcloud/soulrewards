//! What the plugin holds while it runs. Locks are held for a moment, never over a call into
//! the server.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use soulshale_plugin::Uuid;

use crate::config::Settings;
use crate::game::disk::Reads;
use crate::game::external::Waiting;
use crate::game::items::ItemFacts;
use crate::lang::Languages;
use crate::logic::language::Readers;
use crate::logic::resets::Resets;
use crate::menus::Session;
use crate::storage::Storage;

/// Everything read from the files. Replaced as a whole on reload.
pub struct Catalog {
    /// `config.yml`.
    pub settings: Settings,
    /// The texts.
    pub lang: Languages,
    /// What the server knows of the items in the rewards.
    pub items: HashMap<String, ItemFacts>,
}

impl Catalog {
    /// Reads all files. Broken parts are left out and listed; an error when `config.yml`
    /// itself cannot be read.
    pub fn read(
        storage: &Storage,
        readers: &Arc<Readers>,
        problems: &mut Vec<String>,
    ) -> Result<Catalog, String> {
        let settings = storage.config().and_then(|text| Settings::read(&text, problems));
        let settings = settings.map_err(|e| format!("config.yml cannot be read: {e}"))?;
        Ok(Catalog::with(settings, storage, readers, problems))
    }

    /// What counts at a start with an unreadable `config.yml`: every reward is off, so that
    /// nobody gets what the admin did not mean to give.
    #[must_use]
    pub fn closed(storage: &Storage, readers: &Arc<Readers>, problems: &mut Vec<String>) -> Catalog {
        Catalog::with(Settings::default(), storage, readers, problems)
    }

    fn with(
        settings: Settings,
        storage: &Storage,
        readers: &Arc<Readers>,
        problems: &mut Vec<String>,
    ) -> Catalog {
        let files = storage.languages(problems);
        let lang = Languages::new(settings.language.as_deref(), &files, Arc::clone(readers), problems);
        Catalog { settings, lang, items: HashMap::new() }
    }
}

/// What placeholders answer from: a copy of an online player's numbers. By reward, the time it
/// opens; `None` for a reward closed to the player.
pub type Snapshot = [Option<u64>; 3];

/// The shared state.
pub struct Core {
    /// The files.
    pub storage: Storage,
    catalog: Mutex<Arc<Catalog>>,
    /// The client language of the players online.
    pub readers: Arc<Readers>,
    resets: Mutex<Resets>,
    /// Placeholder values by player.
    pub snapshots: Mutex<HashMap<u128, Snapshot>>,
    /// Open menus by player.
    pub sessions: Mutex<HashMap<u128, Session>>,
    /// Commands and money on their way out of a player's record.
    pub external: Mutex<HashMap<u128, Waiting>>,
    /// Player files being read in the background.
    pub reads: Reads,
    /// The latest request to save a player.
    pub saves: Mutex<HashMap<u128, u64>>,
    /// The fireworks of rewards: they hurt nobody.
    pub fireworks: Mutex<Vec<(u128, u64)>>,
    serial: AtomicU64,
    /// Tells the menu tokens of this run from those of earlier ones.
    nonce: u64,
}

/// Locks, also after a handler failed while holding it: the data stays usable.
pub fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The number of a player, as map key.
#[must_use]
pub fn id(uuid: Uuid) -> u128 {
    uuid.to_u128()
}

/// The player of a map key.
#[must_use]
#[allow(clippy::cast_possible_truncation, reason = "the two halves")]
pub fn uuid(id: u128) -> Uuid {
    Uuid { hi: (id >> 64) as u64, lo: id as u64 }
}

/// Milliseconds since 1970.
#[must_use]
pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

impl Core {
    /// Reads the files. `broken` lists lines of `resets.txt` that cannot be read; the file is
    /// kept under another name then, before it is ever written again.
    pub fn new(storage: Storage, broken: &mut Vec<String>) -> Result<Core, String> {
        // `enable` reads the files again and reports what is wrong with them.
        let mut unused = Vec::new();
        let readers = Arc::default();
        let catalog = Catalog::read(&storage, &readers, &mut unused)
            .unwrap_or_else(|_| Catalog::closed(&storage, &readers, &mut unused));
        let (resets, unread) = Resets::read(&storage.resets()?);
        if !unread.is_empty() {
            let copy = storage.keep_resets(now())?;
            broken.extend(unread);
            broken.push(format!("the old file is kept as {copy}"));
        }
        Ok(Core {
            storage,
            catalog: Mutex::new(Arc::new(catalog)),
            readers,
            resets: Mutex::new(resets),
            snapshots: Mutex::default(),
            sessions: Mutex::default(),
            external: Mutex::default(),
            reads: Reads::default(),
            saves: Mutex::default(),
            fireworks: Mutex::default(),
            serial: AtomicU64::new(1),
            nonce: now(),
        })
    }

    /// The settings and texts.
    #[must_use]
    pub fn catalog(&self) -> Arc<Catalog> {
        Arc::clone(&lock(&self.catalog))
    }

    /// Puts freshly read files into use.
    pub fn replace(&self, catalog: Catalog) {
        *lock(&self.catalog) = Arc::new(catalog);
    }

    /// The reset numbers of a player.
    #[must_use]
    pub fn resets_of(&self, player: Uuid) -> [u64; 3] {
        lock(&self.resets).of(id(player))
    }

    /// Resets rewards of a player and saves that.
    pub fn reset(&self, player: Uuid, rewards: &[crate::logic::reward::Reward]) {
        let mut resets = lock(&self.resets);
        resets.reset(id(player), rewards, now());
        // Queued while locked, so that an older content never overtakes a newer.
        self.storage.save_resets(resets.write());
    }

    /// Drops what is remembered about a player who left.
    pub fn forget(&self, player: Uuid) {
        self.readers.forget(id(player));
        lock(&self.sessions).remove(&id(player));
        lock(&self.snapshots).remove(&id(player));
        lock(&self.saves).remove(&id(player));
    }

    /// A number never used before in this run.
    pub fn serial(&self) -> u64 {
        self.serial.fetch_add(1, Ordering::Relaxed)
    }

    /// The mark of one menu session.
    #[must_use]
    pub fn token(&self, serial: u64) -> String {
        format!("{}:{serial}", self.nonce)
    }
}
