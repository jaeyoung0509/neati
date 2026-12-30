//! Measures folders. Reads names and sizes only, never a file's contents.

use std::collections::HashSet;
use std::fs::{self, Metadata};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;

use neati_core::domain::disk_map::{DiskEntryKind, Measured};
use rayon::prelude::*;

/// Anything smaller is counted, and not kept by name.
const SMALLEST_FOLDER: u64 = 1024 * 1024;
const SMALLEST_FILE: u64 = 10 * 1024 * 1024;

/// Folders Finder opens as one thing.
const PACKAGES: &[&str] = &[
    "app",
    "photoslibrary",
    "musiclibrary",
    "tvlibrary",
    "imovielibrary",
    "fcpbundle",
    "sparsebundle",
    "utm",
    "vmwarevm",
    "pvm",
    "logicx",
    "band",
    "xcarchive",
    "framework",
];

/// What one walk shares between its threads and with whoever watches it.
#[derive(Default)]
pub struct Walk {
    pub cancelled: AtomicBool,
    pub files: AtomicU64,
    pub bytes: AtomicU64,
    /// Files with more than one name, so each is counted once.
    seen: Mutex<HashSet<(u64, u64)>>,
}

/// One folder that was listed.
struct Listed {
    parent: usize,
    name: String,
    kind: DiskEntryKind,
    bytes: u64,
    unread: u64,
    children: Vec<Measured>,
}

/// One folder still to list.
struct Next {
    parent: usize,
    path: PathBuf,
    kind: DiskEntryKind,
    /// Inside a package, where nothing is kept by name.
    hidden: bool,
}

impl Walk {
    /// Measures one place, or `None` when there is no real folder there.
    ///
    /// Level by level instead of by recursion, so a deep tree cannot use up a
    /// thread's stack. `leave_out` are places that are measured on their own.
    pub fn measure(&self, place: &Path, name: &str, leave_out: &[PathBuf]) -> Option<Measured> {
        let found = fs::symlink_metadata(place).ok()?;
        if !found.is_dir() {
            return None;
        }
        let mut listed: Vec<Listed> = Vec::new();
        let mut level = vec![Next {
            parent: 0,
            path: place.to_path_buf(),
            kind: DiskEntryKind::Folder,
            hidden: false,
        }];
        while !level.is_empty() && !self.cancelled.load(Ordering::Relaxed) {
            let first = listed.len();
            let results: Vec<(Listed, Vec<Next>)> = level
                .into_par_iter()
                .enumerate()
                .map(|(offset, next)| {
                    self.list(next, first + offset, facts(&found).device, leave_out)
                })
                .collect();
            level = Vec::new();
            for (folder, inside) in results {
                listed.push(folder);
                level.extend(inside);
            }
        }
        // Parents come before their children, so from the end every folder is
        // complete when it is added to the one above.
        while listed.len() > 1 {
            let folder = listed.pop()?;
            let above = &mut listed[folder.parent];
            above.bytes += folder.bytes;
            above.unread += folder.unread;
            if folder.bytes >= SMALLEST_FOLDER && above.kind == DiskEntryKind::Folder {
                let folder = finished(folder);
                above.children.push(folder);
            }
        }
        let mut whole = finished(listed.pop()?);
        whole.name = name.to_string();
        Some(whole)
    }

    fn list(
        &self,
        next: Next,
        index: usize,
        device: u64,
        leave_out: &[PathBuf],
    ) -> (Listed, Vec<Next>) {
        let mut folder = Listed {
            parent: next.parent,
            name: next
                .path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default(),
            kind: next.kind,
            bytes: 0,
            unread: 0,
            children: Vec::new(),
        };
        let mut inside = Vec::new();
        if self.cancelled.load(Ordering::Relaxed) {
            return (folder, inside);
        }
        let Ok(listing) = fs::read_dir(&next.path) else {
            folder.unread = 1;
            return (folder, inside);
        };
        let hidden = next.hidden || next.kind != DiskEntryKind::Folder;
        let mut files = 0;
        for child in listing.flatten() {
            let Ok(found) = child.metadata() else {
                continue;
            };
            let known = facts(&found);
            if found.is_dir() {
                let path = child.path();
                // Another disk is not this one's space, and listing a folder
                // that is only in the cloud would download it.
                if known.device == device && !known.cloud_only && !leave_out.contains(&path) {
                    inside.push(Next {
                        parent: index,
                        kind: if hidden {
                            DiskEntryKind::Package
                        } else {
                            kind_of(&path)
                        },
                        path,
                        hidden,
                    });
                }
                continue;
            }
            files += 1;
            if known.names > 1 && !self.first_time(known.device, known.inode) {
                continue;
            }
            let bytes = known.bytes;
            folder.bytes += bytes;
            if bytes >= SMALLEST_FILE && !hidden {
                folder.children.push(Measured {
                    name: child.file_name().to_string_lossy().into_owned(),
                    kind: DiskEntryKind::File,
                    bytes,
                    unread: 0,
                    children: Vec::new(),
                });
            }
        }
        self.files.fetch_add(files, Ordering::Relaxed);
        self.bytes.fetch_add(folder.bytes, Ordering::Relaxed);
        (folder, inside)
    }

    fn first_time(&self, device: u64, inode: u64) -> bool {
        self.seen
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .insert((device, inode))
    }
}

