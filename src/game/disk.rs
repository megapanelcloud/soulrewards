//! Looking into player files off the players' threads: reading a large one takes ticks. The
//! background threads are shared by all plugins, so only a few reads run at once, and none is
//! left when the plugin stops.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use soulshale_plugin::prelude::*;
use soulshale_plugin::{Uuid, scheduler};

use crate::game::profile;
use crate::state::Core;

const AT_ONCE: usize = 2;
/// The longest a stopping plugin waits for reads under way.
const STOP_WAIT: Duration = Duration::from_secs(1);

/// The reads under way.
#[derive(Debug, Default)]
pub struct Reads {
    running: AtomicUsize,
    stopped: AtomicBool,
}

impl Reads {
    /// Waits for the reads under way; what they find is dropped and they call the server no more.
    pub fn stop(&self) {
        self.stopped.store(true, Ordering::SeqCst);
        let until = Instant::now() + STOP_WAIT;
        while self.running.load(Ordering::SeqCst) > 0 && Instant::now() < until {
            thread::sleep(Duration::from_millis(5));
        }
    }

    fn stopped(&self) -> bool {
        self.stopped.load(Ordering::SeqCst)
    }
}

/// One of the reads allowed at once, given back when it is dropped.
struct Turn(Arc<Core>);

impl Drop for Turn {
    fn drop(&mut self) {
        self.0.reads.running.fetch_sub(1, Ordering::SeqCst);
    }
}

fn turn(core: &Arc<Core>) -> Option<Turn> {
    let taken = core
        .reads
        .running
        .try_update(Ordering::SeqCst, Ordering::SeqCst, |running| (running < AT_ONCE).then_some(running + 1));
    taken.is_ok().then(|| Turn(Arc::clone(core)))
}

/// Reads whether the player's saved data holds the change of `revision` and calls `then` with
/// that on the player's owner. `false` when too many reads are under way: ask again later.
pub fn ask(
    core: &Arc<Core>,
    player: Uuid,
    revision: u64,
    then: impl FnOnce(&Arc<Core>, &Ctx<'_>, bool) -> Result<()> + Send + 'static,
) -> Result<bool> {
    let Some(turn) = turn(core) else {
        return Ok(false);
    };
    scheduler::run_async(move || {
        let core = Arc::clone(&turn.0);
        if core.reads.stopped() {
            return;
        }
        let shown = profile::saved(player, revision).unwrap_or(false);
        if core.reads.stopped() {
            return;
        }
        let back = scheduler::run_on(Owner::of_entity(player), 0, {
            let core = Arc::clone(&core);
            move |ctx| then(&core, ctx, shown)
        });
        if let Err(e) = back {
            soulshale_plugin::warn!("a read of a player file is dropped: {e}");
        }
    })?;
    Ok(true)
}
