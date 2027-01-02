//! Moving a session to another project folder on import (#509). Pure.
//!
//! A remap names an old folder and a new one. Every `cwd` field whose value is
//! the old folder, or a path inside it, is rewritten; nothing else in a line
//! changes. A line that is not a JSON object is copied as it was. When one old
//! folder is inside another, a path goes with the one nearest to it.
//!
//! Claude Code names a project's session folder after the project path with
//! every character other than an ASCII letter or digit replaced by `-`
//! (`/Users/me/app` → `-Users-me-app`). That rule was checked against the
//! session folders on a real machine without reading their contents. A
//! remapped Claude session goes to the folder named for its new path.

use serde_json::Value;

use crate::models::SessionRemap;

/// Claude Code's longest plain folder name; longer paths are shortened by a
/// rule neati has not verified, so a remap to one is refused.
pub const CLAUDE_FOLDER_LIMIT: usize = 200;

/// The `~/.claude/projects` folder name for a project path.
pub fn claude_project_folder(cwd: &str) -> Option<String> {
    if cwd.is_empty() {
        return None;
    }
    let folder: String = cwd
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() {
                character
            } else {
                '-'
            }
        })
        .collect();
    (folder.len() <= CLAUDE_FOLDER_LIMIT).then_some(folder)
}

/// The folders that moved.
///
/// The order they were chosen in never matters: with `/old` and `/old/app`
/// both moved, `/old/app/src` goes with `/old/app`.
#[derive(Debug, Clone, Default)]
pub struct Moves<'a>(&'a [SessionRemap]);

