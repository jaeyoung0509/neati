//! Where each reviewed cache kind keeps the units a person may review.
//!
//! One method per kind: the folders it reads, the names it accepts, who writes
//! there and how long a unit must have been idle. Discovery only names
//! candidates; inspection and removal verify each one again.

use super::*;

/// The candidates of `kind`, sorted by path, each path once.
pub(super) fn candidates(
    kind: ReviewedCacheKind,
    environment: &PlatformEnvironment,
) -> Result<Vec<Candidate>, String> {
    if environment.platform() != PlatformKind::Macos {
        return Err("This owner operation is available on macOS only".into());
    }
    let mut search = Search {
        environment,
        home: environment
            .user_home()
            .ok_or("The user home is unavailable")?,
        budget: MAX_ENTRIES,
        found: Vec::new(),
    };
    match kind {
        ReviewedCacheKind::GoogleUpdaterDownloads => search.google_updater_downloads()?,
        ReviewedCacheKind::NodeCompileCache => search.node_compile_cache()?,
        ReviewedCacheKind::CodexStaging => search.codex_staging()?,
        ReviewedCacheKind::GradleMarkers => search.gradle_markers()?,
        ReviewedCacheKind::GoogleUpdaterLogs => search.google_updater_logs()?,
        ReviewedCacheKind::NodeHeaders => search.node_headers()?,
        ReviewedCacheKind::ElectronArchives => search.electron_archives()?,
        ReviewedCacheKind::ShellCompletions => search.shell_completions()?,
        ReviewedCacheKind::UpdaterStaging => search.updater_staging()?,
        ReviewedCacheKind::EditorOffline => search.editor_offline()?,
        ReviewedCacheKind::IdeIndexes => search.ide_indexes()?,
        ReviewedCacheKind::MessagesPreviews => search.messages_previews()?,
        ReviewedCacheKind::MailDownloads => search.mail_downloads()?,
        ReviewedCacheKind::AbandonedDownloads => search.abandoned_downloads()?,
    }
    let mut found = search.found;
    found.sort_by(|a, b| a.path.cmp(&b.path));
    found.dedup_by(|a, b| a.path == b.path);
    Ok(found)
}

fn candidate(path: PathBuf, owners: &[&str], min_days: u64, label: &str) -> Candidate {
    Candidate {
        path,
        owners: owners.iter().map(|owner| (*owner).into()).collect(),
        min_days,
        label: label.into(),
        retained_reason: None,
    }
}

/// One discovery pass. Every folder it lists draws on one entry budget.
struct Search<'a> {
    environment: &'a PlatformEnvironment,
    home: PathBuf,
    budget: usize,
    found: Vec<Candidate>,
}

