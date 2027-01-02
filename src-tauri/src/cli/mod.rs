//! `neati <command>`: the terminal and agent interface (#498).
//!
//! The CLI is a driving adapter beside the Tauri one. Its handlers receive
//! only the driving ports `composition::application_ports` binds —
//! `CleanUseCase`, `InsightQueries` and the like — so a terminal run scans, chooses and
//! removes exactly as the window does, and a test drives the handlers with
//! fake ports. It runs before Tauri starts and only for a recognised command
//! word; every other launch is the app's.
//!
//! Layout: `args` (grammar) → `context` (CLI composition root) → one module
//! per command family (presentation and approval) → ports.

mod agent_event;
mod ai;
pub mod args;
mod clean;
pub mod context;
mod folders;
mod inventories;
mod leftovers;
pub mod output;
mod scan;
mod sessions;
pub mod skill;
mod system;
#[cfg(test)]
mod tests;
mod text;
mod ui;

use std::sync::Arc;

use args::{Command, Parsed};
use context::CliContext;
use text::say;

const USAGE: &str = "\
neati — free developer disk space on your Mac

USAGE:
  neati <command> [options] [--json] [--quiet]

COMMANDS:
  status              Disk, memory and the last cleanup
  scan [--all]        Caches neati found; --all includes ones that need review
  projects [--all]    Build output and dependency folders in your saved project folders
      --folder PATH   Also scan this folder for this run (repeatable)
  worktrees           Git worktrees in those folders and whether each is finished
      --folder PATH   Also look in this folder for this run
  projects add PATH   Save a project folder (quit neati first)
  projects remove PATH
  clean               Preview what one-button Clean removes (nothing is removed)
      --yes           Permanently remove the previewed set
      --only REF      Remove only these references (repeatable, comma-separated)
      --skip REF      Leave these references out
      --folder PATH   Include this project folder for this run
      --caches-only | --projects-only
  ui                  Choose and clean in a full-screen terminal interface
  large-files [--min-size 500M] [--root downloads|desktop|documents|movies] [--installers]
                      Large files, read-only (remove them in the app)
  apps                Installed apps by size, read-only
  docker              Docker engine status and data, read-only
  ports               Development servers listening on this Mac
  leftovers           Processes that ended Claude Code sessions left running
  leftovers stop [--only PID,…]
                      Asks a person at the terminal about each, then stops it
  ai [--refresh]      AI tool usage (Claude, Codex, Gemini, …)
  ai open claude|codex [--account NAME] [-- ARGUMENTS…]
                      Start the tool here as one of your accounts
  history             Past cleanups
  doctor              Platform self-check (same as `Neati --doctor`)
  skill print         Print the agent skill
  skill install [--target claude|codex] [--dir PATH] [--force]
                      Install the agent skill for Claude Code or Codex
  sessions            Claude Code and Codex sessions by project, read-only
  sessions export --out FILE [--only KEY,…] [--allow-secrets] [--allow-partial]
                      Write chosen sessions to one bundle (never replaces FILE)
  sessions import FILE [--remap OLD=NEW]
                      Verify a bundle and add its sessions (never replaces a file)
  sessions keep KEY…  Copy sessions into neati's own folder before the tool
                      deletes them
  help | version

OPTIONS:
  --json    Print one JSON object on stdout (schema neati.cli/1)
  --quiet   No progress on stderr

`neati clean` only ever removes the set the app's Clean button would: idle,
regenerable caches, idle, verified build output, and the dependency folders of
inactive projects when that rule is on in Settings. Removing items that need
review, large files, apps and Docker data stays in the app. Removal is
permanent.

EXIT CODES:
  0  success: a preview, or everything that was to be removed is gone
  1  the command failed, or something that was to be removed is still there,
     whole or in part
  2  usage error";

/// Runs a CLI command when `args` name one. `None` means start the app.
pub fn run(args: &[String]) -> Option<i32> {
    // An agent's hook, not a person: no word of it is in the usage text.
    if args.first().map(String::as_str) == Some(crate::agent_activity::hooks::EVENT_COMMAND) {
        return Some(agent_event::run(&args[1..]));
    }
    let invocation = match args::parse(args) {
        Parsed::NotCli => return None,
        Parsed::Usage(message) => {
            text::report(&message);
            return Some(2);
        }
        Parsed::Run(invocation) => invocation,
    };
    let json = invocation.json;
    let quiet = invocation.quiet;
    let name = command_name(&invocation.command);
    let outcome = match &invocation.command {
        Command::Help => {
            say!("{USAGE}");
            Ok(0)
        }
        Command::Version => {
            if json {
                output::print_json(
                    "version",
                    serde_json::json!({ "version": env!("CARGO_PKG_VERSION") }),
                )
                .map(|()| 0)
            } else {
                say!("neati {}", env!("CARGO_PKG_VERSION"));
                Ok(0)
            }
        }
        Command::Doctor => {
            let mut doctor = vec!["--doctor".to_string()];
            if json {
                doctor.push("--json".to_string());
            }
            Ok(crate::diagnostics::doctor::run_cli(&doctor).unwrap_or(1))
        }
        Command::SkillPrint => Ok(skill::print()),
        Command::ProjectsAdd { path } => folders::run(folders::Edit::Add, path, json),
        Command::ProjectsRemove { path } => folders::run(folders::Edit::Remove, path, json),
        Command::SkillInstall { target, force } => {
            let home = neati_platform::PlatformEnvironment::native().user_home();
            skill::install(home.as_deref(), target, *force, json)
        }
        command => run_folders(command)
            .and_then(CliContext::native)
            .and_then(|context| {
                dispatch(
                    command,
                    &context,
                    &clean::TerminalApproval,
                    Arc::new(output::Progress::new(quiet)),
                    json,
                )
            }),
    };
    Some(match outcome {
        Ok(code) => code,
        Err(message) => {
            output::print_error(name, json, &message);
            1
        }
    })
}

