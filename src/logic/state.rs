//! What is remembered about a player, as text: when each reward opens again, the two
//! settings and what is still owed. It lives in the player's own data, so it is saved as one
//! with the inventory.

use std::fmt::Write as _;

use crate::logic::reward::{ALL, Reward};

/// A command that still has to run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Command {
    /// Run as the player instead of the console.
    pub as_player: bool,
    /// The line without a slash, placeholders filled in.
    pub line: String,
}

/// What a player has been promised and not yet received.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Owed {
    /// Items by id, with their number.
    pub items: Vec<(String, u32)>,
    /// Money in cents.
    pub money: u64,
    /// Experience levels.
    pub levels: u32,
    /// Commands.
    pub commands: Vec<Command>,
}

impl Owed {
    /// Whether nothing is owed.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.items.is_empty() && self.money == 0 && self.levels == 0 && self.commands.is_empty()
    }

    /// Adds more, items of a kind together.
    pub fn add(&mut self, more: Owed) {
        for (id, count) in more.items {
            self.add_item(id, count);
        }
        self.money = self.money.saturating_add(more.money);
        self.levels = self.levels.saturating_add(more.levels);
        self.commands.extend(more.commands);
    }

    /// Adds items.
    pub fn add_item(&mut self, id: String, count: u32) {
        match self.items.iter_mut().find(|(have, _)| *have == id) {
            Some((_, have)) => *have = have.saturating_add(count),
            None => self.items.push((id, count)),
        }
    }
}

/// When a reward opens again.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Slot {
    /// Milliseconds since 1970; `None` before the player's first visit.
    pub next: Option<u64>,
    /// The reset number of this reward at the last claim.
    pub reset_seen: u64,
}

/// A player's state.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct State {
    /// Counts the changes, to tell which one a saved file holds.
    pub revision: u64,
    /// By [`Reward::index`].
    pub slots: [Slot; 3],
    /// Told about open rewards on join; `None` for the config's default.
    pub notify: Option<bool>,
    /// Open rewards are claimed on join; `None` for the config's default.
    pub auto: Option<bool>,
    /// Still to be handed out.
    pub owed: Owed,
}

impl State {
    /// The slot of a reward.
    #[must_use]
    pub fn slot(&self, reward: Reward) -> Slot {
        self.slots.get(reward.index()).copied().unwrap_or_default()
    }

    /// The slot of a reward, to change it.
    pub fn slot_mut(&mut self, reward: Reward) -> &mut Slot {
        let [daily, weekly, monthly] = &mut self.slots;
        match reward {
            Reward::Daily => daily,
            Reward::Weekly => weekly,
            Reward::Monthly => monthly,
        }
    }

    /// The text kept in the player's data.
    #[must_use]
    pub fn encode(&self) -> String {
        let mut out = format!("v1 {}\n", self.revision);
        for reward in ALL {
            let slot = self.slot(reward);
            if let Some(next) = slot.next {
                let _ = writeln!(out, "claim {} {next} {}", reward.id(), slot.reset_seen);
            }
        }
        for (name, value) in [("notify", self.notify), ("auto", self.auto)] {
            if let Some(value) = value {
                let _ = writeln!(out, "{name} {}", u8::from(value));
            }
        }
        for (id, count) in &self.owed.items {
            let _ = writeln!(out, "item {id} {count}");
        }
        if self.owed.money > 0 {
            let _ = writeln!(out, "money {}", self.owed.money);
        }
        if self.owed.levels > 0 {
            let _ = writeln!(out, "levels {}", self.owed.levels);
        }
        for command in &self.owed.commands {
            let kind = if command.as_player { "player" } else { "console" };
            let _ = writeln!(out, "{kind} {}", command.line);
        }
        out
    }

    /// Reads it. `None` for anything this version does not fully understand: a state read in
    /// part could open a reward a second time.
    #[must_use]
    pub fn decode(text: &str) -> Option<State> {
        let mut lines = text.lines();
        let mut state =
            State { revision: lines.next()?.strip_prefix("v1 ")?.parse().ok()?, ..State::default() };
        for line in lines {
            let (kind, rest) = line.split_once(' ')?;
            match kind {
                "claim" => {
                    let mut parts = rest.split(' ');
                    let reward = Reward::parse(parts.next()?)?;
                    let next = parts.next()?.parse().ok()?;
                    let reset_seen = parts.next()?.parse().ok()?;
                    *state.slot_mut(reward) = Slot { next: Some(next), reset_seen };
                }
                "notify" => state.notify = Some(rest == "1"),
                "auto" => state.auto = Some(rest == "1"),
                "item" => {
                    let (id, count) = rest.split_once(' ')?;
                    state.owed.add_item(id.to_owned(), count.parse().ok()?);
                }
                "money" => state.owed.money = rest.parse().ok()?,
                "levels" => state.owed.levels = rest.parse().ok()?,
                "console" | "player" => {
                    let command = Command { as_player: kind == "player", line: rest.to_owned() };
                    state.owed.commands.push(command);
                }
                _ => return None,
            }
        }
        Some(state)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn survives_its_text() {
        let mut state = State { revision: 9, notify: Some(false), auto: Some(true), ..State::default() };
        *state.slot_mut(Reward::Weekly) = Slot { next: Some(12_345), reset_seen: 7 };
        state.owed.add_item("minecraft:diamond".into(), 2);
        state.owed.money = 1250;
        state.owed.levels = 3;
        state.owed.commands.push(Command { as_player: false, line: "say a  b".into() });
        state.owed.commands.push(Command { as_player: true, line: "spawn".into() });
        assert_eq!(State::decode(&state.encode()), Some(state));
        assert_eq!(State::decode(&State::default().encode()), Some(State::default()));
    }

    #[test]
    fn refuses_what_it_does_not_understand() {
        for bad in
            ["", "v2 1\n", "v1 x\n", "v1 1\nfuture 3\n", "v1 1\nclaim yearly 1 0\n", "v1 1\nclaim daily"]
        {
            assert_eq!(State::decode(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn equal_items_add_up() {
        let mut owed = Owed::default();
        owed.add_item("a:b".into(), 1);
        owed.add(Owed { items: vec![("a:b".into(), 2)], money: 5, ..Owed::default() });
        assert_eq!(owed.items, vec![("a:b".to_owned(), 3)]);
        assert!(!owed.is_empty());
    }
}
