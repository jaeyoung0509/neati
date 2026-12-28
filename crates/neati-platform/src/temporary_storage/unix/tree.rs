//! One bounded walk that measures, classifies and fingerprints a unit.
use super::*;

pub(super) struct Tree {
    pub(super) hash: Sha1,
    pub(super) entries: usize,
    pub(super) logical: u64,
    pub(super) allocated: u64,
    pub(super) newest: u64,
    pub(super) source: bool,
    pub(super) git: bool,
    pub(super) build: bool,
    pub(super) session: bool,
    pub(super) reason: Option<String>,
    pub(super) started: Instant,
    pub(super) allocated_entities: std::collections::HashSet<FileIdentity>,
    pub(super) physical_overlap: bool,
    /// Why a fully measured unit still may not be removed.
    refused: Option<String>,
    /// Whether a link inside the unit is recorded as itself. Generated
    /// framework output never contains one, so there it stays a refusal.
    links: bool,
}
impl Tree {
    /// The walk a snapshot and its later checks share, so they agree on links.
    pub(super) fn for_unit(
        framework: Option<neati_core::domain::storage::FrameworkGeneratedKind>,
    ) -> Self {
        Self {
            links: framework.is_none(),
            ..Self::new()
        }
    }

    pub(super) fn new() -> Self {
        Self {
            refused: None,
            links: false,
            hash: Sha1::new(),
            entries: 0,
            logical: 0,
            allocated: 0,
            newest: 0,
            source: false,
            git: false,
            build: false,
            session: false,
            reason: None,
            started: Instant::now(),
            allocated_entities: std::collections::HashSet::new(),
            physical_overlap: false,
        }
    }
    pub(super) fn walk(
        &mut self,
        file: &File,
        relative: &Path,
        depth: usize,
        device: u64,
        uid: u32,
        cancel: &AtomicBool,
    ) {
        if self.reason.is_some() {
            return;
        }
        if cancel.load(Ordering::Relaxed) {
            self.reason = Some("The scan was stopped before this was measured.".into());
            return;
        }
        if depth > MAX_UNIT_DEPTH
            || self.entries >= MAX_UNIT_ENTRIES
            || self.started.elapsed() >= UNIT_TIME
        {
            self.reason = Some("This folder is too large to check completely.".into());
            return;
        }
        let meta = match file.metadata() {
            Ok(meta) => meta,
            Err(_) => {
                self.reason = Some("neati could not read everything in this folder.".into());
                return;
            }
        };
        if meta.uid() != uid {
            self.reason = Some("Part of this folder belongs to another user.".into());
            return;
        }
        if meta.dev() != device || (!meta.is_dir() && !meta.is_file()) {
            self.reason =
                Some("Part of this folder is on another disk or is not a normal file.".into());
            return;
        }
        if meta.mode() & 0o022 != 0 {
            self.reason = Some("Another user could change files in this folder.".into());
            return;
        }
        self.entries += 1;
        self.hash.update(relative.as_os_str().as_bytes());
        self.hash.update([0]);
        for value in [
            meta.dev(),
            meta.ino(),
            meta.mode() as u64,
            meta.uid() as u64,
            meta.nlink(),
            meta.len(),
            meta.mtime() as u64,
            meta.mtime_nsec() as u64,
        ] {
            self.hash.update(value.to_le_bytes());
        }
        // Staging renames the root and changes its ctime. Descendant ctime
        // remains stable and catches edits that restore length and mtime.
        if depth > 0 {
            self.hash.update(meta.ctime().to_le_bytes());
            self.hash.update(meta.ctime_nsec().to_le_bytes());
        }
        self.newest = self
            .newest
            .max(meta.mtime().max(meta.ctime()).max(0) as u64);
        if meta.is_file() {
            self.logical = self.logical.saturating_add(meta.len());
            self.physical_overlap |= meta.nlink() > 1;
            if self.allocated_entities.insert(identity(&meta)) {
                self.allocated = self
                    .allocated
                    .saturating_add(meta.blocks().saturating_mul(512));
            }
        }
        let name = relative
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or_default();
        self.git |= name == ".git";
        self.source |= matches!(
            name,
            "Cargo.toml" | "package.json" | "pyproject.toml" | "pom.xml"
        ) || matches!(
            relative.extension().and_then(|s| s.to_str()),
            Some("rs" | "svelte" | "tsx" | "py")
        );
        self.build |= matches!(
            name,
            "target"
                | "debug"
                | "release"
                | "node_modules"
                | ".next"
                | ".svelte-kit"
                | ".fingerprint"
        );
        self.session |= matches!(
            name,
            "Local State" | "Cookies" | "History" | "session.json" | "Session Storage" | "Default"
        );
        if meta.is_dir() {
            let (children, truncated) =
                match names(file, MAX_UNIT_ENTRIES.saturating_sub(self.entries)) {
                    Ok(names) => names,
                    Err(reason) => {
                        self.reason = Some(reason);
                        return;
                    }
                };
            if truncated {
                self.reason = Some("This folder is too large to check completely.".into());
                return;
            }
            for name in children {
                if self.links {
                    match self.record_unopenable(file, &name, &relative.join(&name), device, uid) {
                        Ok(true) => continue,
                        Ok(false) => {}
                        Err(reason) => {
                            self.reason = Some(reason);
                            break;
                        }
                    }
                }
                let child = match open_child(file, &name, false) {
                    Ok(file) => file,
                    Err(reason) => {
                        self.reason = Some(reason);
                        break;
                    }
                };
                self.walk(&child, &relative.join(name), depth + 1, device, uid, cancel);
                if self.reason.is_some() {
                    break;
                }
            }
        }
        if file.metadata().ok().is_none_or(|after| {
            meta.dev() != after.dev()
                || meta.ino() != after.ino()
                || meta.mtime() != after.mtime()
                || meta.mtime_nsec() != after.mtime_nsec()
                || meta.ctime() != after.ctime()
                || meta.ctime_nsec() != after.ctime_nsec()
        }) {
            self.reason = Some("This changed while neati was looking. Scan again.".into());
        }
    }