fn finished(folder: Listed) -> Measured {
    let mut children = folder.children;
    children.sort_by(|left, right| (right.bytes, &left.name).cmp(&(left.bytes, &right.name)));
    Measured {
        name: folder.name,
        kind: folder.kind,
        bytes: folder.bytes,
        unread: folder.unread,
        children,
    }
}

fn kind_of(path: &Path) -> DiskEntryKind {
    let package = path
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            PACKAGES
                .iter()
                .any(|known| extension.eq_ignore_ascii_case(known))
        });
    if package {
        DiskEntryKind::Package
    } else {
        DiskEntryKind::Folder
    }
}

struct Facts {
    device: u64,
    inode: u64,
    /// How many names the file has.
    names: u64,
    /// What it takes on the disk.
    bytes: u64,
    /// macOS keeps only its name here until somebody opens it.
    cloud_only: bool,
}

#[cfg(unix)]
fn facts(found: &Metadata) -> Facts {
    use std::os::unix::fs::MetadataExt;
    #[cfg(target_os = "macos")]
    let cloud_only = {
        const SF_DATALESS: u32 = 0x4000_0000;
        std::os::macos::fs::MetadataExt::st_flags(found) & SF_DATALESS != 0
    };
    #[cfg(not(target_os = "macos"))]
    let cloud_only = false;
    Facts {
        device: found.dev(),
        inode: found.ino(),
        names: found.nlink(),
        bytes: found.blocks() * 512,
        cloud_only,
    }
}

/// Only the length is known without opening each file.
#[cfg(not(unix))]
fn facts(found: &Metadata) -> Facts {
    Facts {
        device: 0,
        inode: 0,
        names: 1,
        bytes: found.len(),
        cloud_only: false,
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    const MIB: usize = 1024 * 1024;

    fn write(path: &Path, bytes: usize) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, vec![7u8; bytes]).unwrap();
    }

    fn names(measured: &Measured) -> Vec<&str> {
        measured
            .children
            .iter()
            .map(|child| child.name.as_str())
            .collect()
    }

    #[test]
    fn sizes_add_up_and_only_large_things_keep_their_name() {
        let home = tempfile::tempdir().unwrap();
        write(&home.path().join("movies/long.mov"), 12 * MIB);
        write(&home.path().join("movies/short.mov"), 2 * MIB);
        write(&home.path().join("deep/a/b/c/data"), 3 * MIB);
        write(&home.path().join("tiny/note"), 10);
        write(&home.path().join("Tool.app/Contents/big"), 15 * MIB);

        let walk = Walk::default();
        let whole = walk.measure(home.path(), "home", &[]).unwrap();
        assert_eq!(whole.name, "home");
        assert_eq!(names(&whole), ["Tool.app", "movies", "deep"]);
        assert_eq!(whole.children[0].kind, DiskEntryKind::Package);
        assert!(
            whole.children[0].children.is_empty(),
            "a package is one thing"
        );
        assert_eq!(names(&whole.children[1]), ["long.mov"]);
        assert_eq!(names(&whole.children[2].children[0].children[0]), ["c"]);
        assert_eq!(whole.bytes, walk.bytes.load(Ordering::Relaxed));
        assert!(whole.bytes >= 32 * MIB as u64);
        assert_eq!(walk.files.load(Ordering::Relaxed), 5);
    }

    #[test]
    fn a_file_with_two_names_counts_once_and_a_link_leads_nowhere() {
        let home = tempfile::tempdir().unwrap();
        let elsewhere = tempfile::tempdir().unwrap();
        write(&elsewhere.path().join("big"), 20 * MIB);
        write(&home.path().join("a/one"), 11 * MIB);
        fs::create_dir(home.path().join("b")).unwrap();
        fs::hard_link(home.path().join("a/one"), home.path().join("b/two")).unwrap();
        std::os::unix::fs::symlink(elsewhere.path(), home.path().join("link")).unwrap();

        let whole = Walk::default().measure(home.path(), "home", &[]).unwrap();
        assert!((11 * MIB as u64..12 * MIB as u64).contains(&whole.bytes));
        assert!(Walk::default()
            .measure(&home.path().join("link"), "x", &[])
            .is_none());
    }

    #[test]
    fn what_cannot_be_read_is_counted_and_what_is_left_out_is_not() {
        use std::os::unix::fs::PermissionsExt;
        let home = tempfile::tempdir().unwrap();
        let closed = home.path().join("closed");
        write(&closed.join("data"), 2 * MIB);
        write(&home.path().join("apart/data"), 2 * MIB);
        fs::set_permissions(&closed, fs::Permissions::from_mode(0o000)).unwrap();

        let whole = Walk::default().measure(home.path(), "home", &[home.path().join("apart")]);
        fs::set_permissions(&closed, fs::Permissions::from_mode(0o700)).unwrap();
        let whole = whole.unwrap();
        assert_eq!((whole.unread, whole.children.len()), (1, 0));
    }

    #[test]
    fn a_very_deep_folder_and_a_stopped_walk_both_end() {
        let home = tempfile::tempdir().unwrap();
        let mut deep = home.path().to_path_buf();
        for _ in 0..300 {
            deep.push("d");
        }
        write(&deep.join("data"), 2 * MIB);
        let whole = Walk::default().measure(home.path(), "home", &[]).unwrap();
        assert!(whole.bytes >= 2 * MIB as u64);

        let walk = Walk::default();
        walk.cancelled.store(true, Ordering::Relaxed);
        assert!(walk.measure(home.path(), "home", &[]).is_none());
    }
}
