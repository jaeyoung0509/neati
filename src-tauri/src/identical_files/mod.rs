//! Finds files with the same content that each take their own space (#616).
//!
//! Sizes first, then both ends, then where they are on the disk, and only for
//! what is left the whole content. Nothing is written.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::os::unix::fs::{FileExt, MetadataExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use neati_platform::shared_blocks::{is_synced_folder, open, placement, sharable, FileState};
use rayon::prelude::*;
use sha2::{Digest, Sha256};

/// Smaller files are many and give back little.
pub const SMALLEST: u64 = 1024 * 1024;
const END: usize = 64 * 1024;

#[derive(Default)]
pub struct Search {
    pub cancelled: AtomicBool,
    pub files: AtomicU64,
    pub bytes: AtomicU64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub path: PathBuf,
    pub state: FileState,
}

/// Files with one content. Those in one inner list already share their space.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    pub bytes: u64,
    pub copies: Vec<Vec<Found>>,
}

impl Group {
    /// What is free afterwards, when every copy can be replaced.
    pub fn saves(&self) -> u64 {
        self.bytes * (self.copies.len() as u64 - 1)
    }
}

impl Search {
    fn stopped(&self) -> bool {
        self.cancelled.load(Ordering::Relaxed)
    }

    /// Groups in these folders, the largest saving first.
    pub fn run(&self, roots: &[PathBuf]) -> Vec<Group> {
        let mut by_size: HashMap<(u64, u64), Vec<Found>> = HashMap::new();
        for found in self.candidates(roots) {
            by_size
                .entry((found.state.device, found.state.bytes))
                .or_default()
                .push(found);
        }
        let mut groups: Vec<Group> = by_size
            .into_par_iter()
            .filter(|(_, files)| files.len() > 1)
            .flat_map_iter(|((_, bytes), files)| self.compare(bytes, files))
            .collect();
        groups.sort_by(|left, right| {
            (right.saves(), &left.copies[0][0].path).cmp(&(left.saves(), &right.copies[0][0].path))
        });
        groups
    }

    fn candidates(&self, roots: &[PathBuf]) -> Vec<Found> {
        let mut found = Vec::new();
        // One folder can be inside another chosen one.
        let mut seen = HashSet::new();
        let mut level: Vec<PathBuf> = roots.to_vec();
        while !level.is_empty() && !self.stopped() {
            let listed: Vec<(Vec<Found>, Vec<PathBuf>)> =
                level.par_iter().map(|folder| self.list(folder)).collect();
            level = Vec::new();
            for (files, folders) in listed {
                found.extend(
                    files
                        .into_iter()
                        .filter(|file| seen.insert((file.state.device, file.state.inode))),
                );
                level.extend(folders);
            }
        }
        found
    }

    fn list(&self, folder: &Path) -> (Vec<Found>, Vec<PathBuf>) {
        let mut files = Vec::new();
        let mut folders = Vec::new();
        if self.stopped() {
            return (files, folders);
        }
        // A link in a folder's place is not that folder.
        let real = fs::symlink_metadata(folder).is_ok_and(|found| found.is_dir());
        // Caches are rebuilt, so a clone in there lasts until the next build.
        if !real || folder.join("CACHEDIR.TAG").exists() || is_synced_folder(folder) {
            return (files, folders);
        }
        let mut looked = 0;
        for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
            let Ok(found) = entry.metadata() else {
                continue;
            };
            if found.is_dir() {
                if !is_left_alone(&entry.path()) {
                    folders.push(entry.path());
                }
                continue;
            }
            looked += 1;
            // A file with holes takes less than its size, which would promise
            // too much.
            let whole = found.blocks() * 512 >= found.len();
            if let Some(state) = sharable(&found).filter(|state| whole && state.bytes >= SMALLEST) {
                files.push(Found {
                    path: entry.path(),
                    state,
                });
            }
        }
        self.files.fetch_add(looked, Ordering::Relaxed);
        (files, folders)
    }

    /// Splits files of one size by content, and each content by place.
    fn compare(&self, bytes: u64, files: Vec<Found>) -> Vec<Group> {
        let mut by_ends: HashMap<[u8; 32], Vec<Found>> = HashMap::new();
        for file in files {
            if let Some(ends) = self.ends(&file) {
                by_ends.entry(ends).or_default().push(file);
            }
        }
        let mut groups = Vec::new();
        for alike in by_ends.into_values().filter(|files| files.len() > 1) {
            let mut by_place: HashMap<[i64; 3], Vec<Found>> = HashMap::new();
            for file in alike {
                let place = open(&file.path)
                    .ok()
                    .and_then(|open| placement(&open, file.state.bytes));
                // Without a place it cannot be shown to need its own space.
                if let Some(place) = place {
                    by_place.entry(place).or_default().push(file);
                }
            }
            if by_place.len() < 2 {
                continue;
            }
            let mut by_content: HashMap<[u8; 32], Vec<Vec<Found>>> = HashMap::new();
            for mut together in by_place.into_values() {
                together.sort_by(|left, right| left.path.cmp(&right.path));
                if let Some(content) = self.content(&together[0]) {
                    by_content.entry(content).or_default().push(together);
                }
            }
            for mut copies in by_content.into_values().filter(|copies| copies.len() > 1) {
                // The most shared copy stays, so the fewest files change.
                copies.sort_by(|left, right| {
                    (right.len(), &left[0].path).cmp(&(left.len(), &right[0].path))
                });
                groups.push(Group { bytes, copies });
            }
        }
        groups
    }

    fn ends(&self, file: &Found) -> Option<[u8; 32]> {
        if self.stopped() {
            return None;
        }
        let open = open(&file.path).ok()?;
        let mut buffer = vec![0; END];
        let mut hash = Sha256::new();
        for at in [0, file.state.bytes - END as u64] {
            open.read_exact_at(&mut buffer, at).ok()?;
            hash.update(&buffer);
        }
        Some(hash.finalize().into())
    }

    fn content(&self, file: &Found) -> Option<[u8; 32]> {
        let open = open(&file.path).ok()?;
        let mut buffer = vec![0; 1024 * 1024];
        let mut hash = Sha256::new();
        let mut at = 0;
        loop {
            if self.stopped() {
                return None;
            }
            let read = open.read_at(&mut buffer, at).ok()?;
            if read == 0 {
                break;
            }
            hash.update(&buffer[..read]);
            at += read as u64;
            self.bytes.fetch_add(read as u64, Ordering::Relaxed);
        }
        // It must still be the file that was listed.
        let now = sharable(&open.metadata().ok()?)?;
        (now == file.state && at == file.state.bytes).then(|| hash.finalize().into())
    }
}

