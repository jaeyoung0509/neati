//! Lets files with the same content take their space once (#616).
//!
//! APFS can hold one set of blocks for several files and copies a block only
//! when one of them is changed. [`share`] replaces a file with such a clone of
//! another file. Its name, folder, dates, permissions, tags and content stay.
//!
//! The order is what makes it safe: the clone is made first and is from then
//! on a fixed snapshot, that snapshot is compared with the file byte by byte,
//! and only then do the two change places in one step. The file that was there
//! before is removed last, after proof that nobody wrote to it meanwhile. The
//! way back needs the same proof for the clone: a program may have saved to it
//! while it had the file's name. Without that proof both files stay.

use std::ffi::{CString, OsStr};
use std::fs::File;
use std::io;
use std::os::fd::{AsRawFd, FromRawFd};
use std::os::macos::fs::MetadataExt as _;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{FileExt, MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

use crate::open_files::{OpenFileProbe, OpenFileState};

const COMPARE_AT_ONCE: usize = 1024 * 1024;

/// What a file was when its content was looked at.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FileState {
    pub device: u64,
    pub inode: u64,
    pub bytes: u64,
    /// Seconds and nanoseconds.
    pub changed: (i64, i64),
}

/// Why a file stayed as it was.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kept {
    /// It is gone, or not the file that was looked at.
    Changed,
    /// A program has it open, or that could not be found out.
    Open,
    /// The contents are not the same.
    Different,
    /// It has more than one name, or macOS treats it specially.
    Special,
    /// The disk or its permissions did not allow it.
    Refused,
    /// It was saved or opened while its copy changed places with it. Both
    /// versions stay, and the one without the file's name is here.
    Beside(PathBuf),
}

/// The state of a plain file, or `None` for anything [`share`] would refuse.
pub fn sharable(found: &std::fs::Metadata) -> Option<FileState> {
    /// `UF_NODUMP | UF_HIDDEN`. Compressed, locked, versioned and cloud-only
    /// files carry other flags.
    const HARMLESS: u32 = 0x1 | 0x8000;
    (found.is_file() && found.nlink() == 1 && found.st_flags() & !HARMLESS == 0).then(|| {
        FileState {
            device: found.dev(),
            inode: found.ino(),
            bytes: found.len(),
            changed: (found.mtime(), found.mtime_nsec()),
        }
    })
}

/// Opens a file without following a link in its place.
pub fn open(path: &Path) -> io::Result<File> {
    std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
}

/// Where on the disk the start, middle and end of a file are. Two files with
/// the same answer share their blocks.
pub fn placement(file: &File, bytes: u64) -> Option<[i64; 3]> {
    let last = bytes.checked_sub(1)?;
    let at = |offset: u64| {
        let mut asked = libc::log2phys {
            l2p_flags: 0,
            l2p_contigbytes: 4096,
            l2p_devoffset: i64::try_from(offset / 4096 * 4096).ok()?,
        };
        // SAFETY: the descriptor is open and `asked` is the struct this
        // request reads and fills.
        let done = unsafe { libc::fcntl(file.as_raw_fd(), libc::F_LOG2PHYS_EXT, &mut asked) };
        (done == 0).then_some(asked.l2p_devoffset)
    };
    Some([at(0)?, at(last / 2)?, at(last)?])
}

