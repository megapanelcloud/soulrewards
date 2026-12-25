//! Looking into player files off the players' threads: reading a large one takes ticks. The
//! plugin reads on threads of its own, so that a file that hangs holds up nothing of the server
//! or of other plugins, and none is waited for long when the plugin stops.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use soulshale_plugin::prelude::*;
use soulshale_plugin::{Uuid, scheduler};

use crate::game::profile;
use crate::logic::queue::Queue;
use crate::logic::text::uuid as uuid_text;
use crate::state::{Core, id, lock};

/// The longest a stopping plugin waits for reads under way.
const STOP_WAIT: Duration = Duration::from_secs(1);
/// A read under way this long is taken for hung.
const HUNG_AFTER: Duration = Duration::from_secs(3);

type Job = Box<dyn FnOnce(&Arc<Core>) + Send>;

/// The reads waiting and under way.
#[derive(Default)]
pub struct Reads {
    queue: Mutex<Queue<Job>>,
    wake: Condvar,
    /// Set while the queue is locked, so that no thread goes to sleep past it.
    stopped: AtomicBool,
}

impl Reads {
    /// Waits for the reads under way; what they find is dropped and they call the server no more.
    pub fn stop(&self) {
        {
            let mut queue = lock(&self.queue);
            self.stopped.store(true, Ordering::SeqCst);
            queue.clear();
        }
        self.wake.notify_all();
        let until = Instant::now() + STOP_WAIT;
        while lock(&self.queue).reading() && Instant::now() < until {
            thread::sleep(Duration::from_millis(5));
        }
    }

    fn stopped(&self) -> bool {
        self.stopped.load(Ordering::SeqCst)
    }
}

/// Starts the threads that are missing.
fn staff(core: &Arc<Core>) {
    while !core.reads.stopped() && lock(&core.reads.queue).hire() {
        let own = Arc::clone(core);
        let started = thread::Builder::new().name("rewards-reader".into()).spawn(move || serve(&own));
        if let Err(e) = started {
            lock(&core.reads.queue).not_hired();
            soulshale_plugin::warn!("no thread to read player files: {e}");
            return;
        }
    }
}

/// The life of a reading thread.
fn serve(core: &Arc<Core>) {
    let mut queue = lock(&core.reads.queue);
    while !core.reads.stopped() && !queue.retire() {
        let Some((player, job)) = queue.take(Instant::now()) else {
            queue = core.reads.wake.wait(queue).unwrap_or_else(PoisonError::into_inner);
            continue;
        };
        drop(queue);
        job(core);
        queue = lock(&core.reads.queue);
        queue.done(player);
        // The player's next question can be read now, and this thread may be one too many and
        // end without looking for it.
        core.reads.wake.notify_one();
    }
}

/// Called every second: warns of reads that hang and puts another thread in their place.
pub fn watch(core: &Arc<Core>) {
    let hung = lock(&core.reads.queue).overdue(Instant::now(), HUNG_AFTER);
    for player in hung {
        soulshale_plugin::warn!(
            "reading the player file of {} takes more than {} s; the reward commands and money of \
             this player wait",
            uuid_text(player),
            HUNG_AFTER.as_secs()
        );
    }
    staff(core);
}

/// Reads whether the player's saved data holds the change of `revision` and calls `then` with
/// that on the player's owner. An `urgent` read goes ahead of the others, and a newer question
/// about a player replaces one that has not begun.
pub fn ask(
    core: &Arc<Core>,
    player: Uuid,
    revision: u64,
    urgent: bool,
    then: impl FnOnce(&Arc<Core>, &Ctx<'_>, bool) -> Result<()> + Send + 'static,
) {
    let job: Job = Box::new(move |core| {
        let shown = profile::saved(player, revision).unwrap_or(false);
        if core.reads.stopped() {
            return;
        }
        let back = scheduler::run_on(Owner::of_entity(player), 0, {
            let core = Arc::clone(core);
            move |ctx| then(&core, ctx, shown)
        });
        if let Err(e) = back {
            soulshale_plugin::warn!("a read of a player file is dropped: {e}");
        }
    });
    line_up(core, id(player), urgent, job);
}

fn line_up(core: &Arc<Core>, player: u128, urgent: bool, job: Job) {
    lock(&core.reads.queue).push(player, urgent, job);
    staff(core);
    core.reads.wake.notify_one();
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use super::*;
    use crate::storage::Storage;

    #[test]
    fn a_question_behind_a_hung_read_is_read_once_that_ends() {
        let dir = std::env::temp_dir().join(format!("soulrewards-reads-{}", std::process::id()));
        let core = Arc::new(Core::new(Storage::new(dir), &mut Vec::new()).unwrap());
        let (release, hung) = mpsc::channel::<()>();
        let (answer, answered) = mpsc::channel();
        line_up(&core, 1, false, Box::new(move |_| hung.recv().unwrap()));
        while !lock(&core.reads.queue).reading() {
            thread::sleep(Duration::from_millis(1));
        }
        // As `watch` does it, without its log line: another thread takes the place.
        lock(&core.reads.queue).overdue(Instant::now(), Duration::ZERO);
        staff(&core);
        line_up(&core, 1, false, Box::new(move |_| answer.send(()).unwrap()));
        // The idle threads are asleep when the hung read ends.
        thread::sleep(Duration::from_millis(200));
        release.send(()).unwrap();
        assert!(answered.recv_timeout(Duration::from_secs(5)).is_ok());
        core.reads.stop();
    }
}
