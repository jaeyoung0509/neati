use crate::models::{AgentAdapterHealth, AgentAdapterState, AgentEvidence};
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AgentToolAdapter {
    pub id: &'static str,
    pub display_name: &'static str,
    pub executables: &'static [&'static str],
    /// Package or path segments that identify the CLI when the host process is
    /// a generic runtime (for example `node.exe` running an npm-installed CLI).
    pub command_markers: &'static [&'static str],
    pub integration_available: bool,
}

pub const ADAPTERS: &[AgentToolAdapter] = &[
    AgentToolAdapter {
        id: "antigravity",
        display_name: "Antigravity",
        executables: &["agy", "antigravity"],
        command_markers: &[],
        integration_available: false,
    },
    AgentToolAdapter {
        id: "gemini",
        display_name: "Gemini CLI (legacy / enterprise)",
        executables: &["gemini"],
        command_markers: &["gemini-cli"],
        integration_available: false,
    },
    AgentToolAdapter {
        id: "codex",
        display_name: "Codex CLI",
        executables: &["codex"],
        command_markers: &[],
        integration_available: false,
    },
    AgentToolAdapter {
        id: "claude",
        display_name: "Claude Code",
        executables: &["claude"],
        command_markers: &["claude-code"],
        integration_available: false,
    },
    AgentToolAdapter {
        id: "cursor",
        display_name: "Cursor Agent CLI",
        executables: &["cursor-agent"],
        command_markers: &[],
        integration_available: false,
    },
    AgentToolAdapter {
        id: "grok",
        display_name: "Grok Build",
        executables: &["grok"],
        command_markers: &[],
        integration_available: false,
    },
    AgentToolAdapter {
        id: "copilot",
        display_name: "GitHub Copilot CLI",
        executables: &["copilot"],
        command_markers: &[],
        integration_available: false,
    },
    AgentToolAdapter {
        id: "opencode",
        display_name: "OpenCode",
        // Its npm package runs a file with a dot before the name.
        executables: &["opencode", "omp", ".opencode"],
        command_markers: &[],
        integration_available: false,
    },
];

/// Returns the canonical executable aliases for a known adapter. These match
/// the process executable or process name only; they must never be used to
/// scan command-line arguments, because a project folder named `claude` would
/// otherwise be mistaken for Claude Code.
pub fn executable_aliases(adapter_id: &str) -> &'static [&'static str] {
    ADAPTERS
        .iter()
        .find(|adapter| adapter.id == adapter_id)
        .map_or(&[], |adapter| adapter.executables)
}

/// What node or bun runs: the first word that is no option, or the one after
/// `bun run`.
pub fn script_of(command: &[String]) -> Option<&str> {
    let mut words = command
        .iter()
        .skip(1)
        .map(String::as_str)
        .filter(|word| !word.starts_with('-'));
    words
        .next()
        .filter(|word| !matches!(*word, "run" | "x"))
        .or_else(|| words.next())
}

/// `…/claude/versions/1.2.3`: the native installer names the file of Claude
/// Code after its version, and only the link to it is called `claude`.
pub fn is_versioned_claude(executable: &Path) -> bool {
    let mut parts = executable.iter().rev();
    parts.next().is_some()
        && parts.next().is_some_and(|part| part == "versions")
        && parts.next().is_some_and(|part| part == "claude")
}

/// What an agent keeps running for somebody else, for days if need be, and what
/// so says nothing about the agent being used: the server Codex leaves behind
/// for whoever asks next, and the one of Claude Code that Chrome talks to.
pub fn only_waits(executable: &Path, command: &[impl AsRef<std::ffi::OsStr>]) -> bool {
    executable.iter().any(|part| part == "app-server-daemon")
        || command
            .iter()
            .any(|word| word.as_ref() == "--chrome-native-host")
}

pub fn adapter_for_executable(
    path: &Path,
    environment: &neati_platform::PlatformEnvironment,
) -> Option<&'static AgentToolAdapter> {
    adapter_for_executable_in_roots(
        path,
        environment.user_home().as_deref(),
        &windows_install_roots(),
    )
}

