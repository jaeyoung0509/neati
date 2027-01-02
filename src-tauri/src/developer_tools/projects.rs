//! Which Rust versions the projects in the saved folders ask for (#614).
//!
//! "No project asks for it" is true only after every folder was read and every
//! toolchain file understood. Anything less is no answer, and a toolchain that
//! something may ask for stays.
//!
//! rustup asks the real folder a person works in, then each one above it. So a
//! linked folder is looked into where it really is, and a file above a saved
//! folder counts as well.

use std::collections::BTreeSet;
use std::io;
use std::path::{Component, Path, PathBuf};

use neati_core::domain::startup::is_on_removable_place;

use super::rustup::{asked_for_in, Asks};
use crate::developer_artifacts::by_hand::is_made_by_a_tool;

/// Folders looked into before the saved ones count as too large to check.
pub const MOST_FOLDERS: usize = 50_000;

/// Links that lead on to another link, one after the other.
const MOST_LINKS: usize = 40;

/// More folders only a tool writes, and nobody builds Rust in.
const TOOL_FOLDERS: &[&str] = &[
    ".git",
    ".hg",
    ".svn",
    ".jj",
    ".gradle",
    ".build",
    ".terraform",
];

/// What was found out about the saved folders.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Asked {
    /// A folder, and the toolchain its file names.
    pub toolchains: Vec<(PathBuf, String)>,
    /// Every folder was read, and every file understood.
    pub complete: bool,
}

/// Looks through `saved` and everything below it, `most` folders at most.
pub fn asked_for_below(saved: &[PathBuf], most: usize) -> Asked {
    let mut search = Search {
        asked: Asked {
            toolchains: Vec::new(),
            complete: true,
        },
        starts: Vec::new(),
        saved: 0,
        waiting: Vec::new(),
    };
    // Sorted, so a folder comes before those inside it.
    let mut real = BTreeSet::new();
    for folder in saved {
        match std::fs::canonicalize(folder) {
            Ok(folder) => drop(real.insert(folder)),
            // It is locked, or on a disk that is not connected.
            Err(_) => search.asked.complete = false,
        }
    }
    for folder in real {
        search.start(folder);
    }
    search.saved = search.starts.len();
    let mut looked = 0;
    while let Some(folder) = search.waiting.pop() {
        looked += 1;
        if looked > most {
            search.asked.complete = false;
            break;
        }
        search.look_in(&folder);
        if search.go_on_from(&folder).is_err() {
            search.asked.complete = false;
        }
    }
    search.asked
}

struct Search {
    asked: Asked,
    /// Real folders that are looked through with all that is in them: first
    /// the `saved` ones, then those a link led to.
    starts: Vec<PathBuf>,
    saved: usize,
    waiting: Vec<PathBuf>,
}

impl Search {
    /// It is one of the folders that are looked through, or in one.
    fn is_covered(&self, folder: &Path) -> bool {
        self.starts.iter().any(|start| folder.starts_with(start))
    }

    /// Adds a real folder, unless it is looked through anyway.
    fn start(&mut self, folder: PathBuf) {
        if self.is_covered(&folder) {
            return;
        }
        for above in folder.ancestors().skip(1) {
            self.look_in(above);
        }
        self.starts.push(folder.clone());
        self.waiting.push(folder);
    }

    fn look_in(&mut self, folder: &Path) {
        match asked_for_in(folder) {
            Asks::For(channel) => self.asked.toolchains.push((folder.to_path_buf(), channel)),
            Asks::Unclear => self.asked.complete = false,
            Asks::Nothing => {}
        }
    }

    /// Takes up what is in `folder`, hidden folders too: agents keep checkouts
    /// there.
    fn go_on_from(&mut self, folder: &Path) -> io::Result<()> {
        for entry in std::fs::read_dir(folder)? {
            let entry = entry?;
            let kind = entry.file_type()?;
            if kind.is_symlink() {
                self.follow(&entry.path());
            } else if kind.is_dir() && !is_written_by_a_tool(&entry.path()) {
                self.waiting.push(entry.path());
            }
        }
        Ok(())
    }

    fn follow(&mut self, link: &Path) {
        if is_written_by_a_tool(link) {
            return;
        }
        match std::fs::canonicalize(link) {
            Ok(real) => {
                if !real.is_dir() || is_written_by_a_tool(&real) || self.is_covered(&real) {
                    return;
                }
                // It leads out to a folder around a saved one, such as the
                // home folder. Nobody asked neati to look through all of that.
                let saved = &self.starts[..self.saved];
                if saved.iter().any(|folder| folder.starts_with(&real)) {
                    self.asked.complete = false;
                } else {
                    self.start(real);
                }
            }
            // A link to nothing leads to no project, but a disk can come back.
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                if end_of(link).is_none_or(|place| is_on_removable_place(&place)) {
                    self.asked.complete = false;
                }
            }
            Err(_) => self.asked.complete = false,
        }
    }
}

