use super::*;

mod daylight;
use std::{fs, os::unix::fs::symlink};
use tempfile::tempdir;
use wallpaper_bind::BatteryState;

const EXAMPLE: &str = include_str!("../../tests/aurora.reactive.svg");
const PROFILE: &str = include_str!("../../tests/cpu.reactive.json");

fn parse(input: &str) -> Bindings {
    xml::parse(&EXAMPLE.replace(
        "<range name=\"--load\" source=\"ram\" min=\"0\" max=\"1\"/>",
        input,
    ))
    .unwrap()
}

#[test]
fn profile_only_replaces_the_named_binding_and_missing_readings_remove_it() {
    let root = tempdir().unwrap();
    let svg = root.path().join("aurora.reactive.svg");
    let profile = root.path().join("mine.JSON");
    fs::write(&svg, EXAMPLE).unwrap();
    fs::write(&profile, PROFILE).unwrap();
    let mut samples = Samples {
        battery_charge: Some(0.),
        cpu: Some(100.),
        ram: Some(75.),
        ..Samples::default()
    };
    let artist = load(&svg).unwrap();
    let custom = load(&profile).unwrap();
    assert_eq!(fs::read_to_string(&svg).unwrap(), EXAMPLE);
    assert_eq!(fs::read_to_string(&profile).unwrap(), PROFILE);
    fs::remove_file(svg).unwrap();
    assert_eq!(custom.svg.as_ref(), EXAMPLE.as_bytes());
    let render = |art: &Artwork, s: &Samples| stylesheet(&art.bindings, s).unwrap();
    assert!(render(&artist, &samples).contains("--accent:#ff0000"));
    assert!(render(&custom, &samples).contains("--accent:#00ff00"));
    samples.cpu = None;
    let css = render(&custom, &samples);
    assert!(css.contains("--load:0.75") && !css.contains("--accent"));
    assert_eq!(render(&custom, &Samples::default()), "");
}

