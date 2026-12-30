//! Looking up newer versions of installed apps (#610).
//!
//! Everything here is asked for by a person pressing a button; nothing runs on
//! a timer. The list of installed apps never leaves this Mac: Homebrew's whole
//! public catalogue is downloaded and matched here, and an app's own feed is
//! asked the way that app's updater asks it. `neati_core::domain::app_updates`
//! decides what an answer means.

pub mod appcast_xml;
pub mod bundle;
pub mod catalogue;
pub mod homebrew;
pub mod web;
