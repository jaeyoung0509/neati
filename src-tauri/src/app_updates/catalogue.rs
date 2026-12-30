//! Homebrew's public cask catalogue, reduced while it is read to the entries
//! that name an app installed here. The whole of it would be most of a
//! hundred megabytes in memory.

use neati_core::domain::app_updates::cask::Cask;
use serde::de::{DeserializeSeed, Deserializer, SeqAccess, Visitor};
use std::collections::HashSet;
use std::fmt;

pub const URL: &str = "https://formulae.brew.sh/api/cask.json";
/// About 20 MB on December 29, 2026.
pub const MAX_BYTES: u64 = 96 * 1024 * 1024;

/// `None` when the answer is not the catalogue.
pub fn parse(json: &[u8], bundle_names: &HashSet<String>) -> Option<Vec<Cask>> {
    let mut deserializer = serde_json::Deserializer::from_slice(json);
    Keep(bundle_names).deserialize(&mut deserializer).ok()
}

struct Keep<'a>(&'a HashSet<String>);

impl<'de> DeserializeSeed<'de> for Keep<'_> {
    type Value = Vec<Cask>;
    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Self::Value, D::Error> {
        deserializer.deserialize_seq(self)
    }
}

impl<'de> Visitor<'de> for Keep<'_> {
    type Value = Vec<Cask>;

    fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        formatter.write_str("a list of casks")
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut entries: A) -> Result<Self::Value, A::Error> {
        let mut kept = Vec::new();
        while let Some(cask) = entries.next_element::<Cask>()? {
            if cask.app_names().iter().any(|name| self.0.contains(*name)) {
                kept.push(cask);
            }
        }
        Ok(kept)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_entries_for_apps_on_this_mac_are_kept() {
        let json = br#"[
          {"token":"a","version":"1","artifacts":[{"app":["A.app"]}],"extra":{"x":[1]}},
          {"token":"b","version":"1","artifacts":[{"app":["B.app"]}],"disabled":false},
          {"token":"font","version":"1","artifacts":[{"font":["F.ttf"]}],"depends_on":{}}
        ]"#;
        let names = HashSet::from(["B.app".to_string()]);
        let kept = parse(json, &names).unwrap();
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].token, "b");
        assert!(parse(b"<html>", &names).is_none());
    }
}
