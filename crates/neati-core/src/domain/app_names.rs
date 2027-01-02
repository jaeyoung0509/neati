//! What a person calls the app a folder belongs to (#643).
//!
//! macOS names an app's caches, logs and containers after the app's
//! identifier, `com.stablyai.orca`, and a person knows that app as Orca. What
//! is worked out here is only shown. Ids, references and owners keep the
//! folder's own name, because those are compared with the disk.

use std::collections::HashMap;
use std::path::{Component, Path};
use std::sync::LazyLock;

/// The apps on this Mac, as far as their names go.
pub trait Installed {
    /// The name of the app with this identifier, given in lower case.
    fn name_of(&self, id: &str) -> Option<String>;
    /// The identifier of the app called `name`, in any case. Empty for an app
    /// that states none.
    fn id_of(&self, name: &str) -> Option<String>;
}

/// What a row about a folder says of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderName {
    /// What the row is called: "Orca updater".
    pub title: String,
    /// The app these files belong to: "Orca". `None` for a part of macOS and
    /// for a folder that may be anybody's.
    pub app: Option<String>,
}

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

/// How an identifier starts, besides with the two letters of a country. Any
/// other name with dots is a file: `install.log.0.gz`.
const DOMAINS: [&str; 17] = [
    "app", "chat", "cloud", "codes", "com", "company", "dev", "edu", "info", "net", "org", "pro",
    "software", "studio", "tech", "tools", "xyz",
];

/// Parts that say where an app runs, not what it is called.
const PLATFORM_WORDS: [&str; 23] = [
    "app",
    "application",
    "apps",
    "client",
    "darwin",
    "desktop",
    "desktop-app",
    "desktopclient",
    "electron",
    "mac",
    "macapp",
    "macclient",
    "macos",
    "macosx",
    "main",
    "native",
    "osx",
    "prod",
    "product",
    "production",
    "release",
    "stable",
    "www",
];

/// Parts that name a piece of an app, or the service that packed it, and never
/// the app itself.
const PIECE_WORDS: [&str; 69] = [
    "agent",
    "ai",
    "alpha",
    "background",
    "backup",
    "bak",
    "beta",
    "browser",
    "cache",
    "caches",
    "canary",
    "chat",
    "cli",
    "common",
    "console",
    "core",
    "crashreporter",
    "daemon",
    "data",
    "db",
    "debug",
    "dev",
    "editor",
    "extension",
    "framework",
    "frontend",
    "group",
    "gui",
    "ide",
    "install4j",
    "json",
    "launcher",
    "log",
    "logs",
    "manager",
    "menubar",
    "mobile",
    "nightly",
    "old",
    "overlay",
    "player",
    "plugin",
    "preview",
    "reader",
    "remote",
    "safariextension",
    "script",
    "scripts",
    "sdk",
    "server",
    "service",
    "services",
    "share",
    "shared",
    "simulator",
    "sqlite",
    "staging",
    "studio",
    "temp",
    "tmp",
    "todesktop",
    "tool",
    "tools",
    "txt",
    "ui",
    "viewer",
    "web",
    "widget",
    "xpc",
];

const UPDATER_WORDS: [&str; 5] = ["shipit", "updat", "sparkle", "install", "squirrel"];

/// Endings a maker glues to a name: `KakaoTalkMac`, `paper-desktop`.
const GLUED: [&str; 7] = ["-macos", "-mac", "-osx", "-desktop", "-app", "MacOS", "Mac"];

/// How the parts of macOS that are no apps are called: "macOS akd".
const OF_MACOS: &str = "macOS ";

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

/// The app a folder is named after, by its identifier or by its name:
/// `com.stablyai.orca.ShipIt` is "Orca updater". `None` for a folder that is
/// named after no app, or after nothing a person would know.
pub fn folder_name(folder: &str, installed: &dyn Installed) -> Option<FolderName> {
    by_identifier(folder, installed).or_else(|| {
        // `UBF8T346G9.Office`: what stands behind the team is a name.
        let (text, wrapped) = unwrapped(folder);
        let name = called(text, installed)
            .or_else(|| (wrapped && !text.contains('.') && is_name(text)).then(|| titled(text)))?;
        Some(FolderName {
            title: name.clone(),
            app: Some(name),
        })
    })
}

