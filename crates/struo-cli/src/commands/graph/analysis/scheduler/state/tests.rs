use std::collections::BTreeSet;

use super::*;
use struo_cas::ActionResult;
use struo_frontend::TargetLabel;

fn target(name: &str, deps: &[&str], roles: &[(&str, Vec<&str>)]) -> Arc<GraphTarget> {
    Arc::new(GraphTarget {
        deferred: None,
        definition_deps: Vec::new(),
        label: TargetLabel {
            package: String::new(),
            name: name.to_string(),
            id: name.to_string(),
        },
        kind: "test".to_string(),
        deps: deps.iter().map(|dep| (*dep).to_string()).collect(),
        dependency_edges: roles
            .iter()
            .map(|(role, deps)| {
                (
                    (*role).to_string(),
                    deps.iter().map(|dep| (*dep).to_string()).collect(),
                )
            })
            .collect(),
        srcs: Vec::new(),
        visibility: Vec::new(),
        attrs: BTreeMap::new(),
        capabilities: Vec::new(),
        providers: Vec::new(),
        tools: Vec::new(),
        diagnostics: Vec::new(),
    })
}

fn outcome() -> BuildOutcome {
    let digest = Digest::of_bytes(b"output");
    BuildOutcome {
        workspace_local: false,
        provider: serde_json::json!({"output": "out"}).into(),
        action_digest: Digest::of_bytes(b"action"),
        input_digest: None,
        input_fingerprint: None,
        source_digests: None,
        available_inputs: BTreeMap::from([(
            "out".to_string(),
            AvailableInput {
                blob_digest: digest,
                same_target: true,
                materialized: false,
            },
        )]),
        outputs: vec!["out".to_string()],
        cache_tag: "hit",
        cache_state: struo_core::EvidenceCacheState::Hit,
        result: ActionResult {
            exit_code: 0,
            stdout: None,
            stderr: None,
            outputs: BTreeMap::from([("out".to_string(), digest)]),
        },
        cached_results: Vec::new(),
        intermediate_outputs: BTreeSet::new(),
        per_action_outcomes: Vec::new(),
        cache_keys: Vec::new(),
    }
}

#[test]
fn the_last_reader_moves_an_unretained_outcome() {
    let dep = target("dep", &[], &[]);
    let root = target("root", &["dep"], &[]);
    let targets = HashMap::from([
        ("dep".to_string(), dep),
        ("root".to_string(), Arc::clone(&root)),
    ]);
    let reachable = targets.keys().cloned().collect();
    let retained = HashSet::from(["root".to_string()]);
    let mut state = BuildState::new(&targets, &reachable, &retained).unwrap();
    let outcome = outcome();
    let provider_pointer = std::ptr::from_ref(outcome.provider.as_ref());
    state.record_completion("dep", outcome).unwrap();

    let inputs = state.dependency_inputs(&root, &reachable).unwrap();

    assert!(!state.outcomes.contains_key("dep"));
    assert_eq!(
        std::ptr::from_ref(inputs.providers[0].as_ref()),
        provider_pointer
    );
    assert!(!inputs.available_inputs["out"].same_target);
    assert!(!inputs.available_inputs["out"].materialized);
    assert!(!inputs.early_dependencies);
    assert_eq!(state.ready.len(), 2);
}

#[test]
fn repeated_roles_keep_an_outcome_alive_until_every_edge_is_read() {
    let dep = target("dep", &[], &[]);
    let root = target("root", &["dep"], &[("tools", vec!["dep", "dep"])]);
    let targets = HashMap::from([
        ("dep".to_string(), dep),
        ("root".to_string(), Arc::clone(&root)),
    ]);
    let reachable = targets.keys().cloned().collect();
    let mut state = BuildState::new(&targets, &reachable, &HashSet::new()).unwrap();
    state.record_completion("dep", outcome()).unwrap();
    assert_eq!(state.remaining_readers["dep"], 3);
    assert_eq!(state.remaining_deps["root"], 0);

    let inputs = state.dependency_inputs(&root, &reachable).unwrap();

    assert_eq!(inputs.providers.len(), 1);
    assert_eq!(inputs.providers_by_role["tools"].len(), 2);
    assert_eq!(inputs.action_digests.len(), 3);
    assert!(!state.outcomes.contains_key("dep"));
    assert!(inputs.providers_by_role["tools"]
        .iter()
        .all(|provider| std::ptr::eq(provider.as_ref(), inputs.providers[0].as_ref())));
}

#[test]
fn a_retained_outcome_survives_its_last_dependency_reader() {
    let dep = target("dep", &[], &[]);
    let root = target("root", &["dep"], &[]);
    let targets = HashMap::from([
        ("dep".to_string(), dep),
        ("root".to_string(), Arc::clone(&root)),
    ]);
    let reachable = targets.keys().cloned().collect();
    let mut state = BuildState::new(&targets, &reachable, &reachable).unwrap();
    state.record_completion("dep", outcome()).unwrap();

    let inputs = state.dependency_inputs(&root, &reachable).unwrap();

    assert!(state.outcomes.contains_key("dep"));
    assert!(state.outcomes["dep"].available_inputs["out"].same_target);
    assert!(!inputs.available_inputs["out"].same_target);
    assert!(std::ptr::eq(
        state.outcomes["dep"].provider.as_ref(),
        inputs.providers[0].as_ref()
    ));
}

#[test]
fn incomplete_dependency_identity_survives_intermediate_target_completion() {
    let producer = target("producer", &[], &[]);
    let middle = target("middle", &["producer"], &[]);
    let root = target("root", &["middle"], &[]);
    let targets = HashMap::from([
        ("producer".to_string(), producer),
        ("middle".to_string(), Arc::clone(&middle)),
        ("root".to_string(), Arc::clone(&root)),
    ]);
    let reachable = targets.keys().cloned().collect();
    let mut state = BuildState::new(&targets, &reachable, &HashSet::new()).unwrap();
    state
        .record_early(
            super::super::super::pipeline::EarlyTarget {
                target_id: "producer".to_string(),
                provider: serde_json::json!({}).into(),
                available_inputs: BTreeMap::new(),
            },
            &HashSet::from(["middle".to_string()]),
        )
        .unwrap();
    assert!(
        state
            .dependency_inputs(&middle, &reachable)
            .unwrap()
            .early_dependencies
    );
    state.record_completion("middle", outcome()).unwrap();
    state.record_completion("producer", outcome()).unwrap();
    assert!(
        state
            .dependency_inputs(&root, &reachable)
            .unwrap()
            .early_dependencies
    );
}
