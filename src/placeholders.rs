//! `%soulrewards_...%` for other plugins. Answers come from memory only: they are asked from
//! any thread.

use std::sync::Arc;

use soulshale_plugin::Uuid;
use soulshale_plugin::services::{self, ServicePriority};

use crate::logic::reward::Reward;
use crate::logic::text::{fill_foreign, time_left};
use crate::state::{Core, Snapshot, id, lock, now};

/// `available` and `cooldown_<daily|weekly|monthly>`.
fn answer(snapshot: &Snapshot, params: &str, at: u64, ready: &str) -> Option<String> {
    let open = |next: &u64| *next <= at;
    if params.eq_ignore_ascii_case("available") {
        return Some(snapshot.iter().flatten().filter(|next| open(next)).count().to_string());
    }
    let reward = Reward::parse(params.strip_prefix("cooldown_")?)?;
    Some(match snapshot.get(reward.index()).copied().flatten() {
        Some(next) if open(&next) => ready.to_owned(),
        Some(next) => time_left(next - at),
        None => "-".to_owned(),
    })
}

/// A text from the files as `player` sees it: placeholders of other plugins filled in.
#[must_use]
pub fn shown(player: Option<Uuid>, markup: String) -> String {
    if !markup.contains('%') {
        return markup;
    }
    // One by one, so that each value can be made harmless. Without a provider plugin the text
    // stays as written.
    fill_foreign(&markup, |namespace, params| services::placeholder(namespace, params, player).ok().flatten())
}

/// Offers the values; without them the plugin works as well.
pub fn register(core: Arc<Core>) {
    let provided =
        services::register_placeholders("soulrewards", ServicePriority::Normal, move |player, params| {
            let snapshot = *lock(&core.snapshots).get(&id(player?))?;
            let ready = core.catalog().lang.of(player).raw("placeholder-ready", &[]);
            answer(&snapshot, params, now(), &ready)
        });
    if let Err(e) = provided {
        soulshale_plugin::warn!("no placeholders: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_open_rewards_and_waits() {
        let snapshot = [Some(10), Some(70_000), None];
        let ask = |params: &str| answer(&snapshot, params, 10_000, "Ready");
        assert_eq!(ask("available").as_deref(), Some("1"));
        assert_eq!(ask("cooldown_daily").as_deref(), Some("Ready"));
        assert_eq!(ask("cooldown_weekly").as_deref(), Some("1m 00s"));
        assert_eq!(ask("cooldown_monthly").as_deref(), Some("-"));
        assert_eq!(ask("cooldown_yearly"), None);
        assert_eq!(ask("other"), None);
    }
}