/// Replaces `target` with a clone of `source`, or says why it stays.
pub fn share(
    source: &Path,
    source_state: FileState,
    target: &Path,
    target_state: FileState,
    open_files: &dyn OpenFileProbe,
) -> Result<(), Kept> {
    if source_state.device != target_state.device || source_state.bytes != target_state.bytes {
        return Err(Kept::Different);
    }
    let name = target.file_name().ok_or(Kept::Changed)?;
    let folder = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW)
        .open(target.parent().ok_or(Kept::Changed)?)
        .map_err(|_| Kept::Changed)?;

    let source = open(source).map_err(|_| Kept::Changed)?;
    unchanged(&source, source_state)?;
    let clone = Clone::of(&source, &folder)?;
    // From here on the clone holds what `source` was, whatever happens to it.
    unchanged(&source, source_state)?;
    drop(source);

    let old = open_in(&folder, name, libc::O_RDONLY).map_err(|_| Kept::Changed)?;
    unchanged(&old, target_state)?;
    let new = open_in(&folder, &clone.name, libc::O_RDONLY).map_err(|_| Kept::Refused)?;
    if !same_content(&old, &new, target_state.bytes).map_err(|_| Kept::Refused)? {
        return Err(Kept::Different);
    }
    take_on(&new, &old)?;
    new.sync_all().map_err(|_| Kept::Refused)?;
    let made = new.metadata().map_err(|_| Kept::Refused)?;
    let made = sharable(&made).ok_or(Kept::Refused)?;
    // An open descriptor of our own would look like somebody else's.
    drop((old, new));
    at_rest(&folder, target, target_state, open_files)?;

    swap(&folder, &clone.name, name).map_err(|_| Kept::Refused)?;
    // From here on either file may hold something that is nowhere else, so
    // what has the clone's name is removed only after proof.
    clone.keep.set(true);
    // The old file now has the clone's name. A program that opened it just
    // before the swap would go on writing to a file about to disappear.
    let beside = target.with_file_name(&clone.name);
    let Err(kept) = at_rest(&folder, &beside, target_state, open_files) else {
        clone.keep.set(false);
        return Ok(());
    };
    // The old file takes its name back, unless somebody saved there since.
    let is_clone_at = |name: &OsStr| still(&folder, name, made).is_ok();
    if is_clone_at(name) && swap(&folder, &clone.name, name).is_ok() {
        if at_rest(&folder, &beside, made, open_files).is_ok() {
            clone.keep.set(false);
            return Err(kept);
        }
        // Somebody saved at the very moment of the swap. That is the newest
        // version, so it has the file's name.
        if !is_clone_at(&clone.name) {
            let _ = swap(&folder, &clone.name, name);
        }
    }
    Err(Kept::Beside(target.with_file_name(clone.stay_beside(name))))
}

/// Proves that the file at `path` is `state` and that no program has it open.
fn at_rest(
    folder: &File,
    path: &Path,
    state: FileState,
    open_files: &dyn OpenFileProbe,
) -> Result<(), Kept> {
    let name = path.file_name().ok_or(Kept::Changed)?;
    still(folder, name, state)?;
    match open_files.observe(path) {
        // Asking takes a moment, and a program can write and close in it.
        OpenFileState::Idle => still(folder, name, state),
        OpenFileState::InUse | OpenFileState::Unknown => Err(Kept::Open),
    }
}

fn still(folder: &File, name: &OsStr, state: FileState) -> Result<(), Kept> {
    let file = open_in(folder, name, libc::O_RDONLY).map_err(|_| Kept::Changed)?;
    unchanged(&file, state)
}

/// A clone under a name of its own in the target's folder. What has that name
/// is removed when this is dropped, unless it must stay.
struct Clone<'a> {
    folder: &'a File,
    name: std::ffi::OsString,
    keep: std::cell::Cell<bool>,
}

impl<'a> Clone<'a> {
    fn of(source: &File, folder: &'a File) -> Result<Self, Kept> {
        let name = std::ffi::OsString::from(format!(".neati-{}", uuid::Uuid::new_v4()));
        let path = c_name(&name).map_err(|_| Kept::Refused)?;
        // SAFETY: both descriptors are open and `path` ends with a zero byte.
        // It fails when the name exists, so it never replaces anything.
        let done =
            unsafe { libc::fclonefileat(source.as_raw_fd(), folder.as_raw_fd(), path.as_ptr(), 0) };
        if done != 0 {
            return Err(Kept::Refused);
        }
        Ok(Self {
            folder,
            name,
            keep: std::cell::Cell::new(false),
        })
    }

