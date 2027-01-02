//! Which running process a Keep Awake rule means: the chosen application, a
//! known agent, or the person's own name pattern.

use super::*;
use crate::agent_activity::adapters;

fn command_of(proc: &sysinfo::Process) -> Vec<String> {
    proc.cmd()
        .iter()
        .map(|argument| argument.to_string_lossy().into_owned())
        .collect()
}

/// Warp's own program is called `stable`, so the app around it says whose it is.
fn is_main_program_of(program: &Path, app: &str) -> bool {
    crate::process_list::outermost_app(program).is_some_and(|bundle| {
        program.parent() == Some(&bundle.join("Contents").join("MacOS"))
            && bundle
                .file_stem()
                .is_some_and(|name| name.eq_ignore_ascii_case(app))
    })
}

impl KeepAwakeManager {
    /// Whether this process can say that somebody uses an app or an agent. What
    /// an agent keeps running for others cannot, nor can what neati started.
    pub(super) fn says_something(system: &sysinfo::System, process: &sysinfo::Process) -> bool {
        !process
            .exe()
            .is_some_and(|executable| adapters::only_waits(executable, process.cmd()))
            && !crate::process_list::is_started_by_neati(system, process)
    }

    /// The names in `claude|codex`, as they are compared.
    pub(super) fn names_in(pattern: &str) -> Vec<String> {
        pattern
            .split('|')
            .map(|word| word.trim().to_lowercase())
            .filter(|word| !word.is_empty())
            .collect()
    }

    /// Whether a rule that looks for one of these means this process: as the
    /// whole name of a program, or as any part of its name, path or command.
    pub(super) fn process_is_meant(
        process: &sysinfo::Process,
        wanted: &[String],
        whole_names: bool,
    ) -> bool {
        match whole_names {
            true => wanted
                .iter()
                .any(|name| Self::process_is_named(process, name)),
            false => Self::process_matches_patterns(process, wanted),
        }
    }

    fn process_matches_patterns(proc: &sysinfo::Process, lower_patterns: &[String]) -> bool {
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

    /// Whether a process is the program that a rule neati came with names: that
    /// program, the app around it, or the script node or bun runs. Parts of a
    /// name or of a path are not it: `omp` is inside many words, and `.claude`
    /// holds whole projects.
    fn process_is_named(proc: &sysinfo::Process, name: &str) -> bool {
        let process_name = proc.name().to_string_lossy();
        let started_as = proc.cmd().first().map(|word| word.to_string_lossy());
        let executable = proc.exe();
        Self::program_is_named(&process_name, started_as.as_deref(), executable, name)
            || (Self::is_generic_runtime_host(&process_name, executable)
                && Self::script_is_named(&command_of(proc), name))
    }

    /// `started_as` is the name of the link, where a program was started through one.
    pub(super) fn program_is_named(
        process_name: &str,
        started_as: Option<&str>,
        executable: Option<&Path>,
        name: &str,
    ) -> bool {
        let named = |value: &str| {
            Self::matches_executable_alias(value, name)
                || (name == "terminal" && Self::matches_executable_alias(value, "WindowsTerminal"))
        };
        named(process_name)
            || started_as.is_some_and(named)
            || executable.is_some_and(|path| {
                named(&path.to_string_lossy())
                    || (name == "claude" && adapters::is_versioned_claude(path))
                    || is_main_program_of(path, name)
            })
    }

    pub(super) fn script_is_named(command: &[String], name: &str) -> bool {
        adapters::script_of(command)
            .is_some_and(|script| Self::matches_executable_alias(script, name))
            || adapters::ADAPTERS
                .iter()
                .filter(|adapter| adapter.executables.contains(&name))
                .flat_map(|adapter| adapter.command_markers)
                .any(|marker| crate::dev_ports::classifier::argv_mentions_tool(command, marker))
    }

    pub(super) fn process_matches_application(
        proc: &sysinfo::Process,
        application: &ApplicationIdentity,
    ) -> bool {
        proc.exe().is_some_and(|executable| {
            Self::application_executable_path_matches(application, executable)
        })
    }

    /// The application under the path its process has. macOS keeps Safari
    /// elsewhere and has only a link to it in `/Applications`.
    pub(super) fn behind_a_link(application: &ApplicationIdentity) -> ApplicationIdentity {
        let mut application = application.clone();
        // Windows would answer with another form of the same path.
        if !cfg!(windows) {
            if let Ok(path) = std::fs::canonicalize(&application.path) {
                application.path = path.to_string_lossy().into_owned();
            }
        }
        application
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
        Self::process_identity_matches_agent(
            &proc.name().to_string_lossy(),
            proc.exe(),
            &command_of(proc),
            agent,
        )
    }

    /// Pure matching over the fields that identify a process, so it can be
    /// tested without a live `sysinfo` process.
    pub(super) fn process_identity_matches_agent(
        process_name: &str,
        executable: Option<&Path>,
        cmd: &[String],
        agent: AwakeAgentId,
    ) -> bool {
        let executables = adapters::executable_aliases(agent.adapter_id());
        // Direct installation: the process itself is the CLI.
        let is_cli = |value: &str| {
            executables
                .iter()
                .any(|alias| Self::is_agent_program(value, alias))
        };
        if is_cli(process_name)
            || executable.is_some_and(|path| {
                is_cli(&path.to_string_lossy())
                    || (agent == AwakeAgentId::Claude && adapters::is_versioned_claude(path))
            })
        {
            return true;
        }

        // A CLI that node or bun runs is known only by its package or by the
        // name of its script, never by a folder, so
        // `node C:\dev\claude\server.js` stays unknown.
        Self::is_generic_runtime_host(process_name, executable)
            && executables
                .iter()
                .any(|alias| Self::script_is_named(cmd, alias))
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

    /// On a Mac only a capital letter tells the app `Claude` from the agent
    /// `claude`, and an open window is no agent at work. Windows knows no such
    /// difference.
    fn is_agent_program(value: &str, alias: &str) -> bool {
        let on_windows =
            value.contains('\\') || neati_core::text::without_suffix(value, ".exe").is_some();
        Self::matches_executable_alias(value, alias)
            && (on_windows
                || value
                    .rsplit('/')
                    .next()
                    .is_some_and(|name| name.starts_with(alias)))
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
