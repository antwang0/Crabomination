//! The wire form of a [`CardDefinition`] the name registry can't give back: a
//! token's, a copy's, one an effect rewrote. Only the top-level fields that
//! differ from the default travel (a vanilla token is ~200 bytes, not ~5 KB:
//! a board of them has to fit a network frame).

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{Map, Value};

use crate::card::CardDefinition;

#[derive(Debug, Clone)]
pub struct DefWire(pub Arc<CardDefinition>);

fn fields(def: &CardDefinition) -> Map<String, Value> {
    match serde_json::to_value(def) {
        Ok(Value::Object(m)) => m,
        // A definition is a struct of serializable fields.
        other => unreachable!("a card definition serializes as an object: {other:?}"),
    }
}

fn default_fields() -> &'static Map<String, Value> {
    static DEFAULT: OnceLock<Map<String, Value>> = OnceLock::new();
    DEFAULT.get_or_init(|| fields(&CardDefinition::default()))
}

fn pack(def: &CardDefinition) -> Map<String, Value> {
    let default = default_fields();
    fields(def).into_iter().filter(|(k, v)| default.get(k) != Some(v)).collect()
}

fn unpack(packed: Map<String, Value>) -> Result<CardDefinition, String> {
    let mut full = default_fields().clone();
    full.extend(packed);
    serde_json::from_value(Value::Object(full)).map_err(|e| e.to_string())
}

impl Serialize for DefWire {
    fn serialize<S: Serializer>(&self, ser: S) -> Result<S::Ok, S::Error> {
        pack(&self.0).serialize(ser)
    }
}

impl<'de> Deserialize<'de> for DefWire {
    fn deserialize<D: Deserializer<'de>>(de: D) -> Result<Self, D::Error> {
        let packed = Map::deserialize(de)?;
        unpack(packed).map(|d| Self(Arc::new(d))).map_err(serde::de::Error::custom)
    }
}

/// `#[serde(with = "crabomination_base::def_wire::opt")]` for a stashed
/// `Option<Arc<CardDefinition>>`.
pub mod opt {
    use super::*;

    pub fn serialize<S: Serializer>(def: &Option<Arc<CardDefinition>>, ser: S) -> Result<S::Ok, S::Error> {
        def.clone().map(DefWire).serialize(ser)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(de: D) -> Result<Option<Arc<CardDefinition>>, D::Error> {
        Ok(Option::<DefWire>::deserialize(de)?.map(|d| d.0))
    }
}

/// The same for a plain `Arc<CardDefinition>`.
pub mod arc {
    use super::*;

    pub fn serialize<S: Serializer>(def: &Arc<CardDefinition>, ser: S) -> Result<S::Ok, S::Error> {
        DefWire(def.clone()).serialize(ser)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(de: D) -> Result<Arc<CardDefinition>, D::Error> {
        Ok(DefWire::deserialize(de)?.0)
    }
}

/// The same for a `Vec<(key, Arc<CardDefinition>)>`.
pub mod keyed {
    use super::*;

    pub fn serialize<K: Serialize + Clone, S: Serializer>(
        defs: &[(K, Arc<CardDefinition>)],
        ser: S,
    ) -> Result<S::Ok, S::Error> {
        ser.collect_seq(defs.iter().map(|(k, d)| (k.clone(), DefWire(d.clone()))))
    }

    pub fn deserialize<'de, K: Deserialize<'de>, D: Deserializer<'de>>(
        de: D,
    ) -> Result<Vec<(K, Arc<CardDefinition>)>, D::Error> {
        Ok(Vec::<(K, DefWire)>::deserialize(de)?.into_iter().map(|(k, d)| (k, d.0)).collect())
    }
}

/// Whether the registry gives `def` back by its name. One factory call a name.
pub fn is_registered(def: &CardDefinition) -> bool {
    type ByName = HashMap<&'static str, Option<Arc<CardDefinition>>>;
    static REGISTERED: Mutex<Option<ByName>> = Mutex::new(None);
    let known = REGISTERED
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get_or_insert_with(HashMap::new)
        .entry(def.name)
        .or_insert_with(|| crate::registry::resolve_card(def.name).map(Arc::new))
        .clone();
    known.is_some_and(|k| *k == *def)
}
