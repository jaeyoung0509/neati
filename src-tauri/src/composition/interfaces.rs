//! Binding the interface-agnostic use cases to the services (#498).
//!
//! The driving ports an adapter may call are built here, from the same
//! `DesktopState` the window uses, and each driven port is bound to its
//! in-process adapter here and nowhere else. An adapter receives only the
//! ports; it never sees a service or reaches into `DesktopState`.

use std::sync::Arc;

use crate::agent_leftovers::NativeProcessTable;
use crate::agent_sessions::picker::NativeBundlePicker;
use crate::commands::DesktopState;
use crate::file_share::picker::{NativeInboxFolderPicker, NativeShareFilePicker};
use crate::file_share::transport::NativeShareTransport;
use crate::services::account_launch::{AccountLaunchService, OpenAccounts};
use crate::services::agent_leftovers::{AgentLeftovers, LeftoverProcesses};
use crate::services::agent_sessions::care::{RemovalAdapters, SessionCareService};
use crate::services::agent_sessions::desk::SessionDesk;
use crate::services::agent_sessions::ports::{KeepSessions, SessionLibrary};
use crate::services::agent_sessions::AgentSessionLibrary;
use crate::services::command_line::CommandLineService;
use crate::services::file_share::desk::ShareDesk;
use crate::services::file_share::inbox::InboxDesk;
use crate::services::insights::{InsightQueries, MachineInsights};
use crate::services::one_button_clean::adapters::{
    ServiceCacheCleanup, ServiceProjectCleanup, ServiceWorktreeCleanup,
};
use crate::services::one_button_clean::ports::CleanUseCase;
use crate::services::one_button_clean::sessions::OneButtonSessions;
use crate::services::one_button_clean::OneButtonClean;
use crate::services::task_finish::TaskFinish;

/// The driving ports an interface adapter is given.
#[derive(Clone)]
pub struct ApplicationPorts {
    pub clean: Arc<dyn CleanUseCase>,
    /// The same use case for an interface that shows a preview and executes
    /// it later by id (the window and the Quick Panel).
    pub clean_sessions: Arc<OneButtonSessions>,
    pub insights: Arc<dyn InsightQueries>,
    /// The `neati` command and the agent skill (#500).
    pub command_line: Arc<CommandLineService>,
    /// Agent session inventory and bundles (#508, #509).
    pub sessions: Arc<dyn SessionLibrary>,
    /// Copies of sessions in neati's own folder (#588). Deleting one is held
    /// by the window's desk only.
    pub session_copies: Arc<dyn KeepSessions>,
    /// The same library for the window, with held previews and system
    /// dialogs.
    pub session_desk: Arc<SessionDesk>,
    /// Sending files from this Mac (#580).
    pub share_desk: Arc<ShareDesk>,
    /// Receiving files into one picked folder (#636).
    pub inbox_desk: Arc<InboxDesk>,
    /// Processes finished agent sessions left running.
    pub leftovers: Arc<dyn LeftoverProcesses>,
    /// Finishing the task a worktree was made for (#591).
    pub finish: Arc<TaskFinish>,
    /// Opening a tool as one of the person's accounts (#590).
    pub accounts: Arc<dyn OpenAccounts>,
}

pub fn application_ports(state: &DesktopState) -> ApplicationPorts {
    let caches = Arc::new(ServiceCacheCleanup::new(
        state.cleanup.clone(),
        state.settings.clone(),
        state.catalog_failure(),
    ));
    let projects = Arc::new(ServiceProjectCleanup::new(
        state.storage.clone(),
        state.settings.clone(),
    ));
    let worktrees = Arc::new(ServiceWorktreeCleanup::new(state.worktrees.clone()));
    let clean: Arc<dyn CleanUseCase> = Arc::new(OneButtonClean::new(caches, projects, worktrees));
    let sessions: Arc<dyn SessionLibrary> =
        Arc::new(AgentSessionLibrary::new(state.environment.clone()));
    let processes = Arc::new(NativeProcessTable::new(state.environment.clone()));
    let session_care = Arc::new(SessionCareService::new(
        state.environment.clone(),
        RemovalAdapters {
            processes: processes.clone(),
            use_probe: Arc::new(|paths| {
                neati_platform::open_files::observe_open_files_batch(paths, &|| false)
            }),
            backend: Arc::new(neati_platform::NativeRemovalBackend),
        },
    ));
    let leftovers: Arc<dyn LeftoverProcesses> = Arc::new(AgentLeftovers::new(
        processes,
        state.environment.user_home(),
    ));
    let share_transport = Arc::new(NativeShareTransport::new(state.environment.clone()));
    ApplicationPorts {
        finish: Arc::new(TaskFinish::new(
            state.worktrees.clone(),
            leftovers.clone(),
            sessions.clone(),
            session_care.clone(),
        )),
        accounts: Arc::new(AccountLaunchService::new(
            state.environment.clone(),
            state.settings.clone(),
        )),
        leftovers,
        session_desk: Arc::new(SessionDesk::new(
            sessions.clone(),
            session_care.clone(),
            session_care.clone(),
            Arc::new(NativeBundlePicker),
        )),
        sessions,
        session_copies: session_care,
        share_desk: Arc::new(ShareDesk::new(
            Arc::new(NativeShareFilePicker),
            share_transport.clone(),
        )),
        inbox_desk: Arc::new(InboxDesk::new(
            Arc::new(NativeInboxFolderPicker),
            share_transport,
            Arc::new(neati_platform::NativeSystemActions::new()),
            state.environment.user_home(),
        )),
        clean_sessions: Arc::new(OneButtonSessions::new(clean.clone())),
        clean,
        insights: Arc::new(MachineInsights::new(
            state.system.clone(),
            state.cleanup.clone(),
            state.storage.clone(),
            state.ai.clone(),
        )),
        // The running executable is a process fact observed here, once, as
        // the login item observes it.
        command_line: Arc::new(CommandLineService::new(
            state.environment.clone(),
            std::env::current_exe().ok(),
        )),
    }
}
