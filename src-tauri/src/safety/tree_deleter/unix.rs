//! Reads and unlinks relative to a verified parent directory descriptor, so a
//! replaced pathname cannot redirect either.

use super::*;

/// Metadata read with `fstatat(..., AT_SYMLINK_NOFOLLOW)` from a verified
/// parent directory descriptor. Keeping only the facts deletion policy needs
/// avoids resolving the display pathname to a different filesystem object.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct UnixEntrySnapshot {
    pub(super) device: u64,
    pub(super) inode: u64,
    pub(super) mode: u32,
    pub(super) uid: libc::uid_t,
    pub(super) blocks: u64,
    pub(super) modified_seconds: libc::time_t,
    pub(super) modified_nanoseconds: u32,
}

impl UnixEntrySnapshot {
    pub(super) fn from_stat(stat: &libc::stat) -> Self {
        Self {
            device: u64::try_from(stat.st_dev).unwrap_or(u64::MAX),
            inode: stat.st_ino,
            mode: u32::from(stat.st_mode),
            uid: stat.st_uid,
            blocks: u64::try_from(stat.st_blocks.max(0)).unwrap_or(u64::MAX),
            modified_seconds: stat.st_mtime,
            modified_nanoseconds: u32::try_from(stat.st_mtime_nsec.max(0)).unwrap_or(999_999_999),
        }
    }

    pub(super) fn file_type_bits(self) -> u32 {
        self.mode & libc::S_IFMT as u32
    }

    pub(super) fn is_directory(self) -> bool {
        self.file_type_bits() == libc::S_IFDIR as u32
    }

    pub(super) fn is_file(self) -> bool {
        self.file_type_bits() == libc::S_IFREG as u32
    }

    pub(super) fn is_symlink(self) -> bool {
        self.file_type_bits() == libc::S_IFLNK as u32
    }

    pub(super) fn entry_kind(self) -> crate::models::EntryKind {
        if self.is_directory() {
            crate::models::EntryKind::Directory
        } else if self.is_file() {
            crate::models::EntryKind::File
        } else {
            crate::models::EntryKind::Other
        }
    }

    pub(super) fn is_executable(self) -> bool {
        self.is_file() && self.mode & 0o111 != 0
    }

    pub(super) fn allocated_bytes(self) -> u64 {
        self.blocks.saturating_mul(512)
    }

    pub(super) fn modified(self) -> Option<std::time::SystemTime> {
        if self.modified_seconds >= 0 {
            std::time::SystemTime::UNIX_EPOCH.checked_add(std::time::Duration::new(
                self.modified_seconds as u64,
                self.modified_nanoseconds.min(999_999_999),
            ))
        } else {
            std::time::SystemTime::UNIX_EPOCH.checked_sub(std::time::Duration::from_secs(
                self.modified_seconds.unsigned_abs(),
            ))
        }
    }
}

