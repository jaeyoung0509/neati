//! Which running process a Keep Awake rule means: the chosen application, a
//! known agent, or the person's own name pattern.

use super::*;

impl KeepAwakeManager {
    pub(super) fn process_matches_patterns(
        proc: &sysinfo::Process,
        lower_patterns: &[String],
    ) -> bool {
        if lower_patterns.is_empty() {
            return false;
        }
        let name = proc.name().to_string_lossy().to_lowercase();
        let exe = proc.exe().map(|p| p.to_string_lossy().to_lowercase());
        let cmd = proc
            .cmd()
            .iter()
            .map(|s| s.to_string_lossy().to_lowercase())
            .collect::<Vec<_>>()
            .join(" ");
        Self::matches_strings(&name, exe.as_deref(), &cmd, lower_patterns)
    }

    pub(super) fn process_matches_application(
        proc: &sysinfo::Process,
        application: &ApplicationIdentity,
    ) -> bool {
        proc.exe().is_some_and(|executable| {
            Self::application_executable_path_matches(application, executable)
        })
    }

    pub(super) fn application_identity_is_available(application: &ApplicationIdentity) -> bool {
        if !application.is_structurally_valid() {
            return false;
        }

        let selected = Path::new(&application.path);
        if selected.is_file()
            || selected
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("exe"))
        {
            return selected.is_file();
        }

        selected.is_dir()
            && selected
                .join("Contents")
                .join("MacOS")
                .join(&application.executable_name)
                .is_file()
    }

    pub(super) fn process_matches_agent(proc: &sysinfo::Process, agent: AwakeAgentId) -> bool {
        let cmd: Vec<String> = proc
            .cmd()
            .iter()
            .map(|argument| argument.to_string_lossy().to_string())
            .collect();
        Self::process_identity_matches_agent(
            &proc.name().to_string_lossy(),
            proc.exe(),
            &cmd,
            agent,
        )
    }

    /// Pure matching over the fields that identify a process, so the
    /// executable-alias and hosted-runtime-marker namespaces can be tested
    /// without a live `sysinfo` process.
    pub(super) fn process_identity_matches_agent(
        process_name: &str,
        executable: Option<&Path>,
        cmd: &[String],
        agent: AwakeAgentId,
    ) -> bool {
        let executables = crate::agent_activity::adapters::executable_aliases(agent.adapter_id());
        let markers = crate::agent_activity::adapters::command_markers(agent.adapter_id());
        if executables.is_empty() && markers.is_empty() {
            return false;
        }

        // Direct installation: the process itself is the CLI. Only the
        // executable namespace participates here.
        if executables
            .iter()
            .any(|alias| Self::matches_executable_alias(process_name, alias))
        {
            return true;
        }
        if executable.is_some_and(|path| {
            let value = path.to_string_lossy();
            executables
                .iter()
                .any(|alias| Self::matches_executable_alias(&value, alias))
        }) {
            return true;
        }

        // A CLI hosted by a generic runtime (npm-installed under node/bun) is
        // recognized only through its package marker, never through the bare
        // executable alias, so `node C:\dev\claude\server.js` stays unknown.
        if markers.is_empty() || !Self::is_generic_runtime_host(process_name, executable) {
            return false;
        }
        markers
            .iter()
            .any(|marker| crate::dev_ports::classifier::argv_mentions_tool(cmd, marker))
    }

    pub(super) fn is_generic_runtime_host(process_name: &str, executable: Option<&Path>) -> bool {
        if Self::matches_executable_alias(process_name, "node")
            || Self::matches_executable_alias(process_name, "bun")
        {
            return true;
        }
        executable.is_some_and(|path| {
            let value = path.to_string_lossy();
            Self::matches_executable_alias(&value, "node")
                || Self::matches_executable_alias(&value, "bun")
        })
    }

    pub(crate) fn application_executable_path_matches(
        application: &ApplicationIdentity,
        executable: &Path,
    ) -> bool {
        let selected = Path::new(&application.path);
        if selected.is_file()
            || selected
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("exe"))
        {
            return Self::paths_equal(selected, executable);
        }

        // macOS application bundles expose the CFBundleExecutable under this
        // exact directory. The basename check prevents a different helper in
        // the same bundle from satisfying the rule.
        let expected = selected
            .join("Contents")
            .join("MacOS")
            .join(&application.executable_name);
        Self::paths_equal(&expected, executable)
    }

    pub(super) fn paths_equal(left: &Path, right: &Path) -> bool {
        // The shared flavor-parameterized rule, so Keep Awake matching cannot
        // drift from the rest of the tree and the Windows semantics are
        // covered by `platform::path_algebra` on every runner.
        neati_platform::path_algebra::equal(
            &left.to_string_lossy(),
            &right.to_string_lossy(),
            neati_platform::path_algebra::PathFlavor::current(),
        )
    }

    pub(super) fn matches_executable_alias(value: &str, alias: &str) -> bool {
        let basename = value
            .trim_matches(|character| character == '"' || character == '\'')
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or_default();
        let basename = neati_core::text::without_suffix(basename, ".exe").unwrap_or(basename);
        if basename.eq_ignore_ascii_case(alias) {
            return true;
        }
        for ext in [".js", ".mjs", ".cjs"] {
            if neati_core::text::without_suffix(basename, ext)
                .is_some_and(|stem| stem.eq_ignore_ascii_case(alias))
            {
                return true;
            }
        }
        false
    }

    pub(super) fn matches_strings(
        name_lower: &str,
        exe_lower: Option<&str>,
        cmd_lower: &str,
        lower_patterns: &[String],
    ) -> bool {
        if lower_patterns.is_empty() {
            return false;
        }
        if lower_patterns.iter().any(|pat| name_lower.contains(pat)) {
            return true;
        }
        if let Some(exe) = exe_lower {
            if lower_patterns.iter().any(|pat| exe.contains(pat)) {
                return true;
            }
        }
        !cmd_lower.is_empty() && lower_patterns.iter().any(|pat| cmd_lower.contains(pat))
    }
}
