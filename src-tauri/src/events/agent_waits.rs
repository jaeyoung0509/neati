//! Tells the windows, and the person, that an agent waits (#613).

use tauri::{AppHandle, Emitter};

use super::notifications::show_if_permitted;

pub struct TauriWaitAnnouncer {
    app: AppHandle,
}

impl TauriWaitAnnouncer {
    pub fn new(app: AppHandle) -> Self {
        Self { app }
    }
}

impl crate::services::agent_waits::WaitAnnouncer for TauriWaitAnnouncer {
    fn changed(&self) {
        let _ = self.app.emit("agent-waits-changed", ());
    }

    fn notify(&self, title: &str, body: &str) {
        show_if_permitted(&self.app, "agent-waits", title, body);
    }
}
