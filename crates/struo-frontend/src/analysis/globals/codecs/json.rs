use std::fmt;

use serde::de::{DeserializeSeed, MapAccess, SeqAccess, Visitor};
use serde_json::{Map, Number, Value};

#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub(super) struct ResourceLimit(String);

pub(super) fn strip_comments(src: &str) -> anyhow::Result<String> {
    let bytes = src.as_bytes();
    let mut output = bytes.to_vec();
    let mut index = 0;
    let mut in_string = false;
    let mut escaped = false;
    while index < bytes.len() {
        let byte = bytes[index];
        if in_string {
            if escaped {
                escaped = false;
            } else if byte == b'\\' {
                escaped = true;
            } else if byte == b'"' {
                in_string = false;
            }
        } else if byte == b'"' {
            in_string = true;
        } else if byte == b'/' && matches!(bytes.get(index + 1), Some(b'/' | b'*')) {
            let start = index;
            let block = bytes[index + 1] == b'*';
            index += 2;
            if block {
                while index + 1 < bytes.len() && !(bytes[index] == b'*' && bytes[index + 1] == b'/')
                {
                    index += 1;
                }
                anyhow::ensure!(index + 1 < bytes.len(), "unterminated JSON block comment");
                index += 2;
            } else {
                while index < bytes.len() && !matches!(bytes[index], b'\r' | b'\n') {
                    index += 1;
                }
            }
            for byte in &mut output[start..index] {
                if !matches!(*byte, b'\r' | b'\n') {
                    *byte = b' ';
                }
            }
            continue;
        }
        index += 1;
    }
    Ok(String::from_utf8(output)?)
}

pub(super) fn validate_source(src: &str) -> anyhow::Result<()> {
    if src.len() > 16 * 1024 * 1024 {
        return Err(ResourceLimit("JSON source exceeds 16 MiB".into()).into());
    }
    Ok(())
}

pub(super) fn decode(
    src: &str,
    report_duplicates: bool,
    report_order: bool,
) -> anyhow::Result<(Value, Vec<Value>, Map<String, Value>)> {
    validate_source(src)?;
    let mut duplicates = Vec::new();
    let mut object_keys = Map::new();
    let mut budget = MetadataBudget {
        remaining: 16 * 1024 * 1024 - if report_order { 2 } else { 0 },
        exhausted: false,
        ordered_records: 0,
    };
    let mut path = Vec::new();
    let mut deserializer = serde_json::Deserializer::from_str(src);
    let value = Decoder {
        path: &mut path,
        duplicates: &mut duplicates,
        report_duplicates,
        object_keys: report_order.then_some(&mut object_keys),
        budget: &mut budget,
    }
    .deserialize(&mut deserializer);
    let value = value.map_err(|error| {
        if budget.exhausted {
            anyhow::Error::new(ResourceLimit(error.to_string()))
        } else {
            error.into()
        }
    })?;
    deserializer.end()?;
    Ok((value, duplicates, object_keys))
}

struct Decoder<'a> {
    path: &'a mut Vec<Value>,
    duplicates: &'a mut Vec<Value>,
    report_duplicates: bool,
    object_keys: Option<&'a mut Map<String, Value>>,
    budget: &'a mut MetadataBudget,
}

struct MetadataBudget {
    remaining: usize,
    exhausted: bool,
    ordered_records: usize,
}

impl MetadataBudget {
    fn charge(&mut self, bytes: usize) -> std::io::Result<()> {
        self.remaining = self.remaining.checked_sub(bytes).ok_or_else(|| {
            self.exhausted = true;
            std::io::Error::other("JSON inspection metadata exceeds 16 MiB")
        })?;
        Ok(())
    }

    fn order_record(&mut self) -> std::io::Result<()> {
        if self.ordered_records == 32768 {
            self.exhausted = true;
            return Err(std::io::Error::other(
                "JSON object order exceeds 32768 object/member records",
            ));
        }
        self.ordered_records += 1;
        Ok(())
    }
}

impl std::io::Write for MetadataBudget {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.charge(bytes.len())?;
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[derive(serde::Serialize)]
struct Duplicate<'a> {
    path: &'a [Value],
    key: &'a str,
    previous: &'a Value,
    value: &'a Value,
}

