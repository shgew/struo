use super::tests::{action, execute, lease};
use crate::{Action, RemoteIoLimits, RunOpts, Runner};

fn cache_only(action: &mut Action) {
    if let Action::FetchResponse { cache_only, .. } = action {
        *cache_only = true;
    }
}

fn assert_refusal(action: &Action, error: &crate::Error) {
    let message = error.to_string();
    assert!(message.contains(&action.digest().to_string()), "{message}");
    assert!(message.contains("cache_only = false"), "{message}");
    assert!(!message.contains("private-query"), "{message}");
}

#[test]
fn cache_only_policy_does_not_change_identity_and_defaults_false() {
    let ordinary = action("https://example.test/data".into());
    let mut restricted = ordinary.clone();
    cache_only(&mut restricted);
    assert_eq!(ordinary.digest(), restricted.digest());
    let mut legacy = serde_json::to_value(&ordinary).unwrap();
    legacy.as_object_mut().unwrap().remove("cache_only");
    assert_eq!(ordinary, serde_json::from_value(legacy).unwrap());
}

#[tokio::test]
async fn cache_only_execution_refuses_before_path_validation_staging_and_auth() {
    let workspace = tempfile::tempdir().unwrap();
    let mut requested = action("file:///missing/private-query".into());
    if let Action::FetchResponse {
        destination,
        authorization_env,
        ..
    } = &mut requested
    {
        *destination = crate::WorkspacePath::root();
        *authorization_env = Some("STRUO_CACHE_ONLY_TEST_UNSET_AUTH".into());
    }
    cache_only(&mut requested);
    let permit = lease(RemoteIoLimits {
        max_staging_bytes: 0,
        ..RemoteIoLimits::default()
    })
    .await;
    assert_refusal(
        &requested,
        &execute(&requested, workspace.path(), &permit)
            .await
            .unwrap_err(),
    );
    assert!(std::fs::read_dir(workspace.path())
        .unwrap()
        .next()
        .is_none());
}

#[tokio::test]
async fn cache_only_miss_and_fresh_execution_make_no_source_request_or_output_changes() {
    let workspace = tempfile::tempdir().unwrap();
    let storage = tempfile::tempdir().unwrap();
    std::fs::create_dir(workspace.path().join("response")).unwrap();
    std::fs::write(workspace.path().join("response/sentinel"), b"keep").unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let mut requested = action(format!(
        "http://{}/data?private-query",
        listener.local_addr().unwrap()
    ));
    cache_only(&mut requested);
    let resources = crate::ExecutorResources::new(std::sync::Arc::new(crate::ResourcePool::new(
        crate::ResourceLimits::new(1, 1 << 30),
    )));
    let _held = resources
        .acquire(crate::Executor::Local, &crate::ResourceRequest::default())
        .await;
    let runner = Runner::new(
        struo_cas::Cas::open(storage.path()),
        workspace.path(),
        RunOpts::default(),
    )
    .with_executor_resources(resources);
    let miss = tokio::time::timeout(std::time::Duration::from_secs(2), runner.run(&requested))
        .await
        .expect("cache-only miss waited for admission");
    assert_refusal(&requested, &miss.unwrap_err());
    let fresh = tokio::time::timeout(
        std::time::Duration::from_secs(2),
        runner.run_fresh(&requested, false),
    )
    .await
    .expect("cache-only fresh execution waited for admission");
    assert!(fresh
        .unwrap_err()
        .to_string()
        .contains("cannot bypass authority"));
    assert_eq!(
        std::fs::read(workspace.path().join("response/sentinel")).unwrap(),
        b"keep"
    );
    assert_eq!(
        std::fs::read_dir(workspace.path().join("response"))
            .unwrap()
            .count(),
        1
    );
    assert!(
        tokio::time::timeout(std::time::Duration::from_millis(25), listener.accept())
            .await
            .is_err()
    );
}

#[tokio::test]
async fn evicted_cache_only_response_fails_without_reading_origin_or_changing_destination() {
    let workspace = tempfile::tempdir().unwrap();
    let storage = tempfile::tempdir().unwrap();
    let source = workspace.path().join("source");
    std::fs::write(&source, b"original").unwrap();
    let mut requested = action(reqwest::Url::from_file_path(&source).unwrap().to_string());
    let cas = struo_cas::Cas::open(storage.path());
    let runner = Runner::new(cas.clone(), workspace.path(), RunOpts::default());
    runner.run(&requested).await.unwrap();
    std::fs::remove_dir_all(storage.path().join("cas")).unwrap();
    assert!(cas
        .get_action_result(&crate::observation::key(&requested).unwrap())
        .await
        .unwrap()
        .is_some());
    std::fs::remove_dir_all(workspace.path().join("response")).unwrap();
    std::fs::create_dir(workspace.path().join("response")).unwrap();
    std::fs::write(workspace.path().join("response/sentinel"), b"keep").unwrap();
    std::fs::remove_file(&source).unwrap();
    cache_only(&mut requested);
    assert_refusal(&requested, &runner.run(&requested).await.unwrap_err());
    assert_eq!(
        std::fs::read(workspace.path().join("response/sentinel")).unwrap(),
        b"keep"
    );
    assert_eq!(
        std::fs::read_dir(workspace.path().join("response"))
            .unwrap()
            .count(),
        1
    );
}
