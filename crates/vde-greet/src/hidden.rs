use std::fmt;

use serde::{
    Deserializer, Serializer,
    de::{self, Visitor},
};
use vde_core::Secret;

struct Taken;

impl Visitor<'_> for Taken {
    type Value = Secret;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("what was typed")
    }

    fn visit_str<E: de::Error>(self, typed: &str) -> Result<Secret, E> {
        Ok(Secret::of(typed))
    }
}

pub fn serialize<S: Serializer>(secret: &Secret, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.serialize_str(secret.reveal())
}

pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Secret, D::Error> {
    deserializer.deserialize_str(Taken)
}
