use serde::de::{DeserializeSeed, Error, MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer};

use super::{MAX_RECORD_BYTES, MAX_UPDATES};

mod json;
mod records;
mod visitor;

pub(super) use json::from_slice;

// A complete output update has eight map fields; the transaction has three.
const MAX_MAP_ENTRIES: usize = 8 * MAX_UPDATES + 3;

#[derive(Default)]
struct Budget {
    elements: usize,
    map_entries: usize,
    bytes: usize,
}

impl Budget {
    fn map_entry<E: Error>(&mut self) -> Result<(), E> {
        if self.map_entries == MAX_MAP_ENTRIES {
            return Err(E::custom("too many source transaction map entries"));
        }
        self.map_entries += 1;
        Ok(())
    }

    fn element<E: Error>(&mut self) -> Result<(), E> {
        if self.elements == MAX_UPDATES {
            return Err(E::custom("too many source transaction records"));
        }
        self.elements += 1;
        Ok(())
    }

    fn string<E: Error>(&mut self, value: &str) -> Result<(), E> {
        self.bytes = self.bytes.saturating_add(value.len());
        if self.bytes > MAX_RECORD_BYTES {
            return Err(E::custom("transaction record is too large"));
        }
        Ok(())
    }
}

pub(super) fn deserialize<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    T::deserialize(Bounded {
        inner: deserializer,
        budget: &mut Budget::default(),
    })
}

struct Bounded<'a, D> {
    inner: D,
    budget: &'a mut Budget,
}

macro_rules! delegate {
    ($($method:ident $(($($arg:ident: $ty:ty),*))?);* $(;)?) => {
        $(fn $method<V: Visitor<'de>>(self, $($($arg: $ty,)*)? visitor: V) -> Result<V::Value, D::Error> {
            self.inner.$method($($($arg,)*)? Bounded { inner: visitor, budget: self.budget })
        })*
    };
}

impl<'de, D: Deserializer<'de>> Deserializer<'de> for Bounded<'_, D> {
    type Error = D::Error;

    delegate! {
        deserialize_any; deserialize_bool;
        deserialize_i8; deserialize_i16; deserialize_i32; deserialize_i64; deserialize_i128;
        deserialize_u8; deserialize_u16; deserialize_u32; deserialize_u64; deserialize_u128;
        deserialize_f32; deserialize_f64; deserialize_char; deserialize_str; deserialize_string;
        deserialize_bytes; deserialize_byte_buf; deserialize_option; deserialize_unit;
        deserialize_unit_struct(name: &'static str);
        deserialize_newtype_struct(name: &'static str);
        deserialize_seq; deserialize_tuple(len: usize);
        deserialize_tuple_struct(name: &'static str, len: usize);
        deserialize_map; deserialize_struct(name: &'static str, fields: &'static [&'static str]);
        deserialize_enum(name: &'static str, variants: &'static [&'static str]);
        deserialize_identifier; deserialize_ignored_any;
    }

    fn is_human_readable(&self) -> bool {
        self.inner.is_human_readable()
    }
}

impl<'de, S: DeserializeSeed<'de>> DeserializeSeed<'de> for Bounded<'_, S> {
    type Value = S::Value;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Self::Value, D::Error> {
        self.inner.deserialize(Bounded {
            inner: deserializer,
            budget: self.budget,
        })
    }
}

struct Element<'a, S>(Bounded<'a, S>);

impl<'de, S: DeserializeSeed<'de>> DeserializeSeed<'de> for Element<'_, S> {
    type Value = S::Value;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Self::Value, D::Error> {
        self.0.budget.element::<D::Error>()?;
        self.0.deserialize(deserializer)
    }
}

struct MapKey<'a, S>(Bounded<'a, S>);

impl<'de, S: DeserializeSeed<'de>> DeserializeSeed<'de> for MapKey<'_, S> {
    type Value = S::Value;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Self::Value, D::Error> {
        self.0.budget.map_entry::<D::Error>()?;
        self.0.deserialize(deserializer)
    }
}

impl<'de, A: SeqAccess<'de>> SeqAccess<'de> for Bounded<'_, A> {
    type Error = A::Error;

    fn next_element_seed<S: DeserializeSeed<'de>>(
        &mut self,
        seed: S,
    ) -> Result<Option<S::Value>, Self::Error> {
        self.inner.next_element_seed(Element(Bounded {
            inner: seed,
            budget: self.budget,
        }))
    }
}

impl<'de, A: MapAccess<'de>> MapAccess<'de> for Bounded<'_, A> {
    type Error = A::Error;

    fn next_key_seed<S: DeserializeSeed<'de>>(
        &mut self,
        seed: S,
    ) -> Result<Option<S::Value>, Self::Error> {
        self.inner.next_key_seed(MapKey(Bounded {
            inner: seed,
            budget: self.budget,
        }))
    }

    fn next_value_seed<S: DeserializeSeed<'de>>(
        &mut self,
        seed: S,
    ) -> Result<S::Value, Self::Error> {
        self.inner.next_value_seed(Bounded {
            inner: seed,
            budget: self.budget,
        })
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod safety_tests;
