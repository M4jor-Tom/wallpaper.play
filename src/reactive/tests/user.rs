use super::*;
use std::os::unix::fs::symlink;

const SVG: &str = include_str!("../../../tests/aurora-user.reactive.svg");
const SCHEMA: &str = include_str!("../../../tests/aurora.signals.schema.json");
const ATTRIBUTE: &str = " schema=\"aurora.signals.schema.json\"/>";

fn inline() -> String {
    SVG.replace(ATTRIBUTE, &format!("><schema>{SCHEMA}</schema></signals>"))
}

#[test]
fn sidecar_and_inline_deliver_identical_data_and_pulses_after_snapshot() {
    let unreferenced = inline().replace("var(--notification,0)", "0");
    for text in [SVG, &unreferenced] {
        let root = runtime();
        let art = root.path().join("art");
        fs::create_dir(&art).unwrap();
        let svg = art.join("aurora-user.reactive.svg");
        let schema = art.join("aurora.signals.schema.json");
        fs::write(&svg, text).unwrap();
        fs::write(&schema, SCHEMA).unwrap();
        let mut inputs = load_at(&svg, Some(root.path())).unwrap().inputs.unwrap();
        fs::remove_file(schema).unwrap();
        fs::remove_file(svg).unwrap();
        let publication = root.path().join("wallpaper/aurora/v1");
        fs::write(publication.join("data/build_progress.json"), "0.75").unwrap();
        let event =
            publication.join("events/notification/11111111-1111-1111-1111-111111111111.json");
        fs::write(&event, "null").unwrap();
        assert_eq!(
            css::stylesheet(&inputs.sample()),
            ":root{--build_progress:0.75 !important;--notification:1 !important;}"
        );
        assert!(event.exists());
        inputs.ack();
        assert!(!event.exists());
        assert_eq!(
            css::stylesheet(&inputs.sample()),
            ":root{--build_progress:0.75 !important;}"
        );
    }
}

#[test]
fn rejects_invalid_and_oversized_inline_schema() {
    let dir = File::open(".").unwrap();
    assert!(xml::parse(&inline().replace("aurora:signals:1", "bad"), &dir).is_err());
    let large = inline().replace("</schema>", &format!("{}</schema>", " ".repeat(1 << 20)));
    assert!(
        matches!(xml::parse(&large, &dir), Err(e) if e.contains("inline schema exceeds 1 MiB"))
    );
}

#[test]
fn requires_exactly_one_local_schema() {
    let root = runtime();
    let dir = File::open(root.path()).unwrap();
    let schema = root.path().join("aurora.signals.schema.json");
    fs::write(&schema, SCHEMA).unwrap();
    let mixed = SVG.replace(
        "/></metadata>",
        &format!("><schema>{SCHEMA}</schema></signals></metadata>"),
    );
    assert!(xml::parse(&mixed, &dir).is_err());
    assert!(xml::parse(&SVG.replace(ATTRIBUTE, "/>"), &dir).is_err());
    for name in [
        "./aurora.signals.schema.json",
        "../aurora.signals.schema.json",
        schema.to_str().unwrap(),
    ] {
        assert!(xml::parse(&SVG.replace("aurora.signals.schema.json", name), &dir).is_err());
    }
    fs::rename(&schema, root.path().join("real.json")).unwrap();
    assert!(xml::parse(SVG, &dir).is_err());
    symlink("real.json", schema).unwrap();
    assert!(xml::parse(SVG, &dir).is_err());
}
