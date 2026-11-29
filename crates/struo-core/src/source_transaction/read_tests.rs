use super::super::{
    filesystem::Directory,
    journal::{self, Active},
    prepare,
};
use super::*;

fn fixture() -> (TempDir, TempDir, SourceTransaction) {
    let workspace = TempDir::new().unwrap();
    let outputs = TempDir::new().unwrap();
    std::fs::write(workspace.path().join("manifest"), b"inputs").unwrap();
    std::fs::write(workspace.path().join("lock"), b"old").unwrap();
    std::fs::write(outputs.path().join("new"), b"resolved").unwrap();
    let transaction = SourceTransaction {
        directories: vec![],
        reads: vec![SourceRead {
            path: path("manifest"),
            expected: SourceState::of_bytes(b"inputs"),
            mode: None,
        }],
        updates: vec![update("lock", Some(b"old"), Some(("new", b"resolved")))],
    };
    (workspace, outputs, transaction)
}

#[tokio::test]
async fn semantic_file_mode_changes_reject_publication_without_byte_changes() {
    use std::os::unix::fs::PermissionsExt;
    let (workspace, outputs, original) = fixture();
    let manifest = workspace.path().join("manifest");
    std::fs::set_permissions(&manifest, std::fs::Permissions::from_mode(0o640)).unwrap();
    let mut value = serde_json::to_value(&original).unwrap();
    value["reads"][0]["mode"] = serde_json::json!(0o640);
    let transaction =
        SourceTransaction::from_json_slice(&serde_json::to_vec(&value).unwrap()).unwrap();
    transaction
        .check(workspace.path(), outputs.path(), &pool())
        .await
        .unwrap();
    std::fs::set_permissions(&manifest, std::fs::Permissions::from_mode(0o750)).unwrap();
    assert!(transaction
        .check(workspace.path(), outputs.path(), &pool())
        .await
        .is_err());
    assert!(transaction
        .apply(workspace.path(), outputs.path(), &pool())
        .await
        .is_err());
    assert_eq!(std::fs::read(manifest).unwrap(), b"inputs");
    assert_eq!(
        std::fs::read(workspace.path().join("lock")).unwrap(),
        b"old"
    );
    for (expected, modes) in [
        (SourceState::of_bytes(b"inputs"), vec![0o10000]),
        (SourceState::Absent, vec![0o640]),
        (SourceState::of_bytes(b"inputs"), vec![0o750, 0o640]),
    ] {
        let mut invalid = original.clone();
        invalid.reads = modes
            .into_iter()
            .map(|mode| SourceRead {
                path: path("manifest"),
                expected,
                mode: Some(mode),
            })
            .collect();
        assert!(invalid
            .check(workspace.path(), outputs.path(), &pool())
            .await
            .is_err());
    }
}

#[tokio::test]
async fn stale_manifest_rejects_check_and_apply_with_unchanged_lock() {
    let (workspace, outputs, transaction) = fixture();
    transaction
        .check(workspace.path(), outputs.path(), &pool())
        .await
        .unwrap();
    assert!(!workspace.path().join(".struo").exists());
    std::fs::write(workspace.path().join("manifest"), b"edited").unwrap();
    assert!(transaction
        .check(workspace.path(), outputs.path(), &pool())
        .await
        .is_err());
    assert!(transaction
        .apply(workspace.path(), outputs.path(), &pool())
        .await
        .is_err());
    assert_eq!(
        std::fs::read(workspace.path().join("lock")).unwrap(),
        b"old"
    );
    assert!(!workspace
        .path()
        .join(".struo/source-transactions/active")
        .exists());
}

#[tokio::test]
async fn observed_absence_becoming_present_rejects_publication() {
    for name in ["config", "settings/config"] {
        let (workspace, outputs, mut transaction) = fixture();
        transaction.reads.push(SourceRead {
            path: path(name),
            expected: SourceState::Absent,
            mode: None,
        });
        transaction
            .check(workspace.path(), outputs.path(), &pool())
            .await
            .unwrap();
        if name.contains('/') {
            std::fs::create_dir(workspace.path().join("settings")).unwrap();
        }
        std::fs::write(workspace.path().join(name), b"new input").unwrap();
        assert!(transaction
            .apply(workspace.path(), outputs.path(), &pool())
            .await
            .is_err());
        assert_eq!(
            std::fs::read(workspace.path().join("lock")).unwrap(),
            b"old"
        );
        assert_eq!(
            std::fs::read(workspace.path().join(name)).unwrap(),
            b"new input"
        );
    }
}

