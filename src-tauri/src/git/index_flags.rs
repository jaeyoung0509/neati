//! Files Git was told not to look at.
//!
//! `git status` and `git worktree remove` skip a file whose index entry is
//! marked assume-unchanged, and one marked skip-worktree, so edits to it are
//! invisible to both. Only the marks and names are read here.

use std::path::Path;

/// A large repository's index is tens of megabytes.
const MAX_INDEX_BYTES: u64 = 256 * 1024 * 1024;

/// Whether every file of the checkout at `root` is one Git compares. `false`
/// also when the index cannot be read: then nobody knows.
pub(crate) fn every_file_is_compared(git_dir: &Path, root: &Path) -> bool {
    let index = git_dir.join("index");
    let bytes = match neati_platform::file_ops::read_regular(&index, MAX_INDEX_BYTES) {
        Ok(bytes) => bytes,
        // No index: nothing was ever added or checked out.
        Err(error) => return error.kind() == std::io::ErrorKind::NotFound,
    };
    // A sparse checkout marks the files it leaves out. Those are not here, so
    // no edit of theirs can be lost.
    marked_entries(&bytes).is_some_and(|marked| {
        marked.iter().all(|entry| {
            !entry.assumed_unchanged
                && std::str::from_utf8(&entry.name)
                    .is_ok_and(|name| std::fs::symlink_metadata(root.join(name)).is_err())
        })
    })
}

#[derive(Debug, PartialEq, Eq)]
struct Marked {
    name: Vec<u8>,
    assumed_unchanged: bool,
}

/// Entries that carry either mark, or `None` for a layout not known here
/// (SHA-256 repositories and split indexes included).
fn marked_entries(index: &[u8]) -> Option<Vec<Marked>> {
    const STAT_AND_ID: usize = 40 + 20;
    let word = |at: usize| Some(u32::from_be_bytes(index.get(at..at + 4)?.try_into().ok()?));
    let half = |at: usize| Some(u16::from_be_bytes(index.get(at..at + 2)?.try_into().ok()?));
    if index.get(..4)? != b"DIRC" {
        return None;
    }
    let version = word(4)?;
    if !(2..=4).contains(&version) {
        return None;
    }
    let end = index.len().checked_sub(20)?;
    let mut at = 12;
    let mut previous: Vec<u8> = Vec::new();
    let mut marked = Vec::new();
    for _ in 0..word(8)? {
        let start = at;
        let flags = half(start + STAT_AND_ID)?;
        at = start + STAT_AND_ID + 2;
        let mut skipped = false;
        if flags & 0x4000 != 0 {
            if version < 3 {
                return None;
            }
            skipped = half(at)? & 0x4000 != 0;
            at += 2;
        }
        let kept = if version == 4 {
            let (strip, after) = offset(index, at)?;
            at = after;
            previous.len().checked_sub(strip)?
        } else {
            0
        };
        let length = index.get(at..end)?.iter().position(|byte| *byte == 0)?;
        previous.truncate(kept);
        previous.extend_from_slice(&index[at..at + length]);
        // The stored length is checked, so an entry of another size cannot be
        // read as this one.
        let stated = usize::from(flags & 0x0fff);
        if stated != previous.len().min(0x0fff) {
            return None;
        }
        at += length + 1;
        if version < 4 {
            at = start + (at - start).next_multiple_of(8);
        }
        let assumed_unchanged = flags & 0x8000 != 0;
        if skipped || assumed_unchanged {
            marked.push(Marked {
                name: previous.clone(),
                assumed_unchanged,
            });
        }
    }
    // Extensions follow. A split index keeps most entries in another file.
    while at < end {
        if index.get(at..at + 4)? == b"link" {
            return None;
        }
        at = at.checked_add(8)?.checked_add(word(at + 4)? as usize)?;
    }
    (at == end).then_some(marked)
}

/// Git's variable-length offset, as version 4 writes the shared prefix.
fn offset(bytes: &[u8], mut at: usize) -> Option<(usize, usize)> {
    let mut byte = *bytes.get(at)?;
    let mut value = usize::from(byte & 0x7f);
    while byte & 0x80 != 0 {
        at += 1;
        byte = *bytes.get(at)?;
        value = value
            .checked_add(1)?
            .checked_mul(128)?
            .checked_add(usize::from(byte & 0x7f))?;
    }
    Some((value, at + 1))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    fn git(root: &Path, args: &[&str]) {
        let status = Command::new("git")
            .current_dir(root)
            .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"])
            .args(args)
            .status()
            .unwrap();
        assert!(status.success(), "git {args:?}");
    }

    /// Git writes the index here, so the layout read is the real one.
    #[test]
    fn marks_are_found_in_every_index_version() {
        for version in ["2", "3", "4"] {
            let root = tempfile::tempdir().unwrap();
            let root = root.path();
            git(root, &["init", "-q"]);
            std::fs::create_dir_all(root.join("source/deep")).unwrap();
            for name in ["a", "source/b.txt", "source/bc.txt", "source/deep/d"] {
                std::fs::write(root.join(name), name).unwrap();
            }
            git(root, &["add", "."]);
            git(root, &["update-index", "--index-version", version]);
            let compared = || every_file_is_compared(&root.join(".git"), root);
            assert!(compared(), "version {version}");

            git(
                root,
                &["update-index", "--assume-unchanged", "source/bc.txt"],
            );
            assert!(!compared(), "version {version}");
            git(
                root,
                &["update-index", "--no-assume-unchanged", "source/bc.txt"],
            );
            assert!(compared(), "version {version}");

            git(root, &["update-index", "--skip-worktree", "source/deep/d"]);
            assert!(!compared(), "version {version}");
            // Left out by a sparse checkout: there is nothing to lose.
            std::fs::remove_file(root.join("source/deep/d")).unwrap();
            assert!(compared(), "version {version}");
        }
    }

    #[test]
    fn an_index_that_cannot_be_read_is_not_a_clean_one() {
        let root = tempfile::tempdir().unwrap();
        let root = root.path();
        assert!(every_file_is_compared(root, root));
        for bytes in [&b""[..], b"DIRC", b"DIRC\0\0\0\x09\0\0\0\0", &[0; 64]] {
            std::fs::write(root.join("index"), bytes).unwrap();
            assert!(!every_file_is_compared(root, root));
        }

        git(root, &["init", "-q"]);
        std::fs::write(root.join("a"), "a").unwrap();
        git(root, &["add", "a"]);
        git(root, &["update-index", "--split-index"]);
        assert!(!every_file_is_compared(&root.join(".git"), root));
    }
}
