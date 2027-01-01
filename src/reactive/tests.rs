use super::*;

mod daylight;
mod events;
mod limits;
mod signals;
mod user;
use std::{fs, os::unix::fs::PermissionsExt};
use tempfile::tempdir;
use wallpaper_bind::{BatteryState, Samples};

const EXAMPLE: &str = include_str!("../../tests/aurora.reactive.svg");

const CPU: &str =
    r#"{"version":1,"mappings":{"intensity":{"source":"cpu","map":{"kind":"range","out":[0,1]}}}}"#;

const PAIR: &str = include_str!("../../tests/aurora.reactive.json");

const STUDIO_BOUNDARIES: &str = r##"{"version":1,"mappings":{
    "intensity":{"source":"cpu","map":{"kind":"threshold","stops":[
        {"at":0,"value":0},{"at":0.9999999999999999,"value":1},{"at":1,"value":0}]}},
    "switch_0":{"source":"temperature","bounds":[0,125],"map":{"kind":"threshold","stops":[
        {"at":0,"value":0},{"at":0.776,"value":1}]}},
    "accent":{"source":"temperature","bounds":[0,125],"map":{"kind":"color_ramp","stops":[
        {"at":0.7759999999999999,"value":"#000000"},{"at":0.776,"value":"#ffffff"}]}}
}}"##;

fn mapped(svg: &str, json: &str) -> mappings::Mappings {
    let mut contract = xml::parse(svg, &File::open(".").unwrap()).unwrap();
    mappings::parse(json, &mut contract).unwrap()
}

fn render(routes: &mappings::Mappings, samples: &Samples) -> String {
    let mut values = Values::new();
    mappings::apply(routes, samples, &mut values);
    css::stylesheet(&values)
}

fn runtime() -> tempfile::TempDir {
    let root = tempdir().unwrap();
    fs::set_permissions(root.path(), fs::Permissions::from_mode(0o700)).unwrap();
    root
}

