//! Only top-level SVG metadata can declare the signal contract.
use super::contract::Contract;
use roxmltree::{Document, Node, ParsingOptions};
use std::fs::File;
const SVG: &str = "http://www.w3.org/2000/svg";
const SIGNALS: &str = "urn:wallpaper-play:signals:3";

pub(super) fn parse(text: &str, parent: &File) -> Result<Contract, String> {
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

fn from_root(root: Node<'_, '_>, parent: &File) -> Result<Contract, String> {
    if !root.has_tag_name((SVG, "svg")) {
        return Err("expected an SVG document".into());
    }
    let mut block = None;
    for node in root
        .children()
        .filter(|n| n.has_tag_name((SVG, "metadata")))
        .flat_map(|m| m.children())
        .filter(Node::is_element)
    {
        let tag = node.tag_name();
        if tag.name() == "bindings"
            && tag
                .namespace()
                .is_some_and(|ns| ns.starts_with("urn:wallpaper-play:bindings:"))
        {
            return Err("legacy reactive bindings are not supported".into());
        }
        if tag.name() != "signals" {
            continue;
        }
        if tag.namespace() != Some(SIGNALS) {
            return Err("unsupported signals namespace".into());
        }
        if block.replace(node).is_some() {
            return Err("duplicate signals block".into());
        }
    }
    let block = block.ok_or("missing reactive signals in SVG metadata")?;
    declarations(block, parent)
}

fn declarations(block: Node<'_, '_>, parent: &File) -> Result<Contract, String> {
    if block
        .attributes()
        .any(|a| a.namespace().is_some() || a.name() != "schema")
    {
        return Err("unexpected attribute on signals".into());
    }
    let mut nodes = Vec::new();
    for child in block.children() {
        if child.has_tag_name((SIGNALS, "schema")) {
            nodes.push(child);
        } else if !(child.is_comment()
            || child.is_text() && child.text().unwrap_or_default().trim().is_empty())
        {
            return Err("unexpected content in signals".into());
        }
    }
    Contract::from_xml(block.attribute("schema"), &nodes, parent)
}
