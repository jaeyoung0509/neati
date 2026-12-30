//! One launchd property list, reduced to the facts the list needs.

use neati_core::domain::startup::StartupTrigger;
use plist::{Dictionary, Value};
use std::fs::File;
use std::io::Read;
use std::path::Path;

/// launchd files are a few hundred bytes; anything longer is not one.
const MAX_BYTES: u64 = 256 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Definition {
    pub label: String,
    /// The program launchd starts, then its arguments. Empty when none is named.
    pub command: Vec<String>,
    pub trigger: StartupTrigger,
    /// Bundle ids of the apps the file says it belongs to.
    pub app_ids: Vec<String>,
}

/// `None` when it cannot be read as a property list.
pub fn read(path: &Path) -> Option<Definition> {
    let file = File::open(path).ok()?;
    let metadata = file.metadata().ok()?;
    if !metadata.is_file() || metadata.len() > MAX_BYTES {
        return None;
    }
    let mut bytes = Vec::with_capacity(metadata.len() as usize);
    file.take(MAX_BYTES).read_to_end(&mut bytes).ok()?;
    parse(&bytes)
}

fn parse(bytes: &[u8]) -> Option<Definition> {
    let value = Value::from_reader(std::io::Cursor::new(bytes)).ok()?;
    let dictionary = value.as_dictionary()?;
    let text = |key: &str| {
        dictionary
            .get(key)
            .and_then(Value::as_string)
            .map(str::to_string)
    };
    let mut command = strings(dictionary, "ProgramArguments");
    // `Program` is what runs; the first argument is then only its name.
    if let Some(program) = text("Program") {
        if command.is_empty() {
            command.push(program);
        } else {
            command[0] = program;
        }
    }
    Some(Definition {
        label: text("Label").unwrap_or_default(),
        command,
        trigger: trigger(dictionary),
        app_ids: strings(dictionary, "AssociatedBundleIdentifiers"),
    })
}

/// A key that holds one string or a list of them.
fn strings(dictionary: &Dictionary, key: &str) -> Vec<String> {
    match dictionary.get(key) {
        Some(Value::String(one)) => vec![one.clone()],
        Some(Value::Array(many)) => many
            .iter()
            .filter_map(|value| value.as_string().map(str::to_string))
            .collect(),
        _ => Vec::new(),
    }
}

fn trigger(dictionary: &Dictionary) -> StartupTrigger {
    let is_true = |key: &str| dictionary.get(key).and_then(Value::as_boolean) == Some(true);
    if is_true("RunAtLoad") || is_true("KeepAlive") {
        StartupTrigger::Login
    } else if dictionary.contains_key("StartInterval")
        || dictionary.contains_key("StartCalendarInterval")
    {
        StartupTrigger::Schedule
    } else {
        StartupTrigger::WhenNeeded
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plist(body: &str) -> Vec<u8> {
        format!(r#"<?xml version="1.0"?><plist version="1.0"><dict>{body}</dict></plist>"#)
            .into_bytes()
    }

    #[test]
    fn the_program_key_wins_over_the_first_argument() {
        let read = parse(&plist(
            "<key>Label</key><string>com.x</string><key>Program</key><string>/a/b</string>\
             <key>ProgramArguments</key><array><string>b</string><string>--x</string></array>\
             <key>AssociatedBundleIdentifiers</key><string>com.app</string>\
             <key>KeepAlive</key><true/>",
        ))
        .unwrap();
        assert_eq!(read.command, ["/a/b", "--x"]);
        assert_eq!(read.app_ids, ["com.app"]);
        assert_eq!(read.trigger, StartupTrigger::Login);
    }

    #[test]
    fn an_empty_placeholder_is_read_and_names_nothing() {
        let read = parse(&plist("")).unwrap();
        assert!(read.label.is_empty() && read.command.is_empty());
    }

    #[test]
    fn a_schedule_is_not_a_login_start() {
        let read = parse(&plist(
            "<key>RunAtLoad</key><false/><key>StartInterval</key><integer>60</integer>",
        ))
        .unwrap();
        assert_eq!(read.trigger, StartupTrigger::Schedule);
        assert_eq!(parse(b"not a plist"), None);
    }
}
