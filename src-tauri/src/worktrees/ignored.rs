//! Files Git ignores and removes with a worktree without a word.
//!
//! `git worktree remove` refuses untracked files but not ignored ones, so a
//! local `.env` goes with the checkout. What a build or an install makes again
//! is no loss, and neither is a copy of a file the main checkout still has.
//! Everything else is named before anyone agrees to a removal.

use std::path::Path;

/// Folders and files that tools write again on their own.
const MADE_AGAIN: &[&str] = &[
    "node_modules",
    "target",
    "dist",
    "build",
    "out",
    "vendor",
    "coverage",
    "__pycache__",
    ".venv",
    "venv",
    ".tox",
    ".nox",
    ".pytest_cache",
    ".mypy_cache",
    ".ruff_cache",
    ".gradle",
    ".build",
    ".next",
    ".nuxt",
    ".svelte-kit",
    ".turbo",
    ".parcel-cache",
    ".angular",
    ".nx",
    ".cache",
    ".vite",
    ".zig-cache",
    "zig-out",
    ".stack-work",
    "dist-newstyle",
    "_build",
    "deps",
    "obj",
    "Pods",
    "DerivedData",
    ".dart_tool",
    ".DS_Store",
    "Thumbs.db",
];

/// A copy larger than this is not compared; it counts as only here.
const MAX_COMPARED_BYTES: u64 = 1024 * 1024;

/// What `git status --porcelain=v1 -z --ignored=matching` says.
pub(super) enum Status {
    /// Modified or untracked files.
    Changed,
    /// Nothing but ignored entries, by their paths in the checkout.
    Ignored(Vec<String>),
}

pub(super) fn parse(status: &[u8]) -> Status {
    let mut ignored = Vec::new();
    for entry in status.split(|byte| *byte == 0).filter(|e| !e.is_empty()) {
        match entry.strip_prefix(b"!! ") {
            Some(path) => ignored.push(String::from_utf8_lossy(path).into_owned()),
            None => return Status::Changed,
        }
    }
    Status::Ignored(ignored)
}

/// The ignored entries of `worktree` that would be lost with it, sorted.
pub(super) fn only_here(repository: &Path, worktree: &Path, ignored: Vec<String>) -> Vec<String> {
    let mut lost: Vec<String> = ignored
        .into_iter()
        .filter(|entry| {
            let name = entry.trim_end_matches('/');
            !made_again(name)
                && !worktree.join(name).is_symlink()
                && !same_file(&repository.join(name), &worktree.join(name))
        })
        .collect();
    lost.sort();
    lost
}

fn made_again(entry: &str) -> bool {
    entry
        .split('/')
        .any(|part| MADE_AGAIN.contains(&part) || part.ends_with(".pyc"))
}

fn same_file(kept: &Path, copy: &Path) -> bool {
    use neati_platform::file_ops::read_regular;
    let same_size = match (std::fs::metadata(kept), std::fs::metadata(copy)) {
        (Ok(kept), Ok(copy)) => kept.is_file() && copy.is_file() && kept.len() == copy.len(),
        _ => false,
    };
    same_size
        && matches!(
            (read_regular(kept, MAX_COMPARED_BYTES), read_regular(copy, MAX_COMPARED_BYTES)),
            (Ok(kept), Ok(copy)) if kept == copy
        )
}
