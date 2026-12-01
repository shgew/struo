use std::collections::BTreeMap;
use std::fs::File;
use std::os::unix::fs::MetadataExt;

use super::filesystem::{invalid, Slot};
use super::{SourceTransactionResult, SourceUpdate};

mod native;

#[derive(Clone)]
enum NamePolicy {
    ByteExact,
    AsciiCaseFold,
    #[cfg(target_vendor = "apple")]
    Apple {
        case_sensitive: bool,
    },
    Unknown(String),
}

impl NamePolicy {
    fn key(&self, name: &str) -> Result<String, String> {
        match self {
            Self::ByteExact => Ok(name.to_owned()),
            Self::AsciiCaseFold if name.is_ascii() => Ok(name.to_ascii_lowercase()),
            Self::AsciiCaseFold => Err("non-ASCII names on a casefold directory require filesystem-specific Unicode folding".into()),
            #[cfg(target_vendor = "apple")]
            Self::Apple { case_sensitive } => {
                let normalized = native::canonical(name)?;
                if *case_sensitive { Ok(normalized) }
                else if name.is_ascii() { Ok(normalized.to_ascii_lowercase()) }
                else { Err("non-ASCII names on a case-insensitive Apple volume require filesystem-specific Unicode folding".into()) }
            }
            Self::Unknown(reason) => Err(reason.clone()),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Identity(u64, u64);

impl Identity {
    fn read(file: &File) -> SourceTransactionResult<Self> {
        let metadata = file.metadata()?;
        Ok(Self(metadata.dev(), metadata.ino()))
    }
}

pub(super) fn validate(
    updates: &[SourceUpdate],
    destinations: &[Slot],
    sources: &[Option<File>],
) -> SourceTransactionResult<()> {
    validate_with_policy(updates, destinations, sources, native::policy)
}

fn validate_with_policy(
    updates: &[SourceUpdate],
    destinations: &[Slot],
    sources: &[Option<File>],
    detect: impl Fn(&File) -> NamePolicy,
) -> SourceTransactionResult<()> {
    let mut files = BTreeMap::new();
    let mut absent_parents = BTreeMap::new();
    for ((update, destination), source) in updates.iter().zip(destinations).zip(sources) {
        let path = &update.destination;
        if let Some(source) = source {
            if let Some(previous) = files.insert(Identity::read(source)?, path) {
                return Err(invalid(format!(
                    "destinations `{previous}` and `{path}` resolve to the same file"
                )));
            }
        } else {
            let (_, names) = absent_parents
                .entry(Identity::read(&destination.directory.0)?)
                .or_insert_with(|| (&*destination.directory.0, Vec::new()));
            let name = destination
                .name
                .to_str()
                .ok_or_else(|| invalid("non-UTF8 destination name"))?;
            names.push((path, name));
        }
    }
    for (_, (parent, names)) in absent_parents {
        if names.len() < 2 {
            continue;
        }
        let policy = detect(parent);
        let mut keys = BTreeMap::new();
        for (path, name) in names {
            let key = policy.key(name).map_err(|reason| invalid(format!(
                "cannot establish distinct absent destination slots in the physical parent of `{path}`: {reason}; transaction was not published"
            )))?;
            if let Some(previous) = keys.insert(key, path) {
                return Err(invalid(format!(
                    "absent destinations `{previous}` and `{path}` are filesystem-equivalent"
                )));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::source_transaction::filesystem::Directory;
    use crate::{SourceChange, SourceState, WorkspacePath};
    use std::path::Path;

    fn update(path: &str) -> SourceUpdate {
        SourceUpdate {
            destination: WorkspacePath::try_from(path).unwrap(),
            expected: SourceState::of_bytes(b"old"),
            change: SourceChange::Delete,
        }
    }

    #[test]
    fn identical_file_descriptors_are_rejected_without_hard_links() {
        let root = tempfile::tempdir().unwrap();
        std::fs::write(root.path().join("file"), b"old").unwrap();
        let first = Directory::open(root.path()).unwrap();
        let second = Directory::open(root.path()).unwrap();
        let slots = [
            first.slot(Path::new("file")).unwrap(),
            second.slot(Path::new("file")).unwrap(),
        ];
        let sources = [slots[0].open().unwrap(), slots[1].open().unwrap()];
        assert_eq!(sources[0].as_ref().unwrap().metadata().unwrap().nlink(), 1);
        let error = validate(&[update("A"), update("a")], &slots, &sources).unwrap_err();
        assert!(error.to_string().contains("resolve to the same file"));
        assert_eq!(std::fs::read(root.path().join("file")).unwrap(), b"old");
    }

    #[test]
    fn independent_parent_descriptors_share_the_same_absence_guard() {
        let root = tempfile::tempdir().unwrap();
        let first = Directory::open(root.path()).unwrap();
        let second = Directory::open(root.path()).unwrap();
        let slots = [
            first.slot(Path::new("A")).unwrap(),
            second.slot(Path::new("a")).unwrap(),
        ];
        let sources = [slots[0].open().unwrap(), slots[1].open().unwrap()];
        let error = validate_with_policy(&[update("A"), update("a")], &slots, &sources, |_| {
            NamePolicy::AsciiCaseFold
        })
        .unwrap_err();
        assert!(error.to_string().contains("filesystem-equivalent"));
        assert_eq!(std::fs::read_dir(root.path()).unwrap().count(), 0);
    }

    #[test]
    fn unknown_and_ambiguous_policies_fail_without_a_journal() {
        let root = tempfile::tempdir().unwrap();
        let directory = Directory::open(root.path()).unwrap();
        let slots = [
            directory.slot(Path::new("manifest")).unwrap(),
            directory.slot(Path::new("é")).unwrap(),
        ];
        for policy in [
            NamePolicy::Unknown("unsupported filesystem test policy".into()),
            NamePolicy::AsciiCaseFold,
        ] {
            let error = validate_with_policy(
                &[update("manifest"), update("é")],
                &slots,
                &[None, None],
                |_| policy.clone(),
            )
            .unwrap_err();
            assert!(error
                .to_string()
                .contains("cannot establish distinct absent destination slots"));
            assert_eq!(std::fs::read_dir(root.path()).unwrap().count(), 0);
        }
    }

    #[test]
    fn supported_name_policies_preserve_ordinary_multifile_sets() {
        for policy in [NamePolicy::ByteExact, NamePolicy::AsciiCaseFold] {
            assert_ne!(
                policy.key("manifest").unwrap(),
                policy.key("checksums").unwrap()
            );
        }
        assert_ne!(
            NamePolicy::ByteExact.key("A").unwrap(),
            NamePolicy::ByteExact.key("a").unwrap()
        );
        assert_eq!(
            NamePolicy::AsciiCaseFold.key("A").unwrap(),
            NamePolicy::AsciiCaseFold.key("a").unwrap()
        );
        assert_ne!(
            NamePolicy::ByteExact.key("é").unwrap(),
            NamePolicy::ByteExact.key("e\u{301}").unwrap()
        );
    }
}
