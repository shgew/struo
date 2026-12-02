use super::*;

fn declaration(arguments: &str) -> (AnalysisStore, starlark::Result<()>) {
    let workspace = TempDir::new().unwrap();
    let store = store_for(workspace.path(), "metadata");
    with_active_store(store, || {
        Module::with_temp_heap(|module| {
            let ast = AstModule::parse(
                "response.star",
                format!("fetch_response({arguments})"),
                &Dialect::Standard,
            )?;
            Evaluator::new(&module).eval_module(ast, &globals_for_prelude())?;
            Ok(())
        })
    })
}

#[test]
fn metadata_response_declares_source_policy_without_reading_the_host() {
    let (store, result) = declaration(
        r#"url = "https://example.invalid/metadata?format=1", destination = "out/metadata",
        trust_identity = "public-key-v2", refresh_identity = "generation-3", max_bytes = 4096,
        allow_not_found = True, authorization_env = "NOT_PRESENT",
        capture_errors = True, follow_redirects = True,
        request_headers = {"accept": "application/example+json"},
        response_headers = ["link", "content-type", "link"],
        integrity = {"sha256": "ab" * 32}"#,
    );
    result.unwrap();
    assert_eq!(store.actions.len(), 1);
    let action = &store.actions[0];
    assert!(action.cacheable);
    assert_eq!(action.outputs, ["out/metadata"]);
    assert!(action.inputs.is_empty());
    assert!(store.observations.entries().is_empty());
    let operation = serde_json::to_value(action.operation.as_ref().unwrap()).unwrap();
    assert_eq!(operation["kind"], "fetch_response");
    assert_eq!(
        operation["url"],
        "https://example.invalid/metadata?format=1"
    );
    assert_eq!(operation["trust_identity"], "public-key-v2");
    assert_eq!(operation["refresh_identity"], "generation-3");
    assert_eq!(operation["max_bytes"], 4096);
    assert_eq!(operation["allow_not_found"], true);
    assert_eq!(operation["capture_errors"], true);
    assert_eq!(operation["follow_redirects"], true);
    assert_eq!(operation["authorization_env"], "NOT_PRESENT");
    assert_eq!(
        operation["request_headers"],
        serde_json::json!({"accept": "application/example+json"})
    );
    assert_eq!(
        operation["response_headers"],
        serde_json::json!(["content-type", "link"])
    );
}

#[test]
fn git_reference_response_declares_transport_without_host_work() {
    for url in [
        "git+file:///missing/repository",
        "git+https://example.invalid/repository",
    ] {
        let (store, result) = declaration(&format!("url = {url:?}, destination = 'out/refs', trust_identity = 'public', refresh_identity = 'first', max_bytes = 8192"));
        result.unwrap();
        assert_eq!(store.actions.len(), 1);
        assert!(store.observations.entries().is_empty());
    }
    for policy in [
        "allow_not_found = True",
        "capture_errors = True",
        "follow_redirects = True",
        "authorization_env = 'TOKEN'",
        "integrity = {'sha256': 'ab' * 32}",
    ] {
        let (store, result) = declaration(&format!("url = 'git+file:///missing/repository', destination = 'out/refs', trust_identity = 'public', refresh_identity = 'first', max_bytes = 8192, {policy}"));
        assert!(result.is_err(), "{policy}");
        assert!(store.actions.is_empty());
    }
}

#[test]
fn git_revision_response_retains_expression_and_rejects_invalid_protocol_options() {
    let (store, result) = declaration("url = 'git+https://example.invalid/repository', git_revision = 'origin/main~1', destination = 'out/revision', trust_identity = 'public', refresh_identity = 'first', max_bytes = 65");
    result.unwrap();
    let operation = serde_json::to_value(store.actions[0].operation.as_ref().unwrap()).unwrap();
    assert_eq!(operation["git_revision"], "origin/main~1");
    assert!(store.observations.entries().is_empty());
    let (store, result) = declaration("url = 'git+https://example.invalid/repository', git_revision = 'AbCd~1', git_object_prefix = True, destination = 'out/revision', trust_identity = 'public', refresh_identity = 'first', max_bytes = 65");
    result.unwrap();
    let operation = serde_json::to_value(store.actions[0].operation.as_ref().unwrap()).unwrap();
    assert_eq!(operation["git_object_prefix"], true);
    for revision in ["", "abc", "HEAD", "zabc", &"a".repeat(65)] {
        let (_, result) = declaration(&format!("url = 'git+https://example.invalid/repository', git_revision = {revision:?}, git_object_prefix = True, destination = 'out/revision', trust_identity = 'public', refresh_identity = 'first', max_bytes = 65"));
        assert!(result.is_err(), "accepted prefix {revision:?}");
    }
    let (_, result) = declaration("url = 'git+https://example.invalid/repository', git_object_prefix = True, destination = 'out/revision', trust_identity = 'public', refresh_identity = 'first', max_bytes = 65");
    assert!(result.is_err());
    for (url, expression) in [
        ("https://example.invalid/repository", "main"),
        ("git+https://example.invalid/repository", "--help"),
        ("git+https://example.invalid/repository", "HEAD:source"),
        ("git+https://example.invalid/repository", ""),
    ] {
        let (store, result) = declaration(&format!("url = {url:?}, git_revision = {expression:?}, destination = 'out/revision', trust_identity = 'public', refresh_identity = 'first', max_bytes = 65"));
        assert!(result.is_err());
        assert!(store.actions.is_empty());
    }
}

#[test]
fn metadata_response_rejects_unsafe_or_unbounded_declarations() {
    for changed in [
        "url = 'https://user:secret@example.test/data'",
        "url = 'https://example.test/data#fragment'",
        "url = 'ftp://example.test/data'",
        "destination = '../escape'",
        "destination = ''",
        "trust_identity = ''",
        "refresh_identity = ''",
        "max_bytes = 0",
        "max_bytes = -1",
        "authorization_env = ''",
    ] {
        let mut arguments = BTreeMap::from([
            ("url", "url = 'https://example.test/data'"),
            ("destination", "destination = 'out/response'"),
            ("trust_identity", "trust_identity = 'public'"),
            ("refresh_identity", "refresh_identity = 'generation'"),
            ("max_bytes", "max_bytes = 4096"),
        ]);
        arguments.insert(changed.split('=').next().unwrap().trim(), changed);
        let (store, result) = declaration(&arguments.into_values().collect::<Vec<_>>().join(", "));
        assert!(result.is_err(), "{changed}");
        assert!(store.actions.is_empty(), "{changed}");
    }
}
