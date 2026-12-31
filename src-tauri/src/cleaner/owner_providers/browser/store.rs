//! What a cache store holds, read without following a link and within bounds.

use super::*;

/// The public Arc 1.166.0 bundle establishes the macOS root contract. Only
/// that reviewed installed identity enables its actionable layout; legacy
/// spellings and another bundle/version do not inherit it.
pub(super) fn arc_contract_files(
    environment: &PlatformEnvironment,
) -> Result<Vec<PathBuf>, String> {
    let mut roots = Vec::new();
    if let Some(root) = environment.program_files() {
        roots.push(root);
    }
    if let Some(home) = environment.user_home() {
        roots.push(home.join("Applications"));
    }
    let mut proofs = Vec::new();
    for root in roots {
        let app = root.join("Arc.app");
        if fs::symlink_metadata(&app)
            .is_err_and(|error| error.kind() == std::io::ErrorKind::NotFound)
        {
            continue;
        }
        let files = [
            app.join("Contents/Info.plist"),
            app.join("Contents/Frameworks/ArcCore.framework/Versions/A/Resources/Info.plist"),
        ];
        let mut values = Vec::new();
        for path in &files {
            SymlinkGuard::validate_anchored_path(path, environment).map_err(|e| e.to_string())?;
            let metadata = fs::symlink_metadata(path).map_err(|e| e.to_string())?;
            if !metadata.is_file() || metadata.len() > 262_144 {
                return Err("Arc bundle metadata is unsafe or exceeds its limit".into());
            }
            values
                .push(plist::Value::from_file(path).map_err(|_| "Arc bundle metadata is invalid")?);
        }
        let value = |index: usize, name: &str| {
            values[index]
                .as_dictionary()
                .and_then(|dictionary| dictionary.get(name))
                .and_then(plist::Value::as_string)
        };
        if value(0, "CFBundleName") != Some("Arc")
            || value(0, "CFBundleIdentifier") != Some("company.thebrowser.Browser")
            || value(0, "CFBundleShortVersionString") != Some("1.166.0")
            || value(0, "CFBundleVersion") != Some("87668")
            || value(0, "CFBundleExecutable") != Some("Arc")
            || value(1, "CFBundleIdentifier") != Some("company.thebrowser.browser.framework")
            || value(1, "CFBundleShortVersionString") != Some("154.0.8037.58")
        {
            return Err("Arc's installed bundle/version does not match the verified 1.166.0 / ArcCore154 root contract; cache observations remain unavailable".into());
        }
        let executable = app.join("Contents/MacOS/Arc");
        SymlinkGuard::validate_anchored_path(&executable, environment)
            .map_err(|e| e.to_string())?;
        if !fs::symlink_metadata(&executable).is_ok_and(|metadata| metadata.is_file()) {
            return Err("Arc bundle executable identity is unavailable".into());
        }
        proofs.push(
            files
                .into_iter()
                .chain(std::iter::once(executable))
                .collect::<Vec<_>>(),
        );
    }
    if proofs.len() != 1 {
        return Err("Exactly one verified Arc bundle is required in the platform-stated application roots; no installed or ambiguous identity grants cleanup".into());
    }
    Ok(proofs.remove(0))
}

