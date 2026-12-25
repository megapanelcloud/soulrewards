//! When a reward may be claimed. Times are milliseconds since 1970, so neither time zones
//! nor summer time move them. No wait is longer than one cooldown from now, so that a clock
//! that ran ahead does not lock a reward for longer.

use crate::logic::action::Action;
use crate::logic::reward::Reward;
use crate::logic::state::{Command, Owed, State};
use crate::logic::text::fill_percent;

/// Why a reward cannot be claimed now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Denied {
    /// Switched off in the config.
    Disabled,
    /// The player lacks the permission.
    NoPermission,
    /// Claimed already; milliseconds until it opens again.
    Waiting(u64),
    /// The player is in a disabled world.
    World,
    /// Minutes of play time still missing.
    PlayTime(u64),
    /// Free inventory slots the items need.
    Room(u32),
    /// The player is dead.
    Dead,
    /// A command needs the player's name, and it is not safe in a command.
    Name,
}

impl Denied {
    /// Whether a claim of all rewards mentions it: everything but a reward that is simply not
    /// due or not for this player.
    #[must_use]
    pub fn worth_telling(self) -> bool {
        !matches!(self, Denied::Waiting(_) | Denied::NoPermission | Denied::Disabled)
    }
}

/// What is true about the player and the reward right now.
#[derive(Clone, Copy, Debug)]
pub struct Facts {
    /// The reward is switched on.
    pub enabled: bool,
    /// The player may claim it.
    pub permitted: bool,
    /// The player is alive.
    pub alive: bool,
    /// The player's world allows claims.
    pub world: bool,
    /// Play time still missing, in minutes.
    pub minutes_missing: u64,
    /// The free slots needed beyond the ones there are; 0 when it all fits.
    pub slots_missing: u32,
    /// Its commands can be written for this player.
    pub name_ok: bool,
}

/// Whether the reward may be claimed. `left` is what [`left`] says.
pub fn check(facts: Facts, left: u64) -> Result<(), Denied> {
    let tests = [
        (!facts.enabled, Denied::Disabled),
        (!facts.permitted, Denied::NoPermission),
        (left > 0, Denied::Waiting(left)),
        (!facts.world, Denied::World),
        (facts.minutes_missing > 0, Denied::PlayTime(facts.minutes_missing)),
        (!facts.alive, Denied::Dead),
        (!facts.name_ok, Denied::Name),
        (facts.slots_missing > 0, Denied::Room(facts.slots_missing)),
    ];
    tests.into_iter().find(|(fails, _)| *fails).map_or(Ok(()), |(_, why)| Err(why))
}

/// Milliseconds until the reward opens; 0 when it is open. A player never seen waits as a new
/// one would (see [`start`]).
#[must_use]
pub fn left(state: &State, reward: Reward, reset: u64, now: u64) -> u64 {
    let slot = state.slot(reward);
    if reset > slot.reset_seen {
        return 0;
    }
    slot.next.map_or(0, |next| next.saturating_sub(now))
}

/// Notes a new player's first visit: the reward is open at once, or after its cooldown.
/// Returns whether something changed.
pub fn start(state: &mut State, reward: Reward, open: bool, cooldown: u64, now: u64) -> bool {
    let slot = state.slot_mut(reward);
    if slot.next.is_some() {
        return false;
    }
    slot.next = Some(if open { now } else { now.saturating_add(cooldown) });
    true
}

/// Cuts a wait that is longer than a full cooldown from now: the clock ran ahead at the claim,
/// or the cooldown has been shortened since. Never opens the reward earlier than a claim made
/// now would. Returns whether something changed.
pub fn shorten(state: &mut State, reward: Reward, cooldown: u64, now: u64) -> bool {
    let slot = state.slot_mut(reward);
    let longest = now.saturating_add(cooldown);
    let too_long = slot.next.is_some_and(|next| next > longest);
    if too_long {
        slot.next = Some(longest);
    }
    too_long
}

/// Notes a claim.
pub fn claimed(state: &mut State, reward: Reward, reset: u64, cooldown: u64, now: u64) {
    let slot = state.slot_mut(reward);
    slot.next = Some(now.saturating_add(cooldown));
    slot.reset_seen = slot.reset_seen.max(reset);
}

/// Whether a command of these lines names the player.
#[must_use]
pub fn needs_name(lines: &[Action]) -> bool {
    lines.iter().any(|line| {
        matches!(line, Action::Console(command) | Action::AsPlayer(command) if command.contains("%player%"))
    })
}

