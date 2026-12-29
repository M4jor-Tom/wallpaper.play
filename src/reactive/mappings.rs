//! Mapped signals leave the external contract before any publication store is opened.
use super::{
    Values,
    contract::{Contract, Signal, json},
    files,
};
use serde::Deserialize;
use serde_json::Value;
use std::{collections::BTreeMap, fs::File, io, path::Path};
use wallpaper_bind::{Cable, Output, Samples};

pub(super) type Mappings = BTreeMap<String, (Signal, Cable)>;

pub(super) fn load(parent: &File, name: &Path, contract: &mut Contract) -> io::Result<Mappings> {
    let file = match files::open_local(parent, name) {
        Ok(file) => file,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Mappings::new()),
        Err(e) => return Err(e),
    };
    let text = super::read(file, 1 << 20, "1 MiB")?;
    parse(&text, contract).map_err(io::Error::other)
}

pub(super) fn parse(text: &str, contract: &mut Contract) -> Result<Mappings, String> {
    let Value::Object(mut doc) = json::parse(text)? else {
        return Err("expected a mapping object".into());
    };
    if doc.len() != 2 || doc.get("version").and_then(Value::as_u64) != Some(1) {
        return Err("expected only version: 1 and mappings".into());
    }
    let Some(Value::Object(entries)) = doc.remove("mappings") else {
        return Err("expected a mappings object".into());
    };
    let mut mappings = Mappings::new();
    for (name, entry) in entries {
        let signal = contract
            .signals
            .remove(&name)
            .ok_or_else(|| format!("{name}: undeclared signal"))?;
        let cable = parse_cable(&entry).map_err(|e| format!("{name}: {e}"))?;
        signal.validate_cable(&cable)?;
        // Bind stores range endpoints as f64, which can round an integer into bounds.
        if let Some(out) = entry["map"]["out"].as_array() {
            out.iter().try_for_each(|n| signal.checked(n).map(drop))?;
        }
        mappings.insert(name, (signal, cable));
    }
    Ok(mappings)
}

fn parse_cable(entry: &Value) -> Result<Cable, String> {
    // Serde also accepts positional structs and externally tagged unit variants.
    let map = &entry["map"];
    if !entry["source"].is_string()
        || !map.is_object()
        || map["stops"]
            .as_array()
            .is_some_and(|stops| stops.iter().any(|s| !s.is_object()))
    {
        return Err("expected named cable, map and stop fields".into());
    }
    if entry.get("bounds").is_some_and(Value::is_null) {
        return Err("bounds must be a pair".into());
    }
    if entry.get("overrides").is_some_and(|v| !v.is_object()) {
        return Err("overrides must be an object".into());
    }
    let cable = Cable::deserialize(entry).map_err(|e| e.to_string())?;
    cable.validate()?;
    Ok(cable)
}

pub(super) fn apply(mappings: &Mappings, samples: &Samples, values: &mut Values) {
    for (name, (signal, cable)) in mappings {
        let raw = match cable.resolve(samples) {
            Ok(Some(Output::Number(n))) => Some(Value::Number(n)),
            Ok(Some(Output::Color(c))) => Some(Value::String(c.as_str().to_owned())),
            _ => None,
        };
        let value = raw
            .as_ref()
            .and_then(|v| signal.checked(v).ok())
            .or_else(|| signal.default.clone());
        if let Some(value) = value {
            values.insert(name.clone(), value);
        }
    }
}
