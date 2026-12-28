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
}
impl Tree {
    pub(super) fn new() -> Self {
        Self {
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
            self.reason =
                Some("Inspection was cancelled; scan again before reviewing this unit.".into());
            return;
        }
        if depth > MAX_UNIT_DEPTH
            || self.entries >= MAX_UNIT_ENTRIES
            || self.started.elapsed() >= UNIT_TIME
        {
            self.reason = Some("The unit reached its bounded structural inspection limit. Its measured bytes are partial.".into());
            return;
        }
        let meta = match file.metadata() {
            Ok(meta) => meta,
            Err(_) => {
                self.reason = Some("Entry metadata could not be verified.".into());
                return;
            }
        };
        if meta.uid() != uid {
            self.reason = Some("The unit contains an entry owned by another user.".into());
            return;
        }
        if meta.dev() != device || (!meta.is_dir() && !meta.is_file()) {
            self.reason =
                Some("The unit crosses a filesystem boundary or contains a special file.".into());
            return;
        }
        if meta.mode() & 0o022 != 0 {
            self.reason = Some("The unit contains entries writable by another user.".into());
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
                self.reason = Some(
                    "The unit reached its entry budget; its observed bytes are partial.".into(),
                );
                return;
            }
            for name in children {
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
            self.reason = Some("The unit changed during inspection. Scan again.".into());
        }
    }
}
