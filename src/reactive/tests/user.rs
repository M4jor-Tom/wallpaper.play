use super::*;
use std::{fs, os::unix::fs::PermissionsExt};
use tempfile::tempdir;

const SVG: &str = include_str!("../../../tests/aurora-user.reactive.svg");
const SCHEMA: &str = include_str!("../../../tests/aurora.signals.schema.json");

fn inline() -> String {
    SVG.replace(" schema=\"aurora.signals.schema.json\"", "")
        .replace(
            "</bindings>",
            &format!("<schema>{SCHEMA}</schema></bindings>"),
        )
}

#[test]
fn user_css_preserves_false_bounds_enum_absence_and_repeat_pulses() {
    let schema = r#"{"$schema":"https://json-schema.org/draft/2020-12/schema","$id":"urn:wallpaper:test:signals:1","$defs":{"flag":{"x-kind":"data","type":"boolean"},"mode":{"x-kind":"data","type":"string","enum":["off","on"]},"amount":{"x-kind":"data","type":"number","minimum":10,"maximum":20},"pulse":{"x-kind":"event","type":"null"}}}"#;
    let svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg"><metadata><bindings xmlns="urn:wallpaper-play:bindings:2"><schema>{schema}</schema><range name="--false" source="user.flag" min="0" max="1"/><range name="--same-a" source="user.pulse" min="0" max="1"/><range name="--same-b" source="user.pulse" min="0" max="1"/><range name="--mode" source="user.mode" min="0" max="1"/><range name="--amount" source="user.amount" min="0" max="1"/></bindings></metadata></svg>"#
    );
    let (bindings, _) = xml::parse(&svg, None).unwrap();
    let samples = Samples::default();
    let values = BTreeMap::from([
        ("flag".into(), 0.),
        ("mode".into(), 1.),
        ("amount".into(), 15.),
        ("pulse".into(), 1.),
    ]);
    let css = stylesheet(&bindings, &values, &samples).unwrap();
    assert!(css.contains("--false:0"), "{css}");
    assert!(css.contains("--mode:1"));
    assert!(css.contains("--amount:0.5"));
    assert!(css.contains("--same-a:1") && css.contains("--same-b:1"));
    let absent = stylesheet(&bindings, &BTreeMap::new(), &samples).unwrap();
    assert!(!absent.contains("--false:") && !absent.contains("--same-a:"));
    assert_eq!(stylesheet(&bindings, &values, &samples).unwrap(), css);
    let first = BTreeMap::from([("mode".into(), 0.)]);
    assert!(
        stylesheet(&bindings, &first, &samples)
            .unwrap()
            .contains("--mode:0")
    );
}

#[test]
fn v2_contract_resolves_user_bindings() {
    let (bindings, contract) = xml::parse(&inline(), None).unwrap();
    assert_eq!(bindings.len(), 3);
    assert!(contract.unwrap().signals.contains_key("notification"));
}

#[test]
fn v2_contract_sidecar_and_inline_have_identical_css() {
    let root = tempdir().unwrap();
    fs::set_permissions(root.path(), fs::Permissions::from_mode(0o700)).unwrap();
    let svg = root.path().join("aurora-user.reactive.svg");
    let schema = root.path().join("aurora.signals.schema.json");
    fs::write(&svg, SVG).unwrap();
    fs::write(&schema, SCHEMA).unwrap();
    let (sidecar, _) = xml::parse(SVG, Some(&fs::File::open(root.path()).unwrap())).unwrap();
    let (embedded, _) = xml::parse(&inline(), None).unwrap();
    let values = BTreeMap::from([("build_progress".to_owned(), 0.75)]);
    let samples = Samples {
        daylight: Some(50.),
        ..Samples::default()
    };
    let sidecar_css = stylesheet(&sidecar, &values, &samples).unwrap();
    let embedded_css = stylesheet(&embedded, &values, &samples).unwrap();
    assert_eq!(sidecar_css, embedded_css);
    assert!(sidecar_css.contains("--progress:0.75 !important;"));
    assert!(sidecar_css.contains("--sky:#376693 !important;"));
    assert!(!sidecar_css.contains("--flash:"));
}

#[test]
fn v2_contract_direct_svg_sidecar_is_anchored_and_symlink_is_rejected() {
    use std::os::unix::fs::symlink;
    let root = tempdir().unwrap();
    fs::set_permissions(root.path(), fs::Permissions::from_mode(0o700)).unwrap();
    let svg = root.path().join("aurora-user.reactive.svg");
    fs::write(&svg, SVG).unwrap();
    fs::write(root.path().join("aurora.signals.schema.json"), SCHEMA).unwrap();
    let artwork = load_at(&svg, Some(root.path())).unwrap();
    fs::remove_file(root.path().join("aurora.signals.schema.json")).unwrap();
    assert!(artwork.inputs.is_some());
    let link = root.path().join("linked.reactive.svg");
    symlink(&svg, &link).unwrap();
    assert!(load(&link).is_err());
}

