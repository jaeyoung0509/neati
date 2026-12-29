//! What opens at login, as the window sees it (#611).

use crate::domain::startup::{
    StartupControl, StartupProgram, StartupScope, StartupState, StartupTrigger,
};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct StartupItem {
    /// Names this item to the backend until the list is read again.
    pub id: String,
    pub name: String,
    /// The company that signed the program, when it is signed.
    pub maker: Option<String>,
    /// The installed app it belongs to, when that is certain.
    pub app_name: Option<String>,
    /// launchd's own name for it, for looking it up elsewhere.
    pub label: String,
    /// The program it starts, for display only.
    pub program_path: Option<String>,
    pub scope: StartupScope,
    pub state: StartupState,
    pub trigger: StartupTrigger,
    pub program: StartupProgram,
    pub control: StartupControl,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct StartupInventory {
    pub items: Vec<StartupItem>,
    /// Folders or files that could not be read.
    pub unread: u32,
    /// launchd answered, so on and off are known.
    pub state_known: bool,
}
