use serde_json::Value;

pub(super) enum Normalize {
    Number,
    Color,
    Boolean,
    Enum(Vec<String>),
    Event,
}

pub(super) fn normalization(
    name: &str,
    entry: &Value,
    kind: super::Kind,
) -> Result<Normalize, String> {
    let scalar = entry["type"]
        .as_str()
        .ok_or_else(|| format!("{name}: expected one scalar type"))?;
    let normalized = match scalar {
        "number" | "integer" => match (entry["minimum"].as_f64(), entry["maximum"].as_f64()) {
            (Some(min), Some(max)) if min.is_finite() && max.is_finite() && min < max => {
                Normalize::Number
            }
            (None, None) => Normalize::Number,
            _ => return Err(format!("{name}: ambiguous numeric bounds")),
        },
        "boolean" => Normalize::Boolean,
        "string" if entry["format"] == "color" => Normalize::Color,
        "string" => {
            let choices = entry["enum"]
                .as_array()
                .filter(|xs| !xs.is_empty() && xs.iter().all(Value::is_string))
                .ok_or_else(|| format!("{name}: string signal requires a nonempty string enum"))?;
            let strings: Vec<_> = choices
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect();
            let unique: std::collections::BTreeSet<_> = strings.iter().collect();
            if unique.len() != strings.len() {
                return Err(format!("{name}: enum choices must be unique"));
            }
            Normalize::Enum(strings)
        }
        "null" if kind == super::Kind::Event => Normalize::Event,
        _ => return Err(format!("{name}: unsupported signal type")),
    };
    Ok(normalized)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::reactive) struct CssValue(String);

impl CssValue {
    pub(in crate::reactive) fn as_str(&self) -> &str {
        &self.0
    }
}

pub(super) fn value(norm: &Normalize, value: &Value) -> Result<CssValue, &'static str> {
    let token = match (norm, value) {
        (Normalize::Number, Value::Number(n)) => n.to_string(),
        (Normalize::Boolean, Value::Bool(b)) => u8::from(*b).to_string(),
        (Normalize::Enum(choices), Value::String(s)) => {
            let index = choices
                .iter()
                .position(|choice| choice == s)
                .ok_or("invalid enum value")?;
            let index = u32::try_from(index).map_err(|_| "invalid enum index")?;
            let last = u32::try_from(choices.len() - 1).map_err(|_| "invalid enum size")?;
            (f64::from(index) / f64::from(last.max(1))).to_string()
        }
        (Normalize::Event, Value::Null) => "1".into(),
        (Normalize::Color, Value::String(text)) => {
            let digits = text.strip_prefix('#').ok_or("expected hex color")?;
            if !matches!(digits.len(), 6 | 8) || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err("expected hex color");
            }
            text.to_ascii_lowercase()
        }
        _ => return Err("invalid signal value"),
    };
    Ok(CssValue(token))
}

pub(super) fn valid_name(s: &str) -> bool {
    let mut chars = s.chars();
    chars.next().is_some_and(|c| c.is_ascii_lowercase())
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
        && s.len() <= 64
}

pub(super) fn valid_version(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()) && s.as_bytes()[0] != b'0'
}

// Scalar signals can share constraints but never need recursive schemas.
// Resolve leaves first, without following a chain on the process stack.
pub(super) fn check_refs(schema: &Value) -> Result<(), String> {
    let defs = schema["$defs"]
        .as_object()
        .ok_or("expected a $defs object")?;
    for (key, value) in schema.as_object().ok_or("expected a schema object")? {
        if key != "$id" && key != "$defs" {
            references(key, value, defs, &mut Vec::new())?;
        }
    }
    let mut pending = std::collections::BTreeMap::new();
    for (name, entry) in defs {
        references(name, entry, defs, pending.entry(name.as_str()).or_default())?;
    }
    for _ in 0..=32 {
        let ready: Vec<_> = pending
            .iter()
            .filter(|(_, refs)| refs.iter().all(|target| !pending.contains_key(target)))
            .map(|(&name, _)| name)
            .collect();
        for name in ready {
            pending.remove(name);
        }
        if pending.is_empty() {
            return Ok(());
        }
    }
    Err("signal contract: cyclic or excessively deep references".into())
}

fn references<'a>(
    key: &str,
    value: &'a Value,
    defs: &serde_json::Map<String, Value>,
    refs: &mut Vec<&'a str>,
) -> Result<(), String> {
    match key {
        "$id" => return Err("signal contract: nested resource IDs are forbidden".into()),
        "$ref" | "$dynamicRef" => {
            let target = value
                .as_str()
                .and_then(|s| s.strip_prefix("#/$defs/"))
                .filter(|s| defs.contains_key(*s))
                .ok_or("expected a local signal reference")?;
            refs.push(target);
        }
        _ => {}
    }
    match value {
        Value::Object(map) => map
            .iter()
            .try_for_each(|(k, v)| references(k, v, defs, refs)),
        Value::Array(items) => items.iter().try_for_each(|v| references("", v, defs, refs)),
        _ => Ok(()),
    }
}
