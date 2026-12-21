//! Maps as `[[key, value], …]`, sorted by key. A JSON object key must be a
//! string, so a derived `HashMap<(usize, CardId), _>` failed the whole
//! `GameState` (the undo snapshot, the debug action guard) once a commander
//! dealt combat damage; and inside a `#[serde(flatten)]` group an integer key
//! writes but doesn't read back — every Commander state was unreadable once a
//! commander had been cast. A map from an older snapshot loads.

use serde::de::{MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer, Serializer};
use std::collections::HashMap;
use std::hash::{BuildHasher, Hash};
use std::marker::PhantomData;

pub(crate) fn serialize<K, V, H, S>(m: &HashMap<K, V, H>, s: S) -> Result<S::Ok, S::Error>
where
    K: serde::Serialize + Ord,
    V: serde::Serialize,
    S: Serializer,
{
    let mut pairs: Vec<(&K, &V)> = m.iter().collect();
    pairs.sort_by(|a, b| a.0.cmp(b.0));
    s.collect_seq(pairs)
}

pub(crate) fn deserialize<'de, K, V, H, D>(d: D) -> Result<HashMap<K, V, H>, D::Error>
where
    K: Deserialize<'de> + Eq + Hash,
    V: Deserialize<'de>,
    H: BuildHasher + Default,
    D: Deserializer<'de>,
{
    read(d)
}

/// Any collection of `(key, value)`, from pairs or from a map.
pub(crate) fn read<'de, M, K, V, D>(d: D) -> Result<M, D::Error>
where
    M: FromIterator<(K, V)>,
    K: Deserialize<'de>,
    V: Deserialize<'de>,
    D: Deserializer<'de>,
{
    struct Pairs<M, K, V>(PhantomData<(M, K, V)>);
    impl<'de, M: FromIterator<(K, V)>, K: Deserialize<'de>, V: Deserialize<'de>> Visitor<'de> for Pairs<M, K, V> {
        type Value = M;
        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("a sequence of [key, value] pairs")
        }
        fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<M, A::Error> {
            let mut out = Vec::new();
            while let Some(p) = seq.next_element::<(K, V)>()? {
                out.push(p);
            }
            Ok(out.into_iter().collect())
        }
        fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<M, A::Error> {
            let mut out = Vec::new();
            while let Some(p) = map.next_entry::<K, V>()? {
                out.push(p);
            }
            Ok(out.into_iter().collect())
        }
    }
    d.deserialize_any(Pairs(PhantomData))
}
