//! Lenient typed reads of YAML values: a missing or wrongly typed key gives `None`, and the
//! caller decides the default.

use yaml_rust2::{Yaml, YamlLoader};

/// The first document of a file; an empty file is an empty map.
pub fn parse(text: &str) -> Result<Yaml, String> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut docs = YamlLoader::load_from_str(text).map_err(|e| e.to_string())?;
    Ok(if docs.is_empty() { Yaml::Hash(yaml_rust2::yaml::Hash::new()) } else { docs.swap_remove(0) })
}

/// A scalar as text.
#[must_use]
pub fn text(node: &Yaml) -> Option<String> {
    match node {
        Yaml::String(s) | Yaml::Real(s) => Some(s.clone()),
        Yaml::Integer(n) => Some(n.to_string()),
        Yaml::Boolean(b) => Some(b.to_string()),
        _ => None,
    }
}

/// A whole number.
#[must_use]
pub fn int(node: &Yaml) -> Option<i64> {
    node.as_i64().or_else(|| node.as_str()?.trim().parse().ok())
}

/// A whole number from 0 up, at most `max`.
#[must_use]
pub fn count(node: &Yaml, max: u32) -> Option<u32> {
    int(node).map(|n| u32::try_from(n.max(0)).map_or(max, |n| n.min(max)))
}

/// A decimal number.
#[must_use]
#[allow(clippy::cast_precision_loss, reason = "configured numbers are small")]
pub fn float(node: &Yaml) -> Option<f64> {
    node.as_f64().or_else(|| node.as_i64().map(|n| n as f64)).or_else(|| node.as_str()?.trim().parse().ok())
}

/// `true`/`false`, also `yes`/`no` and `on`/`off`.
#[must_use]
pub fn flag(node: &Yaml) -> Option<bool> {
    node.as_bool().or_else(|| match node.as_str()?.to_ascii_lowercase().as_str() {
        "yes" | "on" | "true" => Some(true),
        "no" | "off" | "false" => Some(false),
        _ => None,
    })
}

/// A list of texts; a single text is a list of one.
#[must_use]
pub fn texts(node: &Yaml) -> Vec<String> {
    match node {
        Yaml::Array(list) => list.iter().filter_map(text).collect(),
        other => text(other).into_iter().collect(),
    }
}

/// The entries of a map in file order, with their keys as text.
pub fn entries(node: &Yaml) -> impl Iterator<Item = (String, &Yaml)> {
    node.as_hash().into_iter().flatten().filter_map(|(k, v)| Some((text(k)?, v)))
}