/// Where a link ends although nothing is there. It can lead to another link,
/// or through a linked folder on the way.
fn end_of(link: &Path) -> Option<PathBuf> {
    let mut reached = PathBuf::new();
    let mut ahead = link.to_path_buf();
    for _ in 0..MOST_LINKS {
        let mut turn = None;
        let mut parts = ahead.components();
        while let Some(part) = parts.next() {
            match part {
                Component::CurDir => continue,
                Component::ParentDir => {
                    reached.pop();
                    continue;
                }
                part => reached.push(part),
            }
            if let Ok(target) = std::fs::read_link(&reached) {
                reached.pop();
                turn = Some(target.join(parts.as_path()));
                break;
            }
        }
        match turn {
            Some(next) => ahead = next,
            None => return Some(reached),
        }
    }
    None
}

fn is_written_by_a_tool(folder: &Path) -> bool {
    let Some(name) = folder.file_name().map(|name| name.to_string_lossy()) else {
        return false;
    };
    let holds = |file: &str| {
        std::fs::symlink_metadata(folder.join(file)).is_ok_and(|found| found.is_file())
    };
    TOOL_FOLDERS.contains(&&*name)
        || is_made_by_a_tool(&name)
        // Cargo and others mark what they write, whatever it is called.
        || holds("CACHEDIR.TAG")
        || holds("pyvenv.cfg")
        // An app. A project can be called `shop.app` too.
        || holds("Contents/Info.plist")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    const FILE: &str = "rust-toolchain.toml";

    fn asks_for(folder: &Path, channel: &str) {
        fs::create_dir_all(folder).unwrap();
        fs::write(
            folder.join(FILE),
            format!("[toolchain]\nchannel = \"{channel}\""),
        )
        .unwrap();
    }

    /// A home folder, by the path rustup would see.
    fn home() -> (tempfile::TempDir, PathBuf) {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().canonicalize().unwrap();
        (folder, path)
    }

    #[test]
    fn a_project_is_found_however_deep_it_lies() {
        let (_home, home) = home();
        let code = home.join("code");
        let deep = code.join("work/client/shop/services/api/native");
        let checkout = code.join("work/client/shop/.claude/worktrees/new-design");
        asks_for(&deep, "1.95.0");
        asks_for(&checkout, "1.96.0");
        // A saved folder inside another one is not looked through twice.
        let asked = asked_for_below(&[code.clone(), code.join("work")], MOST_FOLDERS);
        let mut found = asked.toolchains;
        found.sort();
        assert_eq!(
            found,
            [(checkout, "1.96.0".into()), (deep, "1.95.0".into())]
        );
        assert!(asked.complete);
    }

    #[test]
    fn what_a_tool_wrote_asks_for_nothing() {
        let home = tempfile::tempdir().unwrap();
        for folder in ["node_modules/napi", ".git/modules/x"] {
            asks_for(&home.path().join(folder), "1.80.0");
        }
        asks_for(&home.path().join("target/package/app"), "1.80.0");
        fs::write(home.path().join("target/CACHEDIR.TAG"), "Signature").unwrap();
        let asked = asked_for_below(&[home.path().to_path_buf()], MOST_FOLDERS);
        assert_eq!(
            asked,
            Asked {
                toolchains: vec![],
                complete: true
            }
        );

        // A folder a person called the same is looked into.
        fs::remove_file(home.path().join("target/CACHEDIR.TAG")).unwrap();
        let asked = asked_for_below(&[home.path().to_path_buf()], MOST_FOLDERS);
        assert_eq!(asked.toolchains.len(), 1);
    }

    #[test]
    fn a_file_above_a_saved_folder_counts() {
        let (_home, home) = home();
        let apps = home.join("mono/apps");
        fs::create_dir_all(apps.join("shop")).unwrap();
        asks_for(&home.join("mono"), "1.95.0");
        // Next to it, and not above it.
        asks_for(&home.join("other"), "1.96.0");
        assert_eq!(
            asked_for_below(&[apps], MOST_FOLDERS),
            Asked {
                toolchains: vec![(home.join("mono"), "1.95.0".into())],
                complete: true
            }
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_linked_project_is_looked_into_where_it_really_is() {
        use std::os::unix::fs::symlink;
        let (_home, home) = home();
        let code = home.join("code");
        fs::create_dir_all(code.join("app/docs")).unwrap();
        // What is above the real folder counts, not what is above the link.
        let shop = home.join("work/client/shop");
        asks_for(&shop.join("core"), "1.89.0");
        asks_for(&home.join("work/client"), "1.90.0");
        for link in ["shop", "app/shop-again", "app/docs/core"] {
            let target = if link.ends_with("core") {
                shop.join("core")
            } else {
                shop.clone()
            };
            symlink(target, code.join(link)).unwrap();
        }
        // A way round, a file, and nothing at all.
        symlink("../../app", code.join("app/docs/round")).unwrap();
        symlink(&code, code.join("app/docs/all")).unwrap();
        symlink(&code, shop.join("apps")).unwrap();
        fs::write(shop.join("note.md"), "x").unwrap();
        symlink(shop.join("note.md"), code.join("note.md")).unwrap();
        symlink(home.join("gone"), code.join("gone")).unwrap();
        // A tool's folder that somebody moved elsewhere.
        asks_for(&home.join("big/modules/napi"), "1.70.0");
        symlink(home.join("big/modules"), code.join("app/node_modules")).unwrap();
        symlink("/Volumes/neati-no-such-disk", code.join("node_modules")).unwrap();

        let asked = asked_for_below(std::slice::from_ref(&code), MOST_FOLDERS);
        let mut found = asked.toolchains;
        found.sort();
        found.dedup();
        assert_eq!(
            found,
            [
                (home.join("work/client"), "1.90.0".into()),
                (shop.join("core"), "1.89.0".into()),
            ]
        );
        assert!(asked.complete);

        // A saved folder can be a link as well.
        let linked = home.join("linked");
        symlink(&shop, &linked).unwrap();
        assert_eq!(asked_for_below(&[linked], MOST_FOLDERS).toolchains.len(), 2);
    }

    #[cfg(unix)]
    #[test]
    fn a_link_that_cannot_be_followed_leaves_the_answer_open() {
        use std::os::unix::fs::symlink;
        for target in [
            "/Volumes/neati-no-such-disk/client",
            // Through other links, as a whole or for a part of the way.
            "../../work",
            "../../work/client",
            "../../disk/../disk/client",
            // To the folder that holds the saved one.
            "../..",
        ] {
            let (_home, home) = home();
            let code = home.join("code");
            fs::create_dir_all(code.join("app")).unwrap();
            symlink("/Volumes/neati-no-such-disk", home.join("disk")).unwrap();
            symlink("disk", home.join("work")).unwrap();
            assert!(asked_for_below(std::slice::from_ref(&code), MOST_FOLDERS).complete);
            symlink(target, code.join("app/link")).unwrap();
            assert!(!asked_for_below(&[code], MOST_FOLDERS).complete, "{target}");
        }
    }

    #[test]
    fn an_app_is_no_project_and_a_project_can_have_such_a_name() {
        let (_home, home) = home();
        asks_for(&home.join("Tool.app/Contents/Resources/template"), "1.70.0");
        fs::write(home.join("Tool.app/Contents/Info.plist"), "x").unwrap();
        asks_for(&home.join("shop.app"), "1.95.0");
        let asked = asked_for_below(std::slice::from_ref(&home), MOST_FOLDERS);
        assert_eq!(asked.toolchains, [(home.join("shop.app"), "1.95.0".into())]);
        assert!(asked.complete);
    }

    #[test]
    fn a_folder_that_was_not_read_leaves_the_answer_open() {
        let home = tempfile::tempdir().unwrap();
        let code = home.path().join("code");
        asks_for(&code.join("a"), "1.95.0");
        fs::create_dir_all(code.join("b/c")).unwrap();
        assert!(asked_for_below(std::slice::from_ref(&code), 4).complete);
        assert!(!asked_for_below(std::slice::from_ref(&code), 3).complete);

        // A disk that is not connected.
        let gone = home.path().join("Volumes/work");
        assert!(!asked_for_below(&[code.clone(), gone], MOST_FOLDERS).complete);

        fs::write(code.join("b").join(FILE), "[toolchain\nchannel = ").unwrap();
        let asked = asked_for_below(&[code], MOST_FOLDERS);
        assert!(!asked.complete);
        assert_eq!(asked.toolchains.len(), 1, "what was read still counts");
    }

    #[cfg(unix)]
    #[test]
    fn a_locked_folder_leaves_the_answer_open() {
        use std::os::unix::fs::PermissionsExt;
        let home = tempfile::tempdir().unwrap();
        let locked = home.path().join("client/locked");
        fs::create_dir_all(&locked).unwrap();
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
        let asked = asked_for_below(&[home.path().to_path_buf()], MOST_FOLDERS);
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(!asked.complete);
    }
}
