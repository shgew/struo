use super::*;
use crate::ResourceLimits;
use tempfile::TempDir;

#[path = "destination_tests.rs"]
mod destination_aliases;
#[path = "directory_tests.rs"]
mod directory_membership;
#[path = "recovery_tests.rs"]
mod recovery;
#[path = "read_tests.rs"]
mod semantic_reads;

fn pool() -> Arc<ResourcePool> {
    Arc::new(ResourcePool::new(ResourceLimits::new(1, 8 * 1024 * 1024)))
}

fn path(value: &str) -> WorkspacePath {
    WorkspacePath::try_from(value).unwrap()
}

fn update(destination: &str, before: Option<&[u8]>, after: Option<(&str, &[u8])>) -> SourceUpdate {
    SourceUpdate {
        destination: path(destination),
        expected: before.map_or(SourceState::Absent, SourceState::of_bytes),
        change: after.map_or(SourceChange::Delete, |(file, bytes)| SourceChange::Output {
            path: path(file),
            digest: Digest::of_bytes(bytes),
        }),
    }
}

#[tokio::test]
async fn public_create_replace_delete_and_asymmetric_failure() {
    let workspace = TempDir::new().unwrap();
    let outputs = TempDir::new().unwrap();
    let root = workspace.path();
    std::fs::write(root.join("replace"), b"old").unwrap();
    std::fs::write(root.join("delete"), b"gone").unwrap();
    std::fs::write(outputs.path().join("one"), b"created").unwrap();
    std::fs::write(outputs.path().join("two"), b"replacement").unwrap();
    let transaction = SourceTransaction {
        guards: vec![],
        directories: vec![],
        reads: vec![],
        updates: vec![
            update("replace", Some(b"old"), Some(("two", b"replacement"))),
            update("delete", Some(b"gone"), None),
            update("create", None, Some(("one", b"created"))),
        ],
    };
    let encoded = serde_json::to_vec(&transaction).unwrap();
    let transaction: SourceTransaction = serde_json::from_slice(&encoded).unwrap();
    let proposal = transaction
        .check(root, outputs.path(), &pool())
        .await
        .unwrap();
    assert_eq!(proposal.updates[0].destination.as_str(), "create");
    assert!(!root.join(".struo").exists());
    assert!(!root.join("create").exists());
    assert_eq!(std::fs::read(root.join("replace")).unwrap(), b"old");

    std::fs::remove_file(outputs.path().join("two")).unwrap();
    assert!(transaction
        .apply(root, outputs.path(), &pool())
        .await
        .is_err());
    assert!(!root.join("create").exists());
    assert_eq!(std::fs::read(root.join("replace")).unwrap(), b"old");
    assert_eq!(std::fs::read(root.join("delete")).unwrap(), b"gone");
    std::fs::write(outputs.path().join("two"), b"replacement").unwrap();
    assert_eq!(
        transaction
            .apply(root, outputs.path(), &pool())
            .await
            .unwrap(),
        proposal
    );
    assert_eq!(std::fs::read(root.join("create")).unwrap(), b"created");
    assert_eq!(std::fs::read(root.join("replace")).unwrap(), b"replacement");
    assert!(!root.join("delete").exists());
}

#[tokio::test]
async fn changed_precondition_rejects_whole_set() {
    let workspace = TempDir::new().unwrap();
    let outputs = TempDir::new().unwrap();
    std::fs::write(workspace.path().join("z"), b"old").unwrap();
    std::fs::write(outputs.path().join("new"), b"new").unwrap();
    let transaction = SourceTransaction {
        guards: vec![],
        directories: vec![],
        reads: vec![],
        updates: vec![
            update("a", None, Some(("new", b"new"))),
            update("z", Some(b"old"), None),
        ],
    };
    transaction
        .check(workspace.path(), outputs.path(), &pool())
        .await
        .unwrap();
    std::fs::write(workspace.path().join("z"), b"edited").unwrap();
    assert!(transaction
        .apply(workspace.path(), outputs.path(), &pool())
        .await
        .is_err());
    assert!(!workspace.path().join("a").exists());
    assert_eq!(
        std::fs::read(workspace.path().join("z")).unwrap(),
        b"edited"
    );
}

#[tokio::test]
async fn dangerous_paths_and_aliases_are_rejected() {
    let workspace = TempDir::new().unwrap();
    std::fs::write(workspace.path().join("file"), b"old").unwrap();
    assert!(WorkspacePath::try_from("../escape").is_err());
    assert!(WorkspacePath::try_from("/absolute").is_err());
    for destination in ["", ".struo/x", ".STRUO/x"] {
        let transaction = SourceTransaction {
            guards: vec![],
            directories: vec![],
            reads: vec![],
            updates: vec![update(destination, None, None)],
        };
        assert!(transaction
            .check(workspace.path(), workspace.path(), &pool())
            .await
            .is_err());
    }
    let transaction = SourceTransaction {
        guards: vec![],
        directories: vec![],
        reads: vec![],
        updates: vec![update("file", Some(b"old"), Some(("file", b"old")))],
    };
    assert!(transaction
        .check(workspace.path(), workspace.path(), &pool())
        .await
        .is_err());
    std::fs::hard_link(
        workspace.path().join("file"),
        workspace.path().join("alias"),
    )
    .unwrap();
    let transaction = SourceTransaction {
        guards: vec![],
        directories: vec![],
        reads: vec![],
        updates: vec![update("alias", Some(b"old"), None)],
    };
    assert!(transaction
        .check(workspace.path(), workspace.path(), &pool())
        .await
        .is_err());
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(workspace.path(), workspace.path().join("link")).unwrap();
        let transaction = SourceTransaction {
            guards: vec![],
            directories: vec![],
            reads: vec![],
            updates: vec![update("link/file", Some(b"old"), None)],
        };
        assert!(transaction
            .check(workspace.path(), workspace.path(), &pool())
            .await
            .is_err());
    }
}

#[test]
fn missing_change_is_not_deletion() {
    assert!(serde_json::from_value::<SourceUpdate>(serde_json::json!({
        "destination": "file", "expected": {"kind": "absent"}
    }))
    .is_err());
}

#[test]
fn serialized_api_uses_raw_sha256_preimages() {
    let state = SourceState::of_bytes(b"abc");
    assert_eq!(
        serde_json::to_value(state).unwrap(),
        serde_json::json!({
            "kind": "sha256",
            "digest": "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        })
    );
    assert_ne!(state, SourceState::of_bytes(b"abc\n"));
    assert_ne!(
        SourceState::of_bytes(b"a\r\nb"),
        SourceState::of_bytes(b"a\nb")
    );
    assert_eq!(
        serde_json::to_value(SourceState::Absent).unwrap(),
        serde_json::json!({"kind":"absent"})
    );
    let record = update("destination", Some(b"abc"), Some(("generated", b"new")));
    assert_eq!(
        serde_json::to_value(record).unwrap(),
        serde_json::json!({
            "destination": "destination",
            "expected": {"kind":"sha256", "digest":"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"},
            "change": {"kind":"output", "path":"generated", "digest":Digest::of_bytes(b"new")}
        })
    );
}
