use super::*;

#[tokio::test]
async fn retained_git_outputs_reject_symlinked_ancestors_without_mutating_external_trees() {
    let origin = tempfile::tempdir().unwrap();
    let revision = repository(origin.path());
    let workspace = tempfile::tempdir().unwrap();
    let external = tempfile::tempdir().unwrap();
    let storage = tempfile::tempdir().unwrap();
    let cache = struo_cas::CacheProvider::open_local(storage.path());
    let runner = Runner::with_cache(cache.clone(), workspace.path(), RunOpts::default());
    let acquired = runner.run(&action(origin.path(), &revision)).await.unwrap();
    std::fs::remove_dir_all(workspace.path().join("out")).unwrap();
    std::fs::create_dir(external.path().join("source")).unwrap();
    std::fs::write(
        external.path().join("source/sentinel"),
        b"external original",
    )
    .unwrap();
    std::os::unix::fs::symlink(external.path(), workspace.path().join("out")).unwrap();

    let error = crate::materialize_outputs(&acquired.result, workspace.path(), &cache)
        .await
        .unwrap_err();
    assert!(error.to_string().contains("symbolic link"), "{error}");
    assert_eq!(
        std::fs::read(external.path().join("source/sentinel")).unwrap(),
        b"external original"
    );
    assert!(!external.path().join("source/data").exists());
    assert!(std::fs::read_dir(external.path()).unwrap().all(|entry| {
        !entry
            .unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with(".struo-")
    }));
}

async fn gitfile_source_is_preserved(cached: bool) {
    let origin = tempfile::tempdir().unwrap();
    let revision = repository(origin.path());
    let workspace = tempfile::tempdir().unwrap();
    let storage = tempfile::tempdir().unwrap();
    let runner = Runner::new(
        Cas::open(storage.path()),
        workspace.path(),
        RunOpts::default(),
    );
    let requested = action(origin.path(), &revision);
    let metadata = workspace.path().join("out/source");
    if cached {
        runner.run(&requested).await.unwrap();
        std::fs::remove_dir_all(&metadata).unwrap();
    }
    std::fs::create_dir_all(metadata.parent().unwrap()).unwrap();
    git(
        origin.path(),
        &[
            "init",
            "--quiet",
            "--separate-git-dir",
            metadata.to_str().unwrap(),
        ],
    );
    assert!(origin.path().join(".git").is_file());
    let head = std::fs::read(metadata.join("HEAD")).unwrap();
    let error = runner.run(&requested).await.unwrap_err();
    assert!(error.to_string().contains("gitfile"), "{error}");
    assert_eq!(std::fs::read(metadata.join("HEAD")).unwrap(), head);
    assert_eq!(git(origin.path(), &["rev-parse", "HEAD"]), revision);
    git(origin.path(), &["fsck", "--strict"]);
}

#[tokio::test]
async fn git_acquire_rejects_gitfile_sources_without_destroying_metadata() {
    gitfile_source_is_preserved(false).await;
}

#[tokio::test]
async fn git_acquire_cache_restore_rejects_gitfile_sources_without_destroying_metadata() {
    gitfile_source_is_preserved(true).await;
}
