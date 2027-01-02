//! What a person calls the app a folder belongs to (#643).
//!
//! macOS names an app's caches, logs and containers after the app's
//! identifier, `com.stablyai.orca`, and a person knows that app as Orca. What
//! is worked out here is only shown. Ids, references and owners keep the
//! folder's own name, because those are compared with the disk.

use std::collections::HashMap;
use std::path::{Component, Path};
use std::sync::LazyLock;

/// The name of the installed app with this identifier, given in lower case.
pub type InstalledName<'a> = &'a dyn Fn(&str) -> Option<String>;

/// Identifiers of well-known apps and what they are called, for an app that is
/// not installed any more. Where the rows come from: `docs/design/tool-logos.md`.
static KNOWN: LazyLock<HashMap<&'static str, &'static str>> = LazyLock::new(|| {
    include_str!("app_names.tsv")
        .lines()
        .filter_map(|line| line.split_once('\t'))
        .collect()
});

/// What macOS and apps add to an identifier to name a file after it.
const ENDINGS: [&str; 3] = [".plist", ".savedState", ".binarycookies"];

/// Parts that say where an app runs, not what it is called.
const PLATFORM_WORDS: [&str; 15] = [
    "app",
    "apps",
    "application",
    "mac",
    "macos",
    "macosx",
    "osx",
    "darwin",
    "desktop",
    "client",
    "electron",
    "main",
    "stable",
    "release",
    "production",
];

/// Parts that name a piece of an app, or the service that packed it, and never
/// the app itself.
const PIECE_WORDS: [&str; 36] = [
    "agent",
    "alpha",
    "background",
    "beta",
    "browser",
    "cache",
    "caches",
    "canary",
    "cli",
    "common",
    "core",
    "daemon",
    "data",
    "debug",
    "dev",
    "editor",
    "extension",
    "framework",
    "group",
    "gui",
    "ide",
    "install4j",
    "launcher",
    "menubar",
    "nightly",
    "plugin",
    "preview",
    "sdk",
    "service",
    "services",
    "shared",
    "staging",
    "todesktop",
    "ui",
    "widget",
    "xpc",
];

const UPDATER_WORDS: [&str; 5] = ["shipit", "updat", "sparkle", "install", "squirrel"];

/// Endings a maker glues to a name: `KakaoTalkMac`, `paper-desktop`.
const GLUED: [&str; 7] = ["-macos", "-mac", "-osx", "-desktop", "-app", "MacOS", "Mac"];

/// The longest piece of an app a name still spells out.
const MAX_PIECE: usize = 24;

/// What the table calls the app with this identifier, given in any case.
pub fn known_name(id: &str) -> Option<&'static str> {
    KNOWN.get(id.to_ascii_lowercase().as_str()).copied()
}

/// The identifiers a folder called `folder` may be named after, in lower case:
/// its own, then those of the apps it may be a piece of. Empty when its name
/// is not an identifier.
pub fn identifiers(folder: &str) -> Vec<String> {
    let (text, _) = unwrapped(folder);
    let parts: Vec<&str> = text.split('.').collect();
    if !is_identifier(&parts) {
        return Vec::new();
    }
    (2..=parts.len())
        .rev()
        .map(|known| parts[..known].join(".").to_ascii_lowercase())
        .collect()
}

/// The app a folder called `folder` belongs to: `com.stablyai.orca.ShipIt` is
/// "Orca updater". `None` for a folder that is not named after an identifier,
/// or after one that says nothing a person would know.
pub fn app_name(folder: &str, installed: InstalledName<'_>) -> Option<String> {
    let (text, wrapped) = unwrapped(folder);
    let parts: Vec<&str> = text.split('.').collect();
    let ids = identifiers(folder);
    if ids.is_empty() {
        // `UBF8T346G9.Office`: what stands behind the team is a name.
        return (wrapped && is_name(text)).then(|| titled(text));
    }
    for (dropped, id) in ids.iter().enumerate() {
        if let Some(name) = name_of_id(id, installed) {
            return Some(with_piece(&name, &parts[parts.len() - dropped..]));
        }
    }
    // Two parts are as often a file or a website as an identifier.
    if parts.len() < 3 {
        return None;
    }
    let apple = ids.iter().any(|id| id == "com.apple");
    let first = if apple { 2 } else { 1 };
    let at = (first..parts.len()).rev().find(|at| is_name(parts[*at]))?;
    let name = if apple {
        format!("macOS {}", parts[at])
    } else {
        titled(parts[at])
    };
    Some(with_piece(&name, &parts[at + 1..]))
}

