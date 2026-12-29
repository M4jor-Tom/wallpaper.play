use std::{
    path::Path,
    process::{Command, Output},
};

fn player(args: &[&str], fallback: Option<&Path>) -> std::io::Result<Output> {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_wallpaper-play"));
    cmd.args(args)
        .env_remove("DISPLAY")
        .env_remove("WAYLAND_DISPLAY")
        .env_remove("WALLPAPER_PLAY_INPUT")
        .env_remove("WALLPAPER_PLAY_SVG");
    if let Some(path) = fallback {
        cmd.env("WALLPAPER_PLAY_SVG", path);
    }
    cmd.output()
}

#[test]
fn empty_or_unreadable_images_fail_before_gtk() {
    use std::{fs, os::unix::fs::PermissionsExt};
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("empty.svg");
    fs::write(&path, "").unwrap();
    let out = player(&["--svg", path.to_str().unwrap()], None).unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("empty SVG"));
    fs::write(&path, "<svg/>").unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o000)).unwrap();
    if fs::File::open(&path).is_err() {
        let out = player(&[], Some(&path)).unwrap();
        assert_eq!(out.status.code(), Some(2));
        assert!(String::from_utf8_lossy(&out.stderr).contains("Permission denied"));
    }
}

#[test]
fn picker_dispatch_is_between_explicit_flags_and_the_legacy_svg_environment() {
    let run = |args: &[&str], input: &str| {
        let output = Command::new(env!("CARGO_BIN_EXE_wallpaper-play"))
            .args(args)
            .env_remove("DISPLAY")
            .env_remove("WAYLAND_DISPLAY")
            .env("WALLPAPER_PLAY_SVG", "legacy.svg")
            .env("WALLPAPER_PLAY_INPUT", input)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2), "{output:?}");
        String::from_utf8_lossy(&output.stderr).into_owned()
    };
    let tmp = tempfile::tempdir().unwrap();
    let profile = tmp.path().join("old.reactive.json");
    std::fs::copy("tests/aurora.reactive.svg", tmp.path().join("art.svg")).unwrap();
    std::fs::write(&profile, r#"{"version":1,"svg":"art.svg","overrides":{}}"#).unwrap();
    let profile = profile.to_str().unwrap();
    assert!(run(&[], profile).contains("expected .svg"));
    assert!(run(&["--reactive", profile], "picked.svg").contains("expected .svg"));
    let invalid = tmp.path().join("invalid.Reactive.SVG");
    std::fs::write(&invalid, r#"<svg xmlns="http://www.w3.org/2000/svg"/>"#).unwrap();
    assert!(run(&[], invalid.to_str().unwrap()).contains("missing reactive signals"));
    assert!(run(&[], "missing file.svg").contains("missing file.svg"));
    assert!(run(&[], "Cargo.toml").contains("expected .svg"));
    assert!(run(&["--svg", "explicit.svg"], "tests/unsupported.json").contains("explicit.svg"));
}

#[test]
fn reactive_is_explicit_and_never_retries_bad_metadata_as_an_image() {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    let svg = base.join("aurora.reactive.svg");
    let tmp = tempfile::tempdir().unwrap();
    let invalid = tmp.path().join("invalid.reactive.svg");
    std::fs::write(&invalid, r#"<svg xmlns="http://www.w3.org/2000/svg"/>"#).unwrap();
    let output = player(&["--reactive", invalid.to_str().unwrap()], Some(&svg)).unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("missing reactive signals"),
        "{output:?}"
    );
}

#[test]
fn rejects_excessive_xml_nesting_before_gtk() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("nested.svg");
    let groups = format!("{}{}<defs>", "<g>".repeat(300), "</g>".repeat(300));
    std::fs::write(
        &path,
        include_str!("aurora.reactive.svg").replace("<defs>", &groups),
    )
    .unwrap();
    let output = player(&["--reactive", path.to_str().unwrap()], None).unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("nesting"));
}

#[test]
fn svg_path_or_fallback_but_not_two_explicit_modes() {
    for (args, fallback, expected) in [
        (
            vec!["--svg", "explicit.svg"],
            Some(Path::new("env.svg")),
            "explicit.svg",
        ),
        (vec![], Some(Path::new("env.svg")), "env.svg"),
        (vec![], None, "--svg"),
        (
            vec!["--svg", "tests/unsupported.json"],
            None,
            "expected .svg",
        ),
        (
            vec![],
            Some(Path::new("tests/unsupported.json")),
            "expected .svg",
        ),
        (
            vec!["--svg", "explicit.svg", "--reactive", "other.svg"],
            None,
            "cannot be used with",
        ),
    ] {
        let out = player(&args, fallback).unwrap();
        assert!(!out.status.success());
        assert!(
            String::from_utf8_lossy(&out.stderr).contains(expected),
            "{out:?}"
        );
    }
}
