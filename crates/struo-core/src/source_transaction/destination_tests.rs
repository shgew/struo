use super::*;

#[tokio::test]
async fn ordinary_same_parent_multifile_creation_preserves_the_complete_set() {
    let workspace = TempDir::new().unwrap();
    let outputs = TempDir::new().unwrap();
    std::fs::write(workspace.path().join("0-existing"), b"old").unwrap();
    std::fs::write(outputs.path().join("one"), b"new").unwrap();
    std::fs::write(outputs.path().join("two"), b"checksum").unwrap();
    let transaction = SourceTransaction {
        guards: vec![],
        directories: vec![],
        reads: vec![],
        updates: vec![
            update("0-existing", Some(b"old"), None),
            update("manifest", None, Some(("one", b"new"))),
            update("checksums", None, Some(("two", b"checksum"))),
        ],
    };
    let proposal = transaction
        .check(workspace.path(), outputs.path(), &pool())
        .await
        .unwrap();
    assert_eq!(std::fs::read_dir(workspace.path()).unwrap().count(), 1);
    std::fs::remove_file(outputs.path().join("two")).unwrap();
    assert!(transaction
        .apply(workspace.path(), outputs.path(), &pool())
        .await
        .is_err());
    assert!(!workspace.path().join("manifest").exists());
    assert!(!workspace.path().join("checksums").exists());
    assert_eq!(
        std::fs::read(workspace.path().join("0-existing")).unwrap(),
        b"old"
    );
    assert!(!workspace
        .path()
        .join(".struo/source-transactions/active")
        .exists());
    std::fs::write(outputs.path().join("two"), b"checksum").unwrap();
    assert_eq!(
        transaction
            .apply(workspace.path(), outputs.path(), &pool())
            .await
            .unwrap(),
        proposal
    );
    assert_eq!(
        std::fs::read(workspace.path().join("manifest")).unwrap(),
        b"new"
    );
    assert_eq!(
        std::fs::read(workspace.path().join("checksums")).unwrap(),
        b"checksum"
    );
    assert!(!workspace.path().join("0-existing").exists());
}

#[tokio::test]
async fn absent_destinations_in_distinct_physical_parents_are_supported() {
    let workspace = TempDir::new().unwrap();
    let outputs = TempDir::new().unwrap();
    std::fs::create_dir(workspace.path().join("left")).unwrap();
    std::fs::create_dir(workspace.path().join("right")).unwrap();
    std::fs::write(outputs.path().join("new"), b"new").unwrap();
    let transaction = SourceTransaction {
        guards: vec![],
        directories: vec![],
        reads: vec![],
        updates: vec![
            update("left/lock", None, Some(("new", b"new"))),
            update("right/lock", None, Some(("new", b"new"))),
        ],
    };
    let proposal = transaction
        .check(workspace.path(), outputs.path(), &pool())
        .await
        .unwrap();
    assert_eq!(std::fs::read_dir(workspace.path()).unwrap().count(), 2);
    assert_eq!(
        transaction
            .apply(workspace.path(), outputs.path(), &pool())
            .await
            .unwrap(),
        proposal
    );
    assert_eq!(
        std::fs::read(workspace.path().join("left/lock")).unwrap(),
        b"new"
    );
    assert_eq!(
        std::fs::read(workspace.path().join("right/lock")).unwrap(),
        b"new"
    );
}

#[cfg(target_os = "macos")]
#[tokio::test]
async fn filesystem_equivalent_existing_destinations_are_rejected_on_macos() {
    for (first, alias) in [("A", "a"), ("é", "e\u{301}")] {
        for replacement in [false, true] {
            let workspace = TempDir::new().unwrap();
            let outputs = TempDir::new().unwrap();
            std::fs::write(workspace.path().join(first), b"old").unwrap();
            if !workspace.path().join(alias).exists() {
                eprintln!("filesystem does not equate {first:?} with {alias:?}; skipping pair");
                continue;
            }
            std::fs::write(outputs.path().join("new"), b"new").unwrap();
            let after = replacement.then_some(("new", &b"new"[..]));
            let transaction = SourceTransaction {
                guards: vec![],
                directories: vec![],
                reads: vec![],
                updates: vec![
                    update(first, Some(b"old"), after),
                    update(alias, Some(b"old"), after),
                ],
            };
            let error = transaction
                .check(workspace.path(), outputs.path(), &pool())
                .await
                .unwrap_err();
            assert!(error.to_string().contains("resolve to the same file"));
            assert_eq!(std::fs::read_dir(workspace.path()).unwrap().count(), 1);
            assert!(transaction
                .apply(workspace.path(), outputs.path(), &pool())
                .await
                .is_err());
            assert_eq!(std::fs::read(workspace.path().join(first)).unwrap(), b"old");
            assert_eq!(std::fs::read(workspace.path().join(alias)).unwrap(), b"old");
            assert!(!workspace
                .path()
                .join(".struo/source-transactions/active")
                .exists());
        }
    }
}
