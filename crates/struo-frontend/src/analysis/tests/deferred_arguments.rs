use std::sync::Arc;

use super::*;
use crate::deferred_graph::{DeferredExpansion, DeferredGraph};

const SOURCE: &str = r#"
def _impl(ctx):
    return {}

def first(ctx):
    state = {"pair": ("a", 1), "items": [1], "seed": ctx["args"]["seed"], "input": ctx["extra"]}
    kept = defer_graph(key = "kept", after = [], implementation = "second", promises = {"kept": "custom"}, args = state)
    state["items"].append(2)
    edited = defer_graph(key = "edited", after = [], implementation = "second", promises = {"edited": "custom"}, args = state)
    edited["args"]["items"].append(3)
    edited["implementation"] = "third"
    replaced = defer_graph(key = "replaced", after = [], implementation = "second", promises = {"replaced": "custom"}, args = state)
    replaced["args"] = {"items": [1, 2], "ratio": 1.5}
    by_hand = {"key": "by_hand", "after": [], "implementation": "second", "promises": {"by_hand": "custom"}, "args": {"by": "hand"}}
    return {"targets": [{"name": "now", "kind": "custom"}], "deferred": [kept, edited, by_hand, replaced]}

custom = target_kind(impl = _impl)
"#;

fn requests() -> BTreeMap<String, DeferredGraph> {
    let pool = Arc::new(struo_core::ResourcePool::new(
        struo_core::ResourceLimits::new(1, 1024 * 1024 * 1024),
    ));
    crate::analysis::with_analysis_resources_blocking(pool, expand)
}

fn expand() -> BTreeMap<String, DeferredGraph> {
    let workspace = TempDir::new().unwrap();
    std::fs::write(
        workspace.path().join("struo.toml"),
        "[modules]\npaths = [\"defs.star\"]\n",
    )
    .unwrap();
    std::fs::write(workspace.path().join("defs.star"), SOURCE).unwrap();
    let engine = AnalysisEngine::for_workspace(workspace.path()).unwrap();
    let mut target = target("custom");
    target.deferred = Some(Arc::new(DeferredExpansion {
        owner: target.label.clone(),
        request: DeferredGraph {
            key: "first".into(),
            after: Vec::new(),
            after_any: false,
            implementation: "first".into(),
            promises: BTreeMap::from([("now".into(), "custom".into())]),
            build_deps: BTreeMap::new(),
            selectors: BTreeMap::new(),
            args: Arc::new(serde_json::json!({"seed": "kept"})),
            read: BTreeMap::new(),
        },
    }));
    let targets = engine
        .expand_graph(
            workspace.path(),
            &target,
            &serde_json::json!({"extra": "from inputs"}),
        )
        .unwrap()
        .targets;
    assert!(targets
        .iter()
        .any(|target| target.label.name == "now" && target.deferred.is_none()));
    targets
        .into_iter()
        .filter_map(|target| Some((target.label.name, target.deferred?.request.clone())))
        .collect()
}

#[test]
fn a_request_carries_its_arguments_as_declared_or_as_changed_before_the_return() {
    let requests = requests();
    assert_eq!(
        *requests["kept"].args,
        serde_json::json!({"pair": ["a", 1], "items": [1], "seed": "kept", "input": "from inputs"})
    );
    assert_eq!(requests["kept"].implementation, "second");
    assert_eq!(
        requests["edited"].args["items"],
        serde_json::json!([1, 2, 3])
    );
    assert_eq!(requests["edited"].args["seed"], "kept");
    assert_eq!(requests["edited"].implementation, "third");
    assert_eq!(
        requests["replaced"].args["items"],
        serde_json::json!([1, 2])
    );
    assert_eq!(requests["replaced"].args.as_object().unwrap().len(), 2);
    assert_eq!(*requests["by_hand"].args, serde_json::json!({"by": "hand"}));
}
