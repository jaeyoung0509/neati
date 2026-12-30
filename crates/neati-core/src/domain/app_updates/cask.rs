//! Homebrew's public cask catalogue: finding the entry that is certainly this
//! app, and whether Homebrew can replace it without an administrator.

use super::Offer;
use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeMap;

/// The parts of a catalogue entry that are used.
#[derive(Debug, Clone, Deserialize)]
pub struct Cask {
    pub token: String,
    pub version: String,
    #[serde(default)]
    pub homepage: Option<String>,
    #[serde(default)]
    pub auto_updates: Option<bool>,
    #[serde(default)]
    pub disabled: bool,
    #[serde(default)]
    pub deprecated: bool,
    #[serde(default)]
    pub artifacts: Vec<BTreeMap<String, Value>>,
    #[serde(default)]
    pub depends_on: BTreeMap<String, Value>,
}

/// Everything a plain app bundle needs. Anything else runs an installer or a
/// script, or places files only an administrator may.
const PLAIN_ARTIFACTS: [&str; 9] = [
    "app",
    "target",
    "binary",
    "manpage",
    "bash_completion",
    "fish_completion",
    "zsh_completion",
    "generate_completions_from_executable",
    "zap",
];
/// `uninstall` steps that only close the app.
const PLAIN_UNINSTALL: [&str; 3] = ["quit", "signal", "login_item"];

impl Cask {
    /// File names of the app bundles it installs.
    pub fn app_names(&self) -> Vec<&str> {
        let mut names = Vec::new();
        for artifact in &self.artifacts {
            let Some(app) = artifact.get("app") else {
                continue;
            };
            // `target` renames the bundle, here or as an option in the list.
            let renamed = artifact.get("target").and_then(Value::as_str).or_else(|| {
                app.as_array()?
                    .iter()
                    .find_map(|part| part.get("target")?.as_str())
            });
            match (renamed, app) {
                (Some(renamed), _) => names.push(last_segment(renamed)),
                (None, Value::Array(parts)) => {
                    names.extend(parts.iter().filter_map(Value::as_str).map(last_segment));
                }
                (None, Value::String(one)) => names.push(last_segment(one)),
                _ => {}
            }
        }
        names
    }

    /// What the entry's clean-up steps say about a bundle id.
    fn names_bundle(&self, bundle_id: &str) -> Evidence {
        let mut stated = false;
        for (kind, value) in self.artifacts.iter().flatten() {
            match kind.as_str() {
                "uninstall" => {
                    for step in value.as_array().into_iter().flatten() {
                        let ids = strings(step.get("quit")).chain(strings(step.get("signal")));
                        for id in ids.filter(|id| id.contains('.')) {
                            if id.eq_ignore_ascii_case(bundle_id) {
                                return Evidence::Same;
                            }
                            stated = true;
                        }
                    }
                }
                "zap" => {
                    let mentions = value.as_array().into_iter().flatten().any(|step| {
                        step.as_object().is_some_and(|step| {
                            step.values()
                                .flat_map(|paths| strings(Some(paths)))
                                .any(|path| names_id(path, bundle_id))
                        })
                    });
                    if mentions {
                        return Evidence::Same;
                    }
                }
                _ => {}
            }
        }
        if stated {
            Evidence::Other
        } else {
            Evidence::Silent
        }
    }

    pub fn offer(&self) -> Option<Offer> {
        // "1.101.68.0,201.68": the second part is usually the build.
        let mut parts = self.version.split(',');
        let version = parts.next().filter(|version| *version != "latest")?;
        Some(Offer {
            version: version.to_string(),
            build: parts.next().map(str::to_string),
            minimum_macos: self.minimum_macos(),
        })
    }

    fn minimum_macos(&self) -> Option<String> {
        self.depends_on
            .get("macos")?
            .get(">=")?
            .as_array()?
            .first()?
            .as_str()
            .map(str::to_string)
    }

    /// Homebrew can swap the bundle without asking for a password.
    pub fn is_plain_app(&self) -> bool {
        self.artifacts.iter().flatten().all(|(kind, value)| {
            PLAIN_ARTIFACTS.contains(&kind.as_str())
                || (kind == "uninstall"
                    && value.as_array().into_iter().flatten().all(|step| {
                        step.as_object().is_some_and(|step| {
                            step.keys()
                                .all(|key| PLAIN_UNINSTALL.contains(&key.as_str()))
                        })
                    }))
        })
    }

    pub fn has_plain_token(&self) -> bool {
        is_plain_token(&self.token)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Evidence {
    Same,
    Other,
    Silent,
}

/// A token that is one word to a shell and one argument to `brew`.
pub fn is_plain_token(token: &str) -> bool {
    !token.is_empty()
        && !token.starts_with('-')
        && token.chars().all(|character| {
            character.is_ascii_lowercase()
                || character.is_ascii_digit()
                || "@._+-".contains(character)
        })
}

/// The one entry that is this app, or `None`. Several apps share a name, and
/// a beta or another edition has its own entry, so a name alone is not enough
/// unless Homebrew installed the app here.
pub fn find<'a>(
    casks: &'a [Cask],
    bundle_name: &str,
    bundle_id: Option<&str>,
    installed_by_homebrew: &dyn Fn(&str) -> bool,
) -> Option<&'a Cask> {
    let candidates: Vec<(&Cask, Evidence)> = casks
        .iter()
        .filter(|cask| !cask.disabled && cask.has_plain_token())
        .filter(|cask| cask.app_names().contains(&bundle_name))
        .map(|cask| {
            let evidence = bundle_id.map_or(Evidence::Silent, |id| cask.names_bundle(id));
            (cask, evidence)
        })
        .filter(|(_, evidence)| *evidence != Evidence::Other)
        .collect();
    let only = |matches: Vec<&'a Cask>| match matches.as_slice() {
        [one] => Some(*one),
        _ => None,
    };
    let here: Vec<&Cask> = candidates
        .iter()
        .map(|(cask, _)| *cask)
        .filter(|cask| installed_by_homebrew(&cask.token))
        .collect();
    if !here.is_empty() {
        return only(here);
    }
    only(
        candidates
            .iter()
            .filter(|(cask, evidence)| *evidence == Evidence::Same && !cask.token.contains('@'))
            .map(|(cask, _)| *cask)
            .collect(),
    )
}

