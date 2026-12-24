use super::{
    contract::Contract,
    css,
    xml::{check, required},
};
use roxmltree::Node;
use serde::{
    Deserialize,
    de::value::{Error, StrDeserializer},
};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use wallpaper_bind::{BatteryState, Cable, Mapping, Source, Stop};

pub(super) enum Binding {
    System(Cable),
    User {
        key: String,
        map: Mapping,
        bounds: [f64; 2],
    },
}

pub(super) struct Options {
    pub bounds: Option<[f64; 2]>,
    pub overrides: BTreeMap<BatteryState, Value>,
}

pub(super) fn parse(
    node: Node<'_, '_>,
    contract: Option<&Contract>,
) -> Result<(String, Binding), String> {
    let name = required(node, "name")?;
    let (mut map, bounds) = definition(node)?;
    check(
        node,
        if matches!(map, Mapping::Range { .. }) {
            &["name", "source", "min", "max", "low", "high"]
        } else {
            &["name", "source", "low", "high"]
        },
        true,
    )?;
    let overrides = children(node, &mut map)?;
    let source = required(node, "source")?;
    let options = Options { bounds, overrides };
    Binding::new(source, map, options, contract).map(|binding| (name.into(), binding))
}

fn definition(node: Node<'_, '_>) -> Result<(Mapping, Option<[f64; 2]>), String> {
    let number = |key| {
        required(node, key)?
            .parse::<f64>()
            .map_err(|_| format!("invalid {key}"))
    };
    let map = match node.tag_name().name() {
        "range" => Mapping::Range {
            out: [number("min")?, number("max")?],
        },
        "color" => Mapping::ColorRamp { stops: vec![] },
        "threshold" => Mapping::Threshold { stops: vec![] },
        other => return Err(format!("unknown mapping {other}")),
    };
    let bounds = if node.has_attribute("low") || node.has_attribute("high") {
        Some([number("low")?, number("high")?])
    } else {
        None
    };
    Ok((map, bounds))
}

fn children(
    node: Node<'_, '_>,
    map: &mut Mapping,
) -> Result<BTreeMap<BatteryState, Value>, String> {
    let mut overrides = BTreeMap::new();
    for child in node.children().filter(Node::is_element) {
        if child.tag_name().namespace() != node.tag_name().namespace() {
            return Err(format!("wrong namespace on {}", child.tag_name().name()));
        }
        match child.tag_name().name() {
            "stop" => stop(map, child)?,
            "override" => override_value(map, child, &mut overrides)?,
            other => return Err(format!("unexpected {other}")),
        }
    }
    Ok(overrides)
}

fn stop(map: &mut Mapping, node: Node<'_, '_>) -> Result<(), String> {
    check(node, &["at", "value"], false)?;
    let at = required(node, "at")?
        .parse::<f64>()
        .map_err(|_| "invalid stop at")?
        / 100.;
    let value = required(node, "value")?;
    match map {
        Mapping::ColorRamp { stops } => stops.push(Stop {
            at,
            value: value.to_owned(),
        }),
        Mapping::Threshold { stops } => stops.push(Stop {
            at,
            value: json!(
                value
                    .parse::<f64>()
                    .map_err(|_| "invalid threshold value")?
            ),
        }),
        Mapping::Range { .. } => return Err("range does not take stops".into()),
    }
    Ok(())
}

fn override_value(
    map: &Mapping,
    node: Node<'_, '_>,
    overrides: &mut BTreeMap<BatteryState, Value>,
) -> Result<(), String> {
    check(node, &["state", "value"], false)?;
    let state = BatteryState::deserialize(StrDeserializer::<Error>::new(required(node, "state")?))
        .map_err(|e| e.to_string())?;
    let text = required(node, "value")?;
    let value = if matches!(map, Mapping::ColorRamp { .. }) {
        Value::String(text.into())
    } else {
        json!(text.parse::<f64>().map_err(|_| "invalid override value")?)
    };
    if overrides.insert(state, value).is_some() {
        return Err("duplicate battery override".into());
    }
    Ok(())
}

fn user_binding(
    source: &str,
    map: Mapping,
    options: &Options,
    contract: Option<&Contract>,
) -> Result<Binding, String> {
    let key = source.strip_prefix("user.").ok_or("expected user source")?;
    if !options.overrides.is_empty() {
        return Err("user signals cannot have battery overrides".into());
    }
    let signal = contract
        .and_then(|c| c.signals.get(key))
        .ok_or_else(|| format!("undeclared user signal {source}"))?;
    let bounds = signal.bounds(options.bounds)?;
    map.resolve_input(None, bounds)?;
    css::validate_map(&map, &[])?;
    Ok(Binding::User {
        key: key.into(),
        map,
        bounds,
    })
}

fn system_binding(source: &str, map: Mapping, options: Options) -> Result<Binding, String> {
    let source =
        Source::deserialize(StrDeserializer::<Error>::new(source)).map_err(|e| e.to_string())?;
    let cable = Cable {
        source,
        map,
        bounds: options.bounds,
        overrides: options.overrides,
    };
    css::validate(&cable)?;
    Ok(Binding::System(cable))
}

impl Binding {
    pub(super) fn new(
        source: &str,
        map: Mapping,
        options: Options,
        contract: Option<&Contract>,
    ) -> Result<Self, String> {
        if source.starts_with("user.") {
            return user_binding(source, map, &options, contract);
        }
        system_binding(source, map, options)
    }
}
