//! The tools developers install beside their apps (#614): Homebrew's
//! command-line tools and rustup's toolchains. Each stays its owner's: neati
//! asks `brew` and `rustup`, with fixed arguments, and never deletes for them.
//! Claude Code has no command that removes an old version, so neati removes
//! that one file itself (#635).

pub mod claude_code;
pub mod homebrew;
pub mod projects;
pub mod rustup;

/// What a folder takes on disk, without following links. It only informs, so
/// what cannot be read counts as nothing.
pub(crate) fn allocated(folder: &std::path::Path) -> u64 {
    let mut waiting = vec![folder.to_path_buf()];
    let mut bytes = 0;
    while let Some(folder) = waiting.pop() {
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            match entry.file_type() {
                Ok(kind) if kind.is_dir() => waiting.push(entry.path()),
                Ok(kind) if kind.is_file() => {
                    bytes += crate::scanner::size::get_allocated_size(&entry.path()).unwrap_or(0);
                }
                _ => {}
            }
        }
    }
    bytes
}
