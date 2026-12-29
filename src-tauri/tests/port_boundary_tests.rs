//! The ports-and-adapters boundary of #498, as a build invariant.
//!
//! The CLI is a driving adapter: its handlers may reach only the driving ports
//! `composition::application_ports` builds. The one-button use case is the
//! application core: only its `adapters.rs` may name a concrete service, and
//! none of it may name Tauri, a terminal, or stdout. A reviewer would catch a
//! slip once; this catches it every time.

use std::fs;
use std::path::{Path, PathBuf};

fn source(relative: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(relative)
}

/// Every non-test `.rs` file directly in `directory`, except `allowed`.
fn files(directory: &str, allowed: &[&str]) -> Vec<(String, String)> {
    let mut found: Vec<(String, String)> = fs::read_dir(source(directory))
        .expect("source directory")
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "rs"))
        .filter_map(|path| {
            let name = path.file_name()?.to_string_lossy().into_owned();
            (name != "tests.rs" && !allowed.contains(&name.as_str()))
                .then(|| (name, fs::read_to_string(&path).expect("readable source")))
        })
        .collect();
    found.sort();
    found
}

/// Lines of `text` that are code, not comments.
fn code(text: &str) -> impl Iterator<Item = &str> {
    text.lines()
        .map(str::trim_start)
        .filter(|line| !line.starts_with("//"))
}

fn offenders(files: &[(String, String)], forbidden: &[&str]) -> Vec<String> {
    let mut offenders = Vec::new();
    for (name, text) in files {
        for line in code(text) {
            for needle in forbidden {
                if line.contains(needle) {
                    offenders.push(format!("{name}: `{needle}` in `{}`", line.trim()));
                }
            }
        }
    }
    offenders
}

const CONCRETE_SERVICES: &[&str] = &[
    "DesktopState",
    "CleanupService",
    "StorageService",
    "SystemService",
    "AiService",
    ".state.",
];

#[test]
fn cli_handlers_reach_only_the_driving_ports() {
    // `context.rs` is the CLI's composition root: it may build the state it
    // hands to `application_ports`, and nothing else may.
    let handlers = files("src/cli", &["context.rs"]);
    assert!(handlers.len() >= 6, "the CLI handler modules were found");
    let found = offenders(&handlers, CONCRETE_SERVICES);
    assert!(
        found.is_empty(),
        "CLI handlers bypass the ports:\n{}",
        found.join("\n")
    );
}

#[test]
fn the_terminal_interface_reaches_only_its_two_ports() {
    // #582: a full-screen interface is still an adapter. It may not read the
    // machine itself, start a process, open a connection, or name a port it
    // was not given.
    let ui = files("src/cli/ui", &[]);
    assert_eq!(
        ui.iter().map(|(name, _)| name.as_str()).collect::<Vec<_>>(),
        [
            "crew.rs",
            "mod.rs",
            "state.rs",
            "terminal.rs",
            "text.rs",
            "view.rs"
        ]
    );
    let mut forbidden = CONCRETE_SERVICES.to_vec();
    forbidden.extend([
        "ApplicationPorts",
        "OneButtonSessions",
        "PlatformEnvironment",
        "std::fs",
        "Command::new",
        "reqwest",
        "remove_file",
        "remove_dir",
    ]);
    let found = offenders(&ui, &forbidden);
    assert!(
        found.is_empty(),
        "the terminal interface reaches outward:\n{}",
        found.join("\n")
    );
    // The rules about removal are pure: no port, no thread, no drawing.
    let rules: Vec<_> = ui
        .into_iter()
        .filter(|(name, _)| name == "state.rs")
        .collect();
    let found = offenders(
        &rules,
        &[
            "CleanUseCase",
            "InsightQueries",
            "block_on",
            "thread::",
            "Frame",
        ],
    );
    assert!(
        found.is_empty(),
        "the interface's rules reach outward:\n{}",
        found.join("\n")
    );
}

#[test]
fn the_one_button_core_names_no_service_and_no_interface() {
    let core = files("src/services/one_button_clean", &["adapters.rs"]);
    assert_eq!(
        core.iter()
            .map(|(name, _)| name.as_str())
            .collect::<Vec<_>>(),
        ["mod.rs", "ports.rs", "selection.rs", "sessions.rs"]
    );
    let mut forbidden = CONCRETE_SERVICES.to_vec();
    forbidden.extend(["tauri", "println!", "eprintln!", "std::io::std"]);
    let found = offenders(&core, &forbidden);
    assert!(
        found.is_empty(),
        "the use case core reaches outward:\n{}",
        found.join("\n")
    );
}

