use super::super::{
    filesystem::Directory,
    journal::{self, Active},
    prepare,
};
use super::*;

fn staged(workspace: &TempDir, outputs: &TempDir) -> (Directory, Active, prepare::Prepared) {
    std::fs::write(workspace.path().join("b"), b"old").unwrap();
    std::fs::write(workspace.path().join("c"), b"deleted").unwrap();
    std::fs::write(outputs.path().join("new"), b"new").unwrap();
    let transaction = SourceTransaction {
        guards: vec![],
        directories: vec![],
        reads: vec![],
        updates: vec![
            update("a", None, Some(("new", b"new"))),
            update("b", Some(b"old"), Some(("new", b"new"))),
            update("c", Some(b"deleted"), None),
        ],
    };
    let root = Directory::open(workspace.path()).unwrap();
    let output_root = Directory::open(outputs.path()).unwrap();
    let prepared = prepare::prepare(&transaction, &root, &output_root).unwrap();
    let active = Active::create(&journal::state_directory(&root).unwrap()).unwrap();
    prepare::stage(&prepared, &active).unwrap();
    active.write_journal(&prepared.proposal).unwrap();
    (root, active, prepared)
}

#[tokio::test]
async fn interrupted_publication_recovers_create_replace_delete() {
    let workspace = TempDir::new().unwrap();
    let outputs = TempDir::new().unwrap();
    let (_, active, prepared) = staged(&workspace, &outputs);
    prepare::publish(&prepared, &active).unwrap();
    assert!(SourceTransaction::recover(workspace.path(), &pool())
        .await
        .unwrap());
    assert!(!workspace.path().join("a").exists());
    assert_eq!(std::fs::read(workspace.path().join("b")).unwrap(), b"old");
    assert_eq!(
        std::fs::read(workspace.path().join("c")).unwrap(),
        b"deleted"
    );
    assert!(!SourceTransaction::recover(workspace.path(), &pool())
        .await
        .unwrap());
}

#[test]
fn asymmetric_publication_failure_rolls_back_earlier_files() {
    let workspace = TempDir::new().unwrap();
    let outputs = TempDir::new().unwrap();
    let (root, active, prepared) = staged(&workspace, &outputs);
    active.new_file(1).unwrap().remove().unwrap();
    assert!(prepare::publish(&prepared, &active).is_err());
    assert_eq!(std::fs::read(workspace.path().join("a")).unwrap(), b"new");
    assert!(!workspace.path().join("b").exists());
    journal::rollback(&root, &active, &prepared.proposal).unwrap();
    assert!(!workspace.path().join("a").exists());
    assert_eq!(std::fs::read(workspace.path().join("b")).unwrap(), b"old");
    assert_eq!(
        std::fs::read(workspace.path().join("c")).unwrap(),
        b"deleted"
    );
}

#[tokio::test]
async fn recovery_preserves_external_edits_and_performs_no_partial_rollback() {
    for replace_identity in [false, true] {
        let workspace = TempDir::new().unwrap();
        let outputs = TempDir::new().unwrap();
        let (_, active, prepared) = staged(&workspace, &outputs);
        prepare::publish(&prepared, &active).unwrap();
        if replace_identity {
            std::fs::remove_file(workspace.path().join("b")).unwrap();
            std::fs::write(workspace.path().join("b"), b"new").unwrap();
        } else {
            std::fs::write(workspace.path().join("b"), b"external").unwrap();
        }
        assert!(SourceTransaction::recover(workspace.path(), &pool())
            .await
            .is_err());
        assert_eq!(std::fs::read(workspace.path().join("a")).unwrap(), b"new");
        assert_eq!(
            std::fs::read(workspace.path().join("b")).unwrap(),
            if replace_identity {
                &b"new"[..]
            } else {
                &b"external"[..]
            }
        );
        assert!(!workspace.path().join("c").exists());
        assert_eq!(
            active.old_file(1).unwrap().state().unwrap(),
            SourceState::of_bytes(b"old")
        );
    }
}

#[tokio::test]
async fn recovery_resumes_after_restoring_backup_link() {
    let workspace = TempDir::new().unwrap();
    let outputs = TempDir::new().unwrap();
    let (_, active, prepared) = staged(&workspace, &outputs);
    prepare::publish(&prepared, &active).unwrap();
    let root = Directory::open(workspace.path()).unwrap();
    active
        .old_file(2)
        .unwrap()
        .link_to(&root.slot(Path::new("c")).unwrap())
        .unwrap();
    assert!(SourceTransaction::recover(workspace.path(), &pool())
        .await
        .unwrap());
    assert_eq!(
        std::fs::read(workspace.path().join("c")).unwrap(),
        b"deleted"
    );
}

#[tokio::test]
async fn committed_journal_cleanup_keeps_published_files() {
    let workspace = TempDir::new().unwrap();
    let outputs = TempDir::new().unwrap();
    let (_, active, prepared) = staged(&workspace, &outputs);
    prepare::publish(&prepared, &active).unwrap();
    active.commit().unwrap();
    assert!(SourceTransaction::recover(workspace.path(), &pool())
        .await
        .unwrap());
    assert_eq!(std::fs::read(workspace.path().join("a")).unwrap(), b"new");
    assert_eq!(std::fs::read(workspace.path().join("b")).unwrap(), b"new");
    assert!(!workspace.path().join("c").exists());
}

