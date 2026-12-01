use std::collections::BTreeMap;
use std::fmt;

use serde::de::{Error as _, MapAccess, Visitor};
use serde::{Deserialize, Deserializer};

use super::{MAX_MAPPING_BYTES, MAX_SELECTORS, MAX_TEXT_BYTES};

struct Text(String);

impl<'de> Deserialize<'de> for Text {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct TextVisitor;
        impl Visitor<'_> for TextVisitor {
            type Value = Text;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("deferred selector text of at most 1024 bytes")
            }

            fn visit_str<E: serde::de::Error>(self, value: &str) -> Result<Text, E> {
                if value.len() > MAX_TEXT_BYTES {
                    return Err(E::custom("deferred selector text exceeds 1024 bytes"));
                }
                Ok(Text(value.to_string()))
            }
        }
        deserializer.deserialize_str(TextVisitor)
    }
}

pub(in crate::deferred_graph) fn deserialize<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<BTreeMap<String, String>, D::Error> {
    struct Selectors;
    impl<'de> Visitor<'de> for Selectors {
        type Value = BTreeMap<String, String>;

        fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
            formatter.write_str("at most 64 deferred selector prefixes mapped to promised anchors")
        }

        fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
            let mut selectors = BTreeMap::new();
            let mut bytes = 0usize;
            while let Some(Text(prefix)) = map.next_key::<Text>()? {
                if selectors.len() == MAX_SELECTORS {
                    return Err(A::Error::custom("deferred selectors exceed 64 entries"));
                }
                let Text(anchor) = map.next_value::<Text>()?;
                bytes = bytes
                    .saturating_add(prefix.len())
                    .saturating_add(anchor.len());
                if bytes > MAX_MAPPING_BYTES {
                    return Err(A::Error::custom("deferred selectors exceed 16384 bytes"));
                }
                if selectors.insert(prefix, anchor).is_some() {
                    return Err(A::Error::custom("duplicate deferred selector prefix"));
                }
            }
            Ok(selectors)
        }
    }
    deserializer.deserialize_map(Selectors)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decode(selectors: &str) -> serde_json::Result<crate::deferred_graph::DeferredGraph> {
        serde_json::from_str(&format!(
            "{{\"key\":\"discovery\",\"after\":[],\"implementation\":\"expand\",\"promises\":{{\"ready\":\"product\"}},\"selectors\":{selectors}}}"
        ))
    }

    #[test]
    fn decoding_enforces_entry_text_and_duplicate_limits() {
        let mut selectors = (0..MAX_SELECTORS)
            .map(|index| (format!("source{index}_"), "ready"))
            .collect::<BTreeMap<_, _>>();
        assert!(decode(&serde_json::to_string(&selectors).unwrap()).is_ok());
        selectors.insert("extra_".to_string(), "ready");
        assert!(decode(&serde_json::to_string(&selectors).unwrap()).is_err());
        assert!(decode("{\"source_\":\"ready\",\"source_\":\"ready\"}").is_err());
        assert!(
            decode(&serde_json::json!({"x".repeat(MAX_TEXT_BYTES + 1): "ready"}).to_string())
                .is_err()
        );
        assert!(decode("{\"source_\":17}").is_err());
    }

    #[test]
    fn legacy_requests_default_to_no_selector_claims() {
        let request: crate::deferred_graph::DeferredGraph = serde_json::from_str(
            r#"{"key":"discovery","after":[],"implementation":"expand","promises":{"ready":"product"}}"#,
        ).unwrap();
        assert!(request.selectors.is_empty());
    }
}