pub fn adapter_for_process(
    executable: &Path,
    cmd: &[String],
    environment: &neati_platform::PlatformEnvironment,
) -> Option<&'static AgentToolAdapter> {
    if let Some(adapter) = adapter_for_executable(executable, environment) {
        return Some(adapter);
    }
    let exe_name = executable
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default();
    // Windows-style fixtures keep backslashes when parsed on Unix hosts, so
    // take the last component for either separator.
    let exe_name = exe_name.rsplit(['/', '\\']).next().unwrap_or(exe_name);
    let exe_base = neati_core::text::without_suffix(exe_name, ".exe").unwrap_or(exe_name);
    if exe_base.eq_ignore_ascii_case("node") || exe_base.eq_ignore_ascii_case("bun") {
        // A generic runtime identifies the hosted CLI through its package
        // marker; the bare executable alias is deliberately excluded.
        for adapter in ADAPTERS {
            for marker in adapter.command_markers {
                if crate::dev_ports::classifier::argv_mentions_tool(cmd, marker) {
                    return Some(adapter);
                }
            }
        }
        // A shell starts the link that an installer made, and that link is
        // all the command line says then: `node /opt/homebrew/bin/codex`.
        return script_of(cmd)
            .and_then(|script| adapter_for_executable(Path::new(script), environment));
    }
    None
}

fn adapter_for_executable_in_roots(
    path: &Path,
    home: Option<&Path>,
    windows_roots: &[std::path::PathBuf],
) -> Option<&'static AgentToolAdapter> {
    let path = InstallPath::parse(path)?;
    if !path.is_trusted(home, windows_roots) {
        return None;
    }
    let versioned_claude = is_versioned_claude(Path::new(&path.normalized));
    ADAPTERS.iter().find(|adapter| {
        (versioned_claude && adapter.id == "claude")
            || adapter
                .executables
                .iter()
                .any(|name| path.matches_executable(name))
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PathStyle {
    Unix,
    Windows,
}

/// A lexically validated install path. This does not grant process ownership:
/// callers still verify the process SID/UID, start time, and executable identity.
struct InstallPath {
    style: PathStyle,
    normalized: String,
}

impl InstallPath {
    fn parse(path: &Path) -> Option<Self> {
        let raw = path.to_str()?;
        let style = match raw.as_bytes() {
            [drive, b':', b'/' | b'\\', ..] if drive.is_ascii_alphabetic() => PathStyle::Windows,
            [b'\\', b'\\', ..] | [b'/', b'/', ..] => PathStyle::Windows,
            [b'/', ..] => PathStyle::Unix,
            _ => return None,
        };
        let normalized = match style {
            PathStyle::Unix => raw.to_owned(),
            PathStyle::Windows => {
                let normalized = raw.replace('\\', "/").to_ascii_lowercase();
                match normalized.strip_prefix("//?/") {
                    Some(rest) => match rest.strip_prefix("unc/") {
                        Some(unc) => format!("//{unc}"),
                        None if matches!(rest.as_bytes(),
                            [drive, b':', b'/', ..] if drive.is_ascii_alphabetic()) =>
                        {
                            rest.to_owned()
                        }
                        None => return None,
                    },
                    None if normalized.starts_with("//./") => return None,
                    None => normalized,
                }
            }
        };
        if normalized.split('/').any(|part| part == "..") {
            return None;
        }
        if style == PathStyle::Windows
            && (normalized
                .split('/')
                .any(|part| part.ends_with('.') || part.ends_with(' '))
                || normalized.rfind(':').is_some_and(|index| index != 1))
        {
            return None;
        }
        Some(Self {
            style,
            normalized: normalized.trim_end_matches('/').to_owned(),
        })
    }

    fn matches_executable(&self, expected: &str) -> bool {
        let Some(name) = self.normalized.rsplit('/').next() else {
            return false;
        };
        // On a Mac too: the npm package of Claude Code runs `claude.exe`.
        name.strip_suffix(".exe").unwrap_or(name) == expected
    }

    fn is_trusted(&self, home: Option<&Path>, windows_roots: &[std::path::PathBuf]) -> bool {
        let system_match = match self.style {
            PathStyle::Unix => UNIX_SYSTEM_ROOTS
                .iter()
                .any(|root| self.below(root).is_some_and(is_install_descendant)),
            PathStyle::Windows => windows_roots
                .iter()
                .filter_map(|root| Self::parse(root))
                .any(|root| {
                    self.below(&root.normalized)
                        .is_some_and(is_install_descendant)
                }),
        };
        if system_match {
            return true;
        }

        let Some(home) = home
            .and_then(Self::parse)
            .filter(|home| home.style == self.style)
        else {
            return false;
        };
        let Some(relative) = self.below(&home.normalized) else {
            return false;
        };
        let roots = match self.style {
            PathStyle::Unix => UNIX_USER_ROOTS,
            PathStyle::Windows => WINDOWS_USER_ROOTS,
        };
        roots.iter().any(|root| {
            relative
                .strip_prefix(root)
                .and_then(|tail| tail.strip_prefix('/'))
                .is_some_and(is_install_descendant)
        })
    }

    fn below<'a>(&'a self, root: &str) -> Option<&'a str> {
        self.normalized.strip_prefix(root)?.strip_prefix('/')
    }
}

