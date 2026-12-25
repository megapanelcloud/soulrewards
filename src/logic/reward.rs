//! The three rewards.

/// One of the three rewards.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reward {
    /// Once a day.
    Daily,
    /// Once a week.
    Weekly,
    /// Once a month.
    Monthly,
}

/// Every reward, in the order of the menu.
pub const ALL: [Reward; 3] = [Reward::Daily, Reward::Weekly, Reward::Monthly];

impl Reward {
    /// Its name in commands, permissions, config keys and saved data.
    #[must_use]
    pub fn id(self) -> &'static str {
        match self {
            Reward::Daily => "daily",
            Reward::Weekly => "weekly",
            Reward::Monthly => "monthly",
        }
    }

    /// Its place in per-reward arrays.
    #[must_use]
    pub fn index(self) -> usize {
        match self {
            Reward::Daily => 0,
            Reward::Weekly => 1,
            Reward::Monthly => 2,
        }
    }

    /// The reward with this name, whatever the case.
    #[must_use]
    pub fn parse(name: &str) -> Option<Reward> {
        ALL.into_iter().find(|r| r.id().eq_ignore_ascii_case(name))
    }
}
