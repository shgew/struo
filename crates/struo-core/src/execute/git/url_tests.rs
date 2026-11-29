use super::*;

const DOT_SEGMENTS: [&str; 6] = ["..", "%2e%2e", ".%2e", "%2e.", "%2E%2E", "%2e/%2e%2e"];

async fn normalization_alias_preserves_source(cached: bool, dot_segments: &str) {
    let seed = tempfile::tempdir().unwrap();
    let revision = repository(seed.path());
    let workspace = tempfile::tempdir().unwrap();
    let storage = tempfile::tempdir().unwrap();
    let cache = Cas::open(storage.path());
    let runner = Runner::new(cache.clone(), workspace.path(), RunOpts::default());
    let raw_url = format!(
        "file://{}/alias/{dot_segments}/source",
        workspace.path().display()
    );
    let parsed = reqwest::Url::parse(&raw_url).unwrap();
    assert_ne!(parsed.as_str(), raw_url);
    assert_eq!(
        parsed.to_file_path().unwrap(),
        workspace.path().join("source")
    );
    let mut requested = action(seed.path(), &revision);
    if let Action::GitAcquire { url, .. } = &mut requested {
        *url = raw_url;
    }
    let destination = workspace.path().join("out/source");
    if cached {
        let retained = runner.run(&action(seed.path(), &revision)).await.unwrap();
        cache
            .put_action_result(&requested.digest(), &retained.result)
            .await
            .unwrap();
        assert!(cache
            .get_action_result(&requested.digest())
            .await
            .unwrap()
            .is_some());
        std::fs::remove_dir_all(&destination).unwrap();
    }
    std::fs::create_dir_all(workspace.path().join("out/child")).unwrap();
    std::os::unix::fs::symlink(
        workspace.path().join("out/child"),
        workspace.path().join("alias"),
    )
    .unwrap();
    git(
        seed.path(),
        &[
            "clone",
            "--quiet",
            "--bare",
            "--no-local",
            seed.path().to_str().unwrap(),
            destination.to_str().unwrap(),
        ],
    );
    std::fs::write(destination.join("sentinel"), b"source repository retained").unwrap();
    let head = std::fs::read(destination.join("HEAD")).unwrap();
    git(&destination, &["fsck", "--strict"]);
    let error = runner.run(&requested).await.unwrap_err();
    assert!(
        error.to_string().contains("canonical URL spelling"),
        "cached={cached}/dot_segments={dot_segments}: {error}"
    );
    assert_eq!(std::fs::read(destination.join("HEAD")).unwrap(), head);
    assert_eq!(
        std::fs::read(destination.join("sentinel")).unwrap(),
        b"source repository retained"
    );
    assert_eq!(git(&destination, &["rev-parse", "HEAD"]), revision);
    git(&destination, &["fsck", "--strict"]);
}

#[tokio::test]
async fn git_acquire_rejects_raw_dot_segment_urls_preserving_bare_source() {
    for dot_segments in DOT_SEGMENTS {
        normalization_alias_preserves_source(false, dot_segments).await;
    }
}

#[tokio::test]
async fn git_acquire_cache_restore_rejects_raw_dot_segment_urls_preserving_bare_source() {
    for dot_segments in DOT_SEGMENTS {
        normalization_alias_preserves_source(true, dot_segments).await;
    }
}