    /// Gives the file that has to stay a name its owner can find next to
    /// `like`, and returns the name it has now.
    fn stay_beside(&self, like: &OsStr) -> std::ffi::OsString {
        let like = Path::new(like);
        for attempt in 1..=9 {
            let mut name = like.file_stem().unwrap_or_default().to_os_string();
            name.push(match attempt {
                1 => " (kept by neati)".to_string(),
                _ => format!(" (kept by neati {attempt})"),
            });
            if let Some(extension) = like.extension() {
                name.push(".");
                name.push(extension);
            }
            if rename(self.folder, &self.name, &name, libc::RENAME_EXCL).is_ok() {
                return name;
            }
        }
        self.name.clone()
    }
}

impl Drop for Clone<'_> {
    fn drop(&mut self) {
        if self.keep.get() {
            return;
        }
        if let Ok(name) = c_name(&self.name) {
            // SAFETY: the folder is open and `name` ends with a zero byte.
            unsafe { libc::unlinkat(self.folder.as_raw_fd(), name.as_ptr(), 0) };
        }
    }
}

fn c_name(name: &OsStr) -> io::Result<CString> {
    CString::new(name.as_bytes()).map_err(|_| io::ErrorKind::InvalidInput.into())
}

fn open_in(folder: &File, name: &OsStr, mode: libc::c_int) -> io::Result<File> {
    let name = c_name(name)?;
    let flags = mode | libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC;
    // SAFETY: the folder is open and `name` ends with a zero byte.
    let opened = unsafe { libc::openat(folder.as_raw_fd(), name.as_ptr(), flags) };
    if opened < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: `opened` was just returned and nothing else owns it.
    Ok(unsafe { File::from_raw_fd(opened) })
}

/// Two files of one folder change names in one step.
fn swap(folder: &File, one: &OsStr, other: &OsStr) -> io::Result<()> {
    rename(folder, one, other, libc::RENAME_SWAP)
}

