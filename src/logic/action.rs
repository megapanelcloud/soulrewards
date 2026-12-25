//! The reward lines of the config: `[item] minecraft:iron_ingot 8` and friends.

use crate::logic::firework::Firework;
use crate::logic::money;

/// The most items or levels one line may give.
const MOST_ITEMS: u32 = 2304;
const MOST_LEVELS: u32 = 1000;
const MOST_LINE: usize = 1000;

/// One line of a reward.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// Items by id.
    Item(String, u32),
    /// Money in cents.
    Money(u64),
    /// Experience levels.
    Levels(u32),
    /// A command run by the console.
    Console(String),
    /// A command run as the player.
    AsPlayer(String),
    /// Chat lines, `|` separating them.
    Message(String),
    /// Text above the hotbar.
    Actionbar(String),
    /// The big title.
    Title(String),
    /// The line below the title.
    Subtitle(String),
    /// A sound only the player hears.
    Sound(String),
    /// A firework above the player.
    Firework(Firework),
    /// A text line for readers of one language, `[title:de]`.
    Tagged(String, Box<Action>),
}

/// `minecraft:iron_ingot` for `iron_ingot` or `IRON_INGOT`; `None` for what cannot be an id.
#[must_use]
pub fn item_id(text: &str) -> Option<String> {
    let lower = text.to_ascii_lowercase();
    let (space, path) = lower.split_once(':').unwrap_or(("minecraft", &lower));
    let plain = |s: &str, more: &str| {
        !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || more.as_bytes().contains(&b))
    };
    (plain(space, "_-.") && plain(path, "_-./")).then(|| format!("{space}:{path}"))
}

fn number(text: &str, most: u32) -> Option<u32> {
    text.parse().ok().filter(|n| (1..=most).contains(n))
}

impl Action {
    /// Reads one line.
    pub fn parse(line: &str) -> Result<Action, String> {
        let bad = |why: &str| format!("`{line}`: {why}");
        if line.len() > MOST_LINE || line.chars().any(char::is_control) {
            return Err(bad("too long or with line breaks"));
        }
        let (kind, rest) = line
            .trim()
            .strip_prefix('[')
            .and_then(|l| l.split_once(']'))
            .ok_or_else(|| bad("starts with no [type]"))?;
        let rest = rest.trim();
        let kind = kind.to_ascii_lowercase();
        if rest.is_empty() && kind != "firework" {
            return Err(bad("nothing after the type"));
        }
        if let Some((kind, language)) = kind.split_once(':') {
            if !["message", "actionbar", "title", "subtitle"].contains(&kind) {
                return Err(bad("only message, actionbar, title and subtitle take a language"));
            }
            if !(2..=3).contains(&language.len()) || !language.bytes().all(|b| b.is_ascii_lowercase()) {
                return Err(bad("the language is two or three letters, like de"));
            }
            let line = Action::parse(&format!("[{kind}] {rest}"))?;
            return Ok(Action::Tagged(language.to_owned(), Box::new(line)));
        }
        let command = || rest.strip_prefix('/').unwrap_or(rest).to_owned();
        Ok(match kind.as_str() {
            "item" => {
                let (id, count) = rest.split_once(' ').unwrap_or((rest, "1"));
                let id = item_id(id).ok_or_else(|| bad("not an item id"))?;
                Action::Item(
                    id,
                    number(count.trim(), MOST_ITEMS).ok_or_else(|| bad("count must be 1 to 2304"))?,
                )
            }
            "money" => {
                Action::Money(money::parse(rest).ok_or_else(|| bad("not an amount like 100 or 12.50"))?)
            }
            "levels" => {
                Action::Levels(number(rest, MOST_LEVELS).ok_or_else(|| bad("levels must be 1 to 1000"))?)
            }
            "console" => Action::Console(command()),
            "player" => Action::AsPlayer(command()),
            "message" => Action::Message(rest.to_owned()),
            "actionbar" => Action::Actionbar(rest.to_owned()),
            "title" => Action::Title(rest.to_owned()),
            "subtitle" => Action::Subtitle(rest.to_owned()),
            "sound" => Action::Sound(rest.to_ascii_lowercase()),
            "firework" => Action::Firework(Firework::parse(rest).map_err(|e| bad(&e))?),
            _ => return Err(bad("unknown type")),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_reward_lines() {
        let ok = |line: &str| Action::parse(line).unwrap();
        assert_eq!(ok("[item] IRON_INGOT 8"), Action::Item("minecraft:iron_ingot".into(), 8));
        assert_eq!(ok("[item] mod:thing"), Action::Item("mod:thing".into(), 1));
        assert_eq!(ok("[money] 12.50"), Action::Money(1250));
        assert_eq!(ok("[levels] 3"), Action::Levels(3));
        assert_eq!(ok("[console] /say %player%"), Action::Console("say %player%".into()));
        assert_eq!(ok("[PLAYER] spawn"), Action::AsPlayer("spawn".into()));
        assert!(matches!(ok("[firework]"), Action::Firework(_)));
        assert_eq!(
            ok("[title:DE] Hallo"),
            Action::Tagged("de".into(), Box::new(Action::Title("Hallo".into())))
        );
    }

    #[test]
    fn refuses_broken_lines() {
        for bad in [
            "give x",
            "[item] a b c",
            "[item] stone 0",
            "[money] -5",
            "[dance] now",
            "[console]",
            "[console] say a\nstop",
            "[item:de] stone",
            "[title:german] x",
        ] {
            assert!(Action::parse(bad).is_err(), "{bad}");
        }
    }
}