/// What a row about the folder at `path` is called, when the folder lies where
/// macOS keeps one folder for each app. A piece of an app is named after it:
/// "Mail (WebKit)". `None` keeps the name the row has.
pub fn place_name(path: &Path, installed: InstalledName<'_>) -> Option<String> {
    let parts: Vec<&str> = path
        .components()
        .filter_map(|part| match part {
            Component::Normal(name) => name.to_str(),
            _ => None,
        })
        .collect();
    // Each account's own cache and temporary folder outside its home.
    if let [.., "folders", _, _, "C" | "T", folder] = parts[..] {
        return app_name(folder, installed);
    }
    let library = parts.iter().position(|part| *part == "Library")?;
    match parts[library + 1..] {
        ["Caches" | "Logs", folder] => app_name(folder, installed),
        ["Application Support", app, piece] => Some(piece_of(app, piece, installed)),
        ["Application Support", app, "Partitions", partition, piece] => {
            Some(piece_of(app, &format!("{partition}/{piece}"), installed))
        }
        ["Containers" | "Group Containers", app, ref inside @ ..] => match inside {
            ["Data", "Library", "Caches"] | ["Library", "Caches"] => app_name(app, installed),
            [.., piece] => Some(piece_of(app, piece, installed)),
            [] => app_name(app, installed),
        },
        _ => None,
    }
}

/// The name a shown name starts with: "Mail" of "Mail (WebKit)", "Orca" of
/// "Orca updater". It undoes what this module adds to a name.
pub fn without_piece(shown: &str) -> &str {
    let name = match shown.split_once(" (") {
        Some((name, piece)) if piece.ends_with(')') => name,
        _ => shown,
    };
    [" updater", " helper"]
        .iter()
        .find_map(|tail| name.strip_suffix(tail))
        .unwrap_or(name)
}

fn name_of_id(id: &str, installed: InstalledName<'_>) -> Option<String> {
    let known = || known_name(id).map(str::to_string);
    match installed(id) {
        // "zoom.us" is what Zoom's file is called, not its name.
        Some(name) if name.contains('.') => known().or(Some(name)),
        Some(name) => Some(name),
        None => known(),
    }
}

/// `folder` without the ending of a settings file and without the team or
/// group macOS puts before an identifier, and whether there was one.
fn unwrapped(folder: &str) -> (&str, bool) {
    let text = ENDINGS
        .iter()
        .find_map(|ending| crate::text::without_suffix(folder, ending))
        .unwrap_or(folder);
    let inner = text
        .split_once('.')
        .filter(|(team, _)| {
            team.len() == 10
                && team
                    .bytes()
                    .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit())
        })
        .map_or(text, |(_, rest)| rest);
    let inner = ["group.", "groups.", "systemgroup."]
        .iter()
        .find_map(|group| inner.strip_prefix(group))
        .unwrap_or(inner);
    (inner, inner.len() != text.len())
}

/// `com.maker.app`: letters, digits, `-` and `_` between dots, led by a domain.
fn is_identifier(parts: &[&str]) -> bool {
    let domain = parts[0];
    parts.len() >= 2
        && (2..=8).contains(&domain.len())
        && domain.bytes().all(|byte| byte.is_ascii_alphabetic())
        && parts.iter().all(|part| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || b"-_".contains(&byte))
        })
}

/// Whether one part of an identifier can stand for the app.
fn is_name(part: &str) -> bool {
    let lower = part.to_ascii_lowercase();
    let letters = part.bytes().filter(u8::is_ascii_alphabetic).count();
    let digits = part.bytes().filter(u8::is_ascii_digit).count();
    letters >= 2
        // `230313mzl4w4u92` is a number somebody's server gave out.
        && digits < 4
        && !PLATFORM_WORDS.contains(&lower.as_str())
        && !PIECE_WORDS.contains(&lower.as_str())
        && !lower.contains("helper")
        && !UPDATER_WORDS.iter().any(|word| lower.contains(word))
}

/// An identifier's part as a name: `paper-boat` is "Paper Boat".
fn titled(part: &str) -> String {
    let name = GLUED
        .iter()
        .find_map(|glued| part.strip_suffix(glued))
        .filter(|name| name.len() >= 3)
        .unwrap_or(part);
    if name.bytes().any(|byte| byte.is_ascii_uppercase()) {
        return name.to_string();
    }
    name.split(['-', '_'])
        .filter(|word| !word.is_empty())
        .map(|word| word[..1].to_ascii_uppercase() + &word[1..])
        .collect::<Vec<_>>()
        .join(" ")
}

