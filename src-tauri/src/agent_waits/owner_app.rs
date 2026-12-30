//! The app whose window an agent runs in.

use std::path::{Path, PathBuf};

use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

/// A shell in an editor in a helper is a handful of steps; more is a loop.
const MOST_PARENTS: usize = 24;

/// The outermost app among the parents of `pid`, when there is one. A session
/// inside `tmux` has none: its parents end at the server.
pub fn of_process(pid: u32) -> Option<PathBuf> {
    let mut system = System::new();
    system.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::nothing().with_exe(UpdateKind::Always),
    );
    let mut next = Some(Pid::from_u32(pid));
    let mut found = None;
    for _ in 0..MOST_PARENTS {
        let Some(process) = next.and_then(|pid| system.process(pid)) else {
            break;
        };
        found = process.exe().and_then(outermost_app).or(found);
        next = process.parent();
    }
    found
}

fn outermost_app(program: &Path) -> Option<PathBuf> {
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

#[cfg(test)]
mod tests {
    use super::*;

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
}
