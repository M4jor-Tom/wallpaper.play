//! Only schema elements in the declared namespace are bindings, never artwork.
use super::{Bindings, binding, contract::Contract};
use roxmltree::{Document, Node, ParsingOptions};
use std::fs::File;
type Result<T> = std::result::Result<T, String>;
const SVG: &str = "http://www.w3.org/2000/svg";
const V1: &str = "urn:wallpaper-play:bindings:1";
const V2: &str = "urn:wallpaper-play:bindings:2";

pub(super) fn parse_snapshot(
    text: &str,
    parent: Option<&File>,
    followed: bool,
) -> Result<(Bindings, Option<Contract>)> {
    let (bindings, contract) = if followed {
        parse(text, None)
    } else {
        parse(text, parent)
    }?;
    if followed && contract.is_some() {
        return Err("symlinked v2 SVG".into());
    }
    Ok((bindings, contract))
}

pub(super) fn parse(text: &str, parent: Option<&File>) -> Result<(Bindings, Option<Contract>)> {
    let doc = Document::parse_with_options(
        text,
        ParsingOptions {
            allow_dtd: false,
            nodes_limit: 250_000,
            entity_resolver: None,
        },
    )
    .map_err(|e| e.to_string())?;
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
    from_root(doc.root_element(), parent)
}

fn from_root(root: Node<'_, '_>, parent: Option<&File>) -> Result<(Bindings, Option<Contract>)> {
    if !root.has_tag_name((SVG, "svg")) {
        return Err("expected an SVG document".into());
    }
    let mut blocks = root
        .children()
        .filter(|n| n.has_tag_name((SVG, "metadata")))
        .flat_map(|m| m.children())
        .filter(is_binding_block);
    let block = blocks
        .next()
        .ok_or("missing reactive bindings in SVG metadata")?;
    if blocks.next().is_some() {
        return Err("duplicate bindings block".into());
    }
    let ns = block
        .tag_name()
        .namespace()
        .ok_or("missing binding namespace")?;
    if ns != V1 && ns != V2 {
        return Err("unsupported bindings version".into());
    }
    declarations(block, ns, parent)
}

fn is_binding_block(node: &Node<'_, '_>) -> bool {
    node.tag_name().name() == "bindings"
        && node
            .tag_name()
            .namespace()
            .is_some_and(|ns| ns.starts_with("urn:wallpaper-play:bindings:"))
}

fn declarations(
    block: Node<'_, '_>,
    ns: &str,
    parent: Option<&File>,
) -> Result<(Bindings, Option<Contract>)> {
    check(block, &["schema"], true)?;
    let attribute = block.attribute("schema");
    let nodes: Vec<_> = block
        .children()
        .filter(|n| {
            n.is_element()
                && n.tag_name().namespace() == Some(ns)
                && n.tag_name().name() == "schema"
        })
        .collect();
    let contract = if ns == V1 {
        if attribute.is_some() || !nodes.is_empty() {
            return Err("v1 bindings cannot declare a contract".into());
        }
        None
    } else {
        Some(Contract::from_xml(attribute, &nodes, parent)?)
    };
    let mut bindings = Bindings::new();
    for node in block.children().filter(Node::is_element) {
        if node.tag_name().name() == "schema" && node.tag_name().namespace() == Some(ns) {
            continue;
        }
        if node.tag_name().namespace() != Some(ns) {
            return Err(format!("wrong namespace on {}", node.tag_name().name()));
        }
        let (name, value) = binding::parse(node, contract.as_ref())
            .map_err(|e| format!("{}: {e}", node.attribute("name").unwrap_or("binding")))?;
        valid_variable(&name)?;
        if bindings.insert(name.clone(), value).is_some() {
            return Err(format!("duplicate variable {name}"));
        }
    }
    if bindings.is_empty() {
        return Err("empty bindings block".into());
    }
    Ok((bindings, contract))
}

pub(super) fn required<'a>(node: Node<'a, '_>, key: &str) -> Result<&'a str> {
    node.attribute(key)
        .ok_or_else(|| format!("missing {key} on {}", node.tag_name().name()))
}

pub(super) fn check(node: Node<'_, '_>, attrs: &[&str], nested: bool) -> Result<()> {
    if node
        .attributes()
        .any(|a| a.namespace().is_some() || !attrs.contains(&a.name()))
    {
        return Err(format!(
            "unexpected attribute on {}",
            node.tag_name().name()
        ));
    }
    if node.children().any(|n| {
        !(n.is_comment()
            || (nested && n.is_element())
            || (n.is_text() && n.text().unwrap_or_default().trim().is_empty()))
    }) {
        return Err(format!("unexpected content in {}", node.tag_name().name()));
    }
    Ok(())
}

fn valid_variable(name: &str) -> Result<()> {
    let mut bytes = name.strip_prefix("--").unwrap_or_default().bytes();
    if !bytes
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == b'_')
        || !bytes.all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
    {
        return Err(format!("invalid CSS variable name {name}"));
    }
    Ok(())
}