pub(super) fn unit_fingerprint(
    path: &Path,
    root: &Path,
    browser: &str,
    environment: &PlatformEnvironment,
    kind: BrowserCacheKind,
) -> Result<String, String> {
    let mut digest = Sha256::new();
    let root_identity = ToctouGuard::capture(root).ok_or("Browser root identity is unavailable")?;
    digest.update(format!("{root_identity:?}"));
    if browser == "arc" && environment.platform() == PlatformKind::Macos {
        for file in arc_contract_files(environment)? {
            digest.update(file.as_os_str().as_encoded_bytes());
            digest.update(format!(
                "{:?}",
                ToctouGuard::capture(&file).ok_or("Arc runtime identity is unavailable")?
            ));
            if file
                .extension()
                .is_some_and(|extension| extension == "plist")
            {
                digest.update(fs::read(file).map_err(|e| e.to_string())?);
            }
        }
    }
    let started = std::time::Instant::now();
    let mut pending = vec![(path.to_path_buf(), 0usize)];
    let mut count = 0usize;
    while let Some((entry, depth)) = pending.pop() {
        count += 1;
        if count > MAX_STORE_ENTRIES
            || depth > MAX_STORE_DEPTH
            || started.elapsed() > std::time::Duration::from_secs(10)
        {
            return Err("Browser identity inventory exceeded its bounded budget".into());
        }
        let metadata = fs::symlink_metadata(&entry).map_err(|e| e.to_string())?;
        if metadata.file_type().is_symlink() || (!metadata.is_dir() && !metadata.is_file()) {
            return Err("Browser unit contains a link or unsupported filesystem entry".into());
        }
        #[cfg(unix)]
        if metadata.is_file() {
            use std::os::unix::fs::MetadataExt;
            if metadata.nlink() != 1 {
                return Err("Browser unit contains a shared hard link".into());
            }
        }
        if kind == BrowserCacheKind::RendererCaches {
            let name = entry
                .file_name()
                .and_then(|name| name.to_str())
                .ok_or("Browser cache entry name is invalid")?;
            let lower = name.to_ascii_lowercase();
            let executable = {
                #[cfg(unix)]
                {
                    use std::os::unix::fs::MetadataExt;
                    metadata.is_file() && metadata.mode() & 0o111 != 0
                }
                #[cfg(not(unix))]
                {
                    false
                }
            };
            let facts = crate::models::PathFacts::new(
                name,
                if metadata.is_dir() {
                    crate::models::EntryKind::Directory
                } else {
                    crate::models::EntryKind::File
                },
            )
            .executable(executable);
            if crate::models::classify_structured_state(facts).is_some()
                || (metadata.is_file()
                    && matches!(
                        entry
                            .extension()
                            .and_then(|extension| extension.to_str())
                            .map(str::to_ascii_lowercase)
                            .as_deref(),
                        Some(
                            "js" | "mjs"
                                | "cjs"
                                | "ts"
                                | "tsx"
                                | "jsx"
                                | "py"
                                | "rb"
                                | "sh"
                                | "wasm"
                                | "node"
                                | "dylib"
                        )
                    ))
                || matches!(
                    lower.as_str(),
                    "cookies"
                        | "history"
                        | "login data"
                        | "web data"
                        | "local state"
                        | "preferences"
                        | "secure preferences"
                        | "bookmarks"
                        | "sessions"
                        | "session storage"
                        | "indexeddb"
                        | "local storage"
                        | "extensions"
                        | "extension state"
                        | "scriptcache"
                        | "service worker"
                        | "optguideondevicemodel"
                        | "optimizationguidepredictionmodels"
                )
            {
                return Err("Named renderer cache contains protected profile state, a database, configuration, credential, model or executable".into());
            }
        }
        digest.update(entry.as_os_str().as_encoded_bytes());
        digest.update(format!(
            "{:?}",
            ToctouGuard::capture(&entry).ok_or("Browser entry identity is unavailable")?
        ));
        if metadata.is_dir() {
            let mut children = Vec::new();
            for child in fs::read_dir(entry).map_err(|e| e.to_string())? {
                if children.len() + pending.len() + count >= MAX_STORE_ENTRIES {
                    return Err("Browser identity inventory exceeded its entry limit".into());
                }
                children.push(child.map_err(|e| e.to_string())?.path());
            }
            children.sort();
            pending.extend(children.into_iter().map(|child| (child, depth + 1)));
        }
    }
    Ok(digest
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

/// Disjoint observations: only directories exactly two levels below the store
/// are removable. Every other entry is retained and measured once.
pub(super) fn offline_entries(root: &Path) -> Result<Vec<(PathBuf, bool)>, String> {
    let mut pending = vec![(root.to_path_buf(), 0usize)];
    let mut entries = Vec::new();
    let mut count = 0usize;
    while let Some((directory, depth)) = pending.pop() {
        let metadata = fs::symlink_metadata(&directory).map_err(|error| error.to_string())?;
        if !metadata.is_dir() || metadata.file_type().is_symlink() {
            return Err("CacheStorage contains an unsafe directory".into());
        }
        for entry in fs::read_dir(directory).map_err(|error| error.to_string())? {
            count += 1;
            if count > MAX_STORE_ENTRIES {
                return Err("CacheStorage exceeds its enumeration limit".into());
            }
            let entry = entry.map_err(|error| error.to_string())?;
            let metadata = fs::symlink_metadata(entry.path()).map_err(|error| error.to_string())?;
            if metadata.file_type().is_symlink() {
                return Err("CacheStorage contains a symbolic link".into());
            }
            if metadata.is_dir() && depth == 0 {
                pending.push((entry.path(), 1));
            } else {
                entries.push((entry.path(), metadata.is_dir() && depth == 1));
            }
        }
    }
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(entries)
}

pub(in crate::cleaner::owner_providers) fn inspect_store(root: &Path) -> Result<(), String> {
    let mut stack = vec![(root.to_path_buf(), 0usize)];
    let mut seen = 0usize;
    while let Some((path, depth)) = stack.pop() {
        if depth > MAX_STORE_DEPTH {
            return Err("The browser cache exceeds the supported directory depth".into());
        }
        let metadata = fs::symlink_metadata(&path)
            .map_err(|error| format!("A browser cache entry could not be inspected: {error}"))?;
        let file_type = metadata.file_type();
        if file_type.is_symlink() {
            return Err("The browser cache contains a symbolic link".into());
        }
        if metadata.is_file() {
            continue;
        }
        if !metadata.is_dir() {
            return Err("The browser cache contains an unsupported filesystem object".into());
        }
        let entries = fs::read_dir(&path)
            .map_err(|error| format!("A browser cache directory could not be listed: {error}"))?;
        for entry in entries {
            let entry = entry
                .map_err(|error| format!("A browser cache listing was incomplete: {error}"))?;
            seen += 1;
            if seen > MAX_STORE_ENTRIES {
                return Err("The browser cache exceeds the supported entry limit".into());
            }
            stack.push((entry.path(), depth + 1));
        }
    }
    Ok(())
}
