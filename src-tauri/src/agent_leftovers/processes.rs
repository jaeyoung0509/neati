//! The native process table for leftovers (macOS).
//!
//! Environments and command lines are read here and reduced at once: only the
//! session marks and a short package or script name leave this module. Neither
//! is ever logged.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use neati_platform::PlatformEnvironment;

use super::rule::{ObservedProcess, SessionMarks};
use super::stop::ProcessTable;
use crate::agent_activity::adapters;

const MAX_LABEL: usize = 80;

pub struct NativeProcessTable {
    environment: Arc<PlatformEnvironment>,
}

impl NativeProcessTable {
    pub fn new(environment: Arc<PlatformEnvironment>) -> Self {
        Self { environment }
    }
}

impl ProcessTable for NativeProcessTable {
    #[cfg(target_os = "macos")]
    fn observe(&self) -> Result<Vec<ObservedProcess>, String> {
        use crate::process_owner::ProcessOwner;
        use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

        let mut system = System::new();
        system.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing()
                .with_memory()
                .with_user(UpdateKind::Always)
                .with_exe(UpdateKind::Always)
                .with_cmd(UpdateKind::Always)
                .with_cwd(UpdateKind::Always)
                .with_environ(UpdateKind::Always),
        );
        if system.processes().is_empty() {
            return Err("The running processes could not be read.".to_string());
        }
        let me = ProcessOwner::current();
        Ok(system
            .processes()
            .iter()
            .map(|(pid, process)| {
                let pid = pid.as_u32();
                let name = process.name().to_string_lossy().into_owned();
                let executable = process.exe().map(PathBuf::from);
                let argv: Vec<String> = process
                    .cmd()
                    .iter()
                    .map(|part| part.to_string_lossy().into_owned())
                    .collect();
                let owner = ProcessOwner::verified(
                    process.effective_user_id().or_else(|| process.user_id()),
                    None,
                );
                ObservedProcess {
                    pid,
                    parent: process.parent().map(|parent| parent.as_u32()),
                    own_user: owner.as_ref() == Some(&me),
                    started_at: process.start_time(),
                    working_directory: process.cwd().map(PathBuf::from),
                    has_terminal: has_terminal(pid),
                    memory_bytes: process.memory(),
                    is_agent: is_agent(&name, executable.as_deref(), &argv, &self.environment),
                    is_claude: is_claude(&name, executable.as_deref(), &argv),
                    marks: SessionMarks::from_environment(
                        process.environ().iter().filter_map(|entry| entry.to_str()),
                    ),
                    runs: runs(&argv),
                    name,
                    executable,
                }
            })
            .collect())
    }

    #[cfg(not(target_os = "macos"))]
    fn observe(&self) -> Result<Vec<ObservedProcess>, String> {
        let _ = &self.environment;
        Err("Finding leftover agent processes is available on macOS only.".to_string())
    }

    fn request_stop(&self, pid: u32) -> Result<(), String> {
        if pid <= 1 || pid == std::process::id() {
            return Err("neati never signals itself or launchd.".to_string());
        }
        neati_platform::terminate_process(pid, neati_platform::TerminationMode::Graceful)
    }

    fn pause(&self, duration: Duration) {
        std::thread::sleep(duration);
    }

    fn own_pid(&self) -> u32 {
        std::process::id()
    }
}

/// Whether the process has a controlling terminal; `None` when unreadable.
#[cfg(target_os = "macos")]
fn has_terminal(pid: u32) -> Option<bool> {
    /// `NODEV` from `sys/param.h`, as the unsigned field stores it.
    const NO_DEVICE: u32 = u32::MAX;
    let size = std::mem::size_of::<libc::proc_bsdinfo>() as libc::c_int;
    let mut info = std::mem::MaybeUninit::<libc::proc_bsdinfo>::zeroed();
    // SAFETY: the buffer is a zeroed `proc_bsdinfo` of the stated size, and
    // the kernel writes at most that many bytes.
    let written = unsafe {
        libc::proc_pidinfo(
            pid as libc::c_int,
            libc::PROC_PIDTBSDINFO,
            0,
            info.as_mut_ptr().cast(),
            size,
        )
    };
    if written != size {
        return None;
    }
    // SAFETY: the call reported that it filled the whole structure.
    let info = unsafe { info.assume_init() };
    Some(info.e_tdev != NO_DEVICE)
}