/// Project folders this run adds to the saved ones.
fn run_folders(command: &Command) -> Result<&[String], String> {
    Ok(match command {
        Command::Projects { folders, .. } => folders,
        Command::Worktrees { folders } => folders,
        Command::Clean(options) => &options.folders,
        _ => &[],
    })
}

/// Runs a port-backed command. Everything a handler touches comes in here.
fn dispatch(
    command: &Command,
    context: &CliContext,
    approval: &dyn clean::Approval,
    progress: Arc<output::Progress>,
    json: bool,
) -> Result<i32, String> {
    let ports = &context.ports;
    let home = context.home.as_deref();
    // A relative path is the person's working folder, observed once here.
    let working_directory = std::env::current_dir().ok();
    match command {
        Command::Sessions => sessions::list(ports.sessions.as_ref(), progress, home, json),
        Command::SessionsExport(options) => {
            let destination = sessions::absolute(&options.out, working_directory.as_deref())?;
            sessions::export(
                ports.sessions.as_ref(),
                progress,
                options,
                destination,
                json,
            )
        }
        Command::SessionsImport(options) => {
            let bundle = sessions::absolute(&options.bundle, working_directory.as_deref())?;
            sessions::import(
                ports.sessions.as_ref(),
                progress,
                options,
                bundle,
                working_directory.as_deref(),
                json,
            )
        }
        Command::SessionsKeep { references } => sessions::keep(
            ports.session_copies.as_ref(),
            progress,
            references.clone(),
            json,
        ),
        Command::AiOpen {
            tool,
            account,
            arguments,
        } => ai::open(
            ports.accounts.as_ref(),
            *tool,
            account.as_deref(),
            arguments,
        ),
        Command::Leftovers => leftovers::list(ports.leftovers.as_ref(), json),
        Command::LeftoversStop { only } => leftovers::stop(
            ports.leftovers.as_ref(),
            &leftovers::TerminalStopApproval,
            only,
            json,
        ),
        Command::Status => system::status(ports.insights.as_ref(), json),
        Command::Ports => system::ports(ports.insights.as_ref(), home, json),
        Command::History => system::history(ports.insights.as_ref(), json),
        Command::Ai { refresh } => ai::ai(ports.insights.as_ref(), progress, *refresh, json),
        Command::LargeFiles(options) => {
            inventories::large_files(ports.insights.as_ref(), progress, options, json)
        }
        Command::Apps => inventories::apps(ports.insights.as_ref(), json),
        Command::Docker => inventories::docker(ports.insights.as_ref(), json),
        Command::Scan { all } => scan::Inventory {
            use_case: ports.clean.as_ref(),
            progress,
            home,
            json,
        }
        .caches(*all),
        Command::Projects { all, .. } => scan::Inventory {
            use_case: ports.clean.as_ref(),
            progress,
            home,
            json,
        }
        .projects(*all),
        Command::Worktrees { .. } => scan::Inventory {
            use_case: ports.clean.as_ref(),
            progress,
            home,
            json,
        }
        .worktrees(),
        Command::Clean(options) => clean::CleanRun {
            use_case: ports.clean.as_ref(),
            approval,
            progress,
            home,
            json,
        }
        .run(options),
        Command::Ui => ui::run(ports.clean.clone(), ports.insights.clone(), home),
        Command::Help
        | Command::Version
        | Command::Doctor
        | Command::SkillPrint
        | Command::SkillInstall { .. }
        | Command::ProjectsAdd { .. }
        | Command::ProjectsRemove { .. } => Ok(0),
    }
}

fn command_name(command: &Command) -> &'static str {
    match command {
        Command::Help => "help",
        Command::Version => "version",
        Command::Status => "status",
        Command::Scan { .. } => "scan",
        Command::Worktrees { .. } => "worktrees",
        Command::Projects { .. } | Command::ProjectsAdd { .. } | Command::ProjectsRemove { .. } => {
            "projects"
        }
        Command::LargeFiles(_) => "large-files",
        Command::Apps => "apps",
        Command::Docker => "docker",
        Command::Clean(_) => "clean",
        Command::Ui => "ui",
        Command::Ports => "ports",
        Command::Ai { .. } | Command::AiOpen { .. } => "ai",
        Command::History => "history",
        Command::Doctor => "doctor",
        Command::SkillPrint | Command::SkillInstall { .. } => "skill",
        Command::Sessions
        | Command::SessionsExport(_)
        | Command::SessionsImport(_)
        | Command::SessionsKeep { .. } => "sessions",
        Command::Leftovers | Command::LeftoversStop { .. } => "leftovers",
    }
}