#[test]
fn css_keeps_half_units_that_a_studio_integer_would_round() {
    let cables = parse(r#"<range name="--rpm" source="cpu" min="0" max="25"/>"#);
    let s = Samples {
        cpu: Some(58.),
        ..Samples::default()
    };
    assert_eq!(
        stylesheet(&cables, &s).unwrap(),
        ":root{--rpm:14.5 !important;}"
    );
}

#[test]
fn all_signal_kinds_use_the_shared_clamping_stops_and_battery_states() {
    let cables = parse(
        r##"
        <range name="--gpu" source="gpu" min="1" max="0"/>
        <range name="--up" source="upload" low="0" high="10" min="0" max="100"/>
        <threshold name="--down" source="download" low="5" high="15">
          <stop at="0" value="0"/><stop at="50" value="1"/>
        </threshold>
        <color name="--heat" source="temperature" low="30" high="90">
          <stop at="0" value="#00000000"/><stop at="100" value="#ffffffff"/>
        </color>
        <range name="--power" source="battery" min="0" max="1">
          <override state="NO_BATTERY" value="2"/>
        </range>"##,
    );
    let s = Samples {
        battery_state: Some(BatteryState::NoBattery),
        gpu: Some(25.),
        upload: Some(15.),
        download: Some(10.),
        temperature: Some(60.),
        ..Samples::default()
    };
    let css = stylesheet(&cables, &s).unwrap();
    for value in [
        "--gpu:0.75 ",
        "--up:100.0 ",
        "--down:1.0 ",
        "--heat:#80808080 ",
        "--power:2.0 ",
    ] {
        assert!(css.contains(value), "{value} absent in {css}");
    }
    assert!(!css.contains("--accent"));
}

#[test]
fn rejects_ambiguous_documents_and_untrusted_css_before_sampling() {
    for (from, to) in [
        ("<svg ", "<!DOCTYPE svg SYSTEM 'file:///missing'><svg "),
        ("<svg ", "<?xml-stylesheet href='file:///missing'?> <svg "),
        ("<svg ", "<html "),
        ("bindings:1", "bindings:2"),
        ("--load", "--accent"),
        ("--load", "--a:1;}body{color:red"),
        ("--load", "--2a"),
        ("#ff0000", "#fff;display:none"),
        ("source=\"ram\"", "source=\"bogus\""),
        ("at=\"100\"", "at=\"101\""),
        ("at=\"100\"", "at=\"0\""),
        ("max=\"1\"", "max=\"NaN\""),
        ("<range ", "<range typo='1' "),
        ("<color ", "<color low='1' "),
        ("<range ", "<other/><range "),
        (
            "</bindings>",
            "</bindings><bindings xmlns='urn:wl-svg-bg:bindings:1'/>",
        ),
    ] {
        assert!(
            xml::parse(&EXAMPLE.replace(from, to)).is_err(),
            "accepted {to}"
        );
    }
    let prefixed = EXAMPLE
        .replace(
            "<bindings xmlns=",
            "<b:bindings xmlns:b='urn:wl-svg-bg:bindings:1' xmlns=",
        )
        .replace("</bindings>", "</b:bindings>");
    assert_eq!(xml::parse(&prefixed).unwrap().len(), 2);
}

#[test]
fn no_profile_escape_or_shadowing() {
    let tmp = tempdir().unwrap();
    let dir = tmp.path().join("scope");
    fs::create_dir(&dir).unwrap();
    let outside = tmp.path().join("outside.svg");
    fs::write(&outside, EXAMPLE).unwrap();
    symlink(&outside, dir.join("link.svg")).unwrap();
    let svg = dir.join("aurora.reactive.svg");
    fs::write(&svg, EXAMPLE).unwrap();
    let path = dir.join("bad.json");
    for (from, to) in [
        ("aurora.reactive.svg", "../outside.svg"),
        ("aurora.reactive.svg", outside.to_str().unwrap()),
        ("aurora.reactive.svg", "link.svg"),
        ("--accent", "--unknown"),
        ("--accent", "--load"),
        ("\"version\": 1", "\"version\": 2"),
        ("\"version\": 1", "\"version\": 2,\"version\":1"),
        (
            "\"--accent\":",
            "\"--accent\":{\"source\":\"cpu\",\"map\":{\"kind\":\"range\",\"out\":[0,1]}},\"--accent\":",
        ),
        (
            "\"source\": \"cpu\"",
            "\"source\":\"battery\",\"overrides\":{\"PLUGGED\":\"#123456\",\"PLUGGED\":\"#123456\"}",
        ),
        ("#00ff00", "#00ff00 "),
        (
            "\"overrides\": {",
            r#""overrides": {"--load":{"source":"cpu","map":{"kind":"threshold","stops":[{"at":0,"value":"LOW"}]}},"#,
        ),
        ("\"at\": 1", "\"at\": 100"),
        ("\"source\":", "\"typo\":1,\"source\":"),
    ] {
        fs::write(&path, PROFILE.replace(from, to)).unwrap();
        assert!(load(&path).is_err(), "accepted {to}");
    }
    fs::write(&path, PROFILE).unwrap();
    fs::write(svg, EXAMPLE.replace("#ff0000", " #ff0000")).unwrap();
    assert!(load(&path).is_err(), "profile hid invalid original color");
}

#[test]
fn profile_records_must_be_named_objects() {
    for input in [
        r#"[1,"wall.svg",{}]"#,
        r#"{"version":1,"svg":"wall.svg","overrides":{"--load":["ram",{"kind":"range","out":[0,1]}]}}"#,
        r#"{"version":1,"svg":"wall.svg","overrides":{"--load":{"source":"ram","map":{"kind":"threshold","stops":[[0,1]]}}}}"#,
    ] {
        assert!(profile::parse(input).is_err(), "accepted {input}");
    }
}

#[test]
fn checks_byte_limits_before_parsing() {
    let dir = tempdir().unwrap();
    for (ext, limit) in [("svg", 16), ("json", 1)] {
        let path = dir.path().join(format!("large.{ext}"));
        fs::File::create(&path)
            .unwrap()
            .set_len((limit << 20) + 1)
            .unwrap();
        assert!(load(&path).err().unwrap().to_string().contains("MiB"));
    }
}
