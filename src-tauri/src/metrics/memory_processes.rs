//! How a process is named and grouped for the memory view, and which of those
//! groups a person may ask neati to quit.

use super::memory::MemoryInspector;
use super::memory_termination::MemoryLeaseMember;
use crate::process_owner::ProcessOwner;
use std::path::{Path, PathBuf};

impl MemoryInspector {
    pub(crate) fn normalize_process_name(raw: &str, executable: Option<&Path>) -> String {
        if let Some(app_name) = Self::installed_app_name(executable) {
            return app_name;
        }
        let clean_raw = raw
            .strip_suffix(".exe")
            .or_else(|| raw.strip_suffix(".EXE"))
            .unwrap_or(raw);
        let lower = clean_raw.to_lowercase();
        if lower.contains("cursor") {
            "Cursor".to_string()
        } else if lower.contains("brave") {
            "Brave Browser".to_string()
        } else if lower.contains("chrome") {
            "Google Chrome".to_string()
        } else if lower.contains("docker") || lower.contains("com.docker") {
            "Docker Desktop".to_string()
        } else if lower.contains("claude") {
            "Claude".to_string()
        } else if lower.contains("chatgpt") {
            "ChatGPT".to_string()
        } else if lower.contains("anytype") {
            "Anytype".to_string()
        } else if lower.contains("xcode") || lower.contains("sourcekit") {
            "Xcode".to_string()
        } else if lower.contains("rust-analyzer") {
            "rust-analyzer".to_string()
        } else if lower == "code"
            || lower.starts_with("code helper")
            || lower.contains("visual studio code")
        {
            "VS Code".to_string()
        } else if lower.contains("node") {
            "Node.js".to_string()
        } else if lower.contains("python") {
            "Python".to_string()
        } else if lower.contains("ollama") {
            "Ollama Server".to_string()
        } else if lower.contains("safari") {
            "Safari".to_string()
        } else if lower.contains("antigravity") {
            "Antigravity".to_string()
        } else if lower == "agy" || lower.starts_with("agy ") {
            "agy".to_string()
        } else if lower.contains("kakaotalk") || lower.contains("kakao talk") {
            "KakaoTalk".to_string()
        } else if lower.contains("iterm")
            || lower.contains("terminal")
            || lower.contains("ghostty")
            || lower == "powershell"
            || lower == "cmd"
            || lower == "wt"
        {
            "Terminal".to_string()
        } else {
            clean_raw.to_string()
        }
    }

    fn installed_app_name(executable: Option<&Path>) -> Option<String> {
        let path = executable?.to_str()?;
        #[cfg(target_os = "macos")]
        {
            let is_user_application = path.starts_with("/Applications/")
                || (path.starts_with("/Users/") && path.contains("/Applications/"));
            if !is_user_application {
                return None;
            }
            let bundle_prefix = path.split_once(".app/")?.0;
            bundle_prefix.rsplit('/').next().map(str::to_string)
        }
        #[cfg(target_os = "windows")]
        {
            let normalized = path.replace('/', "\\");
            let is_user_application = normalized.contains("\\AppData\\Local\\Programs\\")
                || normalized.contains("\\AppData\\Roaming\\")
                || normalized.starts_with("C:\\Program Files\\")
                || normalized.starts_with("C:\\Program Files (x86)\\");
            if !is_user_application {
                return None;
            }
            let file_stem = executable?.file_stem()?.to_str()?;
            Some(file_stem.to_string())
        }
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        {
            let _ = path;
            None
        }
    }

    /// Identity a termination lease must be able to revalidate.
    ///
    /// `None` means the process is outside the allowlisted user-app group, is
    /// protected, or its identity cannot be verified from the OS (owner, start
    /// time). A group is reported as terminable only when at least one member
    /// produced one of these in the same pass: offering an action the backend
    /// must refuse would leave the UI with a control that cannot work.
    pub(super) fn termination_member(
        pid: u32,
        own_pid: u32,
        raw_name: &str,
        norm_name: &str,
        process: &sysinfo::Process,
        own_uid: Option<&sysinfo::Uid>,
        current_owner: &ProcessOwner,
    ) -> Option<MemoryLeaseMember> {
        if pid <= 1 || pid == own_pid {
            return None;
        }
        if !Self::can_terminate_process(norm_name, process.exe()) {
            return None;
        }
        if crate::process_protection::is_protected_process(norm_name, Some(raw_name), process.exe())
        {
            return None;
        }
        let owner = ProcessOwner::verified(
            process.effective_user_id().or_else(|| process.user_id()),
            own_uid,
        )?;
        if owner != *current_owner {
            return None;
        }
        if process.start_time() == 0 {
            return None;
        }
        Some(MemoryLeaseMember {
            pid,
            owner,
            start_time: process.start_time(),
            exe: process.exe().map(PathBuf::from),
            group: norm_name.to_string(),
        })
    }