#[test]
fn declared_values() {
    let root = runtime();
    let svg = root.path().join("art.svg");
    fs::write(&svg, EXAMPLE).unwrap();
    fs::write(svg.with_extension("json"), "not a mapping").unwrap();
    let mut art = load_at(&svg, Some(root.path())).unwrap();
    let data = root.path().join("wallpaper/aurora/v1/data");
    let color = data.join("accent.json");
    fs::write(&color, r##""#ABCDEF80""##).unwrap();
    fs::write(data.join("intensity.json"), "0.25").unwrap();
    assert_eq!(art.svg.as_ref(), EXAMPLE.as_bytes());
    let inputs = art.inputs.as_mut().unwrap();
    let css = css::stylesheet(&inputs.sample());
    assert_eq!(
        css,
        ":root{--accent:#abcdef80 !important;--intensity:0.25 !important;}"
    );
    fs::write(&color, r##""#abcdef;fill:red""##).unwrap();
    assert_eq!(css::stylesheet(&inputs.sample()), css);
    fs::remove_file(color).unwrap();
    assert_eq!(
        css::stylesheet(&inputs.sample()),
        ":root{--intensity:0.25 !important;}"
    );
    fs::remove_file(data.join("intensity.json")).unwrap();
    assert_eq!(css::stylesheet(&inputs.sample()), "");
}

#[test]
fn rejects_ambiguous_documents_and_untrusted_css_before_sampling() {
    let parent = File::open(".").unwrap();
    for (from, to) in [
        ("<svg ", "<!DOCTYPE svg SYSTEM 'file:///missing'><svg "),
        ("<svg ", "<?xml-stylesheet href='file:///missing'?> <svg "),
        ("http://www.w3.org/2000/svg", "urn:not-svg"),
        ("metadata", "g"),
        ("signals:3", "signals:4"),
        ("<signals ", "<signals typo='1' "),
        ("<schema>", "text<schema>"),
        ("<schema>", "<range/><schema>"),
        ("<schema>", "<schema xmlns='urn:wrong'>"),
        ("<schema>", "<schema extra='1'>"),
        ("<schema>", "<schema><other/>"),
        ("<schema>", "<schema/><schema>"),
        (
            "</signals>",
            "</signals><signals xmlns='urn:wallpaper-play:signals:3'/>",
        ),
        (
            "</signals>",
            "</signals><signals xmlns='urn:wallpaper-play:signals:2'/>",
        ),
        ("intensity", "accent"),
        ("intensity", "a:1;}body{color:red"),
        ("intensity", "2a"),
    ] {
        assert!(
            xml::parse(&EXAMPLE.replace(from, to), &parent).is_err(),
            "accepted {to}"
        );
    }
}

#[test]
fn signals_must_be_direct_children_of_top_level_svg_metadata() {
    let parent = File::open(".").unwrap();
    for (open, close) in [
        ("<g><metadata>", "</metadata></g>"),
        ("<metadata><g>", "</g></metadata>"),
    ] {
        let nested = EXAMPLE
            .replace("<metadata>", open)
            .replace("</metadata>", close);
        assert!(
            matches!(xml::parse(&nested, &parent), Err(e) if e.contains("missing reactive signals"))
        );
    }
}

#[test]
fn prefixed_signals_and_schema_use_the_namespace_not_the_spelling() {
    let prefixed = EXAMPLE
        .replace("<signals xmlns=", "<s:signals xmlns:s=")
        .replace("</signals>", "</s:signals>")
        .replace("<schema>", "<s:schema>")
        .replace("</schema>", "</s:schema>");
    assert_eq!(
        xml::parse(&prefixed, &File::open(".").unwrap())
            .unwrap()
            .signals
            .len(),
        2
    );
}

#[test]
fn legacy_bindings_are_rejected_alone_or_alongside_signals() {
    let parent = File::open(".").unwrap();
    for legacy in [
        r#"<bindings xmlns="urn:wallpaper-play:bindings:1"><range name="--load" source="ram" min="0" max="1"/></bindings>"#,
        r#"<bindings xmlns="urn:wallpaper-play:bindings:2" schema="aurora.signals.schema.json"><range name="--progress" source="user.build_progress" min="0" max="1"/></bindings>"#,
    ] {
        let old = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg"><metadata>{legacy}</metadata></svg>"#
        );
        let mixed = EXAMPLE.replace("</metadata>", &format!("{legacy}</metadata>"));
        for text in [old, mixed] {
            assert!(matches!(xml::parse(&text, &parent), Err(e) if e.contains("bindings")));
        }
    }
}

#[test]
fn sibling_owns_only_its_keys() {
    let root = runtime();
    let svg = root.path().join("same.reactive.svg");
    let json = svg.with_extension("json");
    fs::write(&svg, EXAMPLE).unwrap();
    let load = || load_at(&svg, Some(root.path())).unwrap();
    fs::write(&json, r#"{"version":1,"mappings":{}}"#).unwrap();
    let before = load();
    assert!(before.sampler().is_none());
    let data = root.path().join("wallpaper/aurora/v1/data");
    fs::write(data.join("intensity.json"), "0.75").unwrap();
    fs::write(data.join("accent.json"), r##""#abcdef""##).unwrap();
    fs::write(&json, CPU).unwrap();
    let mut cpu = load();
    assert!(cpu.sampler().is_some());
    let mut values = cpu.inputs.as_mut().unwrap().sample();
    assert!(!values.contains_key("intensity"));
    mappings::apply(&cpu.mappings, &Samples::default(), &mut values);
    assert_eq!(values["accent"].as_str(), "#abcdef");
    assert!(!values.contains_key("intensity"));
    fs::write(&json, CPU.replace("cpu", "battery")).unwrap();
    let samples = Samples {
        cpu: Some(25.),
        battery_charge: Some(50.),
        ..Samples::default()
    };
    mappings::apply(&cpu.mappings, &samples, &mut values);
    assert_eq!(values["intensity"].as_str(), "0.25");
    let battery = load();
    assert!(battery.sampler().is_some());
    fs::remove_file(&json).unwrap();
    let mut mapped = Values::new();
    mappings::apply(&battery.mappings, &samples, &mut mapped);
    assert_eq!(mapped["intensity"].as_str(), "0.5");
    let mut after = load();
    assert!(after.sampler().is_none());
    let external = after.inputs.as_mut().unwrap().sample();
    assert_eq!(external["intensity"].as_str(), "0.75");
    for art in [before, cpu, battery, after] {
        assert_eq!(art.svg.as_ref(), EXAMPLE.as_bytes());
    }
}
