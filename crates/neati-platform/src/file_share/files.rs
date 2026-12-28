//! A picked file, opened once and served from that open handle.
//!
//! The path is used a single time, right after the person picked it. Every
//! byte a recipient gets comes from the handle opened then, so replacing the
//! path afterwards cannot make neati serve something else.

use std::fs::{File, OpenOptions};
use std::io;
use std::path::Path;
use std::time::SystemTime;

/// Why a picked entry cannot be shared.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenRefusal {
    /// A folder, an app bundle or another package.
    Folder,
    /// A link, whose target the person did not pick.
    Link,
    /// A device, a socket or a pipe.
    NotAFile,
    Unreadable,
}

impl OpenRefusal {
    pub fn reason(self) -> &'static str {
        match self {
            Self::Folder => "neati cannot share a folder or an app bundle. Compress it first.",
            Self::Link => "This is a link. Pick the file it points to.",
            Self::NotAFile => "This is not a regular file.",
            Self::Unreadable => "neati could not read this file.",
        }
    }
}

#[derive(Debug)]
pub struct PickedFile {
    file: File,
    size: u64,
    modified: Option<SystemTime>,
}

impl PickedFile {
    /// Opens `path` without following a link in its last component.
    pub fn open(path: &Path) -> Result<Self, OpenRefusal> {
        let kind = std::fs::symlink_metadata(path)
            .map_err(|_| OpenRefusal::Unreadable)?
            .file_type();
        if kind.is_symlink() {
            return Err(OpenRefusal::Link);
        }
        if kind.is_dir() {
            return Err(OpenRefusal::Folder);
        }
        if !kind.is_file() {
            return Err(OpenRefusal::NotAFile);
        }
        let mut options = OpenOptions::new();
        options.read(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            // The entry may have been swapped since it was looked at: a link
            // is refused by the open itself, and a pipe cannot block it.
            options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC);
        }
        let file = options.open(path).map_err(|_| OpenRefusal::Unreadable)?;
        let metadata = file.metadata().map_err(|_| OpenRefusal::Unreadable)?;
        if !metadata.is_file() {
            return Err(OpenRefusal::NotAFile);
        }
        Ok(Self {
            size: metadata.len(),
            modified: metadata.modified().ok(),
            file,
        })
    }

    pub fn size(&self) -> u64 {
        self.size
    }

    /// Whether the open file is still the one that was picked: not edited, not
    /// deleted, and not replaced by a program that saves through a new file.
    pub fn is_unchanged(&self) -> bool {
        let Ok(metadata) = self.file.metadata() else {
            return false;
        };
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            if metadata.nlink() == 0 {
                return false;
            }
        }
        metadata.len() == self.size && metadata.modified().ok() == self.modified
    }

    /// Reads at `offset` without moving a shared position, so several
    /// transfers can use one handle.
    pub fn read_at(&self, buffer: &mut [u8], offset: u64) -> io::Result<usize> {
        loop {
            #[cfg(unix)]
            let result = std::os::unix::fs::FileExt::read_at(&self.file, buffer, offset);
            #[cfg(windows)]
            let result = std::os::windows::fs::FileExt::seek_read(&self.file, buffer, offset);
            match result {
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                other => return other,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn only_a_regular_file_the_person_picked_is_opened() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("a.txt");
        fs::write(&file, b"hello").unwrap();
        assert_eq!(PickedFile::open(&file).unwrap().size(), 5);
        assert_eq!(
            PickedFile::open(folder.path()).unwrap_err(),
            OpenRefusal::Folder
        );
        assert_eq!(
            PickedFile::open(&folder.path().join("gone")).unwrap_err(),
            OpenRefusal::Unreadable
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_link_or_a_socket_is_never_opened() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("a.txt");
        fs::write(&file, b"hello").unwrap();
        let link = folder.path().join("link.txt");
        std::os::unix::fs::symlink(&file, &link).unwrap();
        let socket = folder.path().join("s");
        let _listener = std::os::unix::net::UnixListener::bind(&socket).unwrap();
        assert_eq!(PickedFile::open(&link).unwrap_err(), OpenRefusal::Link);
        assert_eq!(
            PickedFile::open(&socket).unwrap_err(),
            OpenRefusal::NotAFile
        );
    }

    /// An open file cannot be replaced this way on every platform.
    #[cfg(unix)]
    #[test]
    fn replacing_the_path_never_changes_what_is_read() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a.txt");
        fs::write(&path, b"picked").unwrap();
        let picked = PickedFile::open(&path).unwrap();
        assert!(picked.is_unchanged());

        let other = folder.path().join("other");
        fs::write(&other, b"secret").unwrap();
        fs::rename(&other, &path).unwrap();
        let mut buffer = [0; 6];
        assert_eq!(picked.read_at(&mut buffer, 0).unwrap(), 6);
        assert_eq!(&buffer, b"picked");
        assert!(!picked.is_unchanged(), "a replaced file is not handed out");
    }

    #[cfg(unix)]
    #[test]
    fn an_edited_or_deleted_file_counts_as_changed() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a.txt");
        fs::write(&path, b"one").unwrap();
        let picked = PickedFile::open(&path).unwrap();
        fs::write(&path, b"longer").unwrap();
        assert!(!picked.is_unchanged());

        let picked = PickedFile::open(&path).unwrap();
        fs::remove_file(&path).unwrap();
        assert!(!picked.is_unchanged());
    }
}
