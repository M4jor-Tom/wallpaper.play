use super::*;
use std::os::{fd::AsRawFd, unix::fs::symlink};

#[test]
fn reactive_selection_rejects_direct_and_magic_symlinks() {
    let root = runtime();
    let svg = root.path().join("original.svg");
    fs::write(&svg, EXAMPLE).unwrap();
    let fd = File::open(&svg).unwrap();
    let link = root.path().join("link.svg");
    for target in [
        "original.svg",
        svg.to_str().unwrap(),
        &format!("/proc/self/fd/{}", fd.as_raw_fd()),
    ] {
        symlink(target, &link).unwrap();
        assert!(load_at(&link, Some(root.path())).is_err());
        fs::remove_file(&link).unwrap();
    }
    let dir = root.path().join("linked");
    symlink(root.path(), &dir).unwrap();
    assert!(load_at(&dir.join("original.svg"), Some(root.path())).is_err());
}

#[test]
fn all_declared_signals_publish_even_without_variable_references() {
    let root = runtime();
    let svg = root.path().join("external.svg");
    let text = EXAMPLE.replace("var(--intensity, 0.5)", "0.5").replace(
        "\"minimum\":0, \"maximum\":1",
        "\"minimum\":10, \"maximum\":20",
    );
    fs::write(&svg, text).unwrap();
    let mut inputs = load_at(&svg, Some(root.path())).unwrap().inputs.unwrap();
    let path = root.path().join("wallpaper/aurora/v1/data/intensity.json");
    fs::write(path, "15").unwrap();
    assert_eq!(
        css::stylesheet(&inputs.sample()),
        ":root{--intensity:15 !important;}"
    );
}

#[test]
fn invalid_interpolation_never_suppresses_other_signals() {
    let svg = EXAMPLE.replace("\"maximum\":1", "\"maximum\":1,\"enum\":[0,1]");
    let routes = mapped(&svg, PAIR);
    let samples = Samples {
        ram: Some(50.),
        battery_charge: Some(0.),
        ..Samples::default()
    };
    assert_eq!(
        render(&routes, &samples),
        ":root{--accent:#ff0000 !important;}"
    );
    let routes = mapped(&svg.replace("[0,1]", "[0,1],\"default\":1"), PAIR);
    assert_eq!(
        render(&routes, &samples),
        ":root{--accent:#ff0000 !important;--intensity:1 !important;}"
    );
}

#[test]
fn valid_default_is_used_for_missing_samples_but_not_zero() {
    let svg = EXAMPLE.replace("\"maximum\":1", "\"maximum\":1,\"default\":0.5");
    let routes = mapped(&svg, CPU);
    for (cpu, want) in [(None, "0.5"), (Some(0.), "0.0"), (Some(100.), "1.0")] {
        let samples = Samples {
            cpu,
            ..Samples::default()
        };
        assert_eq!(
            render(&routes, &samples),
            format!(":root{{--intensity:{want} !important;}}")
        );
    }
}

