use std::fs;
use std::time::{Duration, Instant};

use serde_json::Value;
use struo_core::events::profile::{
    ActionProfile, ProfileActionId, ProfileActivity, ProfileCache, ProfileEvent, ProfilePhase,
};
use struo_core::RunEventBus;

use super::BuildProfile;

#[test]
fn trace_preserves_microsecond_spans_and_scopes_dependency_ids() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("build.json");
    let origin = Instant::now().checked_sub(Duration::from_secs(1)).unwrap();
    let profile = BuildProfile::open(path.clone(), origin).unwrap();
    let bus = profile.attach(RunEventBus::new(1));
    bus.record_profile(ProfileEvent::Phase {
        phase: ProfilePhase::GraphLoading,
        start: origin + Duration::from_micros(80),
        end: origin + Duration::from_micros(175),
    });
    let producer_id = ProfileActionId::new("demo", "build", 0);
    let make_producer = |bus| {
        ActionProfile::new(
            Some(bus),
            || producer_id.clone(),
            Some("producer"),
            "copy_path",
        )
        .unwrap()
    };
    make_producer(&bus).finish(ProfileCache::Hit);
    let consumer = ActionProfile::new(
        Some(&bus),
        || ProfileActionId::new("demo", "build", 1),
        Some("copy \"input\"\nagain"),
        "copy_path",
    )
    .unwrap();
    consumer.dependency(&producer_id, origin + Duration::from_micros(300));
    consumer.finish(ProfileCache::Miss);
    drop(consumer);
    let second_bus = profile.attach(RunEventBus::new(1));
    make_producer(&second_bus).finish(ProfileCache::Miss);
    profile.finish(true).unwrap();

    let file: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    let events = file["traceEvents"].as_array().unwrap();
    let loading = events
        .iter()
        .find(|event| event["name"] == "graph_loading")
        .unwrap();
    assert_eq!(loading["ph"], "X");
    assert_eq!(loading["ts"], 80);
    assert_eq!(loading["dur"], 95);
    let mut producers = events
        .iter()
        .filter(|event| event["args"]["identifier"] == "producer");
    let producer_on_first_bus = producers.next().unwrap();
    let producer_on_second_bus = producers.next().unwrap();
    let edge = events
        .iter()
        .find(|event| event["cat"] == "dependency")
        .unwrap();
    assert_eq!(edge["ph"], "i");
    assert_eq!(edge["args"]["identifier"], "copy \"input\"\nagain");
    assert_eq!(edge["args"]["producer_available_at_us"], 300);
    assert_eq!(
        edge["args"]["producer_action_ids"][0],
        producer_on_first_bus["args"]["action_id"]
    );
    assert_ne!(
        edge["args"]["producer_action_ids"][0],
        producer_on_second_bus["args"]["action_id"]
    );
}

#[test]
fn trace_separates_retries_and_flushes_on_build_failure() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("build.json");
    fs::write(&path, "old file").unwrap();
    let profile = BuildProfile::open(path.clone(), Instant::now()).unwrap();
    let bus = profile.attach(RunEventBus::new(1));
    let action = ActionProfile::new(
        Some(&bus),
        || ProfileActionId::new("demo", "build", 0),
        None,
        "command",
    )
    .unwrap();
    let later_capture = action.clone();
    action.finish(ProfileCache::Miss);
    let retry = action.attempt(2);
    drop(retry.span(ProfileActivity::Execution));
    retry.finish(ProfileCache::Miss);
    drop(retry);
    drop(action);
    drop(later_capture.span(ProfileActivity::CacheRestore));
    drop(later_capture);
    assert_eq!(fs::read_to_string(&path).unwrap(), "old file");
    profile.finish(false).unwrap();

    let file: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    let events = file["traceEvents"].as_array().unwrap();
    let execution = events
        .iter()
        .find(|event| event["name"] == "execution")
        .unwrap();
    let restore = events
        .iter()
        .find(|event| event["name"] == "cache_restore")
        .unwrap();
    assert_eq!(execution["args"]["action_id"], restore["args"]["action_id"]);
    assert_eq!(execution["args"]["attempt"], 2);
    assert_eq!(restore["args"]["attempt"], 1);
    assert_eq!(events.last().unwrap()["args"]["success"], false);
}
