//! `Neati agent-event <tool> <pid>`: what an agent's hook starts (#613).
//!
//! It says nothing and always succeeds. Output of a prompt hook would become
//! part of the prompt, and a failing hook can keep an agent from stopping.

use std::io::Read;

use crate::agent_waits::{from_hook, MAX_HOOK_INPUT_BYTES, SOCKET_FILE_NAME};

pub fn run(arguments: &[String]) -> i32 {
    let _ = deliver(arguments);
    0
}

fn deliver(arguments: &[String]) -> Option<()> {
    let tool = arguments.first()?;
    let pid = arguments.get(1).and_then(|pid| pid.parse().ok());
    let mut input = Vec::new();
    std::io::stdin()
        .lock()
        .take(MAX_HOOK_INPUT_BYTES)
        .read_to_end(&mut input)
        .ok()?;
    let message = from_hook(tool, &input, pid)?;
    let environment = neati_platform::PlatformEnvironment::native();
    let socket = crate::settings_store::config_dir(&environment)?.join(SOCKET_FILE_NAME);
    neati_platform::local_events::send(&socket, &serde_json::to_vec(&message).ok()?).ok()
}
