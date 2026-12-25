//! The text lines of a reward in the reader's language.

use std::mem::discriminant;

use crate::logic::action::Action;

/// The texts `config.yml` comes with, by the key that translates them.
const SHIPPED: [(&str, &str); 7] = [
    ("<green>Daily reward collected", "shipped-daily"),
    ("<gold>Premium daily reward collected", "shipped-daily-premium"),
    ("<gold>Weekly reward", "shipped-weekly-title"),
    ("<gray>Come back in seven days", "shipped-weekly-subtitle"),
    ("<gold>Premium weekly reward", "shipped-weekly-premium-title"),
    ("<aqua>Monthly reward", "shipped-monthly-title"),
    ("<aqua>Premium monthly reward", "shipped-monthly-premium-title"),
];

/// The language key of a text left as shipped. A text of the owner has none and shows as
/// written.
#[must_use]
pub fn shipped_key(text: &str) -> Option<&'static str> {
    SHIPPED.iter().find(|(shipped, _)| *shipped == text).map(|(_, key)| *key)
}

/// The lines a reader of `family` gets: where there are lines tagged with its language, such as
/// `[title:de]`, they stand in for the untagged ones of the same type.
#[must_use]
pub fn for_reader<'a>(lines: &'a [Action], family: &str) -> Vec<&'a Action> {
    let replaced = |line: &Action| {
        lines.iter().any(|other| {
            matches!(other, Action::Tagged(tag, inner) if tag == family && discriminant(&**inner) == discriminant(line))
        })
    };
    lines
        .iter()
        .filter_map(|line| match line {
            Action::Tagged(tag, inner) => (tag == family).then_some(&**inner),
            line => (!replaced(line)).then_some(line),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tagged_lines_stand_in_for_their_type() {
        let lines: Vec<Action> = [
            "[title] Weekly",
            "[title:de] Woche",
            "[subtitle] Again soon",
            "[levels] 3",
            "[message:de] Danke",
        ]
        .iter()
        .map(|line| Action::parse(line).unwrap())
        .collect();
        let shown = |family| for_reader(&lines, family).into_iter().cloned().collect::<Vec<_>>();
        let title = |text: &str| Action::Title(text.to_owned());
        let sub = Action::Subtitle("Again soon".to_owned());
        assert_eq!(shown("en"), [title("Weekly"), sub.clone(), Action::Levels(3)]);
        let german = [title("Woche"), sub, Action::Levels(3), Action::Message("Danke".to_owned())];
        assert_eq!(shown("de"), german);
    }

    #[test]
    fn every_shipped_text_of_the_config_has_a_key() {
        let config = include_str!("../../defaults/config.yml");
        for line in config.lines().filter_map(|l| l.trim().strip_prefix("- \"")) {
            let Some((kind, text)) = line.trim_end_matches('"').split_once("] ") else {
                continue;
            };
            if ["[actionbar", "[title", "[subtitle", "[message"].contains(&kind) {
                assert!(shipped_key(text).is_some(), "{text}");
            }
        }
        for (text, key) in SHIPPED {
            assert!(config.contains(text), "{text}");
            for lang in
                [include_str!("../../defaults/lang/en_us.yml"), include_str!("../../defaults/lang/de_de.yml")]
            {
                assert!(lang.contains(&format!("{key}: ")), "{key}");
            }
        }
        // English reads what the config says.
        let english = include_str!("../../defaults/lang/en_us.yml");
        for (text, key) in SHIPPED {
            assert!(english.contains(&format!("{key}: \"{text}\"")), "{key}");
        }
    }
}