fn rename(folder: &File, from: &OsStr, to: &OsStr, how: libc::c_uint) -> io::Result<()> {
    let (from, to) = (c_name(from)?, c_name(to)?);
    let at = folder.as_raw_fd();
    // SAFETY: the folder is open and both names end with a zero byte.
    let done = unsafe { libc::renameatx_np(at, from.as_ptr(), at, to.as_ptr(), how) };
    if done == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

fn unchanged(file: &File, state: FileState) -> Result<(), Kept> {
    let found = file.metadata().map_err(|_| Kept::Changed)?;
    match sharable(&found) {
        Some(now) if now == state => Ok(()),
        Some(_) => Err(Kept::Changed),
        None => Err(Kept::Special),
    }
}

fn same_content(one: &File, other: &File, bytes: u64) -> io::Result<bool> {
    let mut left = vec![0; COMPARE_AT_ONCE];
    let mut right = vec![0; COMPARE_AT_ONCE];
    let mut at = 0;
    while at < bytes {
        let count =
            usize::try_from(bytes - at).map_or(COMPARE_AT_ONCE, |rest| rest.min(COMPARE_AT_ONCE));
        one.read_exact_at(&mut left[..count], at)?;
        other.read_exact_at(&mut right[..count], at)?;
        if left[..count] != right[..count] {
            return Ok(false);
        }
        at += count as u64;
    }
    // Neither may go on after the size it said.
    Ok(one.read_at(&mut left[..1], bytes)? == 0 && other.read_at(&mut right[..1], bytes)? == 0)
}

/// Gives the clone everything about the old file that is not its content, and
/// proves that it took.
fn take_on(new: &File, old: &File) -> Result<(), Kept> {
    // SAFETY: both descriptors are open; no state object is passed.
    let copied = unsafe {
        libc::fcopyfile(
            old.as_raw_fd(),
            new.as_raw_fd(),
            std::ptr::null_mut(),
            libc::COPYFILE_METADATA,
        )
    };
    if copied != 0 {
        return Err(Kept::Refused);
    }
    let before = old.metadata().map_err(|_| Kept::Refused)?;
    set_times(new, &before).map_err(|_| Kept::Refused)?;
    let after = new.metadata().map_err(|_| Kept::Refused)?;
    let looks = |found: &std::fs::Metadata| {
        (
            (found.mode(), found.uid(), found.gid(), found.st_flags()),
            (found.mtime(), found.mtime_nsec()),
            (found.st_birthtime(), found.st_birthtime_nsec()),
        )
    };
    let same_attributes = attributes(new)
        .zip(attributes(old))
        .is_some_and(|(new, old)| new == old);
    if looks(&before) == looks(&after) && same_attributes {
        Ok(())
    } else {
        Err(Kept::Refused)
    }
}

/// When the file was made, changed and last read.
fn set_times(file: &File, like: &std::fs::Metadata) -> io::Result<()> {
    let time = |seconds: i64, nanos: i64| libc::timespec {
        tv_sec: seconds,
        tv_nsec: nanos,
    };
    // In the order of their bits, as the call wants them.
    let mut times = [
        time(like.st_birthtime(), like.st_birthtime_nsec()),
        time(like.mtime(), like.mtime_nsec()),
        time(like.atime(), like.atime_nsec()),
    ];
    // SAFETY: a list of plain integers; zero is valid for each.
    let mut which: libc::attrlist = unsafe { std::mem::zeroed() };
    which.bitmapcount = libc::ATTR_BIT_MAP_COUNT;
    which.commonattr = libc::ATTR_CMN_CRTIME | libc::ATTR_CMN_MODTIME | libc::ATTR_CMN_ACCTIME;
    // SAFETY: the descriptor is open, and the buffer holds exactly the three
    // times that `which` names, with its real size.
    let done = unsafe {
        libc::fsetattrlist(
            file.as_raw_fd(),
            std::ptr::addr_of_mut!(which).cast(),
            times.as_mut_ptr().cast(),
            std::mem::size_of_val(&times),
            0,
        )
    };
    if done == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

/// Tags, where a download came from and the like, by name with their values.
fn attributes(file: &File) -> Option<Vec<(Vec<u8>, Vec<u8>)>> {
    let descriptor = file.as_raw_fd();
    // SAFETY: a null buffer with size 0 only asks for the size.
    let size = unsafe { libc::flistxattr(descriptor, std::ptr::null_mut(), 0, 0) };
    let mut names = vec![0_u8; usize::try_from(size).ok()?];
    // SAFETY: `names` is writable for the length given.
    let size = unsafe { libc::flistxattr(descriptor, names.as_mut_ptr().cast(), names.len(), 0) };
    names.truncate(usize::try_from(size).ok()?);
    let mut found = Vec::new();
    for name in names
        .split(|byte| *byte == 0)
        .filter(|name| !name.is_empty())
    {
        let key = CString::new(name).ok()?;
        let read = |buffer: *mut libc::c_void, length: usize| {
            // SAFETY: `key` ends with a zero byte, and `buffer` is null with
            // length 0 or writable for `length`.
            unsafe { libc::fgetxattr(descriptor, key.as_ptr(), buffer, length, 0, 0) }
        };
        let mut value = vec![0_u8; usize::try_from(read(std::ptr::null_mut(), 0)).ok()?];
        let size = read(value.as_mut_ptr().cast(), value.len());
        value.truncate(usize::try_from(size).ok()?);
        found.push((name.to_vec(), value));
    }
    found.sort();
    Some(found)
}

/// Whether a folder belongs to a cloud drive, which would upload a replaced
/// file again.
pub fn is_synced_folder(folder: &Path) -> bool {
    let Ok(folder) = File::open(folder) else {
        return false;
    };
    attributes(&folder).is_some_and(|attributes| {
        attributes.iter().any(|(name, _)| {
            name.starts_with(b"com.apple.file-provider")
                || name.starts_with(b"com.apple.fileprovider")
        })
    })
}

#[cfg(test)]
#[path = "shared_blocks_tests.rs"]
mod tests;