fn file_name(executable: Option<&Path>) -> Option<&str> {
    executable?.file_name()?.to_str()
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn is_agent(
    name: &str,
    executable: Option<&Path>,
    argv: &[String],
    environment: &PlatformEnvironment,
) -> bool {
    let named = |candidate: &str| {
        adapters::ADAPTERS
            .iter()
            .any(|adapter| adapter.executables.contains(&candidate))
    };
    named(name)
        || file_name(executable).is_some_and(named)
        || executable
            .is_some_and(|path| adapters::adapter_for_process(path, argv, environment).is_some())
}

/// Broad on purpose: a wrong yes only keeps a process from being stopped.
///
/// The native installer runs `~/.local/share/claude/versions/<version>`, whose
/// file name is the version.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn is_claude(name: &str, executable: Option<&Path>, argv: &[String]) -> bool {
    let installed_version = || {
        let parts: Vec<_> = executable
            .into_iter()
            .flat_map(Path::components)
            .map(|part| part.as_os_str())
            .collect();
        parts
            .windows(2)
            .any(|pair| pair[0] == "claude" && pair[1] == "versions")
    };
    name == "claude"
        || file_name(executable) == Some("claude")
        || installed_version()
        || (matches!(name, "node" | "bun")
            && crate::dev_ports::classifier::argv_mentions_tool(argv, "claude-code"))
}

/// The package or script a runtime runs, so five `node` rows can be told
/// apart. Only a package name, a module name or a script's file name is ever
/// returned, never another argument.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn runs(argv: &[String]) -> Option<String> {
    let mut arguments = argv.iter().skip(1).take(6);
    while let Some(argument) = arguments.next() {
        if argument == "-m" {
            return arguments.next().and_then(|module| label(module));
        }
        if argument.starts_with('-') {
            continue;
        }
        if let Some((_, package)) = argument.rsplit_once("node_modules/") {
            let package = package.strip_prefix(".bin/").unwrap_or(package);
            let depth = if package.starts_with('@') { 2 } else { 1 };
            let parts: Vec<&str> = package.split('/').take(depth).collect();
            return label(&parts.join("/"));
        }
        let script = argument.rsplit('/').next().unwrap_or(argument);
        let is_script = script.rsplit_once('.').is_some_and(|(stem, extension)| {
            !stem.is_empty()
                && matches!(extension, "js" | "mjs" | "cjs" | "ts" | "py" | "rb" | "sh")
        });
        // The first plain argument names what runs; later ones are its input.
        return is_script.then(|| label(script)).flatten();
    }
    None
}

fn label(text: &str) -> Option<String> {
    let plain = |character: char| {
        character.is_ascii_alphanumeric() || matches!(character, '.' | '_' | '-' | '@' | '/')
    };
    (!text.is_empty() && text.len() <= MAX_LABEL && text.chars().all(plain))
        .then(|| text.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn argv(parts: &[&str]) -> Vec<String> {
        parts.iter().map(|part| part.to_string()).collect()
    }

    #[test]
    fn a_label_is_a_package_module_or_script_name_only() {
        let cases: &[(&[&str], Option<&str>)] = &[
            (
                &[
                    "node",
                    "/x/node_modules/@scope/server-files/dist/index.js",
                    "--key=abc",
                ],
                Some("@scope/server-files"),
            ),
            (&["node", "/x/node_modules/.bin/vite"], Some("vite")),
            (&["python3", "-m", "http.server"], Some("http.server")),
            (&["python3", "/Users/me/app/server.py"], Some("server.py")),
            (&["node", "--inspect", "./watch.mjs"], Some("watch.mjs")),
            // Anything that is not one of those is not shown.
            (&["curl", "https://example.com/run.sh?x=1"], None),
            (&["node", "-e", "secret()"], None),
            (&["tool", "sk-secret", "later.py"], None),
            (&["node", "/x/two words.js"], None),
            (&["node"], None),
        ];
        for (input, expected) in cases {
            assert_eq!(runs(&argv(input)).as_deref(), *expected, "{input:?}");
        }
    }

    #[test]
    fn claude_code_is_recognised_however_it_was_installed() {
        let versioned = Path::new("/Users/me/.local/share/claude/versions/2.1.346");
        assert!(is_claude("2.1.346", Some(versioned), &[]));
        assert!(is_claude("claude", None, &[]));
        assert!(is_claude(
            "node",
            Some(Path::new("/opt/homebrew/bin/node")),
            &argv(&["node", "/x/node_modules/@anthropic-ai/claude-code/cli.js"]),
        ));
        assert!(!is_claude(
            "node",
            Some(Path::new("/opt/homebrew/bin/node")),
            &argv(&["node", "/Users/me/claude/server.js"]),
        ));
    }
}
