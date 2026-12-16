use std::{
    path::Path,
    process::{Command, Output},
};

fn player(args: &[&str], fallback: Option<&Path>) -> std::io::Result<Output> {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_wl-svg-bg"));
    cmd.args(args)
        .env_remove("DISPLAY")
        .env_remove("WAYLAND_DISPLAY")
        .env_remove("WL_SVG_BG_INPUT")
        .env_remove("WL_SVG_BG_SVG");
    if let Some(path) = fallback {
        cmd.env("WL_SVG_BG_SVG", path);
    }
    cmd.output()
}

#[test]
fn invalid_project_is_reported_before_gtk_even_with_a_stale_svg_fallback() {
    let project = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/unsupported.json");
    let out = player(
        &["--project", project.to_str().unwrap()],
        Some(Path::new("missing.svg")),
    )
    .unwrap();
    assert!(!out.status.success());
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("unsupported project version"),
        "{:?}",
        out.stderr
    );
}

#[test]
fn picker_dispatch_is_between_explicit_flags_and_the_legacy_svg_environment() {
    let run = |args: &[&str], input: &str| {
        let output = Command::new(env!("CARGO_BIN_EXE_wl-svg-bg"))
            .args(args)
            .env_remove("DISPLAY")
            .env_remove("WAYLAND_DISPLAY")
            .env("WL_SVG_BG_SVG", "legacy.svg")
            .env("WL_SVG_BG_INPUT", input)
            .output()
            .unwrap();
        assert!(!output.status.success());
        String::from_utf8_lossy(&output.stderr).into_owned()
    };
    assert!(run(&[], "tests/unsupported.json").contains("unsupported project version"));
    assert!(
        run(&["--reactive", "tests/unsupported.json"], "picked.svg").contains("reactive profile")
    );
    assert!(run(&[], "missing file.svg").contains("missing file.svg"));
    assert!(run(&[], "Cargo.toml").contains("expected .svg or .json"));
    assert!(run(&["--svg", "explicit.svg"], "tests/unsupported.json").contains("explicit.svg"));
    assert!(
        run(&["--project", "tests/unsupported.json"], "missing.svg")
            .contains("unsupported project version")
    );
}

#[test]
fn reactive_is_explicit_and_never_retries_bad_metadata_as_an_image() {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    let svg = base.join("aurora.reactive.svg");
    let invalid = base.join("unsupported.json");
    let output = player(&["--reactive", invalid.to_str().unwrap()], Some(&svg)).unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("reactive profile"),
        "{output:?}"
    );
    for flag in ["--project", "--svg"] {
        let output = player(&["--reactive", "wall.svg", flag, "other"], None).unwrap();
        assert!(String::from_utf8_lossy(&output.stderr).contains("cannot be used with"));
    }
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
            vec!["--svg", "explicit.svg", "--project", "project.json"],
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
