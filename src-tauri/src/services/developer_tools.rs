//! Developer tools in one place (#614).
//!
//! The window sends ids from the last answer and never a name. Whatever is
//! about to change is asked about again right before: a tool must still have
//! the versions that were shown, a list of unneeded tools must still be the
//! same list, and a toolchain must still be free.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

use neati_platform::PlatformEnvironment;
use uuid::Uuid;

use super::SettingsAuthority;
use crate::developer_tools::homebrew::Formulae;
use crate::developer_tools::rustup::{answers_to, asked_for_in, is_owned, Rustup, Toolchain};
use crate::models::{
    RustToolchain, ToolReport, ToolUpdate, ToolchainUse, UnneededTool, UnneededTools,
};

const OLD_LIST: &str = "This list is out of date. Check again.";
const BUSY: &str = "Another tool is being changed. Try again when it is done.";
/// Folders looked into for a project's toolchain file.
const MOST_FOLDERS: usize = 4000;
/// `~/code/client/project`: a saved folder, a group, a project, a package.
const DEEPEST: usize = 3;

pub struct DeveloperTools {
    environment: Arc<PlatformEnvironment>,
    settings: Arc<SettingsAuthority>,
    formulae: Arc<dyn Formulae>,
    rustup: Arc<dyn Rustup>,
    updates: Mutex<Vec<ToolUpdate>>,
    unneeded: Mutex<Option<UnneededTools>>,
    toolchains: Mutex<Vec<RustToolchain>>,
    /// Homebrew and rustup each do one thing at a time.
    changing: Mutex<()>,
}

impl DeveloperTools {
    pub fn new(
        environment: Arc<PlatformEnvironment>,
        settings: Arc<SettingsAuthority>,
        formulae: Arc<dyn Formulae>,
        rustup: Arc<dyn Rustup>,
    ) -> Self {
        Self {
            environment,
            settings,
            formulae,
            rustup,
            updates: Mutex::default(),
            unneeded: Mutex::default(),
            toolchains: Mutex::default(),
            changing: Mutex::default(),
        }
    }

    /// Asks Homebrew once. Uses the network.
    pub fn check(&self) -> Result<ToolReport, String> {
        let _one = self.changing.try_lock().map_err(|_| BUSY.to_string())?;
        if !self.formulae.is_there() {
            return Ok(ToolReport {
                homebrew: false,
                refreshed: false,
                updates: Vec::new(),
                pinned: 0,
                unneeded: None,
            });
        }
        let refreshed = self.formulae.refresh();
        let outdated = self.formulae.outdated()?;
        let pinned = outdated.iter().filter(|tool| tool.pinned).count();
        let mut updates: Vec<ToolUpdate> = outdated
            .into_iter()
            .filter(|tool| !tool.pinned)
            .map(|tool| ToolUpdate {
                id: Uuid::new_v4().to_string(),
                asked_for: self.formulae.asked_for(&tool.name),
                name: tool.name,
                installed: tool.installed,
                newer: tool.newer,
            })
            .collect();
        updates.sort_by(|left, right| {
            (right.asked_for, &left.name).cmp(&(left.asked_for, &right.name))
        });
        let unneeded = self.list_unneeded()?;
        *lock(&self.updates) = updates.clone();
        Ok(ToolReport {
            homebrew: true,
            refreshed,
            updates,
            pinned: u32::try_from(pinned).unwrap_or(u32::MAX),
            unneeded,
        })
    }

    /// Updates one tool, and answers with the version that is there then.
    pub fn upgrade(&self, id: &str) -> Result<String, String> {
        let _one = self.changing.try_lock().map_err(|_| BUSY.to_string())?;
        let tool = lock(&self.updates)
            .iter()
            .find(|tool| tool.id == id)
            .cloned()
            .ok_or(OLD_LIST)?;
        let before = self.formulae.version(&tool.name).ok_or(OLD_LIST)?;
        if before != tool.installed {
            // Another tool's update brought this one along.
            if before == tool.newer {
                self.forget(id);
                return Ok(before);
            }
            return Err(OLD_LIST.to_string());
        }
        let outcome = self.formulae.upgrade(&tool.name);
        // What is there decides, not what Homebrew says about it.
        match (self.formulae.version(&tool.name), outcome) {
            (Some(now), _) if now != before => {
                self.forget(id);
                Ok(now)
            }
            (None, outcome) => Err(format!(
                "{} is not in its folder any more. {} In Terminal, run: brew reinstall {}",
                tool.name,
                outcome.err().unwrap_or_default(),
                tool.name
            )),
            (Some(_), Err(reason)) => Err(reason),
            (Some(_), Ok(())) => {
                Err("Homebrew finished, but it is still the same version.".to_string())
            }
        }
    }

    /// Removes the tools nothing needs, if they are still exactly those shown.
    pub fn remove_unneeded(&self, id: &str) -> Result<Option<UnneededTools>, String> {
        let _one = self.changing.try_lock().map_err(|_| BUSY.to_string())?;
        let shown = lock(&self.unneeded)
            .take_if(|shown| shown.id == id)
            .ok_or(OLD_LIST)?;
        let mut names: Vec<String> = shown.tools.into_iter().map(|tool| tool.name).collect();
        let mut now = self.formulae.unneeded()?;
        names.sort();
        now.sort();
        if names != now {
            return Err(OLD_LIST.to_string());
        }
        self.formulae.remove_unneeded()?;
        // Removing some can leave others that only they needed.
        self.list_unneeded()
    }

