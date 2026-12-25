//! Messages and menu texts: the file of the configured language over the built-in ones.

use std::collections::HashMap;

use soulshale_plugin::{Text, Uuid};

use crate::logic::text::fill;
use crate::logic::yaml;
use crate::placeholders::shown;

/// The built-in languages.
pub const BUILT_IN: [(&str, &str); 2] = [
    ("en_us", include_str!("../defaults/lang/en_us.yml")),
    ("de_de", include_str!("../defaults/lang/de_de.yml")),
];

/// The texts in use.
#[derive(Clone, Debug, Default)]
pub struct Lang(HashMap<String, String>);

impl Lang {
    fn add(&mut self, text: &str) -> Result<(), String> {
        let root = yaml::parse(text)?;
        self.0.extend(yaml::entries(&root).filter_map(|(k, v)| Some((k, yaml::text(v)?))));
        Ok(())
    }

    /// English, then the built-in `language`, then the admin's file of it.
    #[must_use]
    pub fn load(language: &str, file: Option<&str>, problems: &mut Vec<String>) -> Lang {
        let mut lang = Lang::default();
        let built_in = |name: &str| BUILT_IN.iter().find(|(n, _)| *n == name).map(|(_, t)| *t);
        for text in [built_in("en_us"), built_in(language), file].into_iter().flatten() {
            if let Err(e) = lang.add(text) {
                problems.push(format!("lang/{language}.yml cannot be read: {e}"));
            }
        }
        lang
    }

    /// The markup of a text with `values` filled in.
    #[must_use]
    pub fn raw(&self, key: &str, values: &[(&str, &str)]) -> String {
        fill(self.0.get(key).map_or(key, String::as_str), values)
    }

    /// A chat message with the prefix.
    #[must_use]
    pub fn message(&self, viewer: Uuid, key: &str, values: &[(&str, &str)]) -> Text {
        let markup = format!("{}{}", self.raw("prefix", &[]), self.raw(key, values));
        Text::mini(&shown(Some(viewer), markup))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn german_has_every_english_text_and_its_placeholders() {
        let [english, german] = ["en_us", "de_de"].map(|name| {
            let mut lang = Lang::default();
            lang.add(BUILT_IN.iter().find(|(n, _)| *n == name).unwrap().1).unwrap();
            lang
        });
        let braces = |text: &str| {
            let mut found: Vec<&str> =
                text.split('{').skip(1).filter_map(|p| p.split_once('}').map(|(k, _)| k)).collect();
            found.sort_unstable();
            found.join(",")
        };
        assert_eq!(english.0.len(), german.0.len());
        for (key, text) in &english.0 {
            let other = german.0.get(key).unwrap_or_else(|| panic!("de_de lacks {key}"));
            assert_eq!(braces(text), braces(other), "{key}");
        }
    }
}
