//! The one folder an inbox writes to (#636), held open.
//!
//! The path is used a single time, right after the person picked it. Every file
//! is created, named and removed relative to the handle opened then, so a folder
//! put in its place cannot receive anything. Names are single components; the
//! last step gives a finished file its name and never replaces an entry.

use std::ffi::{CStr, CString};
use std::fs::File;
use std::io;
use std::os::fd::{AsRawFd, FromRawFd};
use std::os::unix::ffi::OsStringExt;
use std::os::unix::fs::{FileExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use neati_core::domain::share::names::numbered_name;

use super::inbox::FolderRefusal;

/// Numbers tried before a name is given up.
const MAX_SAME_NAME: u32 = 10_000;

#[derive(Debug)]
pub struct InboxFolder(File);

impl InboxFolder {
    /// Opens `path` without following a link in its last component.
    pub fn open(path: &Path, home: &Path) -> Result<Self, FolderRefusal> {
        let kind = std::fs::symlink_metadata(path)
            .map_err(|_| FolderRefusal::Unreadable)?
            .file_type();
        if !kind.is_dir() || path.extension().is_some_and(|extension| extension == "app") {
            return Err(FolderRefusal::NotAFolder);
        }
        let folder = std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC)
            .open(path)
            .map(Self)
            .map_err(|_| FolderRefusal::Unreadable)?;
        // Judged by where the open folder really is, past links on the way.
        let real = folder.path().map_err(|_| FolderRefusal::Unreadable)?;
        let home = home.canonicalize().map_err(|_| FolderRefusal::Unreadable)?;
        if is_protected(&real, &home) {
            return Err(FolderRefusal::Protected);
        }
        Ok(folder)
    }

    /// Where the open folder is now, even after it was moved or renamed.
    pub fn path(&self) -> io::Result<PathBuf> {
        let mut buffer = [0 as libc::c_char; libc::PATH_MAX as usize];
        // SAFETY: `F_GETPATH` writes at most `PATH_MAX` bytes, ending in a NUL.
        let written =
            unsafe { libc::fcntl(self.0.as_raw_fd(), libc::F_GETPATH, buffer.as_mut_ptr()) };
        if written == -1 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: the call above succeeded, so the buffer holds a C string.
        let path = unsafe { CStr::from_ptr(buffer.as_ptr()) };
        Ok(PathBuf::from(std::ffi::OsString::from_vec(
            path.to_bytes().to_vec(),
        )))
    }

    /// Bytes this user may still write to the folder's disk.
    pub fn free_bytes(&self) -> io::Result<u64> {
        // SAFETY: `statfs` is plain data, filled by the call on success.
        let mut disk: libc::statfs = unsafe { std::mem::zeroed() };
        // SAFETY: the descriptor is open and `disk` is valid for writing.
        if unsafe { libc::fstatfs(self.0.as_raw_fd(), &mut disk) } != 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(disk.f_bavail.saturating_mul(u64::from(disk.f_bsize)))
    }

    /// Creates an empty file under a name of neati's own, marked as downloaded
    /// before a byte is in it. A disk that cannot hold the mark gets no file.
    pub fn create(self: &Arc<Self>) -> io::Result<IncomingFile> {
        let name = CString::new(format!(
            "Receiving {}.neati-part",
            uuid::Uuid::new_v4().simple()
        ))
        .map_err(io::Error::other)?;
        // SAFETY: the folder is open and the name is a valid C string.
        let descriptor = unsafe {
            libc::openat(
                self.0.as_raw_fd(),
                name.as_ptr(),
                libc::O_CREAT | libc::O_EXCL | libc::O_NOFOLLOW | libc::O_RDWR | libc::O_CLOEXEC,
                0o644,
            )
        };
        if descriptor == -1 {
            return Err(io::Error::last_os_error());
        }
        let incoming = IncomingFile {
            folder: self.clone(),
            // SAFETY: the descriptor was just opened and has no other owner.
            file: unsafe { File::from_raw_fd(descriptor) },
            name: Some(name),
        };
        quarantine(&incoming.file)?;
        Ok(incoming)
    }

    fn remove(&self, name: &CStr) {
        // SAFETY: the folder is open and the name is a valid C string.
        unsafe { libc::unlinkat(self.0.as_raw_fd(), name.as_ptr(), 0) };
    }

    /// Renames `from` to `to`, or fails with `AlreadyExists`.
    fn rename_new(&self, from: &CStr, to: &CStr) -> io::Result<()> {
        let at = self.0.as_raw_fd();
        // SAFETY: the folder is open and both names are valid C strings.
        let renamed =
            unsafe { libc::renameatx_np(at, from.as_ptr(), at, to.as_ptr(), libc::RENAME_EXCL) };
        if renamed == 0 {
            return Ok(());
        }
        let error = io::Error::last_os_error();
        match error.raw_os_error() {
            Some(libc::ENOTSUP | libc::EINVAL) => self.rename_over_own(from, to),
            _ => Err(error),
        }
    }

    /// For disks without an exclusive rename: takes the name with an empty file
    /// that must be new, then puts the finished one over it.
    fn rename_over_own(&self, from: &CStr, to: &CStr) -> io::Result<()> {
        let at = self.0.as_raw_fd();
        // SAFETY: the folder is open and both names are valid C strings. The
        // descriptor opened first has no other owner.
        unsafe {
            let own = libc::openat(
                at,
                to.as_ptr(),
                libc::O_CREAT | libc::O_EXCL | libc::O_NOFOLLOW | libc::O_WRONLY | libc::O_CLOEXEC,
                0o644,
            );
            if own == -1 {
                return Err(io::Error::last_os_error());
            }
            drop(File::from_raw_fd(own));
            if libc::renameat(at, from.as_ptr(), at, to.as_ptr()) != 0 {
                let error = io::Error::last_os_error();
                self.remove(to);
                return Err(error);
            }
        }
        Ok(())
    }
}