/// `name` with what the rest of its identifier says about the folder.
fn with_piece(name: &str, rest: &[&str]) -> String {
    let rest: Vec<&str> = rest
        .iter()
        .copied()
        .filter(|part| !PLATFORM_WORDS.contains(&part.to_ascii_lowercase().as_str()))
        .collect();
    let said = |word: &str| {
        rest.iter()
            .any(|part| part.to_ascii_lowercase().contains(word))
    };
    if rest.is_empty() {
        name.to_string()
    } else if UPDATER_WORDS.iter().any(|word| said(word)) {
        if name.to_ascii_lowercase().ends_with("update") || name.ends_with("pdater") {
            return name.to_string();
        }
        format!("{name} updater")
    } else if said("helper") {
        format!("{name} helper")
    } else {
        format!("{name} ({})", shortened(&rest.join(".")))
    }
}

fn piece_of(app: &str, piece: &str, installed: InstalledName<'_>) -> String {
    let name = app_name(app, installed).unwrap_or_else(|| app.to_string());
    let piece = app_name(piece, installed).unwrap_or_else(|| piece.to_string());
    if piece == app || piece == name {
        return name;
    }
    // "Mail (Downloads)" inside Mail stays as it is.
    if piece
        .strip_prefix(name.as_str())
        .is_some_and(|rest| rest.starts_with(' '))
    {
        return piece;
    }
    let piece = piece.strip_prefix("macOS ").unwrap_or(&piece);
    format!("{name} ({})", piece.replace(['(', ')'], ""))
}