    /// The reason this unit may not be removed, once its walk has ended.
    pub(super) fn refusal(&self) -> Option<String> {
        self.reason.clone().or_else(|| self.refused.clone())
    }

    /// Records what cannot be opened as a file or folder, and returns whether
    /// the entry was that. A link is taken by its own metadata and target text
    /// and never followed (#599); removal leaves what it points to. A socket or
    /// pipe holds no bytes and refuses the unit, but not its measurement.
    // The field widths of `stat` differ between the Unix hosts this builds on.
    #[allow(clippy::unnecessary_cast)]
    fn record_unopenable(
        &mut self,
        parent: &File,
        name: &std::ffi::OsStr,
        relative: &Path,
        device: u64,
        uid: u32,
    ) -> Result<bool, String> {
        let status = entry_status(parent, name)?;
        let kind = status.st_mode & libc::S_IFMT;
        if matches!(kind, libc::S_IFREG | libc::S_IFDIR) {
            return Ok(false);
        }
        if kind != libc::S_IFLNK {
            self.refused
                .get_or_insert_with(|| "A program left a socket or pipe in this folder.".into());
            return Ok(true);
        }
        if status.st_uid != uid {
            return Err("Part of this folder belongs to another user.".into());
        }
        if status.st_dev as u64 != device {
            return Err("Part of this folder is on another disk or is not a normal file.".into());
        }
        if self.entries >= MAX_UNIT_ENTRIES {
            return Err("This folder is too large to check completely.".into());
        }
        self.entries += 1;
        self.hash.update(relative.as_os_str().as_bytes());
        self.hash.update([0]);
        self.hash.update(link_target(parent, name)?);
        self.hash.update([0]);
        for value in [
            status.st_ino as u64,
            status.st_ctime as u64,
            status.st_ctime_nsec as u64,
        ] {
            self.hash.update(value.to_le_bytes());
        }
        self.logical = self.logical.saturating_add(status.st_size.max(0) as u64);
        self.allocated = self
            .allocated
            .saturating_add((status.st_blocks.max(0) as u64).saturating_mul(512));
        self.newest = self
            .newest
            .max(status.st_mtime.max(status.st_ctime).max(0) as u64);
        Ok(true)
    }
}