/// What these lines owe a player: items, money, levels and commands. Messages and effects are
/// not owed, they are shown at the claim.
#[must_use]
pub fn plan(lines: &[Action], values: &[(&str, &str)]) -> Owed {
    let mut owed = Owed::default();
    for line in lines {
        match line {
            Action::Item(id, count) => owed.add_item(id.clone(), *count),
            Action::Money(cents) => owed.money = owed.money.saturating_add(*cents),
            Action::Levels(levels) => owed.levels = owed.levels.saturating_add(*levels),
            Action::Console(command) => {
                owed.commands.push(Command { as_player: false, line: fill_percent(command, values) });
            }
            Action::AsPlayer(command) => {
                owed.commands.push(Command { as_player: true, line: fill_percent(command, values) });
            }
            _ => {}
        }
    }
    owed
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: u64 = 86_400_000;

    fn open() -> Facts {
        Facts {
            enabled: true,
            permitted: true,
            alive: true,
            world: true,
            minutes_missing: 0,
            slots_missing: 0,
            name_ok: true,
        }
    }

    #[test]
    fn a_claim_closes_the_reward_for_its_cooldown() {
        let mut state = State::default();
        assert!(start(&mut state, Reward::Daily, true, DAY, 1000));
        assert!(!start(&mut state, Reward::Daily, false, DAY, 5000));
        assert_eq!(left(&state, Reward::Daily, 0, 1000), 0);
        claimed(&mut state, Reward::Daily, 0, DAY, 2000);
        assert_eq!(left(&state, Reward::Daily, 0, 2000), DAY);
        assert_eq!(left(&state, Reward::Daily, 0, 2000 + DAY - 1), 1);
        assert_eq!(left(&state, Reward::Daily, 0, 2000 + DAY), 0);
        assert_eq!(left(&state, Reward::Weekly, 0, 2000), 0);
    }

    #[test]
    fn no_wait_is_longer_than_a_cooldown_from_now() {
        let mut state = State::default();
        assert!(!shorten(&mut state, Reward::Daily, DAY, 1000));
        // Claimed while the clock was a month ahead.
        claimed(&mut state, Reward::Daily, 0, DAY, 31 * DAY);
        assert_eq!(left(&state, Reward::Daily, 0, DAY), 31 * DAY);
        assert!(shorten(&mut state, Reward::Daily, DAY, DAY));
        assert_eq!(left(&state, Reward::Daily, 0, DAY), DAY);
        assert_eq!(left(&state, Reward::Daily, 0, 2 * DAY - 1), 1);
        // A shortened cooldown counts from now; a shorter wait stays as it is.
        assert!(shorten(&mut state, Reward::Daily, DAY / 2, DAY));
        assert_eq!(left(&state, Reward::Daily, 0, DAY), DAY / 2);
        assert!(!shorten(&mut state, Reward::Daily, DAY, DAY));
        assert_eq!(left(&state, Reward::Daily, 0, DAY), DAY / 2);
    }

    #[test]
    fn a_new_player_waits_when_the_config_says_so() {
        let mut state = State::default();
        start(&mut state, Reward::Monthly, false, DAY, 1000);
        assert_eq!(left(&state, Reward::Monthly, 0, 1000), DAY);
    }

    #[test]
    fn a_reset_opens_it_once() {
        let mut state = State::default();
        claimed(&mut state, Reward::Daily, 0, DAY, 1000);
        assert_eq!(left(&state, Reward::Daily, 5, 1000), 0);
        claimed(&mut state, Reward::Daily, 5, DAY, 1000);
        assert_eq!(left(&state, Reward::Daily, 5, 1000), DAY);
        assert_eq!(left(&state, Reward::Daily, 6, 1000), 0);
    }

    #[test]
    fn a_claim_owes_its_goods_and_commands() {
        let lines: Vec<Action> =
            ["[item] stone 2", "[money] 3", "[console] say %player% %type%", "[title] hi"]
                .iter()
                .map(|l| Action::parse(l).unwrap())
                .collect();
        let owed = plan(&lines, &[("player", "Steve"), ("type", "daily")]);
        assert_eq!(owed.items, vec![("minecraft:stone".to_owned(), 2)]);
        assert_eq!(owed.money, 300);
        assert_eq!(owed.commands[0].line, "say Steve daily");
        assert!(needs_name(&lines));
        assert!(!needs_name(&lines[..2]));
    }

    #[test]
    fn a_claim_of_everything_names_what_the_player_can_change() {
        assert!(
            [Denied::PlayTime(3), Denied::Room(1), Denied::World, Denied::Dead, Denied::Name]
                .into_iter()
                .all(Denied::worth_telling)
        );
        assert!(
            ![Denied::Waiting(1), Denied::NoPermission, Denied::Disabled]
                .into_iter()
                .any(Denied::worth_telling)
        );
    }

    #[test]
    fn the_first_reason_wins() {
        assert_eq!(check(open(), 0), Ok(()));
        assert_eq!(check(open(), 5), Err(Denied::Waiting(5)));
        let facts = Facts { permitted: false, ..open() };
        assert_eq!(check(facts, 5), Err(Denied::NoPermission));
        let facts = Facts { slots_missing: 2, minutes_missing: 3, ..open() };
        assert_eq!(check(facts, 0), Err(Denied::PlayTime(3)));
    }
}
