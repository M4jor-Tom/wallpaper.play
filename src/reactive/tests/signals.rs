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
    let mut art = load_at(&root.path().join("only-progress.svg"), Some(root.path())).unwrap();
    let event = root
        .path()
        .join("wallpaper/aurora/v1/events/notification/11111111-1111-1111-1111-111111111111.json");
    fs::write(&event, "null").unwrap();
    let inputs = art.inputs.as_mut().unwrap();
    let css = stylesheet(&art.bindings, &inputs.sample(), &Samples::default()).unwrap();
    assert!(!css.contains("--flash"));
    inputs.ack();
    assert!(!event.exists());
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
fn only_direct_v1_links_can_leave_the_directory() {
    let root = tempdir().unwrap();
    fs::set_permissions(root.path(), fs::Permissions::from_mode(0o700)).unwrap();
    let dir = root.path().join("links");
    fs::create_dir(&dir).unwrap();
    let original = root.path().join("original.svg");
    let profile = dir.join("scene.json");
    let link = dir.join("link.svg");
    fs::write(&profile, r#"{"version":1,"svg":"link.svg","overrides":{}}"#).unwrap();
    for target in [original.clone(), "../original.svg".into()] {
        symlink(target, &link).unwrap();
        fs::write(&original, EXAMPLE).unwrap();
        assert!(load_at(&link, None).is_ok());
        assert!(load_at(&profile, None).is_err());
        fs::write(&original, inline()).unwrap();
        assert!(load_at(&link, Some(root.path())).is_err());
        fs::remove_file(&link).unwrap();
    }
}

#[test]
fn direct_selection_does_not_follow_magic_links() {
    use std::os::fd::AsRawFd;
    let root = tempdir().unwrap();
    let file = root.path().join("original.svg");
    fs::write(&file, EXAMPLE).unwrap();
    let fd = fs::File::open(file).unwrap();
    let link = root.path().join("link.svg");
    symlink(format!("/proc/self/fd/{}", fd.as_raw_fd()), &link).unwrap();
    assert!(load_at(&link, None).is_err());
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