#[tokio::test]
async fn changed_precondition_after_staging_prevents_first_publication() {
    let workspace = TempDir::new().unwrap();
    let outputs = TempDir::new().unwrap();
    let (_, active, prepared) = staged(&workspace, &outputs);
    std::fs::write(workspace.path().join("c"), b"external").unwrap();
    assert!(prepare::publish(&prepared, &active).is_err());
    assert!(!workspace.path().join("a").exists());
    assert_eq!(std::fs::read(workspace.path().join("b")).unwrap(), b"old");
    assert_eq!(
        std::fs::read(workspace.path().join("c")).unwrap(),
        b"external"
    );
}

#[tokio::test]
async fn recovery_bounds_accepted_byte_size_name_lists_and_preserves_journal() {
    let workspace = TempDir::new().unwrap();
    let active = workspace.path().join(".struo/source-transactions/active");
    std::fs::create_dir_all(&active).unwrap();
    let raw = format!(
        "{{\"version\":1,\"proposal\":{{\"updates\":[],\"directories\":[{{\"path\":\"\",\"entries\":[{}]}}]}}}}",
        vec!["\"\""; 170_000].join(",")
    );
    assert!(raw.len() <= MAX_RECORD_BYTES);
    std::fs::write(active.join("journal.json"), &raw).unwrap();
    std::fs::write(active.join("old-0"), b"backup").unwrap();
    std::fs::write(workspace.path().join("lock"), b"outsider").unwrap();
    let low = Arc::new(ResourcePool::new(ResourceLimits::new(1, MEMORY_BYTES - 1)));
    assert!(matches!(
        SourceTransaction::recover(workspace.path(), &low).await,
        Err(SourceTransactionError::Admission(_))
    ));
    let exact = Arc::new(ResourcePool::new(ResourceLimits::new(1, MEMORY_BYTES)));
    let error = SourceTransaction::recover(workspace.path(), &exact)
        .await
        .unwrap_err();
    assert!(error
        .to_string()
        .contains("too many source transaction records"));
    assert_eq!(
        std::fs::read(active.join("journal.json")).unwrap(),
        raw.as_bytes()
    );
    assert_eq!(std::fs::read(active.join("old-0")).unwrap(), b"backup");
    assert_eq!(
        std::fs::read(workspace.path().join("lock")).unwrap(),
        b"outsider"
    );
}

#[tokio::test]
async fn check_and_apply_reject_insufficient_admission_before_filesystem_work() {
    let workspace = TempDir::new().unwrap();
    let missing_outputs = workspace.path().join("missing");
    let transaction = SourceTransaction {
        guards: vec![],
        updates: vec![],
        reads: vec![],
        directories: vec![],
    };
    let low = Arc::new(ResourcePool::new(ResourceLimits::new(1, MEMORY_BYTES - 1)));
    assert!(matches!(
        transaction
            .check(workspace.path(), &missing_outputs, &low)
            .await,
        Err(SourceTransactionError::Admission(_))
    ));
    assert!(matches!(
        transaction
            .apply(workspace.path(), &missing_outputs, &low)
            .await,
        Err(SourceTransactionError::Admission(_))
    ));
    assert_eq!(std::fs::read_dir(workspace.path()).unwrap().count(), 0);
}

#[tokio::test]
async fn recovery_bounds_repeated_map_keys_without_removing_backups() {
    let workspace = TempDir::new().unwrap();
    let active = workspace.path().join(".struo/source-transactions/active");
    std::fs::create_dir_all(&active).unwrap();
    let proposal = [
        "{\"updates\":[{\"destination\":\"lock\",\"expected\":{\"kind\":\"absent\"},\"change\":{\"kind\":\"delete\",\"x\":{",
        &vec!["\"\":0"; 80_000].join(","),
        "}}}]}",
    ].concat();
    let raw = format!("{{\"version\":1,\"proposal\":{proposal}}}");
    assert!(raw.len() < MAX_RECORD_BYTES);
    std::fs::write(active.join("journal.json"), &raw).unwrap();
    std::fs::write(active.join("old-0"), b"backup").unwrap();
    std::fs::write(workspace.path().join("lock"), b"outsider").unwrap();
    let exact = Arc::new(ResourcePool::new(ResourceLimits::new(1, MEMORY_BYTES)));
    let error = SourceTransaction::recover(workspace.path(), &exact)
        .await
        .unwrap_err();
    assert!(
        error
            .to_string()
            .contains("too many source transaction map entries"),
        "{error}"
    );
    assert_eq!(
        std::fs::read(active.join("journal.json")).unwrap(),
        raw.as_bytes()
    );
    assert_eq!(std::fs::read(active.join("old-0")).unwrap(), b"backup");
    assert_eq!(
        std::fs::read(workspace.path().join("lock")).unwrap(),
        b"outsider"
    );
}