impl<'a> Moves<'a> {
    pub fn new(remaps: &'a [SessionRemap]) -> Self {
        Self(remaps)
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Where `path` is now. `None` when it is in none of the folders.
    pub fn place_of(&self, path: &str) -> Option<String> {
        self.0
            .iter()
            .filter_map(|remap| {
                let moved = remap_path(path, &remap.from, &remap.to)?;
                Some((remap.from.trim_end_matches('/').len(), moved))
            })
            .max_by_key(|(length, _)| *length)
            .map(|(_, moved)| moved)
    }
}

/// `value` with `from` replaced by `to`, when `value` is `from` or inside it.
fn remap_path(value: &str, from: &str, to: &str) -> Option<String> {
    let from = from.trim_end_matches('/');
    let to = to.trim_end_matches('/');
    if from.is_empty() {
        return None;
    }
    if value == from {
        return Some(to.to_string());
    }
    value
        .strip_prefix(from)
        .filter(|rest| rest.starts_with('/'))
        .map(|rest| format!("{to}{rest}"))
}

/// Rewrites the `cwd` fields of one JSONL line (without its line ending).
/// `None` means the line stays exactly as it was.
pub fn rewrite_line(line: &[u8], moves: &Moves<'_>) -> Option<Vec<u8>> {
    let original: Value = serde_json::from_slice(line).ok()?;
    if !original.is_object() {
        return None;
    }
    let mut expected = original.clone();
    let mut changes = Vec::new();
    remap_cwd_fields(&mut expected, moves, &mut changes);
    if changes.is_empty() {
        return None;
    }
    // Replace the serialized field in place, so the rest of the line keeps
    // its exact bytes; fall back to re-serializing when the writer spaced it
    // differently.
    changes.sort();
    changes.dedup();
    // Every field is compared with every folder: a line written to hold
    // thousands of them is only serialized again.
    if changes.len() > 32 {
        return serde_json::to_vec(&expected).ok();
    }
    let text = replace_fields(line, &changes);
    match serde_json::from_slice::<Value>(&text) {
        Ok(rewritten) if rewritten == expected => Some(text),
        _ => serde_json::to_vec(&expected).ok(),
    }
}

const FIELD: &[u8] = b"\"cwd\":";

fn field_bytes(value: &str) -> Vec<u8> {
    let mut bytes = FIELD.to_vec();
    bytes.extend(serde_json::to_vec(value).unwrap_or_default());
    bytes
}

/// Gives each `cwd` field its new folder in one pass: a folder can move to
/// where another one was, and must not move on with that one.
fn replace_fields(line: &[u8], changes: &[(String, String)]) -> Vec<u8> {
    let changes: Vec<(Vec<u8>, Vec<u8>)> = changes
        .iter()
        .map(|(old, new)| (field_bytes(old), field_bytes(new)))
        .collect();
    let mut out = Vec::with_capacity(line.len());
    let mut index = 0;
    while index < line.len() {
        let rest = &line[index..];
        let change = match rest.starts_with(FIELD) {
            true => changes.iter().find(|(old, _)| rest.starts_with(old)),
            false => None,
        };
        match change {
            Some((old, new)) => {
                out.extend_from_slice(new);
                index += old.len();
            }
            None => {
                out.push(line[index]);
                index += 1;
            }
        }
    }
    out
}

fn remap_cwd_fields(value: &mut Value, moves: &Moves<'_>, changes: &mut Vec<(String, String)>) {
    match value {
        Value::Object(map) => {
            for (key, entry) in map.iter_mut() {
                if key == "cwd" {
                    if let Value::String(current) = entry {
                        if let Some(next) = moves.place_of(current) {
                            changes.push((current.clone(), next.clone()));
                            *current = next;
                        }
                        continue;
                    }
                }
                remap_cwd_fields(entry, moves, changes);
            }
        }
        Value::Array(items) => {
            for item in items {
                remap_cwd_fields(item, moves, changes);
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn moved(pairs: &[(&str, &str)]) -> Vec<SessionRemap> {
        pairs
            .iter()
            .map(|(from, to)| SessionRemap {
                from: from.to_string(),
                to: to.to_string(),
            })
            .collect()
    }

    #[test]
    fn claude_folders_replace_every_non_alphanumeric_character() {
        assert_eq!(
            claude_project_folder("/Users/me/my_app.v2").as_deref(),
            Some("-Users-me-my-app-v2")
        );
        assert_eq!(claude_project_folder(""), None);
        assert_eq!(
            claude_project_folder(&format!("/{}", "a".repeat(250))),
            None
        );
    }

    #[test]
    fn a_path_is_remapped_only_on_a_component_boundary() {
        assert_eq!(
            remap_path("/old/app", "/old/app", "/new/app").as_deref(),
            Some("/new/app")
        );
        assert_eq!(
            remap_path("/old/app/src", "/old/app/", "/new/app").as_deref(),
            Some("/new/app/src")
        );
        assert_eq!(remap_path("/old/application", "/old/app", "/new/app"), None);
        assert_eq!(remap_path("/elsewhere", "/old/app", "/new/app"), None);
    }

    /// A folder inside another was moved on its own, so what is in it goes
    /// with it. Which of the two was chosen first says nothing.
    #[test]
    fn a_path_goes_with_the_nearest_moved_folder_in_any_order() {
        let outer = ("/old", "/new");
        let inner = ("/old/app", "/other");
        for pairs in [[outer, inner], [inner, outer]] {
            let remaps = moved(&pairs);
            let moves = Moves::new(&remaps);
            let place = |path: &str| moves.place_of(path);
            assert_eq!(place("/old").as_deref(), Some("/new"));
            assert_eq!(place("/old/app").as_deref(), Some("/other"));
            assert_eq!(place("/old/app/src").as_deref(), Some("/other/src"));
            assert_eq!(
                place("/old/application").as_deref(),
                Some("/new/application")
            );
            assert_eq!(place("/older"), None);
            let line = br#"{"cwd":"/old/app","list":[{"cwd":"/old/web"},{"cwd":"/old/app/src"}]}"#;
            assert_eq!(
                String::from_utf8(rewrite_line(line, &moves).unwrap()).unwrap(),
                r#"{"cwd":"/other","list":[{"cwd":"/new/web"},{"cwd":"/other/src"}]}"#
            );
        }
    }

    /// A folder can move to where another one was. Each field moves once.
    #[test]
    fn a_folder_that_took_the_place_of_another_is_not_moved_again() {
        for pairs in [[("/a", "/b"), ("/b", "/c")], [("/b", "/c"), ("/a", "/b")]] {
            let remaps = moved(&pairs);
            let line = br#"{"n":1.50,"cwd":"/a","inner":{"cwd":"/b"}}"#;
            assert_eq!(
                String::from_utf8(rewrite_line(line, &Moves::new(&remaps)).unwrap()).unwrap(),
                r#"{"n":1.50,"cwd":"/b","inner":{"cwd":"/c"}}"#
            );
        }
    }

    #[test]
    fn only_cwd_fields_change_and_the_rest_keeps_its_bytes() {
        let line = br#"{"type":"user","cwd":"/old/app","note":"/old/app stays","n":1.50,"nested":{"cwd":"/old/app/sub"},"list":[{"cwd":"/other"}]}"#;
        let remaps = moved(&[("/old/app", "/new/place")]);
        let rewritten = rewrite_line(line, &Moves::new(&remaps)).expect("rewritten");
        assert_eq!(
            String::from_utf8(rewritten).unwrap(),
            r#"{"type":"user","cwd":"/new/place","note":"/old/app stays","n":1.50,"nested":{"cwd":"/new/place/sub"},"list":[{"cwd":"/other"}]}"#
        );
    }

    #[test]
    fn untouched_and_malformed_lines_are_left_alone() {
        let remaps = moved(&[("/old", "/new")]);
        let moves = Moves::new(&remaps);
        assert_eq!(rewrite_line(br#"{"cwd":"/other"}"#, &moves), None);
        assert_eq!(rewrite_line(b"{\"cwd\":\"/old\"", &moves), None);
        assert_eq!(rewrite_line(b"[1,2]", &moves), None);
    }

    #[test]
    fn a_differently_spaced_field_is_still_rewritten() {
        let line = br#"{"cwd" : "/old/app", "type":"x"}"#;
        let remaps = moved(&[("/old/app", "/new")]);
        let rewritten = rewrite_line(line, &Moves::new(&remaps)).expect("rewritten");
        let value: Value = serde_json::from_slice(&rewritten).unwrap();
        assert_eq!(value["cwd"], "/new");
        assert_eq!(value["type"], "x");
    }
}
