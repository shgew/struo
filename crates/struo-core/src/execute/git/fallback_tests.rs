use super::*;

fn clone_repository(source: &Path, destination: &Path, bare: bool, shared: bool) {
    let mut arguments = vec!["clone", "--quiet"];
    arguments.push(if shared { "--shared" } else { "--no-local" });
    if bare {
        arguments.push("--bare");
    }
    arguments.extend([source.to_str().unwrap(), destination.to_str().unwrap()]);
    git(source, &arguments);
}

#[allow(clippy::fn_params_excessive_bools)]
async fn fallback_is_preserved(cached: bool, shared: bool, bare: bool, alias: bool) {
    let seed = tempfile::tempdir().unwrap();
    let revision = repository(seed.path());
    let workspace = tempfile::tempdir().unwrap();
    let storage = tempfile::tempdir().unwrap();
    let runner = Runner::new(
        Cas::open(storage.path()),
        workspace.path(),
        RunOpts::default(),
    );
    let literal = workspace.path().join("origin");
    let fallback = workspace.path().join("origin.git");
    let mut requested = action(&literal, &revision);
    if !shared {
        if let Action::GitAcquire { destination, .. } = &mut requested {
            *destination = WorkspacePath::try_from("origin.git").unwrap();
        }
    }
    let destination = if shared {
        workspace.path().join("out/source")
    } else {
        fallback.clone()
    };
    if cached {
        clone_repository(seed.path(), &literal, false, false);
        assert_eq!(
            runner.run(&requested).await.unwrap().cache,
            CacheState::Miss
        );
        std::fs::remove_dir_all(&destination).unwrap();
        std::fs::remove_dir_all(&literal).unwrap();
    }
    if shared {
        std::fs::create_dir_all(destination.parent().unwrap()).unwrap();
        clone_repository(seed.path(), &destination, true, false);
        clone_repository(&destination, &fallback, bare, true);
        let metadata = if bare {
            fallback.clone()
        } else {
            fallback.join(".git")
        };
        assert!(metadata.join("objects/info/alternates").is_file());
    } else {
        clone_repository(seed.path(), &fallback, bare, false);
    }
    if alias {
        let empty = workspace.path().join("not-a-repository");
        std::fs::create_dir(&empty).unwrap();
        std::os::unix::fs::symlink(empty, &literal).unwrap();
    } else {
        assert!(!literal.exists());
    }
    let mut repositories = vec![fallback];
    if shared {
        repositories.push(destination);
    }
    for repository in &repositories {
        assert_eq!(git(repository, &["rev-parse", "HEAD"]), revision);
        git(repository, &["fsck", "--strict"]);
    }
    let error = runner.run(&requested).await.unwrap_err();
    assert!(
        error.to_string().contains("implicit local Git"),
        "cached={cached}/shared={shared}/bare={bare}/alias={alias}: {error}"
    );
    for repository in &repositories {
        assert_eq!(git(repository, &["rev-parse", "HEAD"]), revision);
        git(repository, &["fsck", "--strict"]);
    }
}

#[tokio::test]
async fn git_acquire_rejects_implicit_fallback_destinations_preserving_source() {
    for bare in [false, true] {
        for alias in [false, true] {
            fallback_is_preserved(false, false, bare, alias).await;
        }
    }
}

#[tokio::test]
async fn git_acquire_cache_restore_rejects_implicit_fallback_destinations_preserving_source() {
    for bare in [false, true] {
        for alias in [false, true] {
            fallback_is_preserved(true, false, bare, alias).await;
        }
    }
}

#[tokio::test]
async fn git_acquire_rejects_implicit_shared_fallbacks_preserving_origin_and_backing() {
    for bare in [false, true] {
        for alias in [false, true] {
            fallback_is_preserved(false, true, bare, alias).await;
        }
    }
}

#[tokio::test]
async fn git_acquire_cache_restore_rejects_implicit_shared_fallbacks_preserving_both_repositories()
{
    for bare in [false, true] {
        for alias in [false, true] {
            fallback_is_preserved(true, true, bare, alias).await;
        }
    }
}
