//! The applications running right now, and which cache each one owns.

use super::*;

/// Match a trusted executable's bundle to a cache namespace. This does not
/// authorize termination; the memory lease boundary still validates the process.
pub(crate) fn executable_owns_namespace(executable: &Path, namespace: &str) -> bool {
    #[cfg(target_os = "macos")]
    {
        let Some(bundle) = app_bundle_of(executable) else {
            return false;
        };
        let metadata = read_bundle_metadata(bundle).metadata;
        metadata.bundle_id.is_some_and(|id| {
            namespace == id
                || namespace
                    .strip_prefix(&id)
                    .is_some_and(|suffix| suffix.starts_with('.'))
        }) || bundle
            .file_stem()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.eq_ignore_ascii_case(namespace))
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (executable, namespace);
        false
    }
}

/// The bundle identifiers of the applications that are running right now.
///
/// A cleanup scan needs to know whether the application that owns a cache
/// namespace is using it: removing a cache out from under a running
/// application is a race the user did not ask for. The answer comes from the
/// process table rather than from the application inventory — a process whose
/// executable lives inside a `.app` bundle is running that bundle, so the
/// probe costs one process-table pass and one `Info.plist` read per running
/// bundle, and it needs no per-application rule and no inventory walk.
#[derive(Debug, Clone, Default)]
pub struct RunningApplications {
    pub(super) bundle_ids: Vec<String>,
    pub(super) bundle_names: Vec<String>,
    pub(super) bundle_state_known: bool,
    pub(super) process_names: Vec<String>,
    pub(super) process_state_known: bool,
    pub(super) gradle_running: bool,
    pub(super) gradle_state_known: bool,
    pub(super) python_commands_known: bool,
    pub(super) open_files: Option<std::sync::Arc<dyn neati_platform::open_files::OpenFileProbe>>,
    /// Verdicts one scan observed in batches (#493). A fresh `probe()` starts
    /// empty, so planning and execution keep their own single-unit checks.
    pub(super) prefetched_open_files: std::sync::Arc<
        std::sync::Mutex<
            std::collections::HashMap<PathBuf, neati_platform::open_files::OpenFileState>,
        >,
    >,
}

impl RunningApplications {
    pub fn with_open_file_probe(
        mut self,
        probe: std::sync::Arc<dyn neati_platform::open_files::OpenFileProbe>,
    ) -> Self {
        self.open_files = Some(probe);
        self
    }

    /// Observes the open-file state of many units at once and keeps the
    /// verdicts for this scan, so each unit's later check reads its own
    /// verdict instead of starting another lsof (#493).
    pub fn prefetch_open_files(&self, paths: &[PathBuf], is_cancelled: &dyn Fn() -> bool) {
        let mut missing: Vec<PathBuf> = {
            let known = self
                .prefetched_open_files
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            paths
                .iter()
                .filter(|path| !known.contains_key(*path))
                .cloned()
                .collect()
        };
        missing.sort();
        missing.dedup();
        if missing.is_empty() {
            return;
        }
        let states: Vec<_> = match &self.open_files {
            Some(probe) => {
                // Stop is honoured between units: no later probe starts.
                let mut states = Vec::new();
                for path in &missing {
                    if is_cancelled() {
                        break;
                    }
                    states.push(probe.observe(path));
                }
                states
            }
            None => neati_platform::open_files::observe_open_files_batch(&missing, is_cancelled),
        };
        if is_cancelled() {
            // A cancelled batch proves nothing worth keeping.
            return;
        }
        self.prefetched_open_files
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .extend(missing.into_iter().zip(states));
    }

    fn open_file_state(
        &self,
        path: &Path,
        is_cancelled: &dyn Fn() -> bool,
    ) -> neati_platform::open_files::OpenFileState {
        if let Some(state) = self
            .prefetched_open_files
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get(path)
        {
            return *state;
        }
        self.open_files.as_ref().map_or_else(
            || neati_platform::open_files::observe_open_files_with_cancellation(path, is_cancelled),
            |probe| probe.observe(path),
        )
    }

