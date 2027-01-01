pub(super) mod json;
mod schema;
#[cfg(test)]
mod tests;

use jsonschema::Validator;
use roxmltree::Node;
pub(super) use schema::CssValue;
use schema::Normalize;
use serde_json::Value;
use std::{collections::BTreeMap, fs::File};
use wallpaper_bind::{Cable, Mapping};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Data,
    Event,
}

pub(super) struct Signal {
    name: String,
    validator: Validator,
    pub(super) kind: Kind,
    normalize: Normalize,
    pub(super) default: Option<CssValue>,
}

pub(super) struct Contract {
    pub id: String,
    pub version: String,
    pub signals: BTreeMap<String, Signal>,
}

impl Contract {
    pub(super) fn parse(text: &str) -> Result<Self, String> {
        let schema = json::parse(text).map_err(|error| format!("signal contract: {error}"))?;
        let id = schema["$id"]
            .as_str()
            .ok_or("signal contract: invalid $id")?;
        let (id, version) = id
            .strip_prefix("urn:wallpaper:")
            .and_then(|id| id.split_once(":signals:"))
            .ok_or("signal contract: invalid $id")?;
        if !schema::valid_name(id) || !schema::valid_version(version) {
            return Err("signal contract: invalid $id".into());
        }
        if schema["$schema"] != "https://json-schema.org/draft/2020-12/schema" {
            return Err("signal contract: unsupported $schema".into());
        }
        schema::check_refs(&schema)?;
        jsonschema::draft202012::meta::validate(&schema)
            .map_err(|error| format!("signal contract: {error}"))?;
        let defs = schema["$defs"]
            .as_object()
            .filter(|defs| !defs.is_empty())
            .ok_or("signal contract: expected nonempty $defs")?;
        let mut signals = BTreeMap::new();
        for (name, entry) in defs {
            signals.insert(name.clone(), parse_signal(name, entry, &schema["$defs"])?);
        }
        Ok(Self {
            id: id.into(),
            version: version.into(),
            signals,
        })
    }

    pub(super) fn from_xml(
        attribute: Option<&str>,
        nodes: &[Node<'_, '_>],
        parent: &File,
    ) -> Result<Self, String> {
        match (attribute, nodes) {
            (Some(path), []) => {
                let text = super::files::sibling(parent, path)
                    .map_err(|e| format!("signal contract {path}: {e}"))?;
                Self::parse(&text).map_err(|e| format!("{path}: {e}"))
            }
            (None, [schema]) => Self::parse(&schema_text(*schema)?),
            _ => Err("expected exactly one schema attribute or child in signals".into()),
        }
    }
}

fn schema_text(node: Node<'_, '_>) -> Result<String, String> {
    if node.attributes().next().is_some() {
        return Err("invalid schema child".into());
    }
    let mut text = String::new();
    for child in node.children() {
        if child.is_text() {
            text.push_str(child.text().unwrap_or_default());
        } else if !child.is_comment() {
            return Err("invalid schema child".into());
        }
    }
    if text.len() > 1 << 20 {
        return Err("inline schema exceeds 1 MiB".into());
    }
    Ok(text)
}

fn parse_signal(name: &str, entry: &Value, defs: &Value) -> Result<Signal, String> {
    if !schema::valid_name(name) {
        return Err(format!("{name}: invalid signal name"));
    }
    let kind = match entry["x-kind"].as_str() {
        Some("data") => Kind::Data,
        Some("event") => Kind::Event,
        _ => return Err(format!("{name}: invalid or missing x-kind")),
    };
    let normalize = schema::normalization(name, entry, kind)?;
    let selector = serde_json::json!({"$defs": defs, "$ref": format!("#/$defs/{name}")});
    let validator =
        jsonschema::draft202012::new(&selector).map_err(|error| format!("{name}: {error}"))?;
    let mut signal = Signal {
        name: name.into(),
        validator,
        kind,
        normalize,
        default: None,
    };
    if let Some(value) = entry.get("default") {
        if kind == Kind::Event {
            return Err(format!("{name}: events cannot have defaults"));
        }
        signal.default = Some(signal.checked(value)?);
    }
    Ok(signal)
}

impl Signal {
    pub(super) fn validate_cable(&self, cable: &Cable) -> Result<(), String> {
        let compatible = matches!(
            (&self.normalize, &cable.map),
            (
                Normalize::Number,
                Mapping::Range { .. } | Mapping::Threshold { .. }
            ) | (Normalize::Color, Mapping::ColorRamp { .. })
        );
        if self.kind != Kind::Data || !compatible {
            return Err(format!("{}: incompatible mapping target", self.name));
        }
        let check = |value: &Value| self.checked(value).map(drop);
        match &cable.map {
            Mapping::Range { out } => out.iter().try_for_each(|&n| check(&Value::from(n))),
            Mapping::Threshold { stops } => stops.iter().try_for_each(|s| check(&s.value)),
            Mapping::ColorRamp { stops } => stops
                .iter()
                .try_for_each(|s| check(&Value::String(s.value.clone()))),
        }?;
        cable.overrides.values().try_for_each(check)
    }

    /// A library event carries no payload, and only an event schema can accept `null`.
    pub(super) fn validate_event(&self) -> Result<(), String> {
        self.checked(&Value::Null)
            .map(drop)
            .map_err(|_| format!("{}: incompatible mapping target", self.name))
    }

    pub(super) fn decode(&self, text: &str) -> Result<CssValue, String> {
        let value: Value = serde_json::from_str(text)
            .map_err(|_| format!("{}: invalid JSON payload", self.name))?;
        self.checked(&value)
    }

    pub(super) fn checked(&self, value: &Value) -> Result<CssValue, String> {
        if !self.validator.is_valid(value) {
            return Err(format!("{}: value does not match signal schema", self.name));
        }
        schema::value(&self.normalize, value).map_err(|e| format!("{}: {e}", self.name))
    }
}
