use serde_json::json;

use super::super::{
    SourceDirectory, SourceProposal, SourceTransaction, MAX_RECORD_BYTES, MAX_UPDATES,
};

fn empty_names(field: &str, count: usize) -> String {
    format!(
        "{{\"updates\":[],\"directories\":[{{\"path\":\"\",\"entries\":[],\"{field}\":[{}]}}]}}",
        vec!["\"\""; count].join(",")
    )
}

#[test]
fn accepted_byte_size_empty_name_attack_stops_before_materializing_the_list() {
    for field in ["entries", "exclude"] {
        let raw = if field == "entries" {
            empty_names(field, 170_000).replace("\"entries\":[],", "")
        } else {
            empty_names(field, 170_000)
        };
        assert!(raw.len() <= MAX_RECORD_BYTES);
        let transaction = serde_json::from_str::<SourceTransaction>(&raw).unwrap_err();
        let proposal = serde_json::from_str::<SourceProposal>(&raw).unwrap_err();
        for error in [transaction, proposal] {
            assert!(error
                .to_string()
                .contains("too many source transaction records"));
            assert!(error.column() < 4096, "{error}");
        }
        let mut reader = std::io::Cursor::new(raw.as_bytes());
        let error = serde_json::from_reader::<_, SourceTransaction>(&mut reader).unwrap_err();
        assert!(error
            .to_string()
            .contains("too many source transaction records"));
        assert!(reader.position() < 4096);
    }
}

#[test]
fn standalone_directory_lists_are_also_bounded() {
    let raw = json!({"path": "", "entries": vec![""; MAX_UPDATES + 1]});
    let error = serde_json::from_value::<SourceDirectory>(raw).unwrap_err();
    assert!(error
        .to_string()
        .contains("too many source transaction records"));
}

#[test]
fn total_budget_spans_fields_directories_and_nested_name_lists() {
    let read = json!({"path": "input", "expected": {"kind": "absent"}});
    let update = json!({
        "destination": "lock", "expected": {"kind": "absent"},
        "change": {"kind": "delete"}
    });
    let at_limit = json!({
        "updates": vec![update; 200],
        "reads": vec![read; 200],
        "directories": [
            {"path": "a", "entries": vec![""; 300]},
            {"path": "b", "entries": vec![""; 200], "exclude": vec![""; 122]}
        ]
    });
    let parsed: SourceTransaction = serde_json::from_value(at_limit.clone()).unwrap();
    assert_eq!(parsed.updates.len(), 200);
    let mut over_limit = at_limit;
    over_limit["directories"][1]["exclude"]
        .as_array_mut()
        .unwrap()
        .push(json!(""));
    let error = serde_json::from_value::<SourceTransaction>(over_limit).unwrap_err();
    assert!(error
        .to_string()
        .contains("too many source transaction records"));
}

#[test]
fn exhausted_budget_rejects_the_next_element_before_deserializing_it() {
    let raw = format!(
        "{{\"updates\":[],\"directories\":[{{\"path\":\"\",\"entries\":[{},0]}}]}}",
        vec!["\"\""; MAX_UPDATES - 1].join(",")
    );
    let error = serde_json::from_str::<SourceTransaction>(&raw).unwrap_err();
    assert!(error
        .to_string()
        .contains("too many source transaction records"));
}

#[test]
fn oversized_size_hints_do_not_preallocate_untrusted_sequences() {
    struct HugeHint;

    impl<'de> serde::de::SeqAccess<'de> for HugeHint {
        type Error = serde::de::value::Error;

        fn next_element_seed<T: serde::de::DeserializeSeed<'de>>(
            &mut self,
            _seed: T,
        ) -> Result<Option<T::Value>, Self::Error> {
            Ok(None)
        }

        fn size_hint(&self) -> Option<usize> {
            Some(usize::MAX)
        }
    }

    let deserializer = serde::de::value::SeqAccessDeserializer::new(HugeHint);
    let names: Vec<String> = super::deserialize(deserializer).unwrap();
    assert_eq!(names.capacity(), 0);
}