    /// Asks the process table which application bundles are in use.
    ///
    /// Process names guard catalogued caches on every desktop platform;
    /// bundle identifiers additionally identify macOS cache namespaces.
    pub fn probe() -> Self {
        let system = crate::process_list::read(crate::process_list::Detail::CommandLine);
        let mut observed = Self::from_process_names(
            system
                .processes()
                .values()
                .map(|process| process.name().to_string_lossy().into_owned()),
        );
        observed.gradle_state_known = true;
        observed.python_commands_known = true;
        for process in system.processes().values() {
            if process.name().to_string_lossy().starts_with("python") && process.cmd().is_empty() {
                observed.python_commands_known = false;
            }
            let args = process
                .cmd()
                .iter()
                .map(|part| part.to_string_lossy().into_owned())
                .collect::<Vec<_>>();
            if args.iter().take(3).any(|arg| {
                Path::new(arg)
                    .file_name()
                    .and_then(|v| v.to_str())
                    .is_some_and(|name| matches!(name, "conda" | "conda.exe"))
            }) || args
                .windows(2)
                .any(|pair| pair[0] == "-m" && pair[1] == "conda")
            {
                observed.process_names.push("conda".into());
            }
            observed.observe_gradle_command(
                &process.name().to_string_lossy(),
                &process
                    .cmd()
                    .iter()
                    .map(|part| part.to_string_lossy().into_owned())
                    .collect::<Vec<_>>(),
            );
        }
        #[cfg(target_os = "macos")]
        let observed = {
            let mut observed = observed;
            for process in system.processes().values() {
                let Some(executable) = process.exe() else {
                    continue;
                };
                let Some(bundle) = app_bundle_of(executable) else {
                    continue;
                };
                observed.observe_bundle(bundle, executable, Path::new("/System/Library"));
            }
            observed.bundle_ids.sort();
            observed.bundle_ids.dedup();
            observed
        };
        observed
    }

    /// Flat system executable containers have no bundle identity to read. Keep
    /// their process-name guard without treating an absent bundle layout as an
    /// unreadable application. Real application metadata failures stay unknown.
    #[cfg(any(target_os = "macos", all(test, not(target_os = "windows"))))]
    pub(super) fn observe_bundle(
        &mut self,
        bundle: &Path,
        executable: &Path,
        system_library: &Path,
    ) {
        if let Some(name) = bundle.file_stem().and_then(|name| name.to_str()) {
            self.bundle_names.push(name.to_string());
        }
        let definitely_absent = |path: &Path| {
            fs::symlink_metadata(path)
                .is_err_and(|error| error.kind() == std::io::ErrorKind::NotFound)
        };
        if bundle.starts_with(system_library)
            && executable.parent() == Some(bundle)
            && definitely_absent(&bundle.join("Contents"))
            && definitely_absent(&bundle.join("Info.plist"))
        {
            return;
        }
        let observation = read_bundle_metadata(bundle);
        self.bundle_state_known &= observation.incomplete_reason.is_none();
        let metadata = observation.metadata;
        if let Some(name) = metadata.display_name {
            self.bundle_names.push(name);
        }
        if let Some(identifier) = metadata
            .bundle_id
            .filter(|identifier| !identifier.is_empty())
        {
            self.bundle_ids.push(identifier.to_ascii_lowercase());
        }
    }

    /// An empty process table is unknown, not evidence of an idle machine.
    pub fn from_process_names(names: impl IntoIterator<Item = String>) -> Self {
        let process_names = names
            .into_iter()
            .filter(|name| !name.is_empty())
            .collect::<Vec<_>>();
        Self {
            gradle_state_known: !process_names.iter().any(|name| is_java(name)),
            open_files: None,
            prefetched_open_files: Default::default(),
            gradle_running: false,
            python_commands_known: !process_names.iter().any(|name| name.starts_with("python")),
            process_state_known: !process_names.is_empty(),
            process_names,
            bundle_ids: Vec::new(),
            bundle_names: Vec::new(),
            bundle_state_known: true,
        }
    }

    /// States the running bundles. The production probe is the process table;
    /// a test states what it wants the scan to see.
    pub fn from_ids(ids: impl IntoIterator<Item = String>) -> Self {
        let mut bundle_ids: Vec<String> = ids
            .into_iter()
            .map(|identifier| identifier.to_ascii_lowercase())
            .filter(|identifier| !identifier.is_empty())
            .collect();
        bundle_ids.sort();
        bundle_ids.dedup();
        Self {
            bundle_ids,
            bundle_names: Vec::new(),
            bundle_state_known: true,
            process_names: Vec::new(),
            process_state_known: false,
            open_files: None,
            prefetched_open_files: Default::default(),
            gradle_running: false,
            gradle_state_known: false,
            python_commands_known: false,
        }
    }