    pub(super) fn can_terminate_process(name: &str, executable: Option<&Path>) -> bool {
        if crate::process_protection::is_protected_process(name, None, executable) {
            return false;
        }
        // Legacy explicit deny-list entries that are not covered by the shared
        // module stay here until their owners migrate fully.
        let lower = name.to_lowercase();
        let legacy_protected = matches!(
            lower.as_str(),
            "powershell"
                | "powershell.exe"
                | "cmd"
                | "cmd.exe"
                | "wt"
                | "wt.exe"
                | "explorer"
                | "explorer.exe"
                | "svchost"
                | "svchost.exe"
                | "csrss"
                | "csrss.exe"
                | "services"
                | "services.exe"
                | "lsass"
                | "lsass.exe"
                | "taskmgr"
                | "taskmgr.exe"
                | "msmpeng"
                | "msmpeng.exe"
                | "system"
        );
        if legacy_protected {
            return false;
        }

        let explicitly_supported = matches!(
            name,
            "Google Chrome"
                | "Brave Browser"
                | "Cursor"
                | "Docker Desktop"
                | "Claude"
                | "Xcode"
                | "VS Code"
                | "Ollama Server"
                | "Safari"
                | "Antigravity"
                | "agy"
                | "KakaoTalk"
                | "ChatGPT"
                | "Anytype"
        );

        let installed_user_app = executable.and_then(Path::to_str).is_some_and(|path| {
            #[cfg(target_os = "macos")]
            {
                (path.starts_with("/Applications/")
                    || (path.starts_with("/Users/") && path.contains("/Applications/")))
                    && path.contains(".app/Contents/")
            }
            #[cfg(target_os = "windows")]
            {
                let p = path.replace('/', "\\");
                p.contains("\\AppData\\Local\\Programs\\")
                    || p.contains("\\AppData\\Roaming\\")
                    || p.starts_with("C:\\Program Files\\")
                    || p.starts_with("C:\\Program Files (x86)\\")
            }
            #[cfg(not(any(target_os = "macos", target_os = "windows")))]
            {
                let _ = path;
                false
            }
        });

        explicitly_supported || installed_user_app
    }
}

#[cfg(test)]
mod tests {
    use super::MemoryInspector;

    #[test]
    fn browser_helpers_are_grouped_with_their_parent_app() {
        assert_eq!(
            MemoryInspector::normalize_process_name("Google Chrome Helper (Renderer)", None),
            "Google Chrome"
        );
        assert_eq!(
            MemoryInspector::normalize_process_name("Brave Browser Helper (GPU)", None),
            "Brave Browser"
        );
    }

    #[test]
    fn installed_app_helpers_are_grouped_by_bundle_name() {
        use std::path::Path;
        assert_eq!(
            MemoryInspector::normalize_process_name(
                "Anytype Helper (Renderer)",
                Some(Path::new(
                    "/Applications/Anytype.app/Contents/Frameworks/Anytype Helper.app/Contents/MacOS/Anytype Helper"
                ))
            ),
            "Anytype"
        );
    }

    #[test]
    fn user_apps_and_requested_agent_processes_can_be_terminated() {
        use std::path::Path;
        assert!(MemoryInspector::can_terminate_process("agy", None));
        assert!(MemoryInspector::can_terminate_process("Antigravity", None));
        assert!(MemoryInspector::can_terminate_process("ChatGPT", None));
        assert!(MemoryInspector::can_terminate_process("Claude", None));
        assert!(MemoryInspector::can_terminate_process("Anytype", None));
        #[cfg(target_os = "macos")]
        {
            assert!(MemoryInspector::can_terminate_process(
                "KakaoTalk",
                Some(Path::new(
                    "/Applications/KakaoTalk.app/Contents/MacOS/KakaoTalk"
                ))
            ));
            assert!(MemoryInspector::can_terminate_process(
                "Acme",
                Some(Path::new(
                    "/Users/test/Applications/Acme.app/Contents/MacOS/Acme"
                ))
            ));
            assert!(!MemoryInspector::can_terminate_process(
                "spotlightknowledged",
                Some(Path::new("/System/Library/Frameworks/spotlightknowledged"))
            ));
            assert!(!MemoryInspector::can_terminate_process(
                "Terminal",
                Some(Path::new(
                    "/Applications/Terminal.app/Contents/MacOS/Terminal"
                ))
            ));
        }

        #[cfg(target_os = "windows")]
        {
            assert!(MemoryInspector::can_terminate_process(
                "KakaoTalk",
                Some(Path::new(
                    "C:\\Program Files\\Kakao\\KakaoTalk\\KakaoTalk.exe"
                ))
            ));
            assert!(MemoryInspector::can_terminate_process(
                "Acme",
                Some(Path::new(
                    "C:\\Users\\test\\AppData\\Local\\Programs\\Acme\\Acme.exe"
                ))
            ));
            assert!(!MemoryInspector::can_terminate_process(
                "csrss",
                Some(Path::new("C:\\Windows\\System32\\csrss.exe"))
            ));
            assert!(!MemoryInspector::can_terminate_process(
                "Terminal",
                Some(Path::new("C:\\Program Files\\WindowsApps\\wt.exe"))
            ));
        }

        assert!(!MemoryInspector::can_terminate_process("neati", None));
    }

    #[test]
    fn shared_protection_blocks_terminals_shells_and_system() {
        assert!(!MemoryInspector::can_terminate_process("Terminal", None));
        assert!(!MemoryInspector::can_terminate_process("iTerm2", None));
        assert!(!MemoryInspector::can_terminate_process("Ghostty", None));
        assert!(!MemoryInspector::can_terminate_process("neati", None));
    }

    #[test]
    fn protected_targets_are_rejected() {
        assert!(!MemoryInspector::can_terminate_process("Terminal", None));
        assert!(!MemoryInspector::can_terminate_process("neati", None));
    }
}
