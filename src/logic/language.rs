//! Which language a player reads.

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

/// The language alone, `de` for `de_at`.
#[must_use]
pub fn family(code: &str) -> &str {
    code.split_once('_').map_or(code, |(family, _)| family)
}

/// The language a client of `locale` reads, as an index into `codes`: that language, else one
/// of the same family (`de_at` reads `de_de`), else the first one, which is English.
#[must_use]
pub fn pick<S: AsRef<str>>(codes: &[S], locale: Option<&str>) -> usize {
    let Some(locale) = locale.map(str::to_ascii_lowercase) else {
        return 0;
    };
    let wanted = family(&locale);
    let exact = codes.iter().position(|c| c.as_ref() == locale);
    // `de_de` before `de_at`: the language's own country speaks for it.
    let own = format!("{wanted}_{wanted}");
    exact
        .or_else(|| codes.iter().position(|c| c.as_ref() == own))
        .or_else(|| codes.iter().position(|c| family(c.as_ref()) == wanted))
        .unwrap_or(0)
}

/// The client language of the players online.
#[derive(Debug, Default)]
pub struct Readers(Mutex<HashMap<u128, Box<str>>>);

impl Readers {
    fn lock(&self) -> MutexGuard<'_, HashMap<u128, Box<str>>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Notes what a client said.
    pub fn set(&self, player: u128, locale: &str) {
        // A client names it; more than a language tag is none.
        if locale.len() <= 16 {
            self.lock().insert(player, locale.into());
        }
    }

    /// Drops a player who left.
    pub fn forget(&self, player: u128) {
        self.lock().remove(&player);
    }

    /// [`pick`] for a player; English until its client said otherwise.
    #[must_use]
    pub fn language<S: AsRef<str>>(&self, player: u128, codes: &[S]) -> usize {
        pick(codes, self.lock().get(&player).map(|l| &**l))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_locale_reads_its_language_its_family_or_english() {
        let codes = ["en_us", "de_at", "de_de"];
        assert_eq!(pick(&codes, Some("de_DE")), 2);
        assert_eq!(pick(&codes, Some("de_at")), 1);
        assert_eq!(pick(&codes, Some("de_ch")), 2);
        assert_eq!(pick(&codes, Some("en_gb")), 0);
        assert_eq!(pick(&codes, Some("fr_fr")), 0);
        assert_eq!(pick(&codes, None), 0);
    }

    #[test]
    fn readers_are_known_until_they_leave() {
        let readers = Readers::default();
        let codes = ["en_us", "de_de"];
        readers.set(1, "de_de");
        readers.set(2, &"x".repeat(40));
        assert_eq!((readers.language(1, &codes), readers.language(2, &codes)), (1, 0));
        readers.set(1, "en_us");
        assert_eq!(readers.language(1, &codes), 0);
        readers.set(1, "de_de");
        readers.forget(1);
        assert_eq!(readers.language(1, &codes), 0);
    }
}
