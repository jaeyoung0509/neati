//! Whether a program uses a temporary unit, from one bounded `lsof` run.
use super::*;

pub fn unknown_usage(reason: impl Into<String>) -> TemporaryUsageObservation {
    TemporaryUsageObservation {
        state: TemporaryUsageState::UnableToDetermine,
        observed_at: unix_timestamp(), probe: "Open files, working directories and held build locks".into(),
        evidence: vec![reason.into()],
        limitation: "Missing evidence is not an idle verdict. Absence of detected use does not establish abandonment or recoverability.".into(),
    }
}

pub fn observe_temporary_use(
    environment: &PlatformEnvironment,
    path: &Path,
) -> TemporaryUsageObservation {
    observe_with_inspection_handles(environment, path, &[])
}

pub(super) fn observe_with_inspection_handles(
    environment: &PlatformEnvironment,
    path: &Path,
    inspection_fds: &[i32],
) -> TemporaryUsageObservation {
    if environment.platform() != PlatformKind::Macos {
        return unknown_usage("This platform has no implemented temporary-unit use probe.");
    }
    #[cfg(target_os = "macos")]
    {
        let mut command = std::process::Command::new("/usr/sbin/lsof");
        command.args(["-nP", "-Fpcfn"]);
        if std::fs::symlink_metadata(path)
            .ok()
            .is_some_and(|meta| meta.is_dir())
        {
            command.arg("+D");
        } else {
            command.arg("--");
        }
        command.arg(path);
        match crate::subprocess::run_with_timeout(command, Duration::from_secs(3)) {
            Ok(output) => classify_usage_with_inspection_handles(
                output.status.code(),
                &output.stdout,
                &output.stderr,
                Some(std::process::id()),
                inspection_fds,
            ),
            Err(error) => unknown_usage(format!(
                "The bounded use probe failed or timed out: {error}"
            )),
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (path, inspection_fds);
        unknown_usage("The macOS use adapter cannot run on this host.")
    }
}

#[cfg(test)]
pub(super) fn classify_usage(
    code: Option<i32>,
    stdout: &[u8],
    stderr: &[u8],
) -> TemporaryUsageObservation {
    classify_usage_with_inspection_handles(code, stdout, stderr, None, &[])
}

#[cfg(any(test, target_os = "macos"))]
pub(super) fn classify_usage_with_inspection_handles(
    code: Option<i32>,
    stdout: &[u8],
    stderr: &[u8],
    inspection_pid: Option<u32>,
    inspection_fds: &[i32],
) -> TemporaryUsageObservation {
    let text = String::from_utf8_lossy(stdout);
    let mut pid = String::new();
    let mut command = String::new();
    let mut descriptor = String::new();
    let mut evidence = Vec::new();
    let mut excluded = 0usize;
    let mut named = 0usize;
    // Ignoring our own inspection handles is safe only for a complete lsof
    // field stream. A malformed suffix, orphan field or truncated descriptor
    // must never turn a failed probe into a negative use observation.
    let mut complete_fields = std::str::from_utf8(stdout).is_ok() && stdout.last() == Some(&b'\n');
    let mut process_named = false;
    let mut pending_descriptor = false;
    for line in text.lines() {
        if let Some(value) = line.strip_prefix('p') {
            if pending_descriptor || (!pid.is_empty() && !process_named) {
                complete_fields = false;
            }
            if value.parse::<u32>().ok().is_none_or(|value| value == 0) {
                complete_fields = false;
            }
            pid = value.to_string();
            command.clear();
            descriptor.clear();
            process_named = false;
            pending_descriptor = false;
            continue;
        }
        if let Some(value) = line.strip_prefix('c') {
            if pid.is_empty() || !command.is_empty() || pending_descriptor || value.is_empty() {
                complete_fields = false;
            }
            command = value.to_string();
            continue;
        }
        if let Some(value) = line.strip_prefix('f') {
            if pid.is_empty() || command.is_empty() || pending_descriptor || value.is_empty() {
                complete_fields = false;
            }
            descriptor = value.to_string();
            pending_descriptor = true;
            continue;
        }
        if let Some(value) = line.strip_prefix('n') {
            if !pending_descriptor || value.is_empty() {
                complete_fields = false;
            }
            pending_descriptor = false;
            process_named = true;
            named += 1;
            let digits = descriptor.bytes().take_while(u8::is_ascii_digit).count();
            let suffix = &descriptor[digits..];
            let fd = matches!(suffix, "" | "r" | "w" | "u")
                .then(|| descriptor[..digits].parse::<i32>().ok())
                .flatten();
            if digits > 0 && fd.is_none() {
                complete_fields = false;
            }
            if inspection_pid.is_some()
                && pid.parse::<u32>().ok() == inspection_pid
                && fd.is_some_and(|fd| inspection_fds.contains(&fd))
            {
                excluded += 1;
                continue;
            }
            let kind = if descriptor == "cwd" {
                "Working directory"
            } else if value.ends_with(".lock") || value.ends_with(".cargo-lock") {
                "Open build/lock file"
            } else {
                "Open file"
            };
            if evidence.len() < 12 {
                evidence.push(format!("{kind}: {value} · {command} (PID {pid})"));
            }
            continue;
        }
        complete_fields = false;
    }
    complete_fields &= !pending_descriptor && (pid.is_empty() || process_named);
    let state = if !evidence.is_empty() {
        TemporaryUsageState::InUse
    } else if stderr.is_empty()
        && ((code == Some(1) && stdout.is_empty())
            || (matches!(code, Some(0 | 1))
                && complete_fields
                && excluded > 0
                && named == excluded))
    {
        TemporaryUsageState::NoUseDetected
    } else {
        TemporaryUsageState::UnableToDetermine
    };
    if (stdout.len() >= 1024 * 1024 || stderr.len() >= 1024 * 1024)
        && state != TemporaryUsageState::InUse
    {
        return unknown_usage("The use probe exceeded its output budget.");
    }
    if state == TemporaryUsageState::NoUseDetected {
        evidence.push("The completed lsof probe detected no open file, working directory or held build lock in this unit.".into());
    } else if state == TemporaryUsageState::UnableToDetermine {
        evidence.push("The probe was unsupported, incomplete or unsuccessful; no negative use verdict was established.".into());
    }
    if !stderr.is_empty() {
        evidence.push("The probe reported incomplete coverage or an access failure.".into());
    }
    TemporaryUsageObservation {
        state, observed_at: unix_timestamp(), probe: "macOS lsof · 3-second budget".into(), evidence,
        limitation: "No use detected is an observation, not proof that a folder is abandoned. A future session may still need it; unpublished work and recovery were not verified.".into(),
    }
}