impl SafeTreeDeleter {
    pub(super) fn child_name_cstring(name: &OsStr) -> io::Result<CString> {
        let bytes = name.as_bytes();
        if bytes.is_empty() || bytes.contains(&b'/') || bytes == b"." || bytes == b".." {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "refusing unsafe child name",
            ));
        }
        CString::new(bytes).map_err(|_| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "refusing child name containing NUL",
            )
        })
    }

    pub(super) fn clear_readdir_errno() {
        #[cfg(any(
            target_os = "macos",
            target_os = "ios",
            target_os = "freebsd",
            target_os = "openbsd",
            target_os = "netbsd",
            target_os = "dragonfly"
        ))]
        unsafe {
            *libc::__error() = 0;
        }
        #[cfg(any(target_os = "linux", target_os = "android"))]
        unsafe {
            *libc::__errno_location() = 0;
        }
    }

    /// Enumerates basenames through a duplicate of the verified directory
    /// descriptor. `fdopendir` owns the duplicate, while the caller retains the
    /// original descriptor for metadata, child opens, and mutation.
    pub(super) fn read_dir_names(dir_file: &fs::File) -> io::Result<Vec<OsString>> {
        let duplicate = unsafe { libc::dup(dir_file.as_raw_fd()) };
        if duplicate < 0 {
            return Err(io::Error::last_os_error());
        }
        if unsafe { libc::fcntl(duplicate, libc::F_SETFD, libc::FD_CLOEXEC) } < 0 {
            let error = io::Error::last_os_error();
            unsafe {
                libc::close(duplicate);
            }
            return Err(error);
        }
        let stream = unsafe { libc::fdopendir(duplicate) };
        if stream.is_null() {
            let error = io::Error::last_os_error();
            unsafe {
                libc::close(duplicate);
            }
            return Err(error);
        }

        let mut names = Vec::new();
        let read_result = loop {
            Self::clear_readdir_errno();
            let entry = unsafe { libc::readdir(stream) };
            if entry.is_null() {
                let error = io::Error::last_os_error();
                break if error.raw_os_error().unwrap_or(0) == 0 {
                    Ok(())
                } else {
                    Err(error)
                };
            }
            let bytes = unsafe { CStr::from_ptr((*entry).d_name.as_ptr()) }.to_bytes();
            if bytes == b"." || bytes == b".." {
                continue;
            }
            names.push(OsString::from_vec(bytes.to_vec()));
        };
        let close_result = unsafe { libc::closedir(stream) };
        read_result?;
        if close_result != 0 {
            return Err(io::Error::last_os_error());
        }
        names.sort();
        Ok(names)
    }

    /// Reads a child's no-follow metadata relative to the verified parent.
    pub(super) fn metadata_at(parent: &fs::File, name: &OsStr) -> io::Result<UnixEntrySnapshot> {
        let name = Self::child_name_cstring(name)?;
        let mut stat: libc::stat = unsafe { std::mem::zeroed() };
        let result = unsafe {
            libc::fstatat(
                parent.as_raw_fd(),
                name.as_ptr(),
                &mut stat,
                libc::AT_SYMLINK_NOFOLLOW,
            )
        };
        if result == 0 {
            Ok(UnixEntrySnapshot::from_stat(&stat))
        } else {
            Err(io::Error::last_os_error())
        }
    }

    /// Reads a symlink target from the verified parent descriptor without
    /// resolving the display pathname to a possibly replaced directory.
    pub(super) fn read_link_at(parent: &fs::File, name: &OsStr) -> io::Result<PathBuf> {
        let name = Self::child_name_cstring(name)?;
        let mut capacity = 256usize;
        loop {
            let mut buffer = vec![0u8; capacity];
            let length = unsafe {
                libc::readlinkat(
                    parent.as_raw_fd(),
                    name.as_ptr(),
                    buffer.as_mut_ptr() as *mut libc::c_char,
                    buffer.len(),
                )
            };
            if length < 0 {
                return Err(io::Error::last_os_error());
            }
            let length = length as usize;
            if length < buffer.len() {
                buffer.truncate(length);
                return Ok(PathBuf::from(OsString::from_vec(buffer)));
            }
            capacity = capacity.checked_mul(2).ok_or_else(|| {
                io::Error::new(io::ErrorKind::InvalidData, "symlink target is too large")
            })?;
            if capacity > 64 * 1024 {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "symlink target exceeds the safety bound",
                ));
            }
        }
    }

    /// Unlinks a child name relative to a verified parent directory
    /// descriptor. The caller performs a no-follow `fstatat` identity check
    /// immediately before this call. POSIX has no conditional unlink-by-inode,
    /// so this does not claim to eliminate a hostile same-user replacement in
    /// the final check-to-unlink instruction window; it does ensure pathname
    /// replacement cannot redirect traversal to another parent object.
    pub(super) fn unlink_via_parent(
        parent: &fs::File,
        name: &OsStr,
        is_dir: bool,
    ) -> io::Result<()> {
        let name = Self::child_name_cstring(name)?;
        let flags = if is_dir { libc::AT_REMOVEDIR } else { 0 };
        // SAFETY: `name` is a NUL-terminated non-empty basename without `/`,
        // and `parent` is a verified directory fd opened with O_NOFOLLOW.
        let res = unsafe { libc::unlinkat(parent.as_raw_fd(), name.as_ptr(), flags) };
        if res == 0 {
            Ok(())
        } else {
            Err(io::Error::last_os_error())
        }
    }

    /// Removes a single file/symlink relative to its verified parent
    /// directory descriptor opened with O_DIRECTORY | O_NOFOLLOW.
    pub(super) fn remove_file_via_verified_parent(
        path: &Path,
        expected: &fs::Metadata,
    ) -> io::Result<()> {
        let (parent, name) = Self::open_parent_nofollow(path)?;
        let current = Self::metadata_at(&parent, &name)?;
        if current.device != expected.dev()
            || current.inode != expected.ino()
            || current.file_type_bits() != (expected.mode() & libc::S_IFMT as u32)
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "entry changed between verification and deletion",
            ));
        }
        Self::unlink_via_parent(&parent, &name, false)
    }

    /// Removes an empty directory relative to its verified parent descriptor.
    pub(super) fn remove_dir_via_verified_parent(
        path: &Path,
        expected_device: u64,
        expected_inode: u64,
    ) -> io::Result<()> {
        let (parent, name) = Self::open_parent_nofollow(path)?;
        let current = Self::metadata_at(&parent, &name)?;
        if !current.is_directory()
            || current.device != expected_device
            || current.inode != expected_inode
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "directory changed between verification and deletion",
            ));
        }
        Self::unlink_via_parent(&parent, &name, true)
    }

    /// Opens the parent directory without following symlinks and verifies it
    /// is still a directory. Returns the parent handle plus the child basename.
    pub(super) fn open_parent_nofollow(path: &Path) -> io::Result<(fs::File, std::ffi::OsString)> {
        let parent_path = path.parent().ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidInput, "path has no parent directory")
        })?;
        let file_name = path
            .file_name()
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "path has no file name"))?;
        if file_name == "." || file_name == ".." {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "refusing to unlink dot path",
            ));
        }
        let parent = fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC)
            .open(parent_path)?;
        let meta = parent.metadata()?;
        if !meta.is_dir() {
            return Err(io::Error::new(
                io::ErrorKind::NotADirectory,
                "parent is no longer a directory",
            ));
        }
        Ok((parent, file_name.to_os_string()))
    }
}