impl Search<'_> {
    /// The entries of an ordinary, unlinked folder in name order; none when
    /// the folder does not exist.
    fn children(&mut self, root: &Path) -> Result<Vec<PathBuf>, String> {
        match fs::symlink_metadata(root) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(e.to_string()),
            Ok(m) if !m.is_dir() || m.file_type().is_symlink() => {
                return Err("An owner root is not an ordinary directory".into())
            }
            Ok(_) => {}
        }
        SymlinkGuard::validate_anchored_path(root, self.environment).map_err(|e| e.to_string())?;
        let mut entries = Vec::new();
        for entry in fs::read_dir(root).map_err(|e| e.to_string())? {
            self.budget = self
                .budget
                .checked_sub(1)
                .ok_or("Owner discovery exceeded its entry limit")?;
            entries.push(entry.map_err(|e| e.to_string())?.path());
        }
        entries.sort();
        Ok(entries)
    }

    fn google_updater_downloads(&mut self) -> Result<(), String> {
        let path = self
            .home
            .join("Library/Application Support/Google/GoogleUpdater/crx_cache");
        match fs::symlink_metadata(&path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.to_string()),
            Ok(m)
                if m.is_dir()
                    && !m.file_type().is_symlink()
                    && self.children(&path)?.is_empty() => {}
            Ok(_) => self.found.push(candidate(
                path,
                &["GoogleUpdater", "GoogleUpdater Helper"],
                0,
                "Google Updater downloads",
            )),
        }
        Ok(())
    }

    fn node_compile_cache(&mut self) -> Result<(), String> {
        for (path, retained_reason) in super::super::node_temp::discover(self.environment)? {
            let mut unit = candidate(
                path,
                &["node", "nodejs", "npm", "npx", "pnpm", "yarn", "corepack"],
                neati_core::domain::cleanup::temporary_cache::NODE_CACHE_MIN_DAYS,
                "Node compilation cache",
            );
            unit.retained_reason = retained_reason;
            self.found.push(unit);
        }
        Ok(())
    }

    fn codex_staging(&mut self) -> Result<(), String> {
        let root = self.home.join(".cache/codex-runtimes");
        match fs::symlink_metadata(&root) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(e.to_string()),
            Ok(_) => {}
        }
        // The installer activates by renaming payload/codex-primary-runtime
        // into this independent sibling, then removes its staging directory.
        let installed = root.join("codex-primary-runtime");
        SymlinkGuard::validate_anchored_path(&installed, self.environment)
            .map_err(|e| e.to_string())?;
        let manifest = read_owner_manifest(&installed.join("runtime.json"), self.environment)?
            .ok_or("An independently activated runtime is required before staging cleanup")?;
        if manifest.get("bundleFormatVersion").and_then(|v| v.as_u64()) != Some(2)
            || manifest.get("targetPlatform").and_then(|v| v.as_str()) != Some("darwin")
            || manifest
                .get("bundleVersion")
                .and_then(|v| v.as_str())
                .is_none_or(|v| v.is_empty())
        {
            return Err(
                "Runtime installation format is unsupported; staging references cannot be verified"
                    .into(),
            );
        }
        for path in self.children(&root)? {
            let name = path.file_name().and_then(|v| v.to_str()).unwrap_or("");
            let Some(suffix) = name.strip_prefix("codex-runtime-install-") else {
                continue;
            };
            if suffix.len() != 6 || !suffix.bytes().all(|c| c.is_ascii_alphanumeric()) {
                continue;
            }
            let mut unit = candidate(
                path.clone(),
                &[
                    "ChatGPT",
                    "Codex",
                    "Codex (Renderer)",
                    "Codex (Service)",
                    "codex",
                    "node",
                    "python",
                    "python3",
                    "tar",
                    "unzip",
                ],
                7,
                "Runtime installation staging",
            );
            let entries = self.children(&path)?;
            if !fs::symlink_metadata(path.join("payload"))
                .is_ok_and(|m| m.is_dir() && !m.file_type().is_symlink())
                || entries.iter().any(|p| {
                    ![
                        "payload",
                        "node-runtime.tar.xz",
                        "node-runtime.tar.gz",
                        "node-runtime.zip",
                    ]
                    .iter()
                    .any(|name| p.file_name().is_some_and(|leaf| leaf == *name))
                })
            {
                unit.retained_reason =
                    Some("Unrecognized staging layout; its ownership is not established".into());
            }
            self.found.push(unit);
        }
        Ok(())
    }

    fn gradle_markers(&mut self) -> Result<(), String> {
        let root = self
            .environment
            .expand_placeholder("${GRADLE_USER_HOME}/notifications")
            .ok_or("Gradle User Home is ambiguous")?;
        for version in self.children(&root)? {
            let name = version.file_name().and_then(|v| v.to_str()).unwrap_or("");
            if !name.starts_with(|c: char| c.is_ascii_digit())
                || !name
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
            {
                continue;
            }
            let path = version.join("release-features.rendered");
            if fs::symlink_metadata(&path).is_ok_and(|m| m.is_file() && !m.file_type().is_symlink())
            {
                self.found.push(candidate(
                    path,
                    &["gradle", "gradlew"],
                    0,
                    "Gradle release marker",
                ));
            }
        }
        Ok(())
    }

    fn google_updater_logs(&mut self) -> Result<(), String> {
        let root = self
            .home
            .join("Library/Application Support/Google/GoogleUpdater");
        for name in ["updater.log", "updater.log.old"] {
            let path = root.join(name);
            match fs::symlink_metadata(&path) {
                Ok(m) if m.is_file() && !m.file_type().is_symlink() => self.found.push(candidate(
                    path,
                    &["GoogleUpdater", "GoogleUpdater Helper"],
                    0,
                    "Google Updater log",
                )),
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.to_string()),
                _ => {}
            }
        }
        Ok(())
    }

    fn node_headers(&mut self) -> Result<(), String> {
        for key in ["npm_config_devdir", "npm_package_config_node_gyp_devdir"] {
            if self.environment.cache_path_override(key).is_some() {
                return Err(
                    "Custom node-gyp SDK roots require owner review outside this operation".into(),
                );
            }
        }
        for relative in ["Library/Caches/node-gyp", ".cache/node-gyp", ".node-gyp"] {
            for path in self.children(&self.home.join(relative))? {
                let version = path.file_name().and_then(|s| s.to_str()).unwrap_or("");
                if numeric_version(version)
                    && fs::symlink_metadata(path.join("installVersion")).is_ok()
                {
                    self.found.push(candidate(
                        path,
                        &["node", "bun", "clang", "clang++", "make", "ninja"],
                        0,
                        "Node development headers",
                    ));
                }
            }
        }
        Ok(())
    }

    fn electron_archives(&mut self) -> Result<(), String> {
        if self
            .environment
            .cache_path_override("ELECTRON_CACHE")
            .is_some()
            || self
                .environment
                .cache_path_override("electron_config_cache")
                .is_some()
        {
            return Err(
                "Custom Electron download caches are outside the default-root operation".into(),
            );
        }
        for relative in ["Library/Caches/electron", ".cache/electron"] {
            let root = self.home.join(relative);
            for path in self.children(&root)? {
                if fs::symlink_metadata(&path)
                    .is_ok_and(|m| m.is_dir() && !m.file_type().is_symlink())
                {
                    for archive in self.children(&path)? {
                        if electron_archive(&archive) {
                            self.found.push(candidate(
                                archive,
                                &["node", "bun"],
                                0,
                                "Electron download",
                            ));
                        }
                    }
                } else if electron_archive(&path) {
                    self.found
                        .push(candidate(path, &["node", "bun"], 0, "Electron download"));
                }
            }
        }
        Ok(())
    }

    fn shell_completions(&mut self) -> Result<(), String> {
        for path in self.children(&self.home.clone())? {
            let name = path.file_name().and_then(|s| s.to_str()).unwrap_or("");
            if (name == ".zcompdump" || name == ".zcompdump.zwc" || name.starts_with(".zcompdump-"))
                && fs::symlink_metadata(&path).is_ok_and(|m| m.is_file())
            {
                self.found
                    .push(candidate(path, &[], 0, "Zsh completion dump"));
            }
        }
        Ok(())
    }

    fn updater_staging(&mut self) -> Result<(), String> {
        for (relative, owners) in [
            (
                "Library/Caches/cursor-updater/pending",
                &["Cursor", "Cursor Helper", "ShipIt", "installer"][..],
            ),
            (
                "Library/Caches/notion-updater/pending",
                &["Notion", "Notion Helper", "ShipIt", "installer"][..],
            ),
        ] {
            let root = self.home.join(relative);
            let entries = self.children(&root)?;
            if entries.is_empty() {
                continue;
            }
            let referenced = updater_reference(&root, self.environment)?;
            for path in entries {
                let name = path.file_name().and_then(|s| s.to_str()).unwrap_or("");
                if name.ends_with(".zip") || name.ends_with(".dmg") {
                    let mut unit =
                        candidate(path.clone(), owners, 7, "Unreferenced updater archive");
                    unit.retained_reason = referenced
                        .as_ref()
                        .filter(|current| *current == name)
                        .map(|_| {
                            "This archive is referenced by the updater's current manifest"
                                .to_string()
                        });
                    self.found.push(unit);
                }
            }
        }
        Ok(())
    }

    fn editor_offline(&mut self) -> Result<(), String> {
        for (name, owners) in EDITORS {
            let editor = self.home.join("Library/Application Support").join(name);
            let mut roots = vec![editor.join("Service Worker/CacheStorage")];
            for slot in self.children(&editor.join("WebStorage"))? {
                if fs::symlink_metadata(&slot)
                    .is_ok_and(|m| m.is_dir() && !m.file_type().is_symlink())
                {
                    roots.push(slot.join("CacheStorage"));
                }
            }
            for root in roots {
                for origin in self.children(&root)? {
                    if fs::symlink_metadata(&origin)
                        .is_ok_and(|m| m.is_dir() && !m.file_type().is_symlink())
                    {
                        for unit in self.children(&origin)? {
                            if fs::symlink_metadata(&unit).is_ok_and(|m| m.is_dir()) {
                                self.found.push(candidate(unit, owners, 0, name));
                            }
                        }
                    }
                }
            }
        }
        Ok(())
    }

    fn ide_indexes(&mut self) -> Result<(), String> {
        let mut versions = self.children(&self.home.join("Library/Caches/JetBrains"))?;
        versions.extend(
            self.children(&self.home.join("Library/Caches/Google"))?
                .into_iter()
                .filter(|p| {
                    p.file_name()
                        .is_some_and(|s| s.to_string_lossy().starts_with("AndroidStudio"))
                }),
        );
        for version in versions {
            if !supported_ide_version(&version) {
                continue;
            }
            if !fs::symlink_metadata(&version)
                .is_ok_and(|m| m.is_dir() && !m.file_type().is_symlink())
            {
                continue;
            }
            for name in ["index", "caches", "vcs-log"] {
                let path = version.join(name);
                if fs::symlink_metadata(&path).is_ok() {
                    self.found
                        .push(candidate(path, IDE_OWNERS, 0, "IDE indexes"));
                }
            }
        }
        Ok(())
    }

    fn messages_previews(&mut self) -> Result<(), String> {
        for relative in [
            "Library/Messages/StickerCache",
            "Library/Messages/Caches/Previews/Attachments",
            "Library/Messages/Caches/Previews/StickerCache",
        ] {
            let mut pending: Vec<_> = self
                .children(&self.home.join(relative))?
                .into_iter()
                .map(|p| (p, 0))
                .collect();
            while let Some((path, depth)) = pending.pop() {
                let metadata = fs::symlink_metadata(&path).map_err(|e| e.to_string())?;
                if metadata.file_type().is_symlink() {
                    continue;
                }
                if metadata.is_dir() {
                    if depth >= 4 {
                        return Err("Messages preview directory exceeds its supported depth".into());
                    }
                    pending.extend(self.children(&path)?.into_iter().map(|p| (p, depth + 1)));
                } else if metadata.is_file()
                    && path.extension().and_then(|v| v.to_str()).is_some_and(|v| {
                        ["png", "jpg", "jpeg", "heic", "gif", "webp", "tiff"]
                            .contains(&v.to_ascii_lowercase().as_str())
                    })
                {
                    self.found.push(candidate(
                        path,
                        &["Messages", "imagent"],
                        0,
                        "Messages preview image",
                    ));
                }
            }
        }
        Ok(())
    }

    fn mail_downloads(&mut self) -> Result<(), String> {
        for relative in [
            "Library/Containers/com.apple.mail/Data/Library/Mail Downloads",
            "Library/Mail Downloads",
        ] {
            for path in self.children(&self.home.join(relative))? {
                self.found.push(candidate(
                    path,
                    &["Mail", "Mail Web Content", "maild"],
                    30,
                    "Mail attachment copy",
                ));
            }
        }
        Ok(())
    }

    fn abandoned_downloads(&mut self) -> Result<(), String> {
        // Use the platform's actual Downloads location, including redirection.
        let root = self
            .environment
            .known_folder(neati_platform::KnownFolder::Downloads)
            .ok_or("The Downloads folder is unavailable")?;
        for path in self.children(root)? {
            let extension = path.extension().and_then(|s| s.to_str()).unwrap_or("");
            if ["download", "crdownload", "part"].contains(&extension) {
                self.found.push(candidate(
                    path,
                    &[
                        "Google Chrome",
                        "Safari",
                        "Firefox",
                        "Brave Browser",
                        "Microsoft Edge",
                        "Arc",
                        "curl",
                        "wget",
                        "aria2c",
                    ],
                    7,
                    "Incomplete download",
                ));
            }
        }
        Ok(())
    }
}
