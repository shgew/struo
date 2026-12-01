use super::*;

#[test]
fn private_empty_file_requires_confined_execution() {
    let workspace = TempDir::new().unwrap();
    for sandbox in ["off", "read-only-workspace"] {
        let (_, result) = with_active_store(store_for(workspace.path(), ""), || {
            eval_prelude_source_to_repr(format!(
                "run_action(argv = ['cat', private_empty_file()], env = {{'INPUT': private_empty_file()}}, sandbox = {sandbox:?}, network = 'deny', cacheable = False)\nresult = 'accepted'"
            ))
        });
        if sandbox == "off" {
            assert!(result
                .unwrap_err()
                .contains("private paths require read-only-workspace"));
        } else {
            assert_eq!(result.unwrap(), "accepted");
        }
    }
}

#[test]
fn named_environment_snapshot_supplies_a_source_publication_precondition() {
    let raw = std::env::var_os("PATH");
    let state = raw
        .as_ref()
        .map_or(struo_core::SourceState::Absent, |value| {
            struo_core::SourceState::of_bytes(value.as_encoded_bytes())
        });
    let expected =
        serde_json::json!({"state": state, "value": raw.as_ref().and_then(|value| value.to_str())});
    let workspace = TempDir::new().unwrap();
    let (_, result) = with_active_store(store_for(workspace.path(), ""), || {
        eval_prelude_source_to_repr(format!(
            "snapshot = host_env_snapshot('PATH', include_value = True)\nresult = 'ok' if snapshot == json_decode({:?}) else repr(snapshot)",
            expected.to_string(),
        ))
    });
    assert_eq!(result.unwrap(), "ok");
}