fn last_segment(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// A value that holds one string or a list of them.
fn strings(value: Option<&Value>) -> impl Iterator<Item = &str> {
    let (one, many) = match value {
        Some(Value::String(one)) => (Some(one.as_str()), None),
        Some(Value::Array(many)) => (None, Some(many)),
        _ => (None, None),
    };
    one.into_iter()
        .chain(many.into_iter().flatten().filter_map(Value::as_str))
}

/// `~/Library/Caches/dev.warp.Warp-Stable` names that id;
/// `dev.warp.Warp-StableOther` does not.
fn names_id(path: &str, bundle_id: &str) -> bool {
    last_segment(path)
        .strip_prefix(bundle_id)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with(['.', '*']))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn cask(token: &str, artifacts: Value) -> Cask {
        serde_json::from_value(json!({
            "token": token, "version": "2.0,77", "artifacts": artifacts,
            "auto_updates": null, "depends_on": {"macos": {">=": ["14"]}},
        }))
        .unwrap()
    }

    fn chat(token: &str, id: &str) -> Cask {
        cask(
            token,
            json!([{"uninstall": [{"quit": id}]}, {"app": ["Chat.app"], "target": "/Applications/Chat.app"}]),
        )
    }

    const NOWHERE: &dyn Fn(&str) -> bool = &|_| false;

    #[test]
    fn an_app_is_matched_by_its_id_and_not_by_its_name_alone() {
        let casks = [
            chat("chat", "com.good.chat"),
            chat("chat-other", "com.other.chat"),
        ];
        let found =
            |id| find(&casks, "Chat.app", Some(id), NOWHERE).map(|cask| cask.token.as_str());
        assert_eq!(found("com.good.chat"), Some("chat"));
        assert_eq!(found("com.unknown.chat"), None);
        assert!(find(&casks, "Chat.app", None, NOWHERE).is_none());
        assert!(find(&casks, "Other.app", Some("com.good.chat"), NOWHERE).is_none());
    }

    #[test]
    fn another_edition_is_used_only_when_homebrew_installed_that_one() {
        let casks = [
            chat("chat", "com.good.chat"),
            chat("chat@beta", "com.good.chat"),
        ];
        let found = |here: &dyn Fn(&str) -> bool| {
            find(&casks, "Chat.app", Some("com.good.chat"), here).map(|cask| cask.token.clone())
        };
        assert_eq!(found(NOWHERE).as_deref(), Some("chat"));
        assert_eq!(
            found(&|token| token == "chat@beta").as_deref(),
            Some("chat@beta")
        );
        assert_eq!(found(&|_| true), None);
    }

    #[test]
    fn the_files_an_app_leaves_also_name_it() {
        let warp = cask(
            "warp",
            json!([{"app": ["Warp.app"]}, {"zap": [{"trash": ["~/Library/Caches/dev.warp.Warp-Stable"]}]}]),
        );
        let casks = [warp];
        assert!(find(&casks, "Warp.app", Some("dev.warp.Warp-Stable"), NOWHERE).is_some());
        assert!(find(&casks, "Warp.app", Some("dev.warp.Warp"), NOWHERE).is_none());
    }

    #[test]
    fn a_renamed_bundle_is_known_by_its_new_name() {
        let renamed = cask("x", json!([{"app": ["Old.app", {"target": "New.app"}]}]));
        assert_eq!(renamed.app_names(), ["New.app"]);
        let nested = cask("y", json!([{"app": ["Folder/Tool.app"]}]));
        assert_eq!(nested.app_names(), ["Tool.app"]);
    }

    #[test]
    fn only_a_bundle_homebrew_can_swap_quietly_is_plain() {
        assert!(chat("chat", "com.good.chat").is_plain_app());
        for step in [
            json!({"pkg": ["Chat.pkg"]}),
            json!({"installer": [{"manual": "Chat.app"}]}),
            json!({"uninstall": [{"quit": "a.b", "launchctl": "a.b.helper"}]}),
            json!({"uninstall": [{"delete": "/Library/x"}]}),
            json!({"uninstall": [{"script": {"executable": "x"}}]}),
            json!({"postflight_steps": []}),
        ] {
            let cask = cask("chat", json!([{"app": ["Chat.app"]}, step]));
            assert!(!cask.is_plain_app(), "{:?}", cask.artifacts);
        }
    }

    #[test]
    fn a_version_carries_its_build_and_latest_is_no_version() {
        let offer = chat("chat", "a.b").offer().unwrap();
        assert_eq!(offer.version, "2.0");
        assert_eq!(offer.build.as_deref(), Some("77"));
        assert_eq!(offer.minimum_macos.as_deref(), Some("14"));
        let mut latest = chat("chat", "a.b");
        latest.version = "latest".into();
        assert_eq!(latest.offer(), None);
    }

    #[test]
    fn a_token_that_could_be_an_option_is_refused() {
        assert!(is_plain_token("temurin@25") && is_plain_token("visual-studio-code"));
        for token in ["", "--force", "a b", "a;b", "A", "homebrew/cask/x"] {
            assert!(!is_plain_token(token), "{token}");
        }
    }
}
