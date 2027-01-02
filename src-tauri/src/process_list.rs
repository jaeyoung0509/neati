//! The running processes, read with exactly the details a check needs.
//!
//! `sysinfo`'s plain refresh leaves command lines out, so a check that looks
//! for `node …/npm` in one finds nothing and takes a busy tool for an idle
//! one. Every check states what it reads instead.

use std::path::{Path, PathBuf};
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Detail {
    /// Names and program files.
    Program,
    /// Names, program files and command lines.
    CommandLine,
}

pub fn read(detail: Detail) -> System {
    let program = ProcessRefreshKind::nothing().with_exe(UpdateKind::Always);
    let refresh = match detail {
        Detail::Program => program,
        Detail::CommandLine => program.with_cmd(UpdateKind::Always),
    };
    let mut system = System::new();
    system.refresh_processes_specifics(ProcessesToUpdate::All, true, refresh);
    system
}

/// The program file of every process that states one, or `None` when the
/// process list could not be read at all.
pub fn running_programs() -> Option<Vec<PathBuf>> {
    let system = read(Detail::Program);
    if system.processes().is_empty() {
        return None;
    }
    Some(
        system
            .processes()
            .values()
            .filter_map(|process| process.exe().map(Path::to_path_buf))
            .collect(),
    )
}

/// Whether neati started this process, or started what started it. neati asks
/// other tools for their limits, and that is nobody at work. What it opens for
/// somebody belongs to macOS. On Windows a terminal stays its child, so nothing
/// is called its own there.
pub fn is_started_by_neati(system: &System, process: &sysinfo::Process) -> bool {
    if cfg!(target_os = "windows") {
        return false;
    }
    let neati = sysinfo::Pid::from_u32(std::process::id());
    // The bound is for a number that macOS gave to another process meanwhile.
    std::iter::successors(process.parent(), |parent| {
        system.process(*parent).and_then(sysinfo::Process::parent)
    })
    .take(8)
    .any(|parent| parent == neati)
}

/// The app a program belongs to: the outermost bundle, because a helper app
/// inside belongs to the app around it.
pub fn outermost_app(program: &Path) -> Option<PathBuf> {
    program
        .ancestors()
        .filter(|folder| {
            folder
                .extension()
                .is_some_and(|extension| extension == "app")
        })
        .last()
        .map(Path::to_path_buf)
}

/// Whether any of these programs lies inside `folder`.
pub fn runs_inside(programs: &[PathBuf], folder: &Path) -> bool {
    programs.iter().any(|program| {
        #[cfg(target_os = "windows")]
        {
            neati_platform::NativePlatformPaths::windows_path_starts_with(program, folder)
        }
        #[cfg(not(target_os = "windows"))]
        {
            program.starts_with(folder)
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reading_carries_the_details_it_was_asked_for() {
        let own = sysinfo::Pid::from_u32(std::process::id());
        let system = read(Detail::CommandLine);
        let process = system.process(own).expect("this test is running");
        assert!(!process.cmd().is_empty());
        assert!(process.exe().is_some());
    }

    #[cfg(unix)]
    #[test]
    fn what_neati_starts_is_known_however_deep_it_is() {
        let mut shell = std::process::Command::new("/bin/sh")
            .args(["-c", "/bin/sh -c 'echo ready; read line'; true"])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        // Then the inner shell runs as well.
        let mut ready = [0; 6];
        std::io::Read::read_exact(shell.stdout.as_mut().unwrap(), &mut ready).unwrap();
        let system = read(Detail::Program);
        let outer = sysinfo::Pid::from_u32(shell.id());
        let inner = system
            .processes()
            .values()
            .find(|process| process.parent() == Some(outer));
        let answers = [system.process(outer), inner]
            .map(|process| process.map(|process| is_started_by_neati(&system, process)));
        drop(shell.stdin.take());
        shell.wait().unwrap();
        assert_eq!(answers, [Some(true), Some(true)]);
        // Not neati itself, nor what it was started from.
        let own = system
            .process(sysinfo::Pid::from_u32(std::process::id()))
            .unwrap();
        assert!(!is_started_by_neati(&system, own));
        let before = own.parent().and_then(|parent| system.process(parent));
        assert!(!before.is_some_and(|process| is_started_by_neati(&system, process)));
    }

    #[test]
    fn a_helper_belongs_to_the_app_around_it() {
        let helper =
            "/Applications/Code.app/Contents/Frameworks/Code Helper.app/Contents/MacOS/Code Helper";
        assert_eq!(
            outermost_app(Path::new(helper)),
            Some(PathBuf::from("/Applications/Code.app"))
        );
        assert_eq!(outermost_app(Path::new("/bin/zsh")), None);
    }

    #[test]
    fn a_program_runs_inside_its_own_folders_only() {
        let program = std::env::current_exe().unwrap().canonicalize().unwrap();
        let folder = program.parent().unwrap();
        let programs = running_programs().expect("processes are readable");
        assert!(runs_inside(&programs, folder));
        assert!(!runs_inside(&programs, &folder.join("nothing-here")));
    }
}
