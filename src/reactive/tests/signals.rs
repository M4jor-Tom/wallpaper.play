use super::*;
use std::{
    fs,
    os::unix::fs::{PermissionsExt, symlink},
};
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
fn unbound_event_queues_get_directories_without_being_bound() {
    let root = tempdir().unwrap();
    fs::set_permissions(root.path(), fs::Permissions::from_mode(0o700)).unwrap();
    fs::write(
        root.path().join("only-progress.svg"),
        SVG.replace(
            "      <range name=\"--flash\" source=\"user.notification\" min=\"0\" max=\"1\"/>\n",
            "",
        ),
    )
    .unwrap();
    fs::write(root.path().join("aurora.signals.schema.json"), SCHEMA).unwrap();
    let _art = load_at(&root.path().join("only-progress.svg"), Some(root.path())).unwrap();
    assert!(
        root.path()
            .join("wallpaper/aurora/v1/events/notification")
            .is_dir()
    );
}

#[test]
fn v1_direct_and_contained_profile_symlinks_remain_accepted() {
    let root = tempdir().unwrap();
    fs::set_permissions(root.path(), fs::Permissions::from_mode(0o700)).unwrap();
    let svg = root.path().join("original.svg");
    fs::write(&svg, EXAMPLE).unwrap();
    let direct = root.path().join("direct.svg");
    symlink("original.svg", &direct).unwrap();
    assert!(load_at(&direct, None).is_ok());
    let profile = root.path().join("scene.json");
    symlink("original.svg", root.path().join("contained.svg")).unwrap();
    fs::write(
        &profile,
        r#"{"version":1,"svg":"contained.svg","overrides":{}}"#,
    )
    .unwrap();
    assert!(load_at(&profile, None).is_ok());
}

#[test]
fn v2_rejects_non_increasing_explicit_event_bounds_in_xml_and_profile() {
    let xml = inline().replace(
        "source=\"user.notification\" min=\"0\" max=\"1\"",
        "source=\"user.notification\" min=\"0\" max=\"1\" low=\"NaN\" high=\"0\"",
    );
    assert!(xml::parse(&xml, None).is_err());
    let (mut bindings, contract) = xml::parse(&inline(), None).unwrap();
    let profile = profile::parse(r#"{"version":1,"svg":"x.svg","overrides":{"--flash":{"source":"user.notification","map":{"kind":"range","out":[0,1]},"bounds":[1,0]}}}"#).unwrap();
    assert!(profile::apply(profile, &mut bindings, contract.as_ref()).is_err());
}
