//! Asks a running application to quit before it is removed (#604).
//!
//! The window names an app it was shown; the bundle path comes from the backend
//! inventory and the processes from a fresh snapshot, and the answer is the
//! same short-lived lease every other quit in neati uses.
use std::collections::HashMap;
use std::path::Path;
use std::time::Duration;

use crate::metrics::memory_termination::MemoryLeaseMember;
use crate::models::{AppQuitPreview, CapabilityAccess, PlatformFeature};

impl super::StorageService {
    pub async fn preview_app_quit(&self, app_id: &str) -> Result<AppQuitPreview, String> {
        self.platform_capabilities
            .capabilities()
            .require(
                PlatformFeature::ProcessTermination,
                CapabilityAccess::Mutate,
            )
            .map_err(|error| error.to_string())?;
        let record = self.listed_app(app_id)?;
        let by_hand = format!(
            "neati can’t quit {}. Quit it yourself, then try again.",
            record.app.name
        );
        if record.app.is_system_protected {
            return Err(by_hand);
        }
        let quit = self
            .quit_dependencies
            .clone()
            .ok_or_else(|| by_hand.clone())?;
        let observation = quit.sampler.get_observation(Duration::ZERO).await?;
        let bundle = record.path.canonicalize().map_err(|_| by_hand.clone())?;
        let groups = groups_of(&bundle, &observation.termination_candidates).ok_or(by_hand)?;
        Ok(AppQuitPreview {
            name: record.app.name,
            lease_ids: quit.lease(groups),
        })
    }
}

type Group = (String, Vec<MemoryLeaseMember>);

/// The process groups that belong to one bundle, the app itself first. `None`
/// when nothing in it can be quit, or when a group also holds a process from
/// somewhere else: quitting that group would stop more than the person named.
fn groups_of(
    bundle: &Path,
    candidates: &HashMap<String, Vec<MemoryLeaseMember>>,
) -> Option<Vec<Group>> {
    let inside = |member: &MemoryLeaseMember| {
        member
            .exe
            .as_ref()
            .is_some_and(|exe| exe.starts_with(bundle))
    };
    let mut groups: Vec<Group> = candidates
        .iter()
        .filter(|(_, members)| members.iter().any(inside))
        .map(|(name, members)| (name.clone(), members.clone()))
        .collect();
    if groups.is_empty()
        || groups
            .iter()
            .any(|(_, members)| !members.iter().all(inside))
    {
        return None;
    }
    let main = bundle.join("Contents/MacOS");
    groups.sort_by_key(|(name, members)| {
        let is_main = members.iter().any(|member| {
            member
                .exe
                .as_ref()
                .is_some_and(|exe| exe.parent() == Some(main.as_path()))
        });
        (!is_main, name.clone())
    });
    Some(groups)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::process_owner::ProcessOwner;

    fn member(pid: u32, exe: Option<&str>) -> MemoryLeaseMember {
        MemoryLeaseMember {
            pid,
            owner: ProcessOwner::current(),
            start_time: 1,
            exe: exe.map(Into::into),
            group: "group".into(),
        }
    }

    #[test]
    fn only_processes_inside_the_bundle_are_asked_to_quit() {
        let bundle = Path::new("/Applications/Figma.app");
        let main = member(2, Some("/Applications/Figma.app/Contents/MacOS/Figma"));
        let helper = member(
            3,
            Some("/Applications/Figma.app/Contents/Frameworks/H.app/Contents/MacOS/H"),
        );
        let lookalike = member(4, Some("/Applications/Figma.app.old/Contents/MacOS/Figma"));
        let groups = |entries: Vec<(&str, Vec<MemoryLeaseMember>)>| {
            groups_of(
                bundle,
                &entries
                    .into_iter()
                    .map(|(name, members)| (name.to_string(), members))
                    .collect(),
            )
            .map(|groups| groups.into_iter().map(|(name, _)| name).collect::<Vec<_>>())
        };
        assert_eq!(
            groups(vec![
                ("A helper", vec![helper]),
                ("Figma", vec![main.clone()]),
                ("Other", vec![lookalike.clone()])
            ]),
            Some(vec!["Figma".to_string(), "A helper".to_string()])
        );
        assert_eq!(
            groups(vec![("Figma", vec![main.clone(), lookalike.clone()])]),
            None
        );
        assert_eq!(groups(vec![("Figma", vec![main, member(5, None)])]), None);
        assert_eq!(groups(vec![("Other", vec![lookalike])]), None);
    }
}
