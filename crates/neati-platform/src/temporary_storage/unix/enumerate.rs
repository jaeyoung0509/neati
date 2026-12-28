//! Which entries of the temporary roots are reviewed as one unit.
use super::*;

pub(in crate::temporary_storage) fn enumerate(
    environment: &PlatformEnvironment,
) -> (Vec<(PathBuf, PathBuf)>, Vec<String>, bool) {
    let mut roots = environment.temporary_roots();
    roots.sort_by_key(|root| root.components().count());
    let mut seen = Vec::<(PathBuf, FileIdentity)>::new();
    let mut units = Vec::new();
    let mut notes = Vec::new();
    let mut partial = false;
    for root in roots {
        if seen.iter().any(|(parent, _)| root.starts_with(parent)) {
            continue;
        }
        let directory = match open_root(&root) {
            Ok(dir) => dir,
            Err(reason) => {
                notes.push(format!("{}: {reason}", root.display()));
                partial = true;
                continue;
            }
        };
        let entity = match directory.metadata() {
            Ok(metadata) => identity(&metadata),
            Err(_) => {
                notes.push(format!(
                    "{}: root metadata became unavailable",
                    root.display()
                ));
                partial = true;
                continue;
            }
        };
        if seen.iter().any(|(_, other)| other.same_entity(entity)) {
            continue;
        }
        seen.push((root.clone(), entity));
        match names(&directory, MAX_TEMPORARY_UNITS.saturating_sub(units.len())) {
            Ok((children, truncated)) => {
                partial |= truncated;
                for name in children {
                    units.push((root.clone(), root.join(name)));
                }
            }
            Err(reason) => {
                partial = true;
                notes.push(format!("{}: {reason}", root.display()));
            }
        }
    }
    if partial {
        notes.push(
            "The bounded temporary inventory is partial; unmeasured locations are not zero.".into(),
        );
    }
    (units, notes, partial)
}