/// Where macOS keeps iCloud Drive and the folders of other cloud services. They
/// are in Library, and still the person's own folders.
const CLOUD_FOLDERS: [&str; 2] = [
    "Library/Mobile Documents/com~apple~CloudDocs",
    "Library/CloudStorage",
];

fn is_protected(real: &Path, home: &Path) -> bool {
    let inside = real.strip_prefix(home).unwrap_or(real);
    let hidden = inside
        .components()
        .any(|part| part.as_os_str().as_encoded_bytes().starts_with(b"."));
    let library = inside
        .components()
        .find(|part| matches!(part, std::path::Component::Normal(_)))
        .is_some_and(|first| first.as_os_str().eq_ignore_ascii_case("Library"))
        && !CLOUD_FOLDERS.iter().any(|cloud| inside.starts_with(cloud));
    inside.as_os_str().is_empty() || real.parent().is_none() || hidden || library
}

/// Marks `file` the way a browser marks a download, so macOS checks it before
/// it opens. The mark names no sender and no address.
fn quarantine(file: &File) -> io::Result<()> {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let value = format!("0081;{seconds:08x};neati;");
    // SAFETY: the name is a C string and the value is read for its own length.
    let set = unsafe {
        libc::fsetxattr(
            file.as_raw_fd(),
            c"com.apple.quarantine".as_ptr(),
            value.as_ptr().cast(),
            value.len(),
            0,
            0,
        )
    };
    if set == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

/// A file on its way in. Dropping it before it is placed removes it.
#[derive(Debug)]
pub struct IncomingFile {
    folder: Arc<InboxFolder>,
    file: File,
    /// The name it has while it is incomplete.
    name: Option<CString>,
}

impl IncomingFile {
    pub fn write_at(&self, bytes: &[u8], offset: u64) -> io::Result<()> {
        self.file.write_all_at(bytes, offset)
    }

    /// Gives the finished file `wanted`, or that name with a number when it is
    /// taken, and answers what it became.
    pub fn place(mut self, wanted: &str) -> io::Result<String> {
        let part = self
            .name
            .clone()
            .ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))?;
        for number in 1..=MAX_SAME_NAME {
            let name = numbered_name(wanted, number);
            let target = CString::new(name.as_str()).map_err(io::Error::other)?;
            match self.folder.rename_new(&part, &target) {
                Ok(()) => {
                    self.name = None;
                    return Ok(name);
                }
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
            }
        }
        Err(io::ErrorKind::AlreadyExists.into())
    }
}

