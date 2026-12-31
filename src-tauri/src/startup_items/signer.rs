//! Which company signed a program, read with macOS's own `codesign`.
//!
//! This names a maker for the list. It is not a check that the program is
//! genuine or safe, and nothing here says so.

use neati_core::domain::startup::maker_from_authority;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

pub trait ProgramSigner: Send + Sync {
    fn maker(&self, program: &Path) -> Option<String>;
}

pub struct NativeProgramSigner;

/// A certificate says any name it likes. Only one that Apple issued has had
/// that name checked by somebody.
fn chains_to_apple(program: &Path) -> bool {
    let mut command = Command::new("/usr/bin/codesign");
    command
        .args(["--verify", "--ignore-resources", "-R=anchor apple generic"])
        .arg(program);
    neati_platform::subprocess::run_with_timeout(command, Duration::from_secs(10))
        .is_ok_and(|output| output.status.success())
}

impl ProgramSigner for NativeProgramSigner {
    fn maker(&self, program: &Path) -> Option<String> {
        if !cfg!(target_os = "macos") || !program.is_absolute() || !chains_to_apple(program) {
            return None;
        }
        let mut command = Command::new("/usr/bin/codesign");
        command.args(["-dv", "--verbose=2"]).arg(program);
        let output =
            neati_platform::subprocess::run_with_timeout(command, Duration::from_secs(5)).ok()?;
        // codesign describes a signature on stderr.
        String::from_utf8_lossy(&output.stderr)
            .lines()
            .find_map(|line| maker_from_authority(line.strip_prefix("Authority=")?))
    }
}
