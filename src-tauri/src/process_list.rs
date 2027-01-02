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
