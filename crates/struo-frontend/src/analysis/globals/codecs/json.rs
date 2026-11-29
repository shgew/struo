use std::fmt;

use serde::de::{DeserializeSeed, MapAccess, SeqAccess, Visitor};
use serde_json::{Map, Number, Value};

#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub(super) struct ResourceLimit(String);

pub(super) fn validate_source(src: &str) -> anyhow::Result<()> {
    if src.len() > 16 * 1024 * 1024 {
        return Err(ResourceLimit("JSON duplicate reporting source exceeds 16 MiB".into()).into());
    }
    Ok(())
}

pub(super) fn decode(src: &str) -> anyhow::Result<(Value, Vec<Value>)> {
    validate_source(src)?;
    let mut duplicates = Vec::new();
    let mut budget = MetadataBudget {
        remaining: 16 * 1024 * 1024,
        exhausted: false,
    };
    let mut path = Vec::new();
    let mut deserializer = serde_json::Deserializer::from_str(src);
    let value = Decoder {
        path: &mut path,
        duplicates: &mut duplicates,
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
    Ok((value, duplicates))
}

struct Decoder<'a> {
    path: &'a mut Vec<Value>,
    duplicates: &'a mut Vec<Value>,
    budget: &'a mut MetadataBudget,
}

struct MetadataBudget {
    remaining: usize,
    exhausted: bool,
}

impl std::io::Write for MetadataBudget {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.remaining = self.remaining.checked_sub(bytes.len()).ok_or_else(|| {
            self.exhausted = true;
            std::io::Error::other("JSON duplicate metadata exceeds 16 MiB")
        })?;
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

    fn visit_seq<A: SeqAccess<'de>>(self, mut sequence: A) -> Result<Value, A::Error> {
        let mut values = Vec::new();
        loop {
            self.path.push(values.len().into());
            let next = sequence.next_element_seed(Decoder {
                path: self.path,
                duplicates: self.duplicates,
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

    fn visit_map<A: MapAccess<'de>>(self, mut object: A) -> Result<Value, A::Error> {
        let mut values = Map::new();
        while let Some(key) = object.next_key::<String>()? {
            let duplicate = values.contains_key(&key);
            self.path.push(key.clone().into());
            let value = object.next_value_seed(Decoder {
                path: self.path,
                duplicates: self.duplicates,
                budget: self.budget,
            });
            self.path.pop();
            let value = value?;
            if duplicate {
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
        Ok(Value::Object(values))
    }
}
