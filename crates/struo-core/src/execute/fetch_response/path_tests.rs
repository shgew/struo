use super::tests::{action, execute, lease};
use crate::{Action, CacheState, RemoteIoLimits, RunOpts, Runner, WorkspacePath};

#[tokio::test]
async fn nested_source_and_root_destination_fail_before_modifying_files() {
    for root in [false, true] {
        let workspace = tempfile::tempdir().unwrap();
        std::fs::create_dir(workspace.path().join("response")).unwrap();
        let source = workspace.path().join("response/source");
        std::fs::write(&source, b"source").unwrap();
        std::fs::write(workspace.path().join("sentinel"), b"unrelated").unwrap();
        let mut requested = action(reqwest::Url::from_file_path(&source).unwrap().to_string());
        if root {
            if let Action::FetchResponse { destination, .. } = &mut requested {
                *destination = WorkspacePath::root();
            }
        }
        assert!(execute(
            &requested,
            workspace.path(),
            &lease(RemoteIoLimits::default()).await
        )
        .await
        .is_err());
        assert_eq!(std::fs::read(&source).unwrap(), b"source");
        assert_eq!(
            std::fs::read(workspace.path().join("sentinel")).unwrap(),
            b"unrelated"
        );
        assert!(!workspace.path().join("response/body").exists());
    }
}

#[cfg(unix)]
#[tokio::test]
async fn existing_source_alias_into_output_is_rejected_on_miss_and_hit() {
    for cached in [false, true] {
        let workspace = tempfile::tempdir().unwrap();
        let storage = tempfile::tempdir().unwrap();
        let source = workspace.path().join("source");
        std::fs::write(&source, b"source").unwrap();
        let requested = action(reqwest::Url::from_file_path(&source).unwrap().to_string());
        let runner = Runner::new(
            struo_cas::Cas::open(storage.path()),
            workspace.path(),
            RunOpts::default(),
        );
        if cached {
            runner.run(&requested).await.unwrap();
        } else {
            std::fs::create_dir(workspace.path().join("response")).unwrap();
            std::fs::write(workspace.path().join("response/body"), b"source").unwrap();
        }
        std::fs::write(workspace.path().join("response/sentinel"), b"unrelated").unwrap();
        std::fs::remove_file(&source).unwrap();
        std::os::unix::fs::symlink(workspace.path().join("response/body"), &source).unwrap();
        let error = runner.run(&requested).await.unwrap_err();
        assert!(error.to_string().contains("overlap"), "{error}");
        assert_eq!(std::fs::read(&source).unwrap(), b"source");
        assert_eq!(
            std::fs::read(workspace.path().join("response/sentinel")).unwrap(),
            b"unrelated"
        );
    }
}

#[cfg(unix)]
#[tokio::test]
async fn symlink_outputs_and_ancestors_are_rejected_on_miss_and_hit() {
    for cached in [false, true] {
        for ancestor in [false, true] {
            let workspace = tempfile::tempdir().unwrap();
            let external = tempfile::tempdir().unwrap();
            let storage = tempfile::tempdir().unwrap();
            let source = workspace.path().join("source");
            std::fs::write(&source, b"source").unwrap();
            std::fs::write(external.path().join("sentinel"), b"unrelated").unwrap();
            let mut requested = action(reqwest::Url::from_file_path(&source).unwrap().to_string());
            if ancestor {
                if let Action::FetchResponse { destination, .. } = &mut requested {
                    *destination = WorkspacePath::try_from("response/nested").unwrap();
                }
            }
            let runner = Runner::new(
                struo_cas::Cas::open(storage.path()),
                workspace.path(),
                RunOpts::default(),
            );
            if cached {
                runner.run(&requested).await.unwrap();
                std::fs::remove_dir_all(workspace.path().join("response")).unwrap();
            }
            std::os::unix::fs::symlink(external.path(), workspace.path().join("response")).unwrap();
            assert!(runner
                .run(&requested)
                .await
                .unwrap_err()
                .to_string()
                .contains("symbolic link"));
            assert_eq!(std::fs::read(&source).unwrap(), b"source");
            assert_eq!(
                std::fs::read(external.path().join("sentinel")).unwrap(),
                b"unrelated"
            );
            assert_eq!(std::fs::read_dir(external.path()).unwrap().count(), 1);
        }
    }
}

#[tokio::test]
async fn cached_local_observation_replays_when_origin_is_absent() {
    let workspace = tempfile::tempdir().unwrap();
    let storage = tempfile::tempdir().unwrap();
    let source = workspace.path().join("source");
    std::fs::write(&source, b"source").unwrap();
    let requested = action(reqwest::Url::from_file_path(&source).unwrap().to_string());
    let runner = Runner::new(
        struo_cas::Cas::open(storage.path()),
        workspace.path(),
        RunOpts::default(),
    );
    runner.run(&requested).await.unwrap();
    std::fs::remove_file(&source).unwrap();
    std::fs::remove_dir_all(workspace.path().join("response")).unwrap();
    std::fs::write(workspace.path().join("sentinel"), b"unrelated").unwrap();
    assert_eq!(runner.run(&requested).await.unwrap().cache, CacheState::Hit);
    assert_eq!(
        std::fs::read(workspace.path().join("response/body")).unwrap(),
        b"source"
    );
    assert_eq!(
        std::fs::read(workspace.path().join("sentinel")).unwrap(),
        b"unrelated"
    );
    assert!(!source.exists());
}