    pub(super) fn observe_gradle_command(&mut self, name: &str, args: &[String]) {
        if !is_java(name) {
            return;
        }
        if args.is_empty() {
            self.gradle_state_known = false;
            return;
        }
        self.gradle_running |= args.iter().any(|arg| {
            matches!(
                arg.as_str(),
                "org.gradle.launcher.daemon.bootstrap.GradleDaemon"
                    | "org.gradle.launcher.GradleMain"
                    | "org.gradle.wrapper.GradleWrapperMain"
                    | "worker.org.gradle.process.internal.worker.GradleWorkerMain"
            )
        });
    }

    /// Matches a guarded cache owner against the same process snapshot used
    /// for app-bundle ownership; an unreadable table never means idle.
    pub fn running_executables(
        &self,
        policy: &neati_core::domain::cleanup::RunningProcessPolicy,
    ) -> Option<Vec<String>> {
        self.running_executables_with_cancellation(policy, &|| false)
    }

    /// A scan may stop a read-only probe; an interrupted observation is unknown,
    /// while ordinary callers retain the fresh uncancelled path above.
    pub fn running_executables_with_cancellation(
        &self,
        policy: &neati_core::domain::cleanup::RunningProcessPolicy,
        is_cancelled: &dyn Fn() -> bool,
    ) -> Option<Vec<String>> {
        if policy.is_empty() {
            return Some(Vec::new());
        }
        if is_cancelled() {
            return None;
        }
        if !self.process_state_known {
            return None;
        }
        if policy.guards_gradle() && !self.gradle_state_known {
            return None;
        }
        if policy.matches("conda") && !self.python_commands_known {
            return None;
        }
        let mut names: Vec<String> = self
            .process_names
            .iter()
            .filter(|name| policy.matches(name))
            .cloned()
            .collect();
        if policy.guards_gradle() && self.gradle_running {
            names.push("Gradle".into());
        }
        if let Some(owner) = policy.cache_owner() {
            if self.owner_of(owner).is_some()
                || self
                    .bundle_names
                    .iter()
                    .any(|name| name.eq_ignore_ascii_case(owner))
            {
                names.push(owner.to_string());
            }
            // Reverse-DNS namespaces commonly end in their daemon executable.
            // Exact token equality avoids matching parsecd against parsecd-helper.
            let leaf = owner.rsplit('.').next().unwrap_or(owner);
            names.extend(
                self.process_names
                    .iter()
                    .filter(|name| {
                        name.eq_ignore_ascii_case(owner) || name.eq_ignore_ascii_case(leaf)
                    })
                    .cloned(),
            );
        }
        if policy.cache_owner().is_some() && names.is_empty() && !self.bundle_state_known {
            return None;
        }
        if let Some(path) = policy.open_file_path().filter(|_| names.is_empty()) {
            match self.open_file_state(path, is_cancelled) {
                neati_platform::open_files::OpenFileState::Idle => {}
                neati_platform::open_files::OpenFileState::InUse => {
                    names.push("An application using this cache".into())
                }
                neati_platform::open_files::OpenFileState::Unknown => return None,
            }
        }
        names.sort();
        names.dedup();
        Some(names)
    }

    /// The running application that owns a cache namespace, if any.
    ///
    /// A namespace belongs to a bundle when it is that bundle's identifier or
    /// one of its children (`com.example.app`, `com.example.app.helper`), which
    /// is how applications name their per-process caches.
    pub fn owner_of(&self, namespace: &str) -> Option<&str> {
        let namespace = namespace.to_ascii_lowercase();
        self.bundle_ids
            .iter()
            .find(|identifier| {
                namespace == **identifier
                    || namespace
                        .strip_prefix(identifier.as_str())
                        .is_some_and(|suffix| suffix.starts_with('.'))
            })
            .map(String::as_str)
    }

    pub fn is_empty(&self) -> bool {
        self.bundle_ids.is_empty()
    }
}

pub(super) fn is_java(name: &str) -> bool {
    ["java", "java.exe", "javaw", "javaw.exe"]
        .iter()
        .any(|expected| name.eq_ignore_ascii_case(expected))
}

impl neati_core::domain::cleanup::RunningProcessProbe for RunningApplications {
    fn running(
        &self,
        guard: &neati_core::domain::cleanup::RunningProcessPolicy,
    ) -> Option<Vec<String>> {
        self.running_executables(guard)
    }
}
