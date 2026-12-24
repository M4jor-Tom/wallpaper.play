mod json;
mod schema;
#[cfg(test)]
mod tests;

use jsonschema::Validator;
use roxmltree::Node;
use schema::Normalize;
use serde_json::Value;
use std::{collections::BTreeMap, fs::File, path::Path};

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
    pub(super) default: Option<f64>,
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
        schema::reject_refs(&schema, true)?;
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
        parent: Option<&File>,
    ) -> Result<Self, String> {
        match (attribute, nodes.len()) {
            (Some(path), 0) => {
                let parent = parent.ok_or("v2 sidecar requires the SVG parent directory")?;
                let path = Path::new(path);
                let name = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .filter(|_| path.components().count() == 1)
                    .ok_or("redirected schema path")?;
                let text = super::files::sibling(parent, name)
                    .map_err(|e| format!("signal contract: {e}"))?;
                Self::parse(&text)
            }
            (None, 1) => Self::parse(&schema_text(nodes[0])?),
            _ => Err("v2 requires exactly one schema attribute or child".into()),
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
    let default = default_value(name, entry, kind, (&validator, &normalize))?;
    Ok(Signal {
        name: name.into(),
        validator,
        kind,
        normalize,
        default,
    })
}

fn numeric_bounds(bounds: Option<[f64; 2]>) -> Result<[f64; 2], String> {
    let bounds = bounds.ok_or("numeric signal requires explicit bounds")?;
    if bounds[0].is_finite() && bounds[1].is_finite() && bounds[0] < bounds[1] {
        Ok(bounds)
    } else {
        Err("numeric signal requires finite increasing bounds".into())
    }
}

fn default_value(
    name: &str,
    entry: &Value,
    kind: Kind,
    (validator, normalize): (&Validator, &Normalize),
) -> Result<Option<f64>, String> {
    let Some(value) = entry.get("default") else {
        return Ok(None);
    };
    if kind != Kind::Data {
        return Err(format!("{name}: events cannot have defaults"));
    }
    if !validator.is_valid(value) {
        return Err(format!("{name}: default does not match schema"));
    }
    schema::value(name, normalize, value).map(Some)
}

impl Signal {
    pub(super) fn decode(&self, text: &str) -> Result<f64, String> {
        let value: Value = serde_json::from_str(text)
            .map_err(|_| format!("{}: invalid JSON payload", self.name))?;
        if !self.validator.is_valid(&value) {
            return Err(format!(
                "{}: payload does not match signal schema",
                self.name
            ));
        }
        schema::value(&self.name, &self.normalize, &value)
    }

    pub(super) fn bounds(&self, explicit: Option<[f64; 2]>) -> Result<[f64; 2], String> {
        if let Some([low, high]) = explicit {
            numeric_bounds(Some([low, high]))?;
        }
        match self.normalize {
            Normalize::Number(schema) => numeric_bounds(explicit.or(schema)),

            _ => Ok([0., 1.]),
        }
    }
}
