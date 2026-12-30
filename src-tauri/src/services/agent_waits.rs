//! Agents that wait for the person (#613).
//!
//! Connecting an agent is the person's own choice. From then on its hooks
//! reach [`AgentWaits::hear`] through a private socket; nothing is polled, and
//! what is known lives only as long as neati runs.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::UNIX_EPOCH;

use neati_core::domain::agent_waits::{SessionKey, SessionLook, Wait, WaitKind, WaitList};
use neati_platform::{unix_timestamp, PlatformCapabilitiesProvider, PlatformEnvironment};

use super::SettingsAuthority;
use crate::agent_activity::hooks::{self, HookedTool, Hooks};
use crate::agent_waits::{owner_app, AgentMessage};
use crate::git::GitDirectory;
use crate::models::ai_profiles::AiProfileTool;
use crate::models::{
    AgentIntegrationInfo, AgentIntegrationResult, AgentWait, CapabilityAccess, PlatformFeature,
};

/// Other tools neati lists, whose old marker can still be removed.
const TOOLS_WITHOUT_HOOKS: [&str; 6] = [
    "antigravity",
    "cursor",
    "grok",
    "copilot",
    "gemini",
    "opencode",
];

/// Where news about waiting agents goes.
pub trait WaitAnnouncer: Send + Sync {
    /// The list changed, so an open window reads it again.
    fn changed(&self);
    fn notify(&self, title: &str, body: &str);
}

/// What neati remembers of a session to tell whether it still waits.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Facts {
    project: String,
    transcript: Option<PathBuf>,
    pid: Option<u32>,
}

pub struct AgentWaits {
    environment: Arc<PlatformEnvironment>,
    capabilities: Arc<dyn PlatformCapabilitiesProvider>,
    settings: Arc<SettingsAuthority>,
    /// neati's own program, which the agents' hooks start.
    program: Option<PathBuf>,
    list: Mutex<WaitList<Facts>>,
    announcer: OnceLock<Arc<dyn WaitAnnouncer>>,
}

impl AgentWaits {
    pub fn new(
        environment: Arc<PlatformEnvironment>,
        capabilities: Arc<dyn PlatformCapabilitiesProvider>,
        settings: Arc<SettingsAuthority>,
        program: Option<PathBuf>,
    ) -> Self {
        Self {
            environment,
            capabilities,
            settings,
            program,
            list: Mutex::new(WaitList::default()),
            announcer: OnceLock::new(),
        }
    }

    /// Starts hearing hooks on `socket`. Another running neati keeps it.
    pub fn listen(self: &Arc<Self>, socket: &Path, announcer: Arc<dyn WaitAnnouncer>) {
        let _ = self.announcer.set(announcer);
        let waits = self.clone();
        let started = neati_platform::local_events::listen(socket, move |bytes| {
            if let Some(message) = AgentMessage::parse(&bytes) {
                waits.hear(message, unix_timestamp());
            }
        });
        if let Err(error) = started {
            crate::diagnostics::log_error(
                "agent-waits",
                &format!("Agents cannot tell neati that they wait: {error}"),
            );
        }
    }

    fn hear(&self, message: AgentMessage, now: u64) {
        let facts = Facts {
            project: message
                .cwd
                .as_deref()
                .and_then(|cwd| project_name(Path::new(cwd), &self.environment))
                .unwrap_or_else(|| "a project".to_string()),
            transcript: message.transcript.map(PathBuf::from),
            pid: message.pid,
        };
        let key = SessionKey {
            tool_id: message.tool_id,
            session_id: message.session_id,
        };
        let news = lock(&self.list).hear(key, message.signal, facts, now);
        let Some(announcer) = self.announcer.get() else {
            return;
        };
        announcer.changed();
        if let Some((title, body)) = news.and_then(|wait| self.words(&wait)) {
            announcer.notify(&title, &body);
        }
    }

    /// The notification for a new wait, when the person wants that kind.
    fn words(&self, wait: &Wait<Facts>) -> Option<(String, String)> {
        let wanted = self.settings.snapshot().ok()?.agent_notifications;
        let asked_for = match wait.kind {
            WaitKind::Answered => wanted.notify_on_turn_completed,
            WaitKind::Approval | WaitKind::Input => wanted.notify_on_approval_or_input,
        };
        if !wanted.enabled || !asked_for {
            return None;
        }
        let project = if wanted.hide_project_basename {
            "a project"
        } else {
            &wait.facts.project
        };
        let body = match wait.kind {
            WaitKind::Approval => format!("Needs your permission in {project}."),
            WaitKind::Input => format!("Has a question in {project}."),
            WaitKind::Answered => format!("Finished in {project}."),
        };
        Some((tool_name(&wait.key.tool_id).to_string(), body))
    }

    pub fn current(&self) -> Vec<AgentWait> {
        self.current_at(unix_timestamp())
    }

