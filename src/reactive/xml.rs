//! Only schema elements in the declared namespace are bindings, never artwork.
use super::Bindings;
use roxmltree::{Document, Node, ParsingOptions};
use serde::{
    Deserialize,
    de::value::{Error, StrDeserializer},
};
use serde_json::{Value, json};
use wallpaper_studio_ui::{
    Samples,
    bindings::{Cable, Mapping, Stop},
};

const SVG: &str = "http://www.w3.org/2000/svg";
const NS: &str = "urn:wl-svg-bg:bindings:1";
type Result<T> = std::result::Result<T, String>;

pub(super) fn parse(text: &str) -> Result<Bindings> {
    let doc = Document::parse_with_options(
        text,
        ParsingOptions {
            allow_dtd: false,
            nodes_limit: 250_000,
            entity_resolver: None,
        },
    )
    .map_err(|e| e.to_string())?;
    // The tokenizer is iterative; keep excessive nesting out of WebKit too.
    if doc
        .descendants()
        .any(|n| n.is_element() && n.ancestors().nth(257).is_some())
    {
        return Err("SVG nesting exceeds 256 elements".into());
    }
    if doc.descendants().any(|n| {
        n.pi()
            .is_some_and(|pi| pi.target.eq_ignore_ascii_case("xml-stylesheet"))
    }) {
        return Err("stylesheet processing instructions are not allowed".into());
    }
    from_root(doc.root_element())
}

fn from_root(root: Node<'_, '_>) -> Result<Bindings> {
    if !root.has_tag_name((SVG, "svg")) {
        return Err("expected an SVG document".into());
    }
    let mut blocks = root
        .children()
        .filter(|n| n.has_tag_name((SVG, "metadata")))
        .flat_map(|m| m.children())
        .filter(|n| {
            n.tag_name().name() == "bindings"
                && n.tag_name()
                    .namespace()
                    .is_some_and(|ns| ns.starts_with("urn:wl-svg-bg:bindings:"))
        });
    let block = blocks
        .next()
        .ok_or("missing reactive bindings in SVG metadata")?;
    if blocks.next().is_some() {
        return Err("duplicate bindings block".into());
    }
    if !block.has_tag_name((NS, "bindings")) {
        return Err("unsupported bindings version".into());
    }
    declarations(block)
}

fn declarations(block: Node<'_, '_>) -> Result<Bindings> {
    check(block, &[], true)?;
    let mut bindings = Bindings::new();
    for node in block.children().filter(Node::is_element) {
        let name = attr(node, "name")?;
        let mut bytes = name.strip_prefix("--").unwrap_or_default().bytes();
        if !bytes
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic() || c == b'_')
            || !bytes.all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
        {
            return Err(format!("invalid CSS variable name {name}"));
        }
        let cable = binding(node).map_err(|e| format!("{name}: {e}"))?;
        if bindings.insert(name.to_owned(), cable).is_some() {
            return Err(format!("duplicate variable {name}"));
        }
    }
    if bindings.is_empty() {
        return Err("empty bindings block".into());
    }
    Ok(bindings)
}

fn check(node: Node<'_, '_>, attrs: &[&str], nested: bool) -> Result<()> {
    let tag = node.tag_name();
    if tag.namespace() != Some(NS) {
        return Err(format!("wrong namespace on {}", tag.name()));
    }
    for a in node.attributes() {
        if a.namespace().is_some() || !attrs.contains(&a.name()) {
            return Err(format!("unexpected {} attribute {}", tag.name(), a.name()));
        }
    }
    if node.children().any(|n| {
        !(n.is_comment()
            || (nested && n.is_element())
            || (n.is_text() && n.text().unwrap_or_default().trim().is_empty()))
    }) {
        return Err(format!("unexpected content in {}", tag.name()));
    }
    Ok(())
}

fn attr<'a>(node: Node<'a, '_>, key: &str) -> Result<&'a str> {
    node.attribute(key)
        .ok_or_else(|| format!("missing {} on {}", key, node.tag_name().name()))
}

fn choice<T: for<'de> Deserialize<'de>>(node: Node<'_, '_>, key: &str) -> Result<T> {
    T::deserialize(StrDeserializer::<Error>::new(attr(node, key)?)).map_err(|e| e.to_string())
}

fn number(node: Node<'_, '_>, key: &str) -> Result<f64> {
    attr(node, key)?
        .parse::<f64>()
        .ok()
        .filter(|n| n.is_finite())
        .ok_or_else(|| format!("expected a finite number for {key}"))
}

fn binding(node: Node<'_, '_>) -> Result<Cable> {
    let map = match node.tag_name().name() {
        "range" => Mapping::Range {
            out: [number(node, "min")?, number(node, "max")?],
        },
        "color" => Mapping::ColorRamp { stops: vec![] },
        "threshold" => Mapping::Threshold { stops: vec![] },
        other => return Err(format!("unknown mapping {other}")),
    };
    let allowed: &[&str] = if matches!(map, Mapping::Range { .. }) {
        &["name", "source", "low", "high", "min", "max"]
    } else {
        &["name", "source", "low", "high"]
    };
    check(node, allowed, true)?;
    let bounds = if node.has_attribute("low") || node.has_attribute("high") {
        Some([number(node, "low")?, number(node, "high")?])
    } else {
        None
    };
    let mut cable = Cable {
        source: choice(node, "source")?,
        map,
        bounds,
        overrides: std::collections::BTreeMap::new(),
    };
    for item in node.children().filter(Node::is_element) {
        match item.tag_name().name() {
            "stop" => stop(&mut cable.map, item)?,
            "override" => state_override(&mut cable, item)?,
            other => return Err(format!("unexpected {other}")),
        }
    }
    cable.css_value(&Samples::default())?;
    Ok(cable)
}

fn state_override(cable: &mut Cable, item: Node<'_, '_>) -> Result<()> {
    check(item, &["state", "value"], false)?;
    let value = if matches!(cable.map, Mapping::ColorRamp { .. }) {
        Value::from(attr(item, "value")?)
    } else {
        json!(number(item, "value")?)
    };
    if cable
        .overrides
        .insert(choice(item, "state")?, value)
        .is_some()
    {
        return Err("duplicate battery override".into());
    }
    Ok(())
}

fn stop(map: &mut Mapping, node: Node<'_, '_>) -> Result<()> {
    check(node, &["at", "value"], false)?;
    let at = number(node, "at")? / 100.;
    match map {
        Mapping::ColorRamp { stops } => stops.push(Stop {
            at,
            value: attr(node, "value")?.to_owned(),
        }),
        Mapping::Threshold { stops } => stops.push(Stop {
            at,
            value: json!(number(node, "value")?),
        }),
        Mapping::Range { .. } => return Err("range does not take stops".into()),
    }
    Ok(())
}