fn is_install_descendant(relative: &str) -> bool {
    !relative.is_empty()
        && !relative.split('/').any(|part| {
            ["downloads", "desktop", "temp", "tmp"]
                .iter()
                .any(|denied| part.eq_ignore_ascii_case(denied))
        })
}

/// Scoop and Program Files roots on Windows.
///
/// These are facts of the machine that runs the process (they come from its own
/// environment variables), so they stay host-derived; the profile that is
/// searched comes from the description.
fn windows_install_roots() -> Vec<std::path::PathBuf> {
    #[cfg(windows)]
    {
        use neati_platform::PlatformPathsProvider;
        let paths = neati_platform::NativePlatformPaths::new();
        paths
            .application_roots()
            .into_iter()
            .chain(paths.program_data().map(|root| root.join("scoop/shims")))
            .collect()
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

const UNIX_SYSTEM_ROOTS: &[&str] = &[
    "/usr/bin",
    "/usr/local/bin",
    "/opt/homebrew/bin",
    // A `bin` folder often holds only links. A shell starts the link, another
    // program often the file behind it, and the process has the path that was
    // started. This is where Homebrew and npm keep those files.
    "/usr/local/Caskroom",
    "/usr/local/Cellar",
    "/usr/local/lib/node_modules",
    "/opt/homebrew/Caskroom",
    "/opt/homebrew/Cellar",
    "/opt/homebrew/lib/node_modules",
    "/nix/store",
    "/run/current-system/sw/bin",
    "/Applications",
];
const UNIX_USER_ROOTS: &[&str] = &[
    ".local/bin",
    ".local/lib/node_modules",
    ".local/share/claude/versions",
    ".local/share/fnm",
    ".local/share/mise/installs",
    ".local/state/fnm_multishells",
    ".npm-global/bin",
    ".npm-global/lib/node_modules",
    ".cargo/bin",
    ".bun/bin",
    ".bun/install/global",
    ".volta/bin",
    ".volta/tools/image/packages",
    ".codex/packages/standalone",
    ".opencode/bin",
    ".asdf/installs",
    ".nvm/versions",
    "Library/pnpm",
    "Library/Application Support",
];
const WINDOWS_USER_ROOTS: &[&str] = &[
    ".local/bin",
    ".local/share/claude/versions",
    ".cargo/bin",
    ".bun/bin",
    ".volta/bin",
    "appdata/local/programs",
    "appdata/roaming/npm",
    "appdata/local/npm",
    "appdata/local/pnpm",
    "appdata/local/yarn/bin",
    "appdata/roaming/nvm",
    "scoop/shims",
    "scoop/apps",
];

pub fn health_with_integrations(
    observed_ids: &std::collections::HashSet<&str>,
    active_integrations: &std::collections::HashSet<&str>,
    environment: &neati_platform::PlatformEnvironment,
) -> Vec<AgentAdapterHealth> {
    ADAPTERS
        .iter()
        .map(|adapter| {
            let observed = observed_ids.contains(adapter.id);
            let integration_active = active_integrations.contains(adapter.id);
            let installed = observed
                || adapter
                    .executables
                    .iter()
                    .any(|executable| crate::tooling::resolve_with(executable, environment).is_some());
            let state = if integration_active {
                AgentAdapterState::Connected
            } else if installed && adapter.integration_available {
                AgentAdapterState::IntegrationAvailable
            } else if installed {
                AgentAdapterState::ProcessOnly
            } else {
                AgentAdapterState::NotInstalled
            };
            let evidence = if integration_active {
                Some(AgentEvidence::VendorEvent)
            } else if observed {
                Some(AgentEvidence::ProcessObserved)
            } else {
                None
            };
            let message = match (state, observed) {
                (AgentAdapterState::Connected, _) => {
                    format!("{} · verified local integration active.", adapter.display_name)
                }
                (AgentAdapterState::IntegrationAvailable, true) => {
                    "Process observed · detailed local integration is available but not enabled.".to_string()
                }
                (AgentAdapterState::ProcessOnly, true) => {
                    if adapter.id == "gemini" {
                        "Process observed · legacy/enterprise fallback CLI. Transitioned to Antigravity CLI for individual accounts.".to_string()
                    } else {
                        "Process observed · detailed status unavailable.".to_string()
                    }
                }
                (AgentAdapterState::IntegrationAvailable, false) => {
                    "Installed · optional local integration is available; no active process observed.".to_string()
                }
                (AgentAdapterState::ProcessOnly, false) => {
                    if adapter.id == "gemini" {
                        "Installed · legacy/enterprise fallback CLI. Maintained for enterprise/API keys.".to_string()
                    } else {
                        "Installed · process-only observation; no active process observed.".to_string()
                    }
                }
                _ => "Not installed in a supported location.".to_string(),
            };
            AgentAdapterHealth {
                tool_id: adapter.id.to_string(),
                display_name: adapter.display_name.to_string(),
                state,
                evidence,
                message,
                installed_version: None,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn account_name_is_not_mistaken_for_a_temporary_install_directory() {
        let home = Some(Path::new("D:/Users/Temp"));
        assert!(adapter_for_executable_with_home(
            Path::new("D:/Users/Temp/.cargo/bin/codex.exe"),
            home
        )
        .is_some());
        assert!(adapter_for_executable_with_home(
            Path::new("D:/Users/Temp/.cargo/bin/tmp/codex.exe"),
            home
        )
        .is_none());
    }

    fn adapter_for_executable_with_home(
        path: &Path,
        home: Option<&Path>,
    ) -> Option<&'static AgentToolAdapter> {
        let roots = [
            "C:/Program Files",
            "C:/Program Files (x86)",
            "C:/ProgramData/scoop/shims",
        ]
        .map(std::path::PathBuf::from);
        adapter_for_executable_in_roots(path, home, &roots)
    }

    #[test]
    fn claude_code_from_its_own_installer_is_known_by_its_folder() {
        let home = Some(Path::new("/Users/someone"));
        let found = |path: &str| {
            adapter_for_executable_with_home(Path::new(path), home).map(|adapter| adapter.id)
        };
        assert_eq!(
            found("/Users/someone/.local/share/claude/versions/1.2.3"),
            Some("claude")
        );
        for other in [
            // Somebody else's home, a folder anyone can write to, and a file
            // further inside.
            "/Users/other/.local/share/claude/versions/1.2.3",
            "/tmp/claude/versions/1.2.3",
            "/Users/someone/.local/share/claude/versions/1.2.3/bin/tool",
            "/Users/someone/.local/share/codex/versions/1.2.3",
        ] {
            assert_eq!(found(other), None, "{other}");
        }
        assert_eq!(
            adapter_for_executable_with_home(
                Path::new(r"D:\Users\홍 길동\.local\share\claude\versions\1.2.3"),
                Some(Path::new("D:/Users/홍 길동"))
            )
            .map(|adapter| adapter.id),
            Some("claude")
        );
    }

    /// `/opt/homebrew/bin/claude` is a link. A process has the path of the link
    /// when a shell started it, and of the file when another program did.
    #[test]
    fn an_agent_is_known_by_its_link_and_by_the_file_behind_it() {
        let home = Some(Path::new("/Users/someone"));
        for (path, id) in [
            ("/opt/homebrew/bin/claude", "claude"),
            (
                "/opt/homebrew/lib/node_modules/@anthropic-ai/claude-code/bin/claude.exe",
                "claude",
            ),
            ("/Users/someone/.npm-global/bin/claude", "claude"),
            (
                "/Users/someone/.npm-global/lib/node_modules/opencode-ai/bin/.opencode",
                "opencode",
            ),
            (
                "/Users/someone/.local/state/fnm_multishells/12_34/bin/claude",
                "claude",
            ),
            ("/opt/homebrew/Caskroom/claude-code/1.2.3/claude", "claude"),
            ("/opt/homebrew/Caskroom/codex/1.2.3/bin/codex", "codex"),
            ("/usr/local/Cellar/opencode/1.2.3/bin/opencode", "opencode"),
            (
                "/opt/homebrew/lib/node_modules/@openai/codex/vendor/aarch64-apple-darwin/codex/codex",
                "codex",
            ),
            (
                "/Users/someone/.bun/install/global/node_modules/opencode-darwin-arm64/bin/opencode",
                "opencode",
            ),
            (
                "/Users/someone/.codex/packages/standalone/releases/1.2.3/bin/codex",
                "codex",
            ),
            ("/Users/someone/.opencode/bin/opencode", "opencode"),
        ] {
            assert_eq!(
                adapter_for_executable_with_home(Path::new(path), home).map(|adapter| adapter.id),
                Some(id),
                "{path}"
            );
        }
        for path in [
            "/opt/homebrew/Caskroom-evil/codex/1/codex",
            "/opt/homebrew/var/codex",
            // The server that Codex leaves behind is nobody's session.
            "/Users/someone/.codex/packages/app-server-daemon/releases/1.2.3/bin/codex",
        ] {
            assert!(
                adapter_for_executable_with_home(Path::new(path), home).is_none(),
                "{path}"
            );
        }
    }

    #[test]
    fn install_roots_reject_prefix_lookalikes_and_missing_home() {
        for path in [
            "/usr/local/bin-evil/codex",
            "/Applications-evil/codex",
            "C:/Program Files-evil/codex.exe",
            "D:/Users/홍 길동/.cargo/bin-evil/codex.exe",
            "D:/Users/홍 길동/AppData/Roaming/npm-evil/codex.exe",
            "/Program Files/codex.exe",
            "\\Program Files\\codex.exe",
        ] {
            assert!(
                adapter_for_executable_with_home(
                    Path::new(path),
                    Some(Path::new("D:/Users/홍 길동"))
                )
                .is_none(),
                "{path}"
            );
        }
        assert!(adapter_for_executable_with_home(
            Path::new("D:/Users/홍 길동/.cargo/bin/codex.exe"),
            None
        )
        .is_none());
    }

    #[test]
    fn windows_verbatim_and_case_variants_match_without_device_aliases() {
        let home = Some(Path::new("D:/Users/홍 길동"));
        assert_eq!(
            adapter_for_executable_with_home(
                Path::new(r"\\?\d:\USERS\홍 길동\.CARGO\BIN\CODEX.EXE"),
                home
            )
            .unwrap()
            .id,
            "codex"
        );
        for path in [
            r"\\.\D:\Users\홍 길동\.cargo\bin\codex.exe",
            r"D:\Users\홍 길동\.cargo\bin\codex.exe:stream",
        ] {
            assert!(adapter_for_executable_with_home(Path::new(path), home).is_none());
        }
    }

    /// The machine these adapter rules are asserted against: the host, because
    /// the fixtures below are the host's own install locations.
    fn test_environment() -> neati_platform::PlatformEnvironment {
        neati_platform::PlatformEnvironment::native()
    }

    #[cfg(unix)]
    #[test]
    fn exact_executable_match_rejects_substrings_and_cursor_app() {
        assert_eq!(
            adapter_for_executable(Path::new("/opt/homebrew/bin/codex"), &test_environment())
                .unwrap()
                .id,
            "codex"
        );
        assert!(
            adapter_for_executable(Path::new("/tmp/codex-helper"), &test_environment()).is_none()
        );
        assert!(adapter_for_executable(Path::new("/tmp/codex"), &test_environment()).is_none());
        assert!(adapter_for_executable(Path::new("codex"), &test_environment()).is_none());
        assert!(adapter_for_executable(
            Path::new("/Applications/Cursor.app/Contents/MacOS/Cursor"),
            &test_environment(),
        )
        .is_none());
        assert_eq!(
            adapter_for_executable(
                Path::new("/usr/local/bin/cursor-agent"),
                &test_environment()
            )
            .unwrap()
            .id,
            "cursor"
        );
    }

    #[test]
    fn node_hosted_cli_falls_back_to_command_line_matching() {
        let node = Path::new("C:\\Program Files\\nodejs\\node.exe");
        let claude_cmd = vec![
            "node".to_string(),
            "C:\\Users\\tester\\AppData\\Roaming\\npm\\node_modules\\@anthropic-ai\\claude-code\\cli.js"
                .to_string(),
        ];
        assert_eq!(
            adapter_for_process(node, &claude_cmd, &test_environment())
                .unwrap()
                .id,
            "claude"
        );

        let gemini_cmd = vec![
            "node".to_string(),
            "C:\\Users\\tester\\AppData\\Roaming\\npm\\node_modules\\@google\\gemini-cli\\dist\\index.js"
                .to_string(),
        ];
        assert_eq!(
            adapter_for_process(node, &gemini_cmd, &test_environment())
                .unwrap()
                .id,
            "gemini"
        );

        // A Node server without an agent CLI in its command line stays unknown.
        let plain_server = vec!["node".to_string(), "D:\\dev\\server.js".to_string()];
        assert!(adapter_for_process(node, &plain_server, &test_environment()).is_none());

        // Non-Node hosts never fall back to argument inspection.
        assert!(adapter_for_process(
            Path::new("C:\\tools\\python.exe"),
            &claude_cmd,
            &test_environment()
        )
        .is_none());
    }

    /// What a shell starts is the link, and node or bun gets that as its script.
    #[cfg(unix)]
    #[test]
    fn a_script_that_node_or_bun_runs_is_known_by_its_link() {
        let found = |command: &[&str]| {
            let words: Vec<String> = command.iter().map(|word| word.to_string()).collect();
            adapter_for_process(
                &Path::new("/opt/homebrew/bin").join(command[0]),
                &words,
                &test_environment(),
            )
            .map(|adapter| adapter.id)
        };
        assert_eq!(found(&["node", "/opt/homebrew/bin/codex"]), Some("codex"));
        assert_eq!(
            found(&["node", "--no-warnings", "/opt/homebrew/bin/gemini", "-p"]),
            Some("gemini")
        );
        assert_eq!(found(&["bun", "/usr/local/bin/omp"]), Some("opencode"));
        for other in [
            // A project, a folder anyone can write to, and only an input.
            &["node", "/Users/someone/project/claude"][..],
            &["node", "/tmp/codex"],
            &["node", "build.js", "/opt/homebrew/bin/codex"],
            &["node", "codex"],
            &["node"],
        ] {
            assert_eq!(found(other), None, "{other:?}");
        }
    }

    /// They run for days with the agent closed.
    #[test]
    fn what_an_agent_keeps_running_for_somebody_else_only_waits() {
        let server =
            Path::new("/Users/someone/.codex/packages/app-server-daemon/releases/1.2.3/bin/codex");
        assert!(only_waits(server, &["codex", "app-server"]));
        let claude = Path::new("/Users/someone/.local/share/claude/versions/1.2.3");
        assert!(only_waits(claude, &["claude", "--chrome-native-host"]));
        assert!(!only_waits(claude, &["claude", "--continue"]));
        assert!(!only_waits(
            Path::new("/opt/homebrew/bin/codex"),
            &["codex", "app-server"]
        ));
    }

    #[test]
    fn node_hosted_detection_never_matches_a_project_folder_name() {
        let node = Path::new("C:\\Program Files\\nodejs\\node.exe");
        for project in ["claude", "gemini", "codex", "opencode"] {
            let cmd = vec!["node".to_string(), format!("C:\\dev\\{project}\\server.js")];
            assert!(
                adapter_for_process(node, &cmd, &test_environment()).is_none(),
                "project folder {project} must not match an agent adapter"
            );
        }
    }

    #[test]
    fn command_line_fallback_keeps_exact_component_matching() {
        assert!(adapter_for_process(
            Path::new("/usr/local/bin/node"),
            &[
                "node".to_string(),
                "/opt/homebrew/lib/node_modules/claude-code-helper/server.js".to_string(),
            ],
            &test_environment()
        )
        .is_none());
        assert!(adapter_for_process(
            Path::new("/usr/local/bin/node"),
            &[
                "node".to_string(),
                "/opt/homebrew/lib/node_modules/gemini-cli-helper/server.js".to_string(),
            ],
            &test_environment()
        )
        .is_none());
    }

    #[test]
    fn executable_aliases_and_command_markers_stay_separate() {
        let command_markers = |id: &str| {
            ADAPTERS
                .iter()
                .find(|adapter| adapter.id == id)
                .unwrap()
                .command_markers
        };
        assert_eq!(executable_aliases("claude"), &["claude"]);
        assert_eq!(command_markers("claude"), &["claude-code"]);
        assert_eq!(executable_aliases("gemini"), &["gemini"]);
        assert_eq!(command_markers("gemini"), &["gemini-cli"]);
        assert_eq!(
            executable_aliases("opencode"),
            &["opencode", "omp", ".opencode"]
        );
        assert!(command_markers("opencode").is_empty());
    }

    #[test]
    fn test_windows_cli_recognition_korean_spaces() {
        let home = Path::new("D:\\Users\\홍 길동");

        assert_eq!(
            adapter_for_executable_with_home(
                Path::new("D:\\Users\\홍 길동\\.cargo\\bin\\codex.exe"),
                Some(home)
            )
            .unwrap()
            .id,
            "codex"
        );

        assert_eq!(
            adapter_for_executable_with_home(
                Path::new("D:\\Users\\홍 길동\\AppData\\Roaming\\npm\\claude.exe"),
                Some(home)
            )
            .unwrap()
            .id,
            "claude"
        );

        assert_eq!(
            adapter_for_executable_with_home(
                Path::new("D:\\Users\\홍 길동\\AppData\\Local\\Programs\\cursor\\cursor-agent.exe"),
                Some(home)
            )
            .unwrap()
            .id,
            "cursor"
        );

        assert_eq!(
            adapter_for_executable_with_home(
                Path::new("D:\\Users\\홍 길동\\scoop\\shims\\agy.exe"),
                Some(home)
            )
            .unwrap()
            .id,
            "antigravity"
        );
    }

    #[test]
    fn test_windows_cli_rejection_downloads_and_lookalikes() {
        let home = Path::new("D:\\Users\\홍 길동");

        // Reject downloads, desktop, and temp locations
        assert!(adapter_for_executable_with_home(
            Path::new("D:\\Users\\홍 길동\\Downloads\\codex.exe"),
            Some(home)
        )
        .is_none());

        assert!(adapter_for_executable_with_home(
            Path::new("D:\\Users\\홍 길동\\Desktop\\codex.exe"),
            Some(home)
        )
        .is_none());

        assert!(adapter_for_executable_with_home(
            Path::new("D:\\Users\\홍 길동\\AppData\\Local\\Temp\\codex.exe"),
            Some(home)
        )
        .is_none());

        // Reject lookalikes and substrings
        assert!(adapter_for_executable_with_home(
            Path::new("D:\\Users\\홍 길동\\.cargo\\bin\\codex-helper.exe"),
            Some(home)
        )
        .is_none());

        assert!(adapter_for_executable_with_home(
            Path::new("D:\\Users\\홍 길동\\.cargo\\bin\\mycodex.exe"),
            Some(home)
        )
        .is_none());

        // Reject non-exe scripts / files
        assert!(adapter_for_executable_with_home(
            Path::new("D:\\Users\\홍 길동\\.cargo\\bin\\codex.cmd"),
            Some(home)
        )
        .is_none());

        // Reject directory traversal
        assert!(adapter_for_executable_with_home(
            Path::new("D:\\Users\\홍 길동\\.cargo\\bin\\..\\Downloads\\codex.exe"),
            Some(home)
        )
        .is_none());

        // Reject relative paths
        assert!(adapter_for_executable_with_home(Path::new("codex.exe"), Some(home)).is_none());
    }

    #[test]
    fn test_windows_program_files_and_system_recognition() {
        assert_eq!(
            adapter_for_executable_with_home(
                Path::new("C:\\Program Files\\Antigravity\\bin\\antigravity.exe"),
                None
            )
            .unwrap()
            .id,
            "antigravity"
        );

        assert_eq!(
            adapter_for_executable_with_home(
                Path::new("C:\\Program Files (x86)\\GitHub Copilot\\copilot.exe"),
                None
            )
            .unwrap()
            .id,
            "copilot"
        );

        assert_eq!(
            adapter_for_executable_with_home(
                Path::new("C:\\ProgramData\\scoop\\shims\\opencode.exe"),
                None
            )
            .unwrap()
            .id,
            "opencode"
        );
    }
}
