//! Small text rules: placeholders, names, times and markup.

/// Replaces `{key}` for every pair.
#[must_use]
pub fn fill(template: &str, values: &[(&str, &str)]) -> String {
    let mut out = String::with_capacity(template.len() + 16);
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        let found = after.find('}').and_then(|close| {
            let key = &after[..close];
            values.iter().find(|(k, _)| *k == key).map(|(_, v)| (close, *v))
        });
        match found {
            Some((close, value)) => {
                out.push_str(value);
                rest = &after[close + 1..];
            }
            None => {
                out.push('{');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// Replaces `%key%` for every pair, once: what is filled in is not read again.
#[must_use]
pub fn fill_percent(template: &str, values: &[(&str, &str)]) -> String {
    let mut out = String::with_capacity(template.len() + 16);
    let mut rest = template;
    while let Some(open) = rest.find('%') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        let found = after.find('%').and_then(|close| {
            let key = &after[..close];
            values.iter().find(|(k, _)| *k == key).map(|(_, v)| (close, *v))
        });
        match found {
            Some((close, value)) => {
                out.push_str(value);
                rest = &after[close + 1..];
            }
            None => {
                out.push('%');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// Makes text from players or item names harmless inside `MiniMessage`.
#[must_use]
pub fn escape(text: &str) -> String {
    text.replace('\\', "\\\\").replace('<', "\\<")
}

/// The longest value of another plugin's placeholder, in characters.
const MAX_VALUE: usize = 256;

/// A value of another plugin, which may be what a player typed: shortened, shown as written and
/// without legacy colour codes, which would leave the whole line unread.
#[must_use]
pub fn foreign(value: &str) -> String {
    let mut chars = value.chars();
    let plain = std::iter::from_fn(|| {
        let next = chars.next()?;
        if next != '§' {
            return Some(Some(next));
        }
        chars.next();
        Some(None)
    });
    let mut short: String = plain.flatten().take(MAX_VALUE).collect();
    // A backslash of the value must not take back the one that escapes a tag inside the quoted
    // argument of another tag.
    while short.contains("\\<") {
        short = short.replace("\\<", "<");
    }
    // Nor one at its end, which would take back the escape of the value right after it.
    escape(short.trim_end_matches('\\'))
}

/// Fills in `%<namespace>_<params>%`, told apart as the server does it. `value` answers `None`
/// for one nobody knows, which stays as written.
#[must_use]
pub fn fill_foreign(markup: &str, mut value: impl FnMut(&str, &str) -> Option<String>) -> String {
    let mut out = String::with_capacity(markup.len() + 16);
    let mut rest = markup;
    while let Some(open) = rest.find('%') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        let Some(close) = after.find('%') else {
            rest = &rest[open..];
            break;
        };
        let inner = &after[..close];
        let (namespace, params) = inner.split_once('_').unwrap_or((inner, ""));
        // Stricter than "no space", so that the `%` of `50%<gray>%a_b%` does not swallow the
        // placeholder after it.
        let named = |b: u8| b.is_ascii_alphanumeric() || b"-.".contains(&b);
        if namespace.is_empty() || !namespace.bytes().all(named) {
            out.push('%');
            rest = after;
            continue;
        }
        match value(namespace, params) {
            Some(found) => out.push_str(&foreign(&found)),
            None => out.push_str(&rest[open..=open + close + 1]),
        }
        rest = &after[close + 1..];
    }
    out.push_str(rest);
    out
}

/// The words of `MiniMessage` markup without its tags, for the console.
#[must_use]
pub fn strip(markup: &str) -> String {
    let mut out = String::with_capacity(markup.len());
    let mut chars = markup.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' if matches!(chars.peek(), Some('<' | '\\')) => out.extend(chars.next()),
            '<' => {
                // A quoted argument may hold `>`.
                let mut quote = None;
                for c in chars.by_ref() {
                    match (quote, c) {
                        (None, '>') => break,
                        (None, '\'' | '"') => quote = Some(c),
                        (Some(q), c) if c == q => quote = None,
                        _ => {}
                    }
                }
            }
            c => out.push(c),
        }
    }
    out
}

/// A UUID as commands read it.
#[must_use]
pub fn uuid(value: u128) -> String {
    let hex = format!("{value:032x}");
    let part = |from: usize, to: usize| hex.get(from..to).unwrap_or_default();
    [part(0, 8), part(8, 12), part(12, 16), part(16, 20), part(20, 32)].join("-")
}

/// Whether a player name can stand in a command without changing its meaning.
#[must_use]
pub fn is_plain_name(name: &str) -> bool {
    (1..=16).contains(&name.len()) && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

/// `2d 4h`, `3h 05m`, `4m 09s` or `12s`, rounded up to whole seconds.
#[must_use]
pub fn time_left(milliseconds: u64) -> String {
    let total = milliseconds.div_ceil(1000);
    let (days, hours) = (total / 86_400, total / 3600 % 24);
    let (minutes, seconds) = (total / 60 % 60, total % 60);
    if days > 0 {
        format!("{days}d {hours}h")
    } else if hours > 0 {
        format!("{hours}h {minutes:02}m")
    } else if minutes > 0 {
        format!("{minutes}m {seconds:02}s")
    } else {
        format!("{seconds}s")
    }
}

/// `Diamond Sword` for `minecraft:diamond_sword`.
#[must_use]
pub fn title_case(id: &str) -> String {
    let id = id.rsplit(':').next().unwrap_or(id);
    id.split('_')
        .filter(|word| !word.is_empty())
        .map(|word| {
            let mut chars = word.chars();
            let first = chars.next().map(|c| c.to_ascii_uppercase()).unwrap_or_default();
            format!("{first}{}", chars.as_str())
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// The translation key in the SNBT of an item name component, such as
/// `{translate:"block.minecraft.stone"}`.
#[must_use]
pub fn translation_key(component: &str) -> Option<&str> {
    let after = component.split_once("translate")?.1.trim_start_matches(['"', '\'', ':', ' ']);
    let end = after.find(|c: char| !(c.is_ascii_alphanumeric() || "._-/".contains(c)))?;
    after.get(..end).filter(|key| !key.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markup_and_placeholders() {
        assert_eq!(fill("{a} {b} {c} {", &[("a", "{b}"), ("b", "two")]), "{b} two {c} {");
        assert_eq!(fill_percent("%a% 50% %b%", &[("a", "%b%"), ("b", "2")]), "%b% 50% 2");
        assert_eq!(escape("<red>x"), "\\<red>x");
        assert_eq!(strip("<red><hover:show_text:'<b>x'>Hi</hover> \\<you>"), "Hi <you>");
    }

    #[test]
    fn values_of_other_plugins_cannot_add_tags() {
        let nick = "<click:run_command:/op me>Bob";
        let ask = |namespace: &str, params: &str| (namespace == "nick").then(|| format!("{nick}{params}"));
        let line = fill_foreign("<gold>%nick_% won 50% of %other_x%, 100%", ask);
        assert_eq!(line, "<gold>\\<click:run_command:/op me>Bob won 50% of %other_x%, 100%");
        assert_eq!(strip(&line), format!("{nick} won 50% of %other_x%, 100%"));
        assert_eq!(fill_foreign("50%<gray>%nick_% %nick%", ask), format!("50%<gray>\\{nick} \\{nick}"));
        assert_eq!(foreign("\\<red>x"), "\\<red>x");
        assert_eq!(foreign("§a[VIP] §lBo§"), "[VIP] Bo");
        assert_eq!(foreign(&"<".repeat(1000)), "\\<".repeat(MAX_VALUE));
        assert_eq!(foreign("a\\\\"), "a");
        assert_eq!(foreign(&format!("{}\\x", "a".repeat(MAX_VALUE - 1))), "a".repeat(MAX_VALUE - 1));
        let two = |_: &str, params: &str| Some(if params == "x" { "\\" } else { "<obfuscated>" }.to_owned());
        let line = fill_foreign("<hover:show_text:'%a_x%%a_y%'>x</hover>", two);
        assert_eq!(line, "<hover:show_text:'\\<obfuscated>'>x</hover>");
    }

    #[test]
    fn names_ids_and_times() {
        assert_eq!(uuid(1), "00000000-0000-0000-0000-000000000001");
        assert!(is_plain_name("Steve_07"));
        for bad in ["", "@a", "a b", "ü", "abcdefghijklmnopq"] {
            assert!(!is_plain_name(bad), "{bad}");
        }
        assert_eq!(time_left(1), "1s");
        assert_eq!(time_left(249_000), "4m 09s");
        assert_eq!(time_left(11_100_000), "3h 05m");
        assert_eq!(time_left(187_200_000), "2d 4h");
        assert_eq!(title_case("minecraft:iron_ingot"), "Iron Ingot");
    }

    #[test]
    fn finds_the_translation_key() {
        let snbt = "{translate:\"block.minecraft.stone\"}";
        assert_eq!(translation_key(snbt), Some("block.minecraft.stone"));
        let json = "{\"translate\":\"item.minecraft.stick\"}";
        assert_eq!(translation_key(json), Some("item.minecraft.stick"));
        assert_eq!(translation_key("\"Stick\""), None);
    }
}
