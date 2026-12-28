//! The real terminal: taking it over, and always giving it back.
//!
//! Raw mode and the alternate screen outlive a process that forgets them, so
//! every way out goes through [`restore`]: a normal return and an error drop
//! [`Screen`], a panic on the interface thread runs the hook, and signals
//! reach the event loop as a message.

use std::io::{IsTerminal, Stdout};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Once;

use ratatui::backend::CrosstermBackend;
use ratatui::crossterm::cursor::Show;
use ratatui::crossterm::event::{DisableBracketedPaste, EnableBracketedPaste};
use ratatui::crossterm::execute;
use ratatui::crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen,
};
use ratatui::Terminal;

/// Whether this process holds the terminal right now.
static HELD: AtomicBool = AtomicBool::new(false);
static HOOK: Once = Once::new();

/// Why the interface cannot open here, if it cannot.
pub fn refusal() -> Option<String> {
    refusal_for(
        std::io::stdin().is_terminal() && std::io::stdout().is_terminal(),
        std::env::var("TERM").ok().as_deref(),
    )
}

pub(super) fn refusal_for(attached: bool, term: Option<&str>) -> Option<String> {
    let reason = if !attached {
        "`neati ui` needs a terminal for both input and output."
    } else if term == Some("dumb") {
        "`neati ui` cannot draw on this terminal (TERM=dumb)."
    } else {
        return None;
    };
    Some(format!(
        "{reason} Use `neati clean` to preview, `neati status` or `neati ai` instead; each takes --json."
    ))
}

/// The person asked for no colour (<https://no-color.org>).
pub fn no_color() -> bool {
    std::env::var_os("NO_COLOR").is_some_and(|value| !value.is_empty())
}

pub struct Screen {
    pub terminal: Terminal<CrosstermBackend<Stdout>>,
}

impl Screen {
    /// Takes the terminal over. A failure partway gives it back first.
    pub fn open() -> Result<Self, String> {
        restore_on_panic();
        HELD.store(true, Ordering::SeqCst);
        // Pasted text then arrives as one event, which the interface ignores,
        // instead of as keys that could confirm a removal.
        let opened = enable_raw_mode()
            .and_then(|()| {
                execute!(
                    std::io::stdout(),
                    EnterAlternateScreen,
                    EnableBracketedPaste
                )
            })
            .and_then(|()| Terminal::new(CrosstermBackend::new(std::io::stdout())));
        match opened {
            Ok(terminal) => Ok(Self { terminal }),
            Err(error) => {
                restore();
                Err(format!("The terminal could not be opened: {error}"))
            }
        }
    }
}

impl Drop for Screen {
    fn drop(&mut self) {
        restore();
    }
}

/// Gives the terminal back. Safe to call twice; failures have nowhere to go.
fn restore() {
    if HELD.swap(false, Ordering::SeqCst) {
        let _ = execute!(
            std::io::stdout(),
            DisableBracketedPaste,
            LeaveAlternateScreen,
            Show
        );
        let _ = disable_raw_mode();
    }
}

/// A panic on the interface thread restores the terminal before the message
/// prints. One on a worker thread is reported by its job, so printing it would
/// only tear the screen; it goes to the log.
fn restore_on_panic() {
    HOOK.call_once(|| {
        let interface = std::thread::current().id();
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            if HELD.load(Ordering::SeqCst) && std::thread::current().id() != interface {
                crate::diagnostics::log_error("cli", "A background task panicked in neati ui.");
                return;
            }
            restore();
            previous(info);
        }));
    });
}

#[cfg(test)]
mod tests {
    use super::refusal_for;

    #[test]
    fn a_pipe_or_a_dumb_terminal_is_pointed_at_the_other_commands() {
        for (attached, term) in [(false, Some("xterm")), (true, Some("dumb"))] {
            let refusal = refusal_for(attached, term).expect("refused");
            for command in ["neati clean", "neati status", "neati ai", "--json"] {
                assert!(refusal.contains(command), "{refusal}");
            }
        }
        assert_eq!(refusal_for(true, Some("xterm-256color")), None);
        assert_eq!(refusal_for(true, None), None);
    }
}
