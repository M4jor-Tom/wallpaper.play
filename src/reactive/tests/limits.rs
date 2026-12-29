use super::*;

#[test]
fn checks_svg_byte_limit_before_parsing() {
    let dir = runtime();
    let path = dir.path().join("large.svg");
    fs::File::create(&path)
        .unwrap()
        .set_len((16 << 20) + 1)
        .unwrap();
    assert!(
        load_at(&path, Some(dir.path()))
            .err()
            .unwrap()
            .to_string()
            .contains("16 MiB")
    );
}

pub(super) fn sibling_error(svg: &Path) -> String {
    let error = load_at(svg, svg.parent()).err().unwrap().to_string();
    let json = svg.with_extension("json");
    assert!(
        error.contains(json.file_name().unwrap().to_str().unwrap()),
        "{error}"
    );
    error
}

#[test]
fn only_missing_mapping_files_are_optional() {
    let dir = runtime();
    let svg = dir.path().join("art.Reactive.SVG");
    let json = svg.with_extension("json");
    fs::write(&svg, EXAMPLE).unwrap();
    fs::write(&json, [0xff]).unwrap();
    sibling_error(&svg);
    fs::write(&json, "{").unwrap();
    sibling_error(&svg);
    File::create(&json).unwrap().set_len((1 << 20) + 1).unwrap();
    assert!(sibling_error(&svg).contains("1 MiB"));
    fs::write(&json, CPU).unwrap();
    fs::set_permissions(&json, fs::Permissions::from_mode(0o000)).unwrap();
    if File::open(&json).is_err() {
        sibling_error(&svg);
    }
    fs::remove_file(&json).unwrap();
    let target = dir.path().join("valid.json");
    fs::write(&target, CPU).unwrap();
    std::os::unix::fs::symlink(&target, &json).unwrap();
    sibling_error(&svg);
    fs::remove_file(target).unwrap();
    sibling_error(&svg);
    fs::remove_file(&json).unwrap();
    rustix::fs::mkfifoat(CWD, &json, Mode::from_raw_mode(0o600)).unwrap();
    assert!(sibling_error(&svg).contains("regular file"));
    fs::remove_file(&json).unwrap();
    fs::create_dir(&json).unwrap();
    assert!(sibling_error(&svg).contains("regular file"));
    assert!(!dir.path().join("wallpaper").exists());
}

#[test]
fn mapping_documents_are_versioned_objects_without_redirects_or_duplicate_keys() {
    let dir = runtime();
    let svg = dir.path().join("art.reactive.svg");
    fs::write(&svg, EXAMPLE).unwrap();
    for invalid in [
        "[1,{}]".into(),
        r#"{"version":1,"mappings":[]}"#.into(),
        r#"{"version":1,"mappings":{},"svg":"../outside.svg"}"#.into(),
        r#"{"version":1,"mappings":{},"overrides":{}}"#.into(),
        CPU.replace("mappings", "overrides"),
        CPU.replace("version\":1", "version\":2"),
        CPU.replace("version\":1", "version\":1.0"),
        CPU.replace("version\":1", "version\":2,\"version\":1"),
        CPU.replace("\"intensity\":", "\"intensity\":{},\"intensity\":"),
        CPU.replace(
            "\"cpu\"",
            r#""battery","overrides":{"PLUGGED":0,"PLUGGED":1}"#,
        ),
    ] {
        fs::write(svg.with_extension("json"), &invalid).unwrap();
        sibling_error(&svg);
    }
    let duplicate = CPU.replace(r#""source":"#, r#""source":"ram","source":"#);
    fs::write(svg.with_extension("json"), duplicate).unwrap();
    let error = sibling_error(&svg);
    assert!(
        error.contains("intensity") && error.contains("duplicate key") && error.contains("source"),
        "{error}"
    );
}

#[test]
fn invalid_cables_name_the_target_before_opening_inputs() {
    let dir = runtime();
    let svg = dir.path().join("art.reactive.svg");
    fs::write(&svg, EXAMPLE).unwrap();
    for invalid in [
        CPU.replace("cpu", "unknown"),
        CPU.replace("cpu", "user.progress"),
        CPU.replace("\"cpu\"", r#"{"cpu":null}"#),
        CPU.replace("[0,1]", "[0,2]"),
        CPU.replace("[0,1]", "[-1,1]"),
        CPU.replace("[0,1]", r#"[0,"NaN"]"#),
        CPU.replace("\"map\":", "\"bounds\":null,\"map\":"),
        CPU.replace("\"map\":", "\"bounds\":[1,0],\"map\":"),
        CPU.replace("\"map\":", "\"overrides\":[],\"map\":"),
        CPU.replace("\"map\":", "\"typo\":1,\"map\":"),
        CPU.replace("\"out\":", "\"typo\":1,\"out\":"),
        CPU.replace("cpu", "download"),
        CPU.replace("\"cpu\"", r#""cpu","overrides":{"PLUGGED":1}"#),
        CPU.replace("\"cpu\"", r#""battery","overrides":{"PLUGGED":2}"#),
        CPU.replace("\"cpu\"", r#""battery","overrides":{"bogus":1}"#),
        r#"{"version":1,"mappings":{"intensity":["ram",{"kind":"range","out":[0,1]}]}}"#.into(),
        r#"{"version":1,"mappings":{"intensity":{"source":"cpu","map":["range",[0,1]]}}}"#.into(),
    ] {
        fs::write(svg.with_extension("json"), &invalid).unwrap();
        assert!(sibling_error(&svg).contains("intensity"), "{invalid}");
    }
    for target in ["unknown", "--intensity", "accent"] {
        fs::write(svg.with_extension("json"), CPU.replace("intensity", target)).unwrap();
        assert!(sibling_error(&svg).contains(target));
    }
    assert!(!dir.path().join("wallpaper").exists());
}

#[test]
fn range_endpoints_must_match_the_schema_before_float_rounding() {
    let dir = runtime();
    let svg = dir.path().join("art.reactive.svg");
    let json = svg.with_extension("json");
    let schema = EXAMPLE.replace("\"maximum\":1", "\"maximum\":9007199254740992");
    fs::write(&svg, schema).unwrap();
    for out in ["[0,9007199254740993]", "[9007199254740993,0]"] {
        fs::write(&json, CPU.replace("[0,1]", out)).unwrap();
        let error = sibling_error(&svg);
        assert!(error.contains("intensity"), "{error}");
    }
    fs::write(&json, CPU.replace("[0,1]", "[0,9007199254740992]")).unwrap();
    load_at(&svg, Some(dir.path())).unwrap();
}

#[test]
fn a_valid_mapping_cannot_hide_an_invalid_schema_default() {
    let dir = runtime();
    let svg = dir.path().join("art.reactive.svg");
    fs::write(svg.with_extension("json"), PAIR).unwrap();
    let invalid = EXAMPLE.replace(
        r#""format":"color""#,
        r#""format":"color","default":" #ff0000""#,
    );
    fs::write(&svg, invalid).unwrap();
    let error = load_at(&svg, None).err().unwrap().to_string();
    assert!(
        error.contains("accent") && error.contains("hex color"),
        "{error}"
    );
}