fn shortened(piece: &str) -> String {
    // Parts of an identifier are ASCII, so every byte is a place to cut.
    match piece.get(..MAX_PIECE) {
        Some(start) if piece.len() > MAX_PIECE => format!("{start}…"),
        _ => piece.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nothing(_: &str) -> Option<String> {
        None
    }

    fn name(folder: &str) -> Option<String> {
        app_name(folder, &nothing)
    }

    fn place(path: &str) -> Option<String> {
        place_name(Path::new(path), &nothing)
    }

    fn some(text: &str) -> Option<String> {
        Some(text.to_string())
    }

    #[test]
    fn the_table_holds_one_plain_row_for_each_identifier_in_order() {
        let rows: Vec<_> = include_str!("app_names.tsv").lines().collect();
        assert!(rows.len() > 1_500);
        assert_eq!(KNOWN.len(), rows.len(), "a row twice or without a tab");
        assert!(rows.windows(2).all(|pair| pair[0] < pair[1]), "sorted");
        for (id, name) in KNOWN.iter() {
            assert!(is_identifier_row(id), "{id}");
            assert!(!name.is_empty() && name.trim() == *name, "{id}");
            assert!(name.len() <= 40 && !name.contains(['/', '\\']), "{id}");
        }
    }

    fn is_identifier_row(id: &str) -> bool {
        id.contains('.')
            && id.bytes().all(|byte| {
                byte.is_ascii_lowercase() || byte.is_ascii_digit() || b".-_".contains(&byte)
            })
    }

    #[test]
    fn a_known_app_has_its_name_and_its_pieces_are_named_after_it() {
        for (folder, expected) in [
            ("com.stablyai.orca", "Orca"),
            ("com.stablyai.orca.ShipIt", "Orca updater"),
            ("com.stablyai.orca.helper.Renderer", "Orca helper"),
            ("com.microsoft.VSCode", "Visual Studio Code"),
            ("com.google.Chrome.canary", "Google Chrome Canary"),
            ("com.google.Chrome.AbC4eF", "Google Chrome (AbC4eF)"),
            ("com.todesktop.230313mzl4w4u92", "Grok Build"),
            ("com.exafunction.windsurf", "Devin"),
            ("md.obsidian", "Obsidian"),
            ("com.apple.Safari.SafeBrowsing", "Safari (SafeBrowsing)"),
            ("com.stablyai.orca.plist", "Orca"),
            ("com.stablyai.orca.savedState", "Orca"),
            ("UBF8T346G9.com.microsoft.teams2", "Microsoft Teams"),
            ("com.google.GoogleUpdater.update", "Google Updater"),
        ] {
            assert_eq!(name(folder), some(expected), "{folder}");
        }
    }

    #[test]
    fn an_unknown_identifier_says_what_it_can() {
        for (folder, expected) in [
            ("com.example.paperboat", "Paperboat"),
            ("com.example.paper-boat", "Paper Boat"),
            ("com.example.PaperBoatMac", "PaperBoat"),
            ("com.paperboat.app", "Paperboat"),
            ("com.paperboat.desktop.ShipIt", "Paperboat updater"),
            ("com.example.paperboat.helper", "Paperboat helper"),
            ("com.example.paperboat.beta", "Paperboat (beta)"),
            ("group.com.example.paperboat", "Paperboat"),
            ("group.com.example.shared", "Example (shared)"),
            ("243LU875E5.groups.com.example.paperboat", "Paperboat"),
            ("UBF8T346G9.Office", "Office"),
            ("com.apple.akd", "macOS akd"),
            ("com.apple.e5rt.e5bundlecache", "macOS e5bundlecache"),
        ] {
            assert_eq!(name(folder), some(expected), "{folder}");
        }
    }

    #[test]
    fn a_name_that_is_not_an_identifier_is_left_alone() {
        for folder in [
            "Homebrew",
            "ms-playwright",
            "claude-cli-nodejs",
            "zoom.us",
            "llama.cpp",
            "v1.2.3",
            "fsck_hfs.log",
            "com.todesktop.241012zzz7yxs0e",
            "com.app.desktop",
            "com.example.",
            "..",
            "",
            "한글.이름.앱",
            "com.example.한글",
        ] {
            assert_eq!(name(folder), None, "{folder}");
        }
    }

    #[test]
    fn an_installed_apps_own_name_comes_first() {
        let installed = |id: &str| match id {
            "com.stablyai.orca" => some("Orca Nightly"),
            "com.example.paperboat" => some("Paper Boat"),
            "us.zoom.xos" => some("zoom.us"),
            "com.example.dotted" => some("dotted.io"),
            _ => None,
        };
        let name = |folder| app_name(folder, &installed);
        assert_eq!(name("com.stablyai.orca"), some("Orca Nightly"));
        assert_eq!(
            name("com.Example.PaperBoat.ShipIt"),
            some("Paper Boat updater")
        );
        // A file name with a dot is not a name while there is a better one.
        assert_eq!(name("us.zoom.xos"), some("Zoom"));
        assert_eq!(name("com.example.dotted"), some("dotted.io"));
    }

    #[test]
    fn a_folder_is_named_only_where_macos_keeps_one_for_each_app() {
        for (path, expected) in [
            ("/Users/me/Library/Caches/com.stablyai.orca", "Orca"),
            ("/Users/me/Library/Logs/com.stablyai.orca", "Orca"),
            (
                "/private/var/folders/ab/cdef/C/com.apple.iconservices",
                "macOS icons",
            ),
            (
                "/Users/me/Library/Application Support/Slack/Code Cache",
                "Slack (Code Cache)",
            ),
            (
                "/Users/me/Library/Application Support/com.stablyai.orca/Cache",
                "Orca (Cache)",
            ),
            (
                "/Users/me/Library/Application Support/Notion/Partitions/notion/Cache",
                "Notion (notion/Cache)",
            ),
            (
                "/Users/me/Library/Containers/com.apple.mail/Data/Library/Caches/com.apple.mail",
                "Mail",
            ),
            (
                "/Users/me/Library/Containers/com.apple.mail/Data/Library/Caches/WebKit",
                "Mail (WebKit)",
            ),
            (
                "/Users/me/Library/Containers/com.apple.mail/Data/Library/Caches/com.apple.mail.tmp",
                "Mail (tmp)",
            ),
            (
                "/Users/me/Library/Containers/com.apple.mail/Data/Library/Caches/com.apple.akd",
                "Mail (akd)",
            ),
            (
                "/Users/me/Library/Containers/com.apple.mail/Data/Library/Caches",
                "Mail",
            ),
            (
                "/Users/me/Library/Group Containers/group.com.apple.notes/Library/Caches/x",
                "Notes (x)",
            ),
        ] {
            assert_eq!(place(path), some(expected), "{path}");
        }
        for path in [
            "/Users/me/Library/Caches",
            "/Users/me/Library/Caches/Homebrew",
            "/Users/me/Library/Caches/com.stablyai.orca/deeper",
            "/Users/me/Library/Logs/DiagnosticReports/com.stablyai.orca",
            "/Users/me/Library/Application Support/Code/logs/20260101T101010",
            "/Users/me/projects/com.stablyai.orca",
        ] {
            assert_eq!(place(path), None, "{path}");
        }
    }

    #[test]
    fn a_shown_name_leads_back_to_the_app() {
        for shown in ["Orca", "Orca updater", "Orca helper", "Orca (Cache)"] {
            assert_eq!(without_piece(shown), "Orca", "{shown}");
        }
        assert_eq!(without_piece("Mail (WebKit"), "Mail (WebKit");
        assert_eq!(without_piece("Visual Studio Code"), "Visual Studio Code");
    }

    #[test]
    fn a_long_piece_is_cut() {
        let folder = format!("com.stablyai.orca.{}", "x".repeat(90));
        assert_eq!(
            name(&folder),
            some(&format!("Orca ({}…)", "x".repeat(MAX_PIECE)))
        );
    }
}
