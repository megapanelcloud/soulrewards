//! Which player file is read next, and by how many threads. Reads that an act waits for go
//! first, a player has one read at a time, and a read that hangs gets another thread in its
//! place, so that it holds up its own player only.

use std::collections::{HashMap, VecDeque};
use std::time::{Duration, Instant};

/// Threads reading at once.
pub const READERS: usize = 4;
/// Hung reads that are made up for; beyond that the others wait.
const MAX_HUNG: usize = 8;

#[derive(Debug)]
struct Running {
    since: Instant,
    hung: bool,
}

/// The reads waiting and under way, with `J` what a read does.
#[derive(Debug)]
pub struct Queue<J> {
    urgent: VecDeque<(u128, J)>,
    normal: VecDeque<(u128, J)>,
    running: HashMap<u128, Running>,
    threads: usize,
}

impl<J> Default for Queue<J> {
    fn default() -> Self {
        Queue { urgent: VecDeque::new(), normal: VecDeque::new(), running: HashMap::new(), threads: 0 }
    }
}

impl<J> Queue<J> {
    /// Lines a read up. It replaces one of the player that has not begun.
    pub fn push(&mut self, player: u128, urgent: bool, job: J) {
        let (line, other) =
            if urgent { (&mut self.urgent, &mut self.normal) } else { (&mut self.normal, &mut self.urgent) };
        other.retain(|(p, _)| *p != player);
        match line.iter_mut().find(|(p, _)| *p == player) {
            Some(waiting) => waiting.1 = job,
            None => line.push_back((player, job)),
        }
    }

    /// The next read, which now counts as under way.
    pub fn take(&mut self, now: Instant) -> Option<(u128, J)> {
        let running = &self.running;
        let free = |line: &VecDeque<(u128, J)>| line.iter().position(|(p, _)| !running.contains_key(p));
        let next = match free(&self.urgent) {
            Some(at) => self.urgent.remove(at),
            None => free(&self.normal).and_then(|at| self.normal.remove(at)),
        };
        if let Some((player, _)) = &next {
            self.running.insert(*player, Running { since: now, hung: false });
        }
        next
    }

    /// The read of this player has ended.
    pub fn done(&mut self, player: u128) {
        self.running.remove(&player);
    }

    /// The players whose read has been under way for `after`: each is named once, and another
    /// thread is wanted in its place.
    pub fn overdue(&mut self, now: Instant, after: Duration) -> Vec<u128> {
        let late = |r: &Running| !r.hung && now.saturating_duration_since(r.since) >= after;
        self.running
            .iter_mut()
            .filter(|(_, r)| late(r))
            .map(|(player, r)| {
                r.hung = true;
                *player
            })
            .collect()
    }

    /// Whether any read is under way.
    #[must_use]
    pub fn reading(&self) -> bool {
        !self.running.is_empty()
    }

    /// Drops the reads that have not begun.
    pub fn clear(&mut self) {
        self.urgent.clear();
        self.normal.clear();
    }

    fn wanted(&self) -> usize {
        READERS + self.running.values().filter(|r| r.hung).count().min(MAX_HUNG)
    }

    /// Whether another thread is to be started; it is counted then.
    pub fn hire(&mut self) -> bool {
        let short = self.threads < self.wanted();
        self.threads += usize::from(short);
        short
    }

    /// Whether the asking thread is one too many and is to end; it is not counted then.
    pub fn retire(&mut self) -> bool {
        let spare = self.threads > self.wanted();
        self.threads -= usize::from(spare);
        spare
    }

    /// A counted thread could not be started.
    pub fn not_hired(&mut self) {
        self.threads = self.threads.saturating_sub(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urgent_reads_go_first_and_a_newer_question_replaces_a_waiting_one() {
        let (mut queue, now) = (Queue::default(), Instant::now());
        queue.push(1, false, 1);
        queue.push(2, false, 2);
        queue.push(3, true, 3);
        queue.push(1, false, 10);
        queue.push(2, true, 20);
        assert_eq!(queue.take(now), Some((3, 3)));
        assert_eq!(queue.take(now), Some((2, 20)));
        assert_eq!(queue.take(now), Some((1, 10)));
        assert_eq!(queue.take(now), None);
    }

    #[test]
    fn a_player_has_one_read_at_a_time() {
        let (mut queue, now) = (Queue::default(), Instant::now());
        queue.push(1, false, 1);
        assert_eq!(queue.take(now), Some((1, 1)));
        queue.push(1, true, 2);
        queue.push(2, false, 3);
        assert_eq!(queue.take(now), Some((2, 3)));
        assert_eq!(queue.take(now), None);
        queue.done(1);
        assert_eq!(queue.take(now), Some((1, 2)));
        assert!(queue.reading());
        queue.done(1);
        queue.done(2);
        assert!(!queue.reading());
        queue.push(1, false, 4);
        queue.clear();
        assert_eq!(queue.take(now), None);
    }

    #[test]
    fn a_hung_read_is_named_once_and_replaced_until_it_ends() {
        let (mut queue, start) = (Queue::<u8>::default(), Instant::now());
        let after = Duration::from_secs(3);
        assert_eq!((0..).take_while(|_| queue.hire()).count(), READERS);
        queue.push(1, false, 1);
        queue.take(start);
        assert_eq!(queue.overdue(start + Duration::from_secs(2), after), Vec::<u128>::new());
        assert!(!queue.hire());
        assert_eq!(queue.overdue(start + after, after), vec![1]);
        assert_eq!(queue.overdue(start + after * 2, after), Vec::<u128>::new());
        assert!(queue.hire());
        assert!(!queue.hire() && !queue.retire());
        queue.done(1);
        assert!(queue.retire());
        assert!(!queue.retire());
    }

    #[test]
    fn hung_reads_are_made_up_for_only_up_to_a_limit() {
        let (mut queue, start) = (Queue::default(), Instant::now());
        for player in 0..20 {
            queue.push(player, false, 0_u8);
            queue.take(start);
        }
        queue.overdue(start + Duration::from_secs(9), Duration::from_secs(3));
        assert_eq!((0..).take_while(|_| queue.hire()).count(), READERS + MAX_HUNG);
        queue.not_hired();
        assert!(queue.hire());
    }
}