#[test]
fn mapped_numbers_require_numeric_data_not_events_or_encoded_choices() {
    let root = runtime();
    let svg = root.path().join("only.reactive.svg");
    fs::write(svg.with_extension("json"), CPU).unwrap();
    for target in [
        r#""x-kind":"event", "type":"number""#,
        r#""x-kind":"data", "type":"boolean""#,
        r#""x-kind":"data", "type":"string", "enum":["off","on"]"#,
    ] {
        fs::write(
            &svg,
            EXAMPLE.replace(r#""x-kind":"data", "type":"number""#, target),
        )
        .unwrap();
        let error = limits::sibling_error(&svg);
        assert!(
            error.contains("intensity") && error.contains("incompatible"),
            "{error}"
        );
    }
}

#[test]
fn unavailable_mapping_does_not_consume_a_publication_or_block_an_event() {
    let root = runtime();
    let svg = root.path().join("event.reactive.svg");
    let text = EXAMPLE.replace(
        r#""$defs": {"#,
        r#""$defs": {"flash":{"x-kind":"event","type":"null"},"#,
    );
    fs::write(&svg, text).unwrap();
    fs::write(svg.with_extension("json"), PAIR).unwrap();
    let mut art = load_at(&svg, Some(root.path())).unwrap();
    let store = root.path().join("wallpaper/aurora/v1");
    fs::write(store.join("data/intensity.json"), "0.8").unwrap();
    let event = store.join("events/flash/11111111-1111-1111-1111-111111111111.json");
    fs::write(&event, "null").unwrap();
    let inputs = art.inputs.as_mut().unwrap();
    let mut values = inputs.sample();
    mappings::apply(&art.mappings, &Samples::default(), &mut values);
    assert_eq!(css::stylesheet(&values), ":root{--flash:1 !important;}");
    assert!(event.exists());
    inputs.ack();
    assert!(!event.exists());
}

#[test]
fn css_keeps_half_units_that_a_studio_integer_would_round() {
    let routes = mapped(
        &EXAMPLE
            .replace("intensity", "rpm")
            .replace("\"maximum\":1", "\"maximum\":25"),
        &CPU.replace("intensity", "rpm").replace("[0,1]", "[0,25]"),
    );
    let samples = Samples {
        cpu: Some(58.),
        ..Samples::default()
    };
    assert_eq!(render(&routes, &samples), ":root{--rpm:14.5 !important;}");
}

#[test]
fn all_signal_kinds_use_the_shared_clamping_stops_and_battery_states() {
    let svg = EXAMPLE.replace(
        r#""$defs": {"#,
        r#""$defs": {
        "gpu":{"x-kind":"data","type":"number"},
        "up":{"x-kind":"data","type":"number"},
        "down":{"x-kind":"data","type":"number"},
        "heat":{"x-kind":"data","type":"string","format":"color"},
        "power":{"x-kind":"data","type":"number"},"#,
    );
    let routes = mapped(
        &svg,
        r##"{"version":1,"mappings":{
        "gpu":{"source":"gpu","map":{"kind":"range","out":[1,0]}},
        "up":{"source":"upload","bounds":[0,10],"map":{"kind":"range","out":[0,100]}},
        "down":{"source":"download","bounds":[5,15],"map":{"kind":"threshold","stops":[{"at":0,"value":0},{"at":0.5,"value":1}]}},
        "heat":{"source":"temperature","bounds":[30,90],"map":{"kind":"color_ramp","stops":[{"at":0,"value":"#00000000"},{"at":1,"value":"#ffffffff"}]}},
        "power":{"source":"battery","overrides":{"NO_BATTERY":2},"map":{"kind":"range","out":[0,1]}}
    }}"##,
    );
    let samples = Samples {
        battery_state: Some(BatteryState::NoBattery),
        gpu: Some(25.),
        upload: Some(15.),
        download: Some(10.),
        temperature: Some(60.),
        ..Samples::default()
    };
    let css = render(&routes, &samples);
    for value in [
        "--gpu:0.75 ",
        "--up:100.0 ",
        "--down:1 ",
        "--heat:#80808080 ",
        "--power:2 ",
    ] {
        assert!(css.contains(value), "{value} absent in {css}");
    }
    assert!(!css.contains("--accent"));
}

#[test]
fn sibling_preserves_adjacent_fractional_stops() {
    let root = runtime();
    let svg = root.path().join("art.reactive.svg");
    let switch = r#""$defs": {"switch_0":{"x-kind":"data","type":"integer","enum":[0,1]},"#;
    fs::write(&svg, EXAMPLE.replace(r#""$defs": {"#, switch)).unwrap();
    fs::write(svg.with_extension("json"), STUDIO_BOUNDARIES).unwrap();
    let art = load_at(&svg, Some(root.path())).unwrap();
    let samples = Samples {
        cpu: Some(100_f64.next_down()),
        temperature: Some(97.),
        ..Samples::default()
    };
    assert_eq!(
        render(&art.mappings, &samples),
        ":root{--accent:#ffffff !important;--intensity:1 !important;--switch_0:1 !important;}"
    );
}