fn by_identifier(folder: &str, installed: &dyn Installed) -> Option<FolderName> {
    let (text, _) = unwrapped(folder);
    let parts: Vec<&str> = text.split('.').collect();
    let ids = identifiers(folder);
    for (dropped, id) in ids.iter().enumerate() {
        if let Some(name) = name_of_id(id, installed) {
            let title = with_piece(&name, &parts[parts.len() - dropped..]);
            let app = (!name.starts_with(OF_MACOS)).then_some(name);
            return Some(FolderName { title, app });
        }
    }
    // Nobody knows the app, so its identifier has to say what it is called. Two
    // parts are as often a file or a website as an identifier.
    let domain = parts[0].to_ascii_lowercase();
    if ids.len() < 2 || (domain.len() != 2 && !DOMAINS.contains(&domain.as_str())) {
        return None;
    }
    let apple = ids.iter().any(|id| id == "com.apple");
    let first = if apple { 2 } else { 1 };
    let at = (first..parts.len()).rev().find(|at| {
        is_name(parts[*at]) && (apple || !is_anothers(&titled(parts[*at]), &ids[0], installed))
    })?;
    let rest = &parts[at + 1..];
    Some(if apple {
        FolderName {
            title: with_piece(&format!("{OF_MACOS}{}", parts[at]), rest),
            app: None,
        }
    } else {
        let name = titled(parts[at]);
        FolderName {
            title: with_piece(&name, rest),
            app: Some(name),
        }
    })
}