/// Folders a program keeps in order by itself, or that Finder shows as one
/// thing.
fn is_left_alone(folder: &Path) -> bool {
    let name = folder.file_name().unwrap_or_default().to_string_lossy();
    if matches!(&*name, ".git" | ".Trash" | "Library") {
        return true;
    }
    let extension = name.rsplit_once('.').map_or("", |(_, extension)| extension);
    [
        "app",
        "photoslibrary",
        "musiclibrary",
        "tvlibrary",
        "imovielibrary",
        "fcpbundle",
        "sparsebundle",
        "logicx",
        "band",
    ]
    .iter()
    .any(|package| extension.eq_ignore_ascii_case(package))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(path: &Path, seed: u8, bytes: usize) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let content: Vec<u8> = (0..bytes).map(|at| (at % 249) as u8 ^ seed).collect();
        fs::write(path, content).unwrap();
        fs::File::open(path).unwrap().sync_all().unwrap();
    }

    fn names(root: &Path, group: &Group) -> Vec<Vec<String>> {
        let short = |found: &Found| {
            let path = found.path.strip_prefix(root).unwrap();
            path.to_string_lossy().into_owned()
        };
        group
            .copies
            .iter()
            .map(|copies| copies.iter().map(short).collect())
            .collect()
    }

    #[test]
    fn only_equal_files_with_their_own_space_are_found() {
        const SIZE: usize = 2 * 1024 * 1024;
        let home = tempfile::tempdir().unwrap();
        let root = home.path();
        write(&root.join("a/film"), 1, SIZE);
        write(&root.join("b/film"), 1, SIZE);
        // The same blocks as a/film already.
        let copied = std::process::Command::new("/bin/cp")
            .arg("-c")
            .args([root.join("a/film"), root.join("a/film clone")])
            .status()
            .unwrap();
        assert!(copied.success());
        // The same size and the same ends.
        write(&root.join("b/other"), 1, SIZE);
        let other = fs::OpenOptions::new()
            .write(true)
            .open(root.join("b/other"))
            .unwrap();
        other.write_all_at(b"!", SIZE as u64 / 2).unwrap();
        other.sync_all().unwrap();
        write(&root.join("a/small"), 1, 1000);
        write(&root.join("b/small"), 1, 1000);
        for skipped in [".git/film", "Tool.app/film", "cache/film"] {
            write(&root.join(skipped), 1, SIZE);
        }
        for sparse in ["a/sparse", "b/sparse"] {
            let file = fs::File::create(root.join(sparse)).unwrap();
            let long: u64 = 256 * 1024 * 1024;
            for at in [0, long / 2 - 4096, long - 8192] {
                file.write_all_at(&[7; 8192], at).unwrap();
            }
            file.sync_all().unwrap();
            let found = file.metadata().unwrap();
            assert!(found.blocks() * 512 < found.len(), "it has holes");
        }
        fs::write(root.join("cache/CACHEDIR.TAG"), "Signature").unwrap();
        std::os::unix::fs::symlink(root.join("a/film"), root.join("link")).unwrap();

        // The second folder is inside the first.
        let search = Search::default();
        let groups = search.run(&[root.to_path_buf(), root.join("a")]);
        assert_eq!(groups.len(), 1, "{groups:?}");
        assert_eq!(
            names(root, &groups[0]),
            [vec!["a/film", "a/film clone"], vec!["b/film"]]
        );
        assert_eq!(groups[0].saves(), SIZE as u64);

        search.cancelled.store(true, Ordering::Relaxed);
        assert!(search.run(&[root.to_path_buf()]).is_empty());
    }
}
