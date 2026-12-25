//! Which rewards an admin has reset. Kept beside the player data, so that offline players can
//! be reset: a claim remembers the number it has seen, a higher one opens the reward again.

use std::collections::BTreeMap;

use crate::logic::reward::{ALL, Reward};

/// Reset numbers by player and reward.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Resets(BTreeMap<u128, [u64; 3]>);

impl Resets {
    /// The reset numbers of a player, 0 for never reset.
    #[must_use]
    pub fn of(&self, player: u128) -> [u64; 3] {
        self.0.get(&player).copied().unwrap_or_default()
    }

    /// Resets rewards of a player. The number is at least `now` (milliseconds since 1970), so
    /// that it stays above what a player has seen even when a write of this file was lost.
    pub fn reset(&mut self, player: u128, rewards: &[Reward], now: u64) {
        let numbers = self.0.entry(player).or_default();
        for reward in rewards {
            if let Some(number) = numbers.get_mut(reward.index()) {
                *number = now.max(number.saturating_add(1));
            }
        }
    }

    /// One line per player: `<uuid as hex> <daily> <weekly> <monthly>`.
    #[must_use]
    pub fn write(&self) -> String {
        self.0.iter().map(|(player, [d, w, m])| format!("{player:032x} {d} {w} {m}\n")).collect()
    }

    /// Reads the file; unreadable lines are listed.
    #[must_use]
    pub fn read(text: &str) -> (Resets, Vec<String>) {
        let mut resets = Resets::default();
        let mut broken = Vec::new();
        for (number, line) in text.lines().enumerate().filter(|(_, l)| !l.trim().is_empty()) {
            let mut parts = line.split_whitespace();
            let player = parts.next().and_then(|p| u128::from_str_radix(p, 16).ok());
            let numbers: Vec<u64> = parts.filter_map(|p| p.parse().ok()).collect();
            match (player, <[u64; ALL.len()]>::try_from(numbers)) {
                (Some(player), Ok(numbers)) => {
                    resets.0.insert(player, numbers);
                }
                _ => broken.push(format!("resets.txt line {} cannot be read", number + 1)),
            }
        }
        (resets, broken)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_only_grow_and_survive_the_file() {
        let mut resets = Resets::default();
        resets.reset(7, &[Reward::Daily], 1000);
        resets.reset(7, &[Reward::Daily, Reward::Monthly], 500);
        assert_eq!(resets.of(7), [1001, 0, 500]);
        assert_eq!(resets.of(8), [0, 0, 0]);
        let (read, broken) = Resets::read(&format!("{}junk\n", resets.write()));
        assert_eq!(read, resets);
        assert_eq!(broken.len(), 1);
    }
}