    fn current_at(&self, now: u64) -> Vec<AgentWait> {
        lock(&self.list)
            .current(now, look)
            .into_iter()
            .map(|wait| AgentWait {
                id: id(&wait.key),
                tool_name: tool_name(&wait.key.tool_id).to_string(),
                tool_id: wait.key.tool_id,
                project: wait.facts.project,
                kind: wait.kind,
                since: wait.since,
            })
            .collect()
    }

    /// Brings forward the app whose window the agent runs in.
    pub fn show(&self, wait_id: &str) -> Result<(), String> {
        let wait = lock(&self.list)
            .current(unix_timestamp(), look)
            .into_iter()
            .find(|wait| id(&wait.key) == wait_id)
            .ok_or("This agent is not waiting any more.")?;
        let app = wait
            .facts
            .pid
            .and_then(owner_app::of_process)
            .ok_or("neati could not tell which window it runs in.")?;
        neati_platform::system_actions::open_app(&app)
    }

    pub fn integrations(&self) -> Result<Vec<AgentIntegrationInfo>, String> {
        self.require(CapabilityAccess::Inspect)?;
        let home = self.home()?;
        Ok([HookedTool::Claude, HookedTool::Codex]
            .into_iter()
            .map(|tool| self.hooks(tool, &home).info())
            .chain(
                TOOLS_WITHOUT_HOOKS
                    .iter()
                    .map(|tool| hooks::legacy_info(tool, &home)),
            )
            .collect())
    }

    pub fn connect(&self, tool_id: &str) -> Result<AgentIntegrationResult, String> {
        self.require(CapabilityAccess::Mutate)?;
        let tool = HookedTool::from_id(tool_id).ok_or("This tool cannot tell neati anything.")?;
        let program = self
            .program
            .as_deref()
            .filter(|program| neati_platform::login_item::is_installed_app(program))
            .ok_or("Open neati from the Applications folder first.")?;
        self.hooks(tool, &self.home()?).connect(program)
    }

    pub fn disconnect(&self, tool_id: &str) -> Result<AgentIntegrationResult, String> {
        self.require(CapabilityAccess::Mutate)?;
        let home = self.home()?;
        match HookedTool::from_id(tool_id) {
            Some(tool) => self.hooks(tool, &home).disconnect(),
            None => hooks::remove_legacy_marker(tool_id, &home),
        }
    }

    fn hooks(&self, tool: HookedTool, home: &Path) -> Hooks {
        let profile = match tool {
            HookedTool::Claude => AiProfileTool::Claude,
            HookedTool::Codex => AiProfileTool::Codex,
        };
        let profiles = self
            .settings
            .snapshot()
            .map(|settings| settings.ai_tool_profiles)
            .unwrap_or_default();
        Hooks::new(
            tool,
            home,
            profiles
                .into_iter()
                .filter(|added| added.tool == profile)
                .map(|added| PathBuf::from(added.path)),
        )
    }

    fn require(&self, access: CapabilityAccess) -> Result<(), String> {
        self.capabilities
            .capabilities()
            .require(PlatformFeature::AiIntegrations, access)
            .map_err(|error| error.to_string())
    }

    fn home(&self) -> Result<PathBuf, String> {
        self.environment
            .user_home()
            .ok_or_else(|| "The home folder is not available.".to_string())
    }
}

fn tool_name(tool_id: &str) -> &'static str {
    HookedTool::from_id(tool_id).map_or("An agent", HookedTool::display_name)
}

fn id(key: &SessionKey) -> String {
    format!("{}:{}", key.tool_id, key.session_id)
}

fn look(facts: &Facts) -> SessionLook {
    SessionLook {
        gone: facts.pid.is_some_and(neati_platform::process::is_gone),
        last_activity: facts
            .transcript
            .as_deref()
            .and_then(|file| std::fs::symlink_metadata(file).ok())
            .filter(std::fs::Metadata::is_file)
            .and_then(|found| found.modified().ok())
            .and_then(|at| at.duration_since(UNIX_EPOCH).ok())
            .map(|at| at.as_secs()),
    }
}

/// "neati", or "neati · login-fix" inside a linked worktree.
fn project_name(cwd: &Path, environment: &PlatformEnvironment) -> Option<String> {
    let root = crate::agent_activity::projects::project_root(cwd, environment)?;
    let name = |folder: &Path| Some(folder.file_name()?.to_string_lossy().into_owned());
    let own = name(&root)?;
    let main = match crate::git::git_directory(&root, environment) {
        GitDirectory::Resolved { git_dir, identity }
            if git_dir != identity && identity.ends_with(".git") =>
        {
            identity.parent().and_then(name)
        }
        _ => None,
    };
    Some(match main {
        Some(main) if main != own => format!("{main} · {own}"),
        _ => own,
    })
}

fn lock(list: &Mutex<WaitList<Facts>>) -> MutexGuard<'_, WaitList<Facts>> {
    // What waits is a disposable reading.
    list.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[cfg(all(test, unix))]
#[path = "agent_waits_tests.rs"]
mod tests;
