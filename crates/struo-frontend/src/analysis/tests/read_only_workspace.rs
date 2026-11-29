use super::*;

#[test]
fn bind_permission_requires_confined_discovery() {
    let temporary = TempDir::new().unwrap();
    let (_, result) = with_active_store(store_for(temporary.path(), ""), || {
        run("host_command([\"/bin/true\"], allow_network_bind = True)")
    });
    assert!(result
        .unwrap_err()
        .to_string()
        .contains("allow_network_bind requires read_only_workspace"));
}

#[test]
fn original_path_read_only_actions_require_uncached_pipe_only_execution() {
    let tmp = TempDir::new().unwrap();
    for policy in ["deny", "bind-only"] {
        let store = store_for(tmp.path(), "package");
        let (store, ()) = with_active_store(store, || {
            run(&format!(r#"run_action(argv = ["tool"], cacheable = False, network = "{policy}", sandbox = "read-only-workspace", stdout = ".struo/out/metadata", outputs = [".struo/out/metadata"])"#)).unwrap();
        });
        assert_eq!(store.actions.len(), 1);
        assert_eq!(store.actions[0].network.as_deref(), Some(policy));
        assert_eq!(
            store.actions[0].sandbox.as_deref(),
            Some("read-only-workspace")
        );
    }
    for extra in [
        "cacheable = True, network = \"deny\"",
        "cacheable = False, network = \"unrestricted\"",
        "cacheable = False, network = \"deny\", outputs = [\"source\"]",
        "cacheable = False, network = \"deny\", clean_paths = [\"source\"]",
        "cacheable = False, network = \"deny\", create_dirs = [\"scratch\"]",
        "cacheable = False, network = \"deny\", inherit_parent_env = True",
        "cacheable = False, network = \"deny\", intermediate = True",
        "cacheable = True, network = \"bind-only\"",
        "cacheable = False, network = \"bind-only\", outputs = [\"source\"]",
        "cacheable = False, network = \"bind-only\", stdout = \"source\", outputs = [\"source\"]",
    ] {
        let source =
            format!("run_action(argv = [\"tool\"], sandbox = \"read-only-workspace\", {extra})");
        let error = run(&source).unwrap_err().to_string();
        assert!(error.contains("read-only-workspace"), "{extra}: {error}");
    }
    for sandbox in ["off", "inputs", "copied-inputs"] {
        let source = format!(
            r#"run_action(argv = ["tool"], cacheable = False, network = "bind-only", sandbox = "{sandbox}")"#
        );
        let error = run(&source).unwrap_err().to_string();
        assert!(error.contains("read-only-workspace"), "{sandbox}: {error}");
    }
}
