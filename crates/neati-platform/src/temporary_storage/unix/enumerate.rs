//! Which entries of the temporary roots are reviewed as one unit.
use super::*;

pub(in crate::temporary_storage) fn enumerate(
    environment: &PlatformEnvironment,
) -> TemporaryCandidates {
    let mut roots = environment.temporary_roots();
    roots.sort_by_key(|root| root.components().count());
    let mut seen = Vec::<(PathBuf, FileIdentity)>::new();
    let mut found = TemporaryCandidates::default();
    for root in roots {
        if seen.iter().any(|(parent, _)| root.starts_with(parent)) {
            continue;
        }
        let opened = open_root(&root).and_then(|directory| {
            let metadata = directory
                .metadata()
                .map_err(|_| "root metadata became unavailable")?;
            Ok((directory, identity(&metadata)))
        });
        let (directory, entity) = match opened {
            Ok(opened) => opened,
            Err(reason) => {
                found.miss(&root, &reason);
                continue;
            }
        };
        if seen.iter().any(|(_, other)| other.same_entity(entity)) {
            continue;
        }
        seen.push((root.clone(), entity));
        // Its own budget: another account can fill the shared folder, and
        // that must not hide what is in the person's own.
        let children = match names(&directory, MAX_ROOT_ENTRIES) {
            Ok((children, truncated)) => {
                found.partial |= truncated;
                children
            }
            Err(reason) => {
                found.miss(&root, &reason);
                continue;
            }
        };
        for name in children {
            if let Some(scratch) = open_agent_scratch(environment, &directory, &name) {
                match agent_units(&scratch, &root.join(&name), &root, MAX_ROOT_ENTRIES) {
                    Ok(units) => {
                        found.units.extend(units);
                        continue;
                    }
                    // Running sessions may be inside, so it is shown whole and
                    // never offered.
                    Err(reason) => {
                        found.miss(&root.join(&name), &reason);
                        found.units.push(TemporaryCandidate {
                            path: root.join(&name),
                            root: root.clone(),
                            kind: TemporaryCandidateKind::AgentShared,
                        });
                        continue;
                    }
                }
            }
            if holds_bytes(&directory, &name) {
                found.units.push(TemporaryCandidate {
                    path: root.join(name),
                    root: root.clone(),
                    kind: TemporaryCandidateKind::Direct,
                });
            } else {
                found.without_bytes += 1;
            }
        }
    }
    if found.partial {
        found.notes.push(
            "Some temporary locations could not be read, so there may be more than this.".into(),
        );
    }
    found
}

impl TemporaryCandidates {
    fn miss(&mut self, place: &Path, reason: &str) {
        self.partial = true;
        self.notes.push(format!("{}: {reason}", place.display()));
    }
}

/// Claude Code keeps every session's scratch files in `claude-<uid>`. Only that
/// exact private folder of the current user is opened.
fn open_agent_scratch(
    environment: &PlatformEnvironment,
    root: &File,
    name: &std::ffi::OsStr,
) -> Option<File> {
    let uid = environment.current_user_id()?;
    if name.to_str()? != format!("claude-{uid}") {
        return None;
    }
    let folder = open_child(root, name, true).ok()?;
    let metadata = folder.metadata().ok()?;
    (metadata.uid() == uid && metadata.mode() & 0o022 == 0).then_some(folder)
}

/// `claude-<uid>/<project>/<session id>` and `claude-<uid>/s/<12 digits>` are
/// one session each. Anything else there belongs to all sessions.
fn agent_units(
    scratch: &File,
    scratch_path: &Path,
    root: &Path,
    cap: usize,
) -> Result<Vec<TemporaryCandidate>, String> {
    let mut units = Vec::new();
    let mut push = |path: PathBuf, kind| {
        units.push(TemporaryCandidate {
            root: root.into(),
            path,
            kind,
        })
    };
    let (groups, mut truncated) = names(scratch, cap)?;
    for group in groups {
        let path = scratch_path.join(&group);
        let is_session = |name: &std::ffi::OsStr| {
            name.to_str().is_some_and(|name| {
                if group == "s" {
                    name.len() == 12 && name.bytes().all(|byte| byte.is_ascii_digit())
                } else {
                    uuid::Uuid::try_parse(name).is_ok()
                }
            })
        };
        let children = open_child(scratch, &group, true)
            .and_then(|folder| names(&folder, cap))
            .map(|(children, more)| {
                truncated |= more;
                children
            })
            .unwrap_or_default();
        if !children.iter().any(|name| is_session(name)) {
            push(path, TemporaryCandidateKind::AgentShared);
            continue;
        }
        for name in children {
            let kind = if is_session(&name) {
                TemporaryCandidateKind::AgentSession
            } else {
                TemporaryCandidateKind::AgentShared
            };
            push(path.join(name), kind);
        }
    }
    if truncated {
        return Err("The agent scratch folder holds too many entries to list one by one.".into());
    }
    Ok(units)
}

fn holds_bytes(directory: &File, name: &std::ffi::OsStr) -> bool {
    entry_status(directory, name)
        .is_ok_and(|status| matches!(status.st_mode & libc::S_IFMT, libc::S_IFREG | libc::S_IFDIR))
}