#[test]
fn the_session_use_case_names_no_interface() {
    // #508, #509: the session library and the window's desk reach the bounded
    // context and the driven picker port, never Tauri, a terminal or a service.
    let core = files("src/services/agent_sessions", &[]);
    assert_eq!(
        core.iter()
            .map(|(name, _)| name.as_str())
            .collect::<Vec<_>>(),
        ["care.rs", "desk.rs", "mod.rs", "ports.rs"]
    );
    let mut forbidden = CONCRETE_SERVICES.to_vec();
    forbidden.extend([
        "tauri",
        "println!",
        "eprintln!",
        "std::io::std",
        "NativeBundlePicker",
    ]);
    let found = offenders(&core, &forbidden);
    assert!(
        found.is_empty(),
        "the session use case reaches outward:\n{}",
        found.join("\n")
    );
    let context = files("src/agent_sessions", &[]);
    let found = offenders(
        &context,
        &[
            "tauri",
            "println!",
            "eprintln!",
            "remove_file",
            "remove_dir",
        ],
    );
    assert!(
        found.is_empty(),
        "the session context names an interface or deletes:\n{}",
        found.join("\n")
    );
}

#[test]
fn the_share_use_case_names_no_interface_and_no_native_adapter() {
    // #580: the desk drives the picker and the transport through their ports.
    let core = files("src/services/file_share", &[]);
    assert_eq!(
        core.iter()
            .map(|(name, _)| name.as_str())
            .collect::<Vec<_>>(),
        ["desk.rs", "mod.rs"]
    );
    let mut forbidden = CONCRETE_SERVICES.to_vec();
    forbidden.extend([
        "tauri",
        "println!",
        "eprintln!",
        "std::process",
        "NativeShareFilePicker",
        "NativeShareTransport",
        "Tunnel::open",
        "ShareListener::start",
    ]);
    let found = offenders(&core, &forbidden);
    assert!(
        found.is_empty(),
        "the share use case reaches outward:\n{}",
        found.join("\n")
    );
}

#[test]
fn ports_are_bound_only_in_the_composition_root() {
    let mut bindings = Vec::new();
    for directory in ["src/cli", "src/cli/ui", "src/services", "src/commands"] {
        for (name, text) in files(directory, &[]) {
            if code(&text).any(|line| {
                line.contains("ServiceCacheCleanup::new")
                    || line.contains("ServiceProjectCleanup::new")
                    || line.contains("NativeBundlePicker")
                    || line.contains("AgentSessionLibrary::new")
                    || line.contains("NativeShareFilePicker")
                    || line.contains("NativeShareTransport::new")
            }) {
                bindings.push(format!("{directory}/{name}"));
            }
        }
    }
    assert!(
        bindings.is_empty(),
        "ports bound outside composition: {bindings:?}"
    );
    let composition =
        fs::read_to_string(source("src/composition/interfaces.rs")).expect("composition source");
    assert!(composition.contains("ServiceCacheCleanup::new"));
    assert!(composition.contains("ServiceProjectCleanup::new"));
    assert!(composition.contains("NativeBundlePicker"));
    assert!(composition.contains("AgentSessionLibrary::new"));
    assert!(composition.contains("NativeShareFilePicker"));
    assert!(composition.contains("NativeShareTransport::new"));
}

#[test]
fn usage_alerts_read_only_the_cached_snapshot() {
    // #536: the alert timer reads the usage neati already collected. Neither
    // the decision nor its adapter may start a collection or run a provider
    // CLI, and the decision itself names no clock, file, Tauri or service.
    let alerts = files("src/usage_alerts", &[]);
    assert_eq!(
        alerts
            .iter()
            .map(|(name, _)| name.as_str())
            .collect::<Vec<_>>(),
        ["decide.rs", "mod.rs"]
    );
    let collection = [
        "fetch_usage_snapshot",
        ".usage_snapshot(",
        "ProviderCollectionService",
        "collect_parallel",
        "AiUsageCollector",
        "Command::new",
        "reqwest",
    ];
    let found = offenders(&alerts, &collection);
    assert!(
        found.is_empty(),
        "usage alerts start a collection:\n{}",
        found.join("\n")
    );
    let decision: Vec<_> = alerts
        .iter()
        .filter(|(name, _)| name == "decide.rs")
        .cloned()
        .collect();
    let mut forbidden = CONCRETE_SERVICES.to_vec();
    forbidden.extend([
        "tauri",
        "std::fs",
        "SystemTime",
        "unix_timestamp",
        "notify(",
    ]);
    let found = offenders(&decision, &forbidden);
    assert!(
        found.is_empty(),
        "the usage alert decision reaches outward:\n{}",
        found.join("\n")
    );
}
