use std::io::{Cursor, Read};

use serde::Deserialize;

use super::super::{SourceProposal, SourceTransaction, MAX_RECORD_BYTES};

fn repeated_map_keys() -> String {
    format!(
        "{{\"updates\":[{{\"destination\":\"lock\",\"expected\":{{\"kind\":\"absent\"}},\"change\":{{\"kind\":\"delete\",\"x\":{{{}}}}}}}]}}",
        vec!["\"\":0"; 80_000].join(",")
    )
}

#[test]
fn repeated_empty_map_keys_are_charged_before_tagged_enum_buffering() {
    let raw = repeated_map_keys();
    assert!(raw.len() < MAX_RECORD_BYTES);
    let mut reader = Cursor::new(raw.as_bytes());
    let error = serde_json::from_reader::<_, SourceTransaction>(&mut reader).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("too many source transaction map entries"),
        "{error}"
    );
    assert!(reader.position() < 64 * 1024);
    let error = serde_json::from_str::<SourceProposal>(&raw).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("too many source transaction map entries"),
        "{error}"
    );
    let error = SourceTransaction::from_json_slice(raw.as_bytes()).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("too many source transaction map entries"),
        "{error}"
    );
}

#[test]
fn structural_budget_spans_sibling_maps() {
    let raw = format!(
        "{{\"updates\":[{{\"destination\":\"lock\",\"expected\":{{\"kind\":\"absent\"}},\"change\":{{\"kind\":\"delete\",\"x\":{{{}}},\"y\":{{{}}}}}}}]}}",
        vec!["\"\":0"; 5000].join(","),
        vec!["\"\":0"; 5000].join(",")
    );
    let error = SourceTransaction::from_json_slice(raw.as_bytes()).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("too many source transaction map entries"),
        "{error}"
    );
}

#[test]
fn map_budget_is_independent_of_the_semantic_record_budget() {
    let update = serde_json::json!({
        "destination": "a",
        "expected": {"kind": "sha256", "digest": "0".repeat(64)},
        "change": {"kind": "output", "path": "b", "digest": "0".repeat(64)}
    });
    let raw = serde_json::to_vec(&serde_json::json!({"updates": vec![update; 950]})).unwrap();
    let parsed = SourceTransaction::from_json_slice(&raw).unwrap();
    assert_eq!(parsed.updates.len(), 950);
}

#[test]
fn exhausted_map_budget_rejects_before_decoding_the_next_key_or_value() {
    let mut reader = Cursor::new(br#"{"unfinished key"#);
    let mut deserializer = serde_json::Deserializer::from_reader(&mut reader);
    let mut budget = super::Budget {
        map_entries: super::MAX_MAP_ENTRIES,
        ..Default::default()
    };
    let error = serde_json::Value::deserialize(super::Bounded {
        inner: &mut deserializer,
        budget: &mut budget,
    })
    .unwrap_err();
    assert!(
        error
            .to_string()
            .contains("too many source transaction map entries"),
        "{error}"
    );
    assert!(reader.position() <= 2);
}

#[test]
fn bounded_reader_stops_an_unterminated_first_string_before_serde() {
    let prefix = br#"{"updates":[{"destination":""#;
    let mut reader = Cursor::new(prefix)
        .chain(std::io::repeat(b'x'))
        .take((MAX_RECORD_BYTES * 4) as u64);
    let error = SourceTransaction::from_json_reader(&mut reader).unwrap_err();
    assert!(
        error.to_string().contains("JSON exceeds 512 KiB"),
        "{error}"
    );
    assert_eq!(reader.limit(), (MAX_RECORD_BYTES * 3 - 1) as u64);
    let mut suffix = [0];
    assert_eq!(reader.read(&mut suffix).unwrap(), 1);
    assert_eq!(suffix, [b'x']);
}

#[test]
fn encoded_limit_is_checked_before_json_decoding() {
    let mut bytes = br#"{"updates":[]}"#.to_vec();
    bytes.resize(MAX_RECORD_BYTES, b' ');
    assert!(SourceTransaction::from_json_slice(&bytes).is_ok());
    assert!(SourceTransaction::from_json_reader(bytes.as_slice()).is_ok());
    bytes.push(b' ');
    for error in [
        SourceTransaction::from_json_slice(&bytes).unwrap_err(),
        SourceTransaction::from_json_reader(bytes.as_slice()).unwrap_err(),
    ] {
        assert!(
            error.to_string().contains("JSON exceeds 512 KiB"),
            "{error}"
        );
    }
    let invalid_oversized = vec![b'x'; MAX_RECORD_BYTES + 1];
    let error = SourceTransaction::from_json_slice(&invalid_oversized).unwrap_err();
    assert!(
        error.to_string().contains("JSON exceeds 512 KiB"),
        "{error}"
    );
}