#[test]
fn v2_contract_sidecar_comes_from_nested_svg_not_profile_directory() {
    let root = tempdir().unwrap();
    fs::set_permissions(root.path(), fs::Permissions::from_mode(0o700)).unwrap();
    let art = root.path().join("art");
    fs::create_dir(&art).unwrap();
    let svg = art.join("aurora-user.reactive.svg");
    fs::write(&svg, SVG).unwrap();
    fs::write(art.join("aurora.signals.schema.json"), SCHEMA).unwrap();
    fs::write(root.path().join("aurora.signals.schema.json"), "{}").unwrap();
    let profile = root.path().join("scene.json");
    fs::write(
        &profile,
        r#"{"version":1,"svg":"art/aurora-user.reactive.svg","overrides":{}}"#,
    )
    .unwrap();
    let artwork = load_at(&profile, Some(root.path())).unwrap();
    let link_profile = root.path().join("linked.json");
    std::os::unix::fs::symlink(&svg, art.join("linked.svg")).unwrap();
    fs::write(
        &link_profile,
        r#"{"version":1,"svg":"art/linked.svg","overrides":{}}"#,
    )
    .unwrap();
    assert!(load(&link_profile).is_err());
    fs::remove_file(art.join("aurora.signals.schema.json")).unwrap();
    assert!(artwork.inputs.is_some());
}

#[test]
fn v1_remains_compatible_and_rejects_user_sources() {
    let (bindings, contract) = xml::parse(EXAMPLE, None).unwrap();
    assert_eq!(bindings.len(), 2);
    assert!(contract.is_none());
    assert!(
        xml::parse(
            &EXAMPLE.replace("source=\"ram\"", "source=\"user.progress\""),
            None
        )
        .is_err()
    );
}

#[test]
fn v2_contract_profile_cannot_hide_invalid_original_mapping() {
    let root = tempdir().unwrap();
    fs::set_permissions(root.path(), fs::Permissions::from_mode(0o700)).unwrap();
    fs::write(
        root.path().join("aurora-user.reactive.svg"),
        SVG.replace("min=\"0\" max=\"1\"", "min=\"NaN\" max=\"1\""),
    )
    .unwrap();
    fs::write(root.path().join("aurora.signals.schema.json"), SCHEMA).unwrap();
    let profile = root.path().join("scene.json");
    fs::write(&profile, r#"{"version":1,"svg":"aurora-user.reactive.svg","overrides":{"--progress":{"source":"user.build_progress","map":{"kind":"range","out":[0,1]}}}}"#).unwrap();
    assert!(load(&profile).is_err());
}

#[test]
fn v2_contract_rejects_invalid_and_oversized_inline_schema() {
    assert!(xml::parse(&inline().replace("aurora:signals:1", "bad"), None).is_err());
    let large = inline().replace("</schema>", &format!("{}</schema>", " ".repeat(1 << 20)));
    assert!(
        xml::parse(&large, None)
            .err()
            .unwrap()
            .contains("inline schema exceeds 1 MiB")
    );
}

#[test]
fn v2_contract_rejects_bad_namespaces_duplicates_and_undeclared_signals() {
    assert!(xml::parse(&SVG.replace("bindings:2", "bindings:3"), None).is_err());
    let private = tempdir().unwrap();
    fs::set_permissions(private.path(), fs::Permissions::from_mode(0o700)).unwrap();
    let redirected = SVG.replace(
        "aurora.signals.schema.json",
        "../aurora.signals.schema.json",
    );
    assert!(xml::parse(&redirected, Some(&fs::File::open(private.path()).unwrap())).is_err());
    let duplicate = inline().replace("</metadata>", "<bindings xmlns=\"urn:wallpaper-play:bindings:2\" schema=\"aurora.signals.schema.json\"/></metadata>");
    assert!(xml::parse(&duplicate, None).is_err());
    let wrong = inline()
        .replace(
            "xmlns=\"urn:wallpaper-play:bindings:2\"",
            "xmlns=\"urn:wallpaper-play:bindings:2\" xmlns:x=\"urn:wrong\"",
        )
        .replace("<schema>", "<x:schema>")
        .replace("</schema>", "</x:schema>");
    assert!(xml::parse(&wrong, None).is_err());
    assert!(xml::parse(&inline().replace("user.notification", "user.missing"), None).is_err());
    let invalid_original = inline().replace("min=\"0\" max=\"1\"", "min=\"NaN\" max=\"1\"");
    assert!(xml::parse(&invalid_original, None).is_err());
    let both = SVG.replace(
        "</bindings>",
        &format!("<schema>{SCHEMA}</schema></bindings>"),
    );
    assert!(xml::parse(&both, None).is_err());
}