impl Drop for IncomingFile {
    fn drop(&mut self) {
        if let Some(name) = self.name.take() {
            self.folder.remove(&name);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(folder: &Path) -> Vec<String> {
        let mut names: Vec<_> = std::fs::read_dir(folder)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    fn opened() -> (tempfile::TempDir, Arc<InboxFolder>) {
        let home = tempfile::tempdir().unwrap();
        let folder = home.path().join("In");
        std::fs::create_dir(&folder).unwrap();
        let opened = InboxFolder::open(&folder, home.path()).unwrap();
        (home, Arc::new(opened))
    }

    #[test]
    fn a_finished_file_replaces_nothing_and_an_unfinished_one_is_removed() {
        let (home, folder) = opened();
        let at = home.path().join("In");
        std::fs::write(at.join("a.txt"), "mine").unwrap();
        std::os::unix::fs::symlink("/etc/hosts", at.join("a 2.txt")).unwrap();
        for content in ["one", "two"] {
            let file = folder.create().unwrap();
            file.write_at(content.as_bytes(), 0).unwrap();
            file.place("a.txt").unwrap();
        }
        drop(folder.create().unwrap());
        assert_eq!(names(&at), ["a 2.txt", "a 3.txt", "a 4.txt", "a.txt"]);
        assert_eq!(std::fs::read_to_string(at.join("a.txt")).unwrap(), "mine");
        assert_eq!(std::fs::read_to_string(at.join("a 4.txt")).unwrap(), "two");
    }

    #[test]
    fn a_disk_without_an_exclusive_rename_still_replaces_nothing() {
        let (home, folder) = opened();
        let at = home.path().join("In");
        std::fs::write(at.join("taken"), "mine").unwrap();
        let mut file = folder.create().unwrap();
        file.write_at(b"new", 0).unwrap();
        let part = file.name.clone().unwrap();
        let refused = folder.rename_over_own(&part, c"taken").unwrap_err();
        assert_eq!(refused.kind(), io::ErrorKind::AlreadyExists);
        folder.rename_over_own(&part, c"free").unwrap();
        file.name = None;
        assert_eq!(names(&at), ["free", "taken"]);
        assert_eq!(std::fs::read_to_string(at.join("taken")).unwrap(), "mine");
        assert_eq!(std::fs::read_to_string(at.join("free")).unwrap(), "new");
    }

    #[test]
    fn a_received_file_is_marked_as_downloaded_and_not_executable() {
        use std::os::unix::fs::PermissionsExt;
        let (home, folder) = opened();
        folder.create().unwrap().place("tool.command").unwrap();
        let path = home.path().join("In/tool.command");
        let mode = std::fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o111, 0);
        let file = File::open(&path).unwrap();
        let mut value = [0_u8; 128];
        // SAFETY: the buffer is valid for its own length.
        let length = unsafe {
            libc::fgetxattr(
                file.as_raw_fd(),
                c"com.apple.quarantine".as_ptr(),
                value.as_mut_ptr().cast(),
                value.len(),
                0,
                0,
            )
        };
        let value = std::str::from_utf8(&value[..usize::try_from(length).unwrap()]).unwrap();
        assert!(
            value.starts_with("0081;") && value.contains(";neati;"),
            "{value}"
        );
    }

    #[test]
    fn files_follow_the_picked_folder_and_not_its_old_path() {
        let (home, folder) = opened();
        std::fs::rename(home.path().join("In"), home.path().join("Moved")).unwrap();
        std::fs::create_dir(home.path().join("In")).unwrap();
        folder.create().unwrap().place("a").unwrap();
        assert!(names(&home.path().join("In")).is_empty());
        assert_eq!(names(&home.path().join("Moved")), ["a"]);
        assert!(folder.path().unwrap().ends_with("Moved"));
    }

    #[test]
    fn folders_other_programs_read_settings_from_are_refused() {
        let home = tempfile::tempdir().unwrap();
        let open = |path: &Path| InboxFolder::open(path, home.path()).map(|_| ());
        for (name, expected) in [
            ("Downloads", Ok(())),
            ("Photos/Phone", Ok(())),
            (".ssh", Err(FolderRefusal::Protected)),
            ("work/.git", Err(FolderRefusal::Protected)),
            ("Library/LaunchAgents", Err(FolderRefusal::Protected)),
            ("Library/Mobile Documents/com~apple~CloudDocs/In", Ok(())),
            ("Tool.app", Err(FolderRefusal::NotAFolder)),
        ] {
            let path = home.path().join(name);
            std::fs::create_dir_all(&path).unwrap();
            assert_eq!(open(&path), expected, "{name}");
        }
        assert_eq!(open(home.path()), Err(FolderRefusal::Protected));
        assert_eq!(open(Path::new("/")), Err(FolderRefusal::Protected));
        let link = home.path().join("link");
        std::os::unix::fs::symlink(home.path().join("Downloads"), &link).unwrap();
        assert_eq!(open(&link), Err(FolderRefusal::NotAFolder));
        // A link on the way does not hide where the folder really is.
        let detour = home.path().join("detour");
        std::os::unix::fs::symlink(home.path().join("Library"), &detour).unwrap();
        assert_eq!(
            open(&detour.join("LaunchAgents")),
            Err(FolderRefusal::Protected)
        );
    }
}