impl<'de> DeserializeSeed<'de> for Decoder<'_> {
    type Value = Value;

    fn deserialize<D: serde::Deserializer<'de>>(self, deserializer: D) -> Result<Value, D::Error> {
        deserializer.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for Decoder<'_> {
    type Value = Value;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a JSON value")
    }

    fn visit_unit<E>(self) -> Result<Value, E> {
        Ok(Value::Null)
    }

    fn visit_bool<E>(self, value: bool) -> Result<Value, E> {
        Ok(Value::Bool(value))
    }

    fn visit_i64<E>(self, value: i64) -> Result<Value, E> {
        Ok(value.into())
    }

    fn visit_u64<E>(self, value: u64) -> Result<Value, E> {
        Ok(value.into())
    }

    fn visit_f64<E: serde::de::Error>(self, value: f64) -> Result<Value, E> {
        Number::from_f64(value)
            .map(Value::Number)
            .ok_or_else(|| E::custom("non-finite JSON number"))
    }

    fn visit_str<E>(self, value: &str) -> Result<Value, E> {
        Ok(Value::String(value.to_owned()))
    }

    fn visit_string<E>(self, value: String) -> Result<Value, E> {
        Ok(Value::String(value))
    }

    fn visit_seq<A: SeqAccess<'de>>(mut self, mut sequence: A) -> Result<Value, A::Error> {
        let mut values = Vec::new();
        loop {
            self.path.push(values.len().into());
            let next = sequence.next_element_seed(Decoder {
                path: self.path,
                duplicates: self.duplicates,
                report_duplicates: self.report_duplicates,
                object_keys: self.object_keys.as_deref_mut(),
                budget: self.budget,
            });
            self.path.pop();
            let Some(value) = next? else {
                break;
            };
            values.push(value);
        }
        Ok(Value::Array(values))
    }

    fn visit_map<A: MapAccess<'de>>(mut self, mut object: A) -> Result<Value, A::Error> {
        let mut values = Map::new();
        let mut keys = Vec::new();
        if self.object_keys.is_some() {
            self.budget
                .order_record()
                .map_err(serde::de::Error::custom)?;
            serde_json::to_writer(&mut *self.budget, &self.path)
                .map_err(serde::de::Error::custom)?;
            let escapes = self
                .path
                .iter()
                .filter_map(Value::as_str)
                .map(|key| {
                    key.bytes()
                        .filter(|byte| matches!(*byte, b'~' | b'/'))
                        .count()
                })
                .sum::<usize>();
            // The encoded component array bounds a pointer before RFC 6901 expansion.
            self.budget
                .charge(escapes.saturating_add(5))
                .map_err(serde::de::Error::custom)?;
        }
        while let Some(key) = object.next_key::<String>()? {
            if self.object_keys.is_some() {
                self.budget
                    .order_record()
                    .map_err(serde::de::Error::custom)?;
                self.budget.charge(1).map_err(serde::de::Error::custom)?;
                serde_json::to_writer(&mut *self.budget, &key).map_err(serde::de::Error::custom)?;
                keys.push(key.clone());
            }
            let duplicate = values.contains_key(&key);
            self.path.push(key.clone().into());
            let value = object.next_value_seed(Decoder {
                path: self.path,
                duplicates: self.duplicates,
                report_duplicates: self.report_duplicates,
                object_keys: self.object_keys.as_deref_mut(),
                budget: self.budget,
            });
            self.path.pop();
            let value = value?;
            if duplicate && self.report_duplicates {
                if self.duplicates.len() >= 32768 {
                    self.budget.exhausted = true;
                    return Err(serde::de::Error::custom(
                        "JSON duplicate metadata exceeds 32768 records",
                    ));
                }
                let record = Duplicate {
                    path: self.path,
                    key: &key,
                    previous: &values[&key],
                    value: &value,
                };
                serde_json::to_writer(&mut *self.budget, &record)
                    .map_err(serde::de::Error::custom)?;
                self.duplicates
                    .push(serde_json::to_value(record).map_err(serde::de::Error::custom)?);
            }
            values.insert(key, value);
        }
        if let Some(object_keys) = self.object_keys {
            let mut pointer = String::new();
            for component in self.path.iter() {
                pointer.push('/');
                match component {
                    Value::String(key) => {
                        pointer.push_str(&key.replace('~', "~0").replace('/', "~1"));
                    }
                    index => pointer.push_str(&index.to_string()),
                }
            }
            object_keys.insert(pointer, keys.into());
        }
        Ok(Value::Object(values))
    }
}