#[tokio::test]
async fn valid_manifest_and_lock_transaction_reports_normalized_reads() {
    let (workspace, outputs, mut transaction) = fixture();
    transaction.reads.push(transaction.reads[0].clone());
    transaction.reads.push(SourceRead {
        path: path("lock"),
        expected: SourceState::of_bytes(b"old"),
        mode: None,
    });
    let proposal = transaction
        .check(workspace.path(), outputs.path(), &pool())
        .await
        .unwrap();
    assert_eq!(proposal.reads.len(), 2);
    assert_eq!(proposal.reads[0].path.as_str(), "lock");
    assert_eq!(proposal.reads[1].path.as_str(), "manifest");
    assert_eq!(
        transaction
            .apply(workspace.path(), outputs.path(), &pool())
            .await
            .unwrap(),
        proposal
    );
    assert_eq!(
        std::fs::read(workspace.path().join("manifest")).unwrap(),
        b"inputs"
    );
    assert_eq!(
        std::fs::read(workspace.path().join("lock")).unwrap(),
        b"resolved"
    );
}

#[test]
fn read_preconditions_are_rechecked_after_staging() {
    use std::os::unix::fs::PermissionsExt;
    for permission_only in [false, true] {
        let (workspace, outputs, mut transaction) = fixture();
        let manifest = workspace.path().join("manifest");
        std::fs::set_permissions(&manifest, std::fs::Permissions::from_mode(0o640)).unwrap();
        transaction.reads[0].mode = Some(0o640);
        let root = Directory::open(workspace.path()).unwrap();
        let prepared = prepare::prepare(
            &transaction,
            &root,
            &Directory::open(outputs.path()).unwrap(),
        )
        .unwrap();
        let active = Active::create(&journal::state_directory(&root).unwrap()).unwrap();
        prepare::stage(&prepared, &active).unwrap();
        active.write_journal(&prepared.proposal).unwrap();
        if permission_only {
            std::fs::set_permissions(&manifest, std::fs::Permissions::from_mode(0o750)).unwrap();
        } else {
            std::fs::write(&manifest, b"edited after staging").unwrap();
        }
        assert!(prepare::publish(&prepared, &active).is_err());
        assert_eq!(
            std::fs::read(workspace.path().join("lock")).unwrap(),
            b"old"
        );
        journal::rollback(&root, &active, &prepared.proposal).unwrap();
    }
}

#[tokio::test]
async fn recovery_does_not_require_old_semantic_inputs_or_read_write_preimages() {
    let (workspace, outputs, mut transaction) = fixture();
    transaction.reads.push(SourceRead {
        path: path("lock"),
        expected: SourceState::of_bytes(b"old"),
        mode: None,
    });
    let root = Directory::open(workspace.path()).unwrap();
    let prepared = prepare::prepare(
        &transaction,
        &root,
        &Directory::open(outputs.path()).unwrap(),
    )
    .unwrap();
    let active = Active::create(&journal::state_directory(&root).unwrap()).unwrap();
    prepare::stage(&prepared, &active).unwrap();
    active.write_journal(&prepared.proposal).unwrap();
    prepare::publish(&prepared, &active).unwrap();
    std::fs::write(workspace.path().join("manifest"), b"external edit").unwrap();
    assert!(SourceTransaction::recover(workspace.path(), &pool())
        .await
        .unwrap());
    assert_eq!(
        std::fs::read(workspace.path().join("manifest")).unwrap(),
        b"external edit"
    );
    assert_eq!(
        std::fs::read(workspace.path().join("lock")).unwrap(),
        b"old"
    );
}

#[tokio::test]
async fn conflicting_reads_and_read_write_expectations_are_clear_errors() {
    for read_write in [false, true] {
        let (workspace, outputs, mut transaction) = fixture();
        let name = if read_write { "lock" } else { "manifest" };
        transaction.reads.push(SourceRead {
            path: path(name),
            expected: SourceState::Absent,
            mode: None,
        });
        let error = transaction
            .check(workspace.path(), outputs.path(), &pool())
            .await
            .unwrap_err();
        assert!(error.to_string().contains("conflicting"));
        assert_eq!(
            std::fs::read(workspace.path().join("lock")).unwrap(),
            b"old"
        );
        assert!(!workspace.path().join(".struo").exists());
    }
}

#[test]
fn legacy_serialized_transactions_and_proposals_default_to_no_reads() {
    let legacy = serde_json::json!({"updates": []});
    let transaction: SourceTransaction = serde_json::from_value(legacy.clone()).unwrap();
    let proposal: SourceProposal = serde_json::from_value(legacy.clone()).unwrap();
    assert!(transaction.reads.is_empty());
    assert!(proposal.reads.is_empty());
    assert!(transaction.directories.is_empty());
    assert!(proposal.directories.is_empty());
    assert_eq!(serde_json::to_value(transaction).unwrap(), legacy);
    assert_eq!(serde_json::to_value(proposal).unwrap(), legacy);
}

#[tokio::test]
async fn semantic_read_paths_never_follow_symlinks() {
    let (workspace, outputs, mut transaction) = fixture();
    let external = TempDir::new().unwrap();
    std::fs::write(external.path().join("manifest"), b"inputs").unwrap();
    std::os::unix::fs::symlink(external.path(), workspace.path().join("link")).unwrap();
    transaction.reads[0].path = path("link/manifest");
    assert!(transaction
        .check(workspace.path(), outputs.path(), &pool())
        .await
        .is_err());
    assert_eq!(
        std::fs::read(workspace.path().join("lock")).unwrap(),
        b"old"
    );
}
