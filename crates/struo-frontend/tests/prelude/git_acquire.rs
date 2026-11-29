use super::*;

#[test]
fn git_acquire_output_is_an_explicit_input_to_following_work() {
    let workspace = TempDir::new().unwrap();
    let store = store_for(workspace.path(), "p");
    let (store, ()) = with_active_store(store, || {
        Module::with_temp_heap(|module| {
            let source = r#"
git_acquire(
    url = "https://example.test/source.git",
    revision = "ab" * 20,
    destination = ".struo/out/p/source",
    submodules = "reject",
    cache_only = True,
    identifier = "source-acquisition",
)
run_action(
    argv = ["consumer", ".struo/out/p/source"],
    inputs = [".struo/out/p/source"],
    outputs = [".struo/out/p/result"],
    identifier = "source-consumer",
)
"#;
            let ast = AstModule::parse("git.star", source.to_string(), &Dialect::Standard).unwrap();
            Evaluator::new(&module)
                .eval_module(ast, &globals_for_prelude())
                .unwrap();
        });
    });
    assert_eq!(store.actions.len(), 2);
    let acquisition = action_by_identifier(&store, "source-acquisition");
    assert!(matches!(
        acquisition.operation,
        Some(DeclaredActionOperation::GitAcquire {
            cache_only: true,
            ..
        })
    ));
    assert!(acquisition.inputs.is_empty());
    assert!(acquisition.cacheable);
    assert_eq!(acquisition.outputs, [".struo/out/p/source"]);
    let consumer = action_by_identifier(&store, "source-consumer");
    assert!(consumer
        .inputs
        .iter()
        .any(|input| input == ".struo/out/p/source"));
    assert!(store.observations.entries().is_empty());
    assert!(!workspace.path().join(".struo/out/p/source").exists());
}
