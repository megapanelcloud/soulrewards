//! Messages and menu texts, per language: the server's files over the built-in ones. Every
//! player reads the language of its client, unless `config.yml` sets one for all.

use std::collections::HashMap;
use std::sync::Arc;

use soulshale_plugin::{Text, Uuid};

use crate::logic::language::{Readers, family};
use crate::logic::text::fill;
use crate::logic::yaml;
use crate::placeholders::shown;

/// The built-in languages, English first.
pub const BUILT_IN: [(&str, &str); 2] = [
    ("en_us", include_str!("../defaults/lang/en_us.yml")),
    ("de_de", include_str!("../defaults/lang/de_de.yml")),
];

/// The texts of one language.
#[derive(Clone, Debug, Default)]
pub struct Lang {
    code: String,
    texts: HashMap<String, String>,
}

impl Lang {
    fn add(&mut self, text: &str) -> Result<(), String> {
        let root = yaml::parse(text)?;
        self.texts.extend(yaml::entries(&root).filter_map(|(k, v)| Some((k, yaml::text(v)?))));
        Ok(())
    }

    /// English, then the built-in `code`, then the server's file of it.
    fn read(code: &str, files: &[(String, String)], problems: &mut Vec<String>) -> Lang {
        let built_in = |name: &str| BUILT_IN.iter().find(|(n, _)| *n == name).map(|(_, t)| *t);
        let file = |name: &str| files.iter().find(|(n, _)| n == name).map(|(_, t)| t.as_str());
        // A language of the owner lacks what the owner's English may have changed.
        let english = file("en_us").filter(|_| built_in(code).is_none());
        let own = file(code);
        let mut lang = Lang { code: code.to_owned(), texts: HashMap::new() };
        for text in
            [built_in("en_us"), english, built_in(code).filter(|_| code != "en_us")].into_iter().flatten()
        {
            // What is wrong with the server's English is reported where it is the own file.
            let _ = lang.add(text);
        }
        if let Some(Err(e)) = own.map(|text| lang.add(text)) {
            problems.push(format!("lang/{code}.yml cannot be read: {e}"));
        }
        lang
    }

    /// The language alone, such as `de`.
    #[must_use]
    pub fn family(&self) -> &str {
        family(&self.code)
    }

    /// The markup of a text with `values` filled in.
    #[must_use]
    pub fn raw(&self, key: &str, values: &[(&str, &str)]) -> String {
        fill(self.texts.get(key).map_or(key, String::as_str), values)
    }

    /// A chat message with the prefix.
    #[must_use]
    pub fn message(&self, viewer: Uuid, key: &str, values: &[(&str, &str)]) -> Text {
        let markup = format!("{}{}", self.raw("prefix", &[]), self.raw(key, values));
        Text::mini(&shown(Some(viewer), markup))
    }
}

/// Every language and who reads which.
#[derive(Debug)]
pub struct Languages {
    /// English first, matching `english` and then `others`.
    codes: Vec<String>,
    english: Lang,
    others: Vec<Lang>,
    /// The language of everyone; `None` follows each client.
    fixed: Option<usize>,
    readers: Arc<Readers>,
}

impl Languages {
    /// The built-in languages and the server's `files` (code, content).
    #[must_use]
    pub fn new(
        fixed: Option<&str>,
        files: &[(String, String)],
        readers: Arc<Readers>,
        problems: &mut Vec<String>,
    ) -> Languages {
        let mut codes: Vec<String> = BUILT_IN.iter().map(|(code, _)| (*code).to_owned()).collect();
        for code in files.iter().map(|(code, _)| code.as_str()).chain(fixed) {
            if !codes.iter().any(|c| c == code) {
                codes.push(code.to_owned());
            }
        }
        let english = Lang::read("en_us", files, problems);
        let others = codes.iter().skip(1).map(|code| Lang::read(code, files, problems)).collect();
        let fixed = fixed.and_then(|fixed| codes.iter().position(|c| c == fixed));
        Languages { codes, english, others, fixed, readers }
    }

    /// The texts `player` reads; `None` is the console.
    #[must_use]
    pub fn of(&self, player: Option<Uuid>) -> &Lang {
        let index = self
            .fixed
            .unwrap_or_else(|| player.map_or(0, |p| self.readers.language(p.to_u128(), &self.codes)));
        index.checked_sub(1).and_then(|i| self.others.get(i)).unwrap_or(&self.english)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn languages(fixed: Option<&str>, files: &[(&str, &str)], readers: &Arc<Readers>) -> Languages {
        let files: Vec<(String, String)> =
            files.iter().map(|(c, t)| ((*c).to_owned(), (*t).to_owned())).collect();
        let mut problems = Vec::new();
        let languages = Languages::new(fixed, &files, Arc::clone(readers), &mut problems);
        assert_eq!(problems, Vec::<String>::new());
        languages
    }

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
        assert_eq!(english.texts.len(), german.texts.len());
        for (key, text) in &english.texts {
            let other = german.texts.get(key).unwrap_or_else(|| panic!("de_de lacks {key}"));
            assert_eq!(braces(text), braces(other), "{key}");
        }
    }

    #[test]
    fn each_player_reads_the_language_of_its_client() {
        let readers = Arc::new(Readers::default());
        readers.set(1, "de_at");
        readers.set(2, "fr_fr");
        let player = |n| Some(Uuid { hi: 0, lo: n });
        let files = [("fr_fr", "close-name: Fermer\n"), ("en_us", "back-name: Return\n")];
        let auto = languages(None, &files, &readers);
        let close = |all: &Languages, who| all.of(who).raw("close-name", &[]);
        assert_eq!(close(&auto, player(1)), "<red>Schließen");
        assert_eq!(close(&auto, player(2)), "Fermer");
        assert_eq!(close(&auto, player(3)), "<red>Close");
        assert_eq!(close(&auto, None), "<red>Close");
        assert_eq!((auto.of(player(1)).family(), auto.of(player(2)).family()), ("de", "fr"));
        // The owner's English counts where a language of the owner lacks a text.
        assert_eq!(auto.of(player(2)).raw("back-name", &[]), "Return");
        assert_eq!(auto.of(player(1)).raw("back-name", &[]), "<gray>Zurück");
        // One set for all.
        let german = languages(Some("de_de"), &files, &readers);
        assert_eq!(close(&german, player(2)), "<red>Schließen");
        assert_eq!(close(&german, None), "<red>Schließen");
    }
}
