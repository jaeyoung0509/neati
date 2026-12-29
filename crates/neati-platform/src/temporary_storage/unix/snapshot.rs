//! The reviewed facts a later removal must find unchanged.
use super::*;

pub(in crate::temporary_storage) fn snapshot(
    environment: &PlatformEnvironment,
    root: &Path,
    path: &Path,
    cancel: &AtomicBool,
    framework: Option<neati_core::domain::storage::FrameworkGeneratedKind>,
) -> TemporaryUnitSnapshot {
    let mut result = TemporaryUnitSnapshot {
        framework,
        root: root.into(),
        path: path.into(),
        root_identity: FileIdentity::UNKNOWN,
        identity: FileIdentity::UNKNOWN,
        ancestors: vec![],
        fingerprint: String::new(),
        changed_at: None,
        physical_overlap: false,
        logical_bytes: None,
        allocated_bytes: None,
        newest_activity: None,
        partial: true,
        blocked_reason: None,
        contents: vec![],
    };
    let observed = (|| -> Result<(File, File, u32), String> {
        if (framework.is_none()
            && !environment
                .temporary_roots()
                .iter()
                .any(|stated| root == stated))
            || path == root
            || !path.starts_with(root)
        {
            return Err("The unit is outside the exact stated temporary roots.".into());
        }
        let uid = environment
            .current_user_id()
            .ok_or("The current-user ownership identity is unavailable.")?;
        let parent = open_root(root)?;
        let relative = path
            .strip_prefix(root)
            .map_err(|_| "The unit is outside its root")?;
        let mut cursor = parent
            .try_clone()
            .map_err(|_| "The root descriptor could not be held")?;
        let mut ancestors = vec![];
        let components = relative.components().collect::<Vec<_>>();
        for (index, component) in components.iter().enumerate() {
            let std::path::Component::Normal(name) = component else {
                return Err("Ambiguous temporary-unit components are refused.".into());
            };
            cursor = open_child(&cursor, name, index + 1 < components.len())?;
            if index + 1 < components.len() {
                let meta = cursor
                    .metadata()
                    .map_err(|_| "The reviewed ancestor could not be inspected")?;
                if meta.uid() != uid || meta.mode() & 0o022 != 0 {
                    return Err(
                        "The folder around this one belongs to, or can be changed by, another user."
                            .into(),
                    );
                }
                ancestors.push(identity(&meta));
            }
        }
        result.ancestors = ancestors;
        let child = cursor;
        Ok((parent, child, uid))
    })();
    match observed {
        Err(reason) => result.blocked_reason = Some(reason),
        Ok((parent, child, uid)) => {
            let (Ok(parent_meta), Ok(child_meta)) = (parent.metadata(), child.metadata()) else {
                result.blocked_reason = Some("Held unit metadata became unavailable.".into());
                result.contents.push(TemporaryContentKind::Unknown);
                return result;
            };
            result.root_identity = identity(&parent_meta);
            result.identity = identity(&child_meta);
            result.changed_at = Some((child_meta.ctime(), child_meta.ctime_nsec()));
            let mut tree = Tree::for_unit(framework);
            tree.walk(&child, Path::new(""), 0, parent_meta.dev(), uid, cancel);
            result.logical_bytes = (tree.entries > 0).then_some(tree.logical);
            result.allocated_bytes = (tree.entries > 0).then_some(tree.allocated);
            result.physical_overlap = tree.physical_overlap;
            result.newest_activity = (tree.newest != 0).then_some(tree.newest);
            result.partial = tree.reason.is_some();
            result.blocked_reason = tree.refusal();
            result.fingerprint = crate::digest_hex(tree.hash.finalize());
            if tree.build {
                result.contents.push(TemporaryContentKind::BuildOutput);
            }
            if tree.source {
                result.contents.push(TemporaryContentKind::SourceCheckout);
            }
            if tree.git {
                result.contents.push(TemporaryContentKind::GitMetadata);
            }
            if tree.session {
                result
                    .contents
                    .push(TemporaryContentKind::BrowserOrSessionData);
            }
        }
    }
    if result.contents.is_empty() {
        result.contents.push(TemporaryContentKind::Unknown);
    }
    result
}
