//! A profile replaces entire cables. It cannot introduce names or change their types.
use super::{
    Bindings,
    binding::{Binding, Options},
    contract::Contract,
};
use serde::{
    Deserialize, Deserializer,
    de::{Error, MapAccess, Visitor},
};
use serde_json::Value;
use std::{collections::BTreeMap, fmt, io, marker::PhantomData, path::PathBuf};
use wallpaper_bind::{BatteryState, Mapping};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Profile {
    version: u32,
    pub svg: PathBuf,
    #[serde(deserialize_with = "unique")]
    overrides: BTreeMap<String, Replacement>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Replacement {
    source: String,
    map: Mapping,
    #[serde(default, deserialize_with = "bounds")]
    bounds: Option<[f64; 2]>,
    #[serde(default, deserialize_with = "unique")]
    overrides: BTreeMap<BatteryState, Value>,
}

// Omission is allowed; an explicit null is not a pair of bounds.
fn bounds<'de, D: Deserializer<'de>>(d: D) -> Result<Option<[f64; 2]>, D::Error> {
    <[f64; 2]>::deserialize(d).map(Some)
}

// Derived structs reject duplicate fields; maps normally silently keep the last key.
pub(super) fn unique<'de, D, K, V>(d: D) -> Result<BTreeMap<K, V>, D::Error>
where
    D: Deserializer<'de>,
    K: Deserialize<'de> + Ord + fmt::Debug,
    V: Deserialize<'de>,
{
    d.deserialize_map(Unique(PhantomData))
}

struct Unique<K, V>(PhantomData<(K, V)>);
impl<'de, K: Deserialize<'de> + Ord + fmt::Debug, V: Deserialize<'de>> Visitor<'de>
    for Unique<K, V>
{
    type Value = BTreeMap<K, V>;
    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("an object with unique keys")
    }
    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
        let mut values = BTreeMap::new();
        while let Some(key) = map.next_key()? {
            ensure_new(&values, &key)?;
            values.insert(key, map.next_value()?);
        }
        Ok(values)
    }
}

pub(super) fn ensure_new<K: Ord + fmt::Debug, V, E: Error>(
    map: &BTreeMap<K, V>,
    key: &K,
) -> Result<(), E> {
    if map.contains_key(key) {
        return Err(E::custom(format!("duplicate key {key:?}")));
    }
    Ok(())
}

// Serde's derived struct decoder also accepts positional arrays. Check the
// required object shapes separately, after the typed pass rejects duplicates.
fn check_objects(text: &str) -> io::Result<()> {
    let json: Value = serde_json::from_str(text)?;
    let entries = json["overrides"]
        .as_object()
        .ok_or_else(|| io::Error::other("expected a reactive profile object"))?;
    for (name, entry) in entries {
        let map = &entry["map"];
        if !entry["source"].is_string()
            || !map.is_object()
            || map["stops"]
                .as_array()
                .is_some_and(|stops| stops.iter().any(|s| !s.is_object()))
        {
            return Err(io::Error::other(format!(
                "{name}: expected named binding, map and stop fields"
            )));
        }
    }
    Ok(())
}

pub(super) fn parse(text: &str) -> io::Result<Profile> {
    let profile: Profile = serde_json::from_str(text)
        .map_err(|e| io::Error::other(format!("reactive profile: {e}")))?;
    check_objects(text)?;
    if profile.version != 1 {
        return Err(io::Error::other("unsupported reactive profile version"));
    }
    Ok(profile)
}

pub(super) fn apply(
    profile: Profile,
    bindings: &mut Bindings,
    contract: Option<&Contract>,
) -> io::Result<()> {
    for (name, replacement) in profile.overrides {
        let original = bindings
            .get_mut(&name)
            .ok_or_else(|| io::Error::other(format!("undeclared variable {name}")))?;
        if output_type(original) != matches!(replacement.map, Mapping::ColorRamp { .. }) {
            return Err(io::Error::other(format!(
                "{name}: incompatible output type"
            )));
        }
        let binding = Binding::new(
            replacement.source.as_str(),
            replacement.map,
            Options {
                bounds: replacement.bounds,
                overrides: replacement.overrides,
            },
            contract,
        )
        .map_err(|e| io::Error::other(format!("{name}: {e}")))?;
        *original = binding;
    }
    Ok(())
}

const fn output_type(binding: &Binding) -> bool {
    match binding {
        Binding::System(c) => matches!(c.map, Mapping::ColorRamp { .. }),
        Binding::User { map, .. } => matches!(map, Mapping::ColorRamp { .. }),
    }
}