/// What a row about the folder at `path` is called, when the folder lies where
/// macOS keeps one folder for each app. A piece of an app is named after it:
/// "Mail (WebKit)". `None` keeps the name the row has.
pub fn place_name(path: &Path, installed: &dyn Installed) -> Option<FolderName> {
    let parts: Vec<&str> = path
        .components()
        .filter_map(|part| match part {
            Component::Normal(name) => name.to_str(),
            _ => None,
        })
        .collect();
    // Each account's own cache and temporary folder outside its home. Tools
    // leave plain names there, and an app its identifier.
    if let [.., "folders", _, _, "C" | "T", folder] = parts[..] {
        return by_identifier(folder, installed);
    }
    let library = parts.iter().position(|part| *part == "Library")?;
    match parts[library + 1..] {
        ["Caches" | "Logs", folder] => folder_name(folder, installed),
        ["Application Support", app, ref inside @ ..] => {
            let piece = match inside {
                [piece] => piece.to_string(),
                ["Partitions", partition, piece] => format!("{partition}/{piece}"),
                _ => return None,
            };
            // Only apps keep such a piece here, so a plain name is an app's.
            let plain = (!app.contains('.')).then(|| app.to_string());
            Some(piece_of(app, plain, &piece, installed))
        }
        ["Containers" | "Group Containers", app, ref inside @ ..] => match inside {
            [] | ["Data", "Library", "Caches"] | ["Library", "Caches"] => {
                folder_name(app, installed)
            }
            [.., piece] => Some(piece_of(app, None, piece, installed)),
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

fn name_of_id(id: &str, installed: &dyn Installed) -> Option<String> {
    let known = || known_name(id).map(str::to_string);
    match installed.name_of(id) {
        // "zoom.us" is what Zoom's file is called, not its name.
        Some(name) if name.contains('.') => known().or(Some(name)),
        Some(name) => Some(name),
        None => known(),
    }
}

/// The name of the app that `name` stands for in any case: "Discord" for
/// `discord`.
fn called(name: &str, installed: &dyn Installed) -> Option<String> {
    match installed.id_of(name) {
        Some(id) => name_of_id(&id, installed).or_else(|| Some(name.to_string())),
        None => known_ids(name)
            .next()
            .and_then(known_name)
            .map(str::to_string),
    }
}

/// The identifiers of the well-known apps called `name`, in any case.
fn known_ids(name: &str) -> impl Iterator<Item = &'static str> + '_ {
    KNOWN
        .iter()
        .filter(move |(_, known)| known.eq_ignore_ascii_case(name))
        .map(|(id, _)| *id)
}

/// Whether `name`, read out of the identifier `id`, is what people call an app
/// of another maker: `com.othermaker.music` is not Music.
fn is_anothers(name: &str, id: &str, installed: &dyn Installed) -> bool {
    let maker = |id: &str| id.match_indices('.').nth(1).map_or(id.len(), |(at, _)| at);
    let same_maker = |other: &str| other[..maker(other)].eq_ignore_ascii_case(&id[..maker(id)]);
    let found = installed.id_of(name);
    (found.is_some() || known_ids(name).next().is_some())
        && !found.as_deref().is_some_and(same_maker)
        && !known_ids(name).any(same_maker)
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
        .map(|word| {
            let (first, rest) = word.split_at(word.chars().next().map_or(0, char::len_utf8));
            first.to_uppercase() + rest
        })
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

/// The folder `piece` inside the one of `app`, which is called `plain` when
/// nobody knows it by another name.
fn piece_of(
    app: &str,
    plain: Option<String>,
    piece: &str,
    installed: &dyn Installed,
) -> FolderName {
    let owner = folder_name(app, installed).unwrap_or_else(|| FolderName {
        title: app.to_string(),
        app: plain,
    });
    let named = by_identifier(piece, installed).map_or_else(|| piece.to_string(), |it| it.title);
    let title = if named == app || named == owner.title {
        owner.title
    } else if named
        .strip_prefix(owner.title.as_str())
        .is_some_and(|rest| rest.starts_with(' '))
    {
        // "Mail (Downloads)" inside Mail stays as it is.
        named
    } else {
        let piece = named.strip_prefix(OF_MACOS).unwrap_or(&named);
        format!("{} ({})", owner.title, piece.replace(['(', ')'], ""))
    };
    FolderName {
        title,
        app: owner.app,
    }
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

    /// The installed apps of a test, each with its identifier and its name.
    struct Apps<'a>(&'a [(&'a str, &'a str)]);

    impl Installed for Apps<'_> {
        fn name_of(&self, id: &str) -> Option<String> {
            let mut apps = self.0.iter().filter(|app| !app.0.is_empty());
            apps.find(|app| app.0.eq_ignore_ascii_case(id))
                .map(|app| app.1.to_string())
        }

        fn id_of(&self, name: &str) -> Option<String> {
            let mut apps = self.0.iter();
            apps.find(|app| app.1.eq_ignore_ascii_case(name))
                .map(|app| app.0.to_string())
        }
    }

    const NO_APPS: Apps<'static> = Apps(&[]);

    fn title(folder: &str) -> Option<String> {
        folder_name(folder, &NO_APPS).map(|name| name.title)
    }

    fn place(path: &str) -> Option<FolderName> {
        place_name(Path::new(path), &NO_APPS)
    }

    fn named(title: &str, app: Option<&str>) -> Option<FolderName> {
        Some(FolderName {
            title: title.to_string(),
            app: app.map(str::to_string),
        })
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
            // One app may have several identifiers, but not several spellings.
            assert!(
                known_ids(name).all(|other| KNOWN[other] == *name),
                "{id}: {name}"
            );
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
        for (folder, title, app) in [
            ("com.stablyai.orca", "Orca", "Orca"),
            ("com.stablyai.orca.ShipIt", "Orca updater", "Orca"),
            ("com.stablyai.orca.helper.Renderer", "Orca helper", "Orca"),
            (
                "com.microsoft.VSCode",
                "Visual Studio Code",
                "Visual Studio Code",
            ),
            (
                "com.google.Chrome.canary",
                "Google Chrome Canary",
                "Google Chrome Canary",
            ),
            (
                "com.google.Chrome.AbC4eF",
                "Google Chrome (AbC4eF)",
                "Google Chrome",
            ),
            ("com.todesktop.230313mzl4w4u92", "Grok Build", "Grok Build"),
            ("com.exafunction.windsurf", "Devin", "Devin"),
            ("md.obsidian", "Obsidian", "Obsidian"),
            ("com.electron.realtimeboard", "Miro", "Miro"),
            (
                "com.apple.Safari.SafeBrowsing",
                "Safari (SafeBrowsing)",
                "Safari",
            ),
            ("com.stablyai.orca.plist", "Orca", "Orca"),
            ("com.stablyai.orca.savedState", "Orca", "Orca"),
            (
                "UBF8T346G9.com.microsoft.teams2",
                "Microsoft Teams",
                "Microsoft Teams",
            ),
            (
                "com.google.GoogleUpdater.update",
                "Google Updater",
                "Google Updater",
            ),
        ] {
            assert_eq!(
                folder_name(folder, &NO_APPS),
                named(title, Some(app)),
                "{folder}"
            );
        }
    }

    #[test]
    fn an_unknown_identifier_says_what_it_can() {
        for (folder, title, app) in [
            ("com.example.paperboat", "Paperboat", Some("Paperboat")),
            ("com.example.paper-boat", "Paper Boat", Some("Paper Boat")),
            ("com.example.PaperBoatMac", "PaperBoat", Some("PaperBoat")),
            ("com.paperboat.app", "Paperboat", Some("Paperboat")),
            ("com.paperboat.native", "Paperboat", Some("Paperboat")),
            (
                "com.paperboat.desktop.ShipIt",
                "Paperboat updater",
                Some("Paperboat"),
            ),
            (
                "com.example.paperboat.helper",
                "Paperboat helper",
                Some("Paperboat"),
            ),
            (
                "com.example.paperboat.beta",
                "Paperboat (beta)",
                Some("Paperboat"),
            ),
            (
                "com.example.paperboat.log",
                "Paperboat (log)",
                Some("Paperboat"),
            ),
            (
                "group.com.example.paperboat",
                "Paperboat",
                Some("Paperboat"),
            ),
            (
                "group.com.example.shared",
                "Example (shared)",
                Some("Example"),
            ),
            (
                "243LU875E5.groups.com.example.paperboat",
                "Paperboat",
                Some("Paperboat"),
            ),
            ("UBF8T346G9.Office", "Office", Some("Office")),
            ("UBF8T346G9.종이배boat", "종이배boat", Some("종이배boat")),
            // What belongs to macOS and is no app.
            ("com.apple.akd", "macOS akd", None),
            ("com.apple.e5rt.e5bundlecache", "macOS e5bundlecache", None),
            ("com.apple.iconservices", "macOS icons", None),
        ] {
            assert_eq!(folder_name(folder, &NO_APPS), named(title, app), "{folder}");
        }
    }

    /// "Music" would be taken for Apple's app, with its icon.
    #[test]
    fn a_guess_never_takes_the_name_of_an_app_by_another_maker() {
        for (folder, expected) in [
            ("com.othermaker.music", some("Othermaker (music)")),
            ("group.com.othermaker.mail", some("Othermaker (mail)")),
            ("com.othermaker.orca.ShipIt", some("Othermaker updater")),
            ("com.mail.app", None),
            // The same maker may well have changed the identifier.
            ("com.spotify.spotify", some("Spotify")),
        ] {
            assert_eq!(title(folder), expected, "{folder}");
        }
        let installed = Apps(&[("io.kite.desktop", "Kite"), ("", "Paperboat")]);
        let title = |folder| folder_name(folder, &installed).map(|name| name.title);
        assert_eq!(title("com.example.kite"), some("Example (kite)"));
        assert_eq!(title("io.kite.beta2"), some("Beta2"));
        assert_eq!(title("io.kite.daemon"), some("Kite (daemon)"));
        assert_eq!(title("com.example.paperboat"), some("Example (paperboat)"));
    }

    #[test]
    fn a_folder_named_after_no_app_is_left_alone() {
        for folder in [
            "GeoServices",
            "SentryCrash",
            "ms-playwright",
            "claude-cli-nodejs",
            "20261220T101530",
            "0b8f6f0e-2f7c-4a8e-9d39-0a5d3c6f2b11.dmp",
            "llama.cpp",
            "v1.2.3",
            "fsck_hfs.log",
            "install.log.0.gz",
            "com.todesktop.241012zzz7yxs0e",
            "com.app.desktop",
            "com.example.",
            "..",
            "",
            "한글.이름.앱",
            "com.example.한글",
        ] {
            assert_eq!(folder_name(folder, &NO_APPS), None, "{folder}");
        }
    }

    #[test]
    fn a_folder_with_the_plain_name_of_an_app_is_that_apps() {
        assert_eq!(
            folder_name("discord", &NO_APPS),
            named("Discord", Some("Discord"))
        );
        let installed = Apps(&[("us.zoom.xos", "zoom.us"), ("", "Paperboat")]);
        for (folder, name) in [("zoom.us", "Zoom"), ("paperboat", "paperboat")] {
            assert_eq!(folder_name(folder, &NO_APPS), None, "{folder}");
            assert_eq!(
                folder_name(folder, &installed),
                named(name, Some(name)),
                "{folder}"
            );
        }
    }

    #[test]
    fn an_installed_apps_own_name_comes_first() {
        let installed = Apps(&[
            ("com.stablyai.orca", "Orca Nightly"),
            ("com.example.paperboat", "Paper Boat"),
            ("us.zoom.xos", "zoom.us"),
            ("com.example.dotted", "dotted.io"),
        ]);
        let title = |folder| folder_name(folder, &installed).map(|name| name.title);
        assert_eq!(title("com.stablyai.orca"), some("Orca Nightly"));
        assert_eq!(
            title("com.Example.PaperBoat.ShipIt"),
            some("Paper Boat updater")
        );
        // A file name with a dot is not a name while there is a better one.
        assert_eq!(title("us.zoom.xos"), some("Zoom"));
        assert_eq!(title("com.example.dotted"), some("dotted.io"));
    }

    #[test]
    fn a_folder_is_named_only_where_macos_keeps_one_for_each_app() {
        for (path, title, app) in [
            ("Caches/com.stablyai.orca", "Orca", Some("Orca")),
            ("Logs/com.stablyai.orca", "Orca", Some("Orca")),
            ("Logs/Slack", "Slack", Some("Slack")),
            (
                "Application Support/Slack/Code Cache",
                "Slack (Code Cache)",
                Some("Slack"),
            ),
            (
                "Application Support/discord/Cache",
                "Discord (Cache)",
                Some("Discord"),
            ),
            // Nobody knows it, but only an app keeps such a folder there.
            (
                "Application Support/Paperboat/GPUCache",
                "Paperboat (GPUCache)",
                Some("Paperboat"),
            ),
            (
                "Application Support/com.stablyai.orca/Cache",
                "Orca (Cache)",
                Some("Orca"),
            ),
            (
                "Application Support/com.mail.app/Cache",
                "com.mail.app (Cache)",
                None,
            ),
            (
                "Application Support/Notion/Partitions/notion/Cache",
                "Notion (notion/Cache)",
                Some("Notion"),
            ),
            (
                "Containers/com.apple.mail/Data/Library/Caches/com.apple.mail",
                "Mail",
                Some("Mail"),
            ),
            (
                "Containers/com.apple.mail/Data/Library/Caches/WebKit",
                "Mail (WebKit)",
                Some("Mail"),
            ),
            (
                "Containers/com.apple.mail/Data/Library/Caches/com.apple.mail.tmp",
                "Mail (tmp)",
                Some("Mail"),
            ),
            (
                "Containers/com.apple.mail/Data/Library/Caches/com.apple.akd",
                "Mail (akd)",
                Some("Mail"),
            ),
            (
                "Containers/com.apple.mail/Data/Library/Caches",
                "Mail",
                Some("Mail"),
            ),
            (
                "Containers/com.apple.geod/Data/tmp/x",
                "macOS geod (x)",
                None,
            ),
            (
                "Group Containers/group.com.apple.notes/Library/Caches/x",
                "Notes (x)",
                Some("Notes"),
            ),
        ] {
            let path = format!("/Users/me/Library/{path}");
            assert_eq!(place(&path), named(title, app), "{path}");
        }
        for (folder, expected) in [
            ("com.apple.iconservices", named("macOS icons", None)),
            ("com.stablyai.orca", named("Orca", Some("Orca"))),
            // A tool's own temporary folder, not the app of that name.
            ("claude", None),
        ] {
            let path = format!("/private/var/folders/ab/cdef/T/{folder}");
            assert_eq!(place(&path), expected, "{path}");
        }
        for path in [
            "/Users/me/Library/Caches",
            "/Users/me/Library/Caches/GeoServices",
            "/Users/me/Library/Caches/com.stablyai.orca/deeper",
            "/Users/me/Library/Logs/DiagnosticReports/com.stablyai.orca",
            "/Users/me/Library/Application Support/Slack",
            "/Users/me/Library/Application Support/Code/logs/20260101T101010",
            "/Users/me/Library/Application Support/Arc/Crashpad/completed/0b8f.dmp",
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
            title(&folder),
            some(&format!("Orca ({}…)", "x".repeat(MAX_PIECE)))
        );
    }
}