    pub fn toolchains(&self) -> Result<Vec<RustToolchain>, String> {
        let toolchains: Vec<RustToolchain> = self
            .judged_toolchains()?
            .into_iter()
            .map(|(toolchain, used_by)| RustToolchain {
                id: Uuid::new_v4().to_string(),
                bytes: if used_by == ToolchainUse::Linked {
                    0
                } else {
                    crate::developer_tools::allocated(&toolchain.path)
                },
                name: toolchain.name,
                used_by,
            })
            .collect();
        *lock(&self.toolchains) = toolchains.clone();
        Ok(toolchains)
    }

    pub fn remove_toolchain(&self, id: &str) -> Result<(), String> {
        let _one = self.changing.try_lock().map_err(|_| BUSY.to_string())?;
        let name = lock(&self.toolchains)
            .iter()
            .find(|toolchain| toolchain.id == id)
            .map(|toolchain| toolchain.name.clone())
            .ok_or(OLD_LIST)?;
        let (toolchain, used_by) = self
            .judged_toolchains()?
            .into_iter()
            .find(|(toolchain, _)| toolchain.name == name)
            .ok_or(OLD_LIST)?;
        match used_by {
            ToolchainUse::Free => {}
            ToolchainUse::Unknown => {
                return Err(format!(
                    "Not every project could be checked for {name}, so it stays."
                ))
            }
            _ => return Err(format!("{name} is in use now, so it stays.")),
        }
        let outcome = self.rustup.uninstall(&name);
        if toolchain.path.exists() {
            return Err(outcome
                .err()
                .unwrap_or_else(|| "rustup finished, but the toolchain is still there.".into()));
        }
        lock(&self.toolchains).retain(|toolchain| toolchain.id != id);
        Ok(())
    }

    fn forget(&self, id: &str) {
        lock(&self.updates).retain(|tool| tool.id != id);
    }

    fn list_unneeded(&self) -> Result<Option<UnneededTools>, String> {
        let names = self.formulae.unneeded()?;
        let unneeded = (!names.is_empty()).then(|| UnneededTools {
            id: Uuid::new_v4().to_string(),
            tools: names
                .into_iter()
                .map(|name| UnneededTool {
                    bytes: self.formulae.bytes(&name),
                    name,
                })
                .collect(),
        });
        lock(&self.unneeded).clone_from(&unneeded);
        Ok(unneeded)
    }

    fn judged_toolchains(&self) -> Result<Vec<(Toolchain, ToolchainUse)>, String> {
        let Some(toolchains) = self.rustup.toolchains()? else {
            return Ok(Vec::new());
        };
        let mut wanted = self.rustup.overrides()?;
        let (asking, all_looked_at) = self.projects_asking();
        wanted.extend(asking);
        Ok(toolchains
            .into_iter()
            .map(|toolchain| {
                let project = wanted
                    .iter()
                    .find(|(_, channel)| answers_to(&toolchain.name, channel));
                let used_by = if toolchain.default {
                    ToolchainUse::Default
                } else if !is_owned(&toolchain) {
                    ToolchainUse::Linked
                } else if let Some((folder, _)) = project {
                    ToolchainUse::Project {
                        name: folder.file_name().map_or_else(
                            || "a folder".to_string(),
                            |name| name.to_string_lossy().into_owned(),
                        ),
                    }
                } else if all_looked_at {
                    ToolchainUse::Free
                } else {
                    ToolchainUse::Unknown
                };
                (toolchain, used_by)
            })
            .collect())
    }

    /// Projects in the saved folders whose own file names a toolchain, and
    /// whether every folder was looked at.
    fn projects_asking(&self) -> (Vec<(PathBuf, String)>, bool) {
        let Ok(settings) = self.settings.snapshot() else {
            return (Vec::new(), false);
        };
        let saved = settings.project_folders;
        let home = self.environment.user_home();
        let mut waiting: Vec<(PathBuf, usize)> = saved
            .iter()
            .map(|folder| match (folder.strip_prefix("~/"), &home) {
                (Some(rest), Some(home)) => (home.join(rest), 0),
                _ => (PathBuf::from(folder), 0),
            })
            .collect();
        let mut found = Vec::new();
        let mut looked = 0;
        while let Some((folder, depth)) = waiting.pop() {
            looked += 1;
            if looked > MOST_FOLDERS {
                return (found, false);
            }
            if let Some(channel) = asked_for_in(&folder) {
                found.push((folder.clone(), channel));
            }
            if depth < DEEPEST {
                waiting.extend(subfolders(&folder).map(|folder| (folder, depth + 1)));
            }
        }
        (found, true)
    }
}

fn subfolders(folder: &Path) -> impl Iterator<Item = PathBuf> {
    std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .filter(|entry| {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            !name.starts_with('.') && !matches!(&*name, "node_modules" | "target" | "vendor")
        })
        .map(|entry| entry.path())
}

fn lock<T>(value: &Mutex<T>) -> MutexGuard<'_, T> {
    // Every value here is a disposable reading.
    value
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[cfg(test)]
#[path = "developer_tools_tests.rs"]
mod tests;
