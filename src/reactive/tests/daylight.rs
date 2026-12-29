use super::*;

#[test]
fn daylight_threshold_switches_at_fifty_percent_and_missing_removes_it() {
    let routes = mapped(
        EXAMPLE,
        r#"{"version":1,"mappings":{"intensity":{"source":"daylight","map":{"kind":"threshold","stops":[{"at":0,"value":0},{"at":0.5,"value":1}]}}}}"#,
    );
    for (daylight, want) in [(Some(49.9), "0"), (Some(50.), "1")] {
        let samples = Samples {
            daylight,
            ..Samples::default()
        };
        assert_eq!(
            render(&routes, &samples),
            format!(":root{{--intensity:{want} !important;}}")
        );
    }
    assert!(render(&routes, &Samples::default()).is_empty());
}

/* Tests adapted from wallpaper.studio.ui/src/bindings.rs.
MIT License

Copyright (c) 2026 theta

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
*/
#[test]
fn color_and_threshold_change_at_the_exact_fractional_stop() {
    let routes = mapped(
        EXAMPLE,
        r##"{"version":1,"mappings":{
        "accent":{"source":"download","bounds":[0,125],"map":{"kind":"color_ramp","stops":[{"at":0,"value":"#ff0000"},{"at":0.776,"value":"#00ff00"}]}},
        "intensity":{"source":"download","bounds":[0,125],"map":{"kind":"threshold","stops":[{"at":0,"value":0},{"at":0.776,"value":1}]}}
    }}"##,
    );
    for (n, color, value) in [(96., "#03fc00", 0), (97., "#00ff00", 1)] {
        let samples = Samples {
            download: Some(n),
            ..Samples::default()
        };
        assert_eq!(
            render(&routes, &samples),
            format!(":root{{--accent:{color} !important;--intensity:{value} !important;}}")
        );
    }
}

#[test]
fn paired_art_needs_no_runtime_and_handles_battery_absence_independently() {
    let art = load_at(Path::new("tests/aurora.reactive.svg"), None).unwrap();
    assert!(art.inputs.is_none());
    assert!(art.sampler().is_some());
    let mut sample = Samples::default();
    assert!(render(&art.mappings, &sample).is_empty());
    sample.battery_charge = Some(50.);
    assert_eq!(
        render(&art.mappings, &sample),
        ":root{--accent:#808000 !important;}"
    );
    sample.battery_state = Some(BatteryState::NoBattery);
    sample.ram = Some(75.);
    assert_eq!(
        render(&art.mappings, &sample),
        ":root{--intensity:0.75 !important;}"
    );
}

#[test]
fn threshold_stops_and_inactive_states_never_inject_text_or_exceed_the_schema() {
    let root = runtime();
    let svg = root.path().join("art.reactive.svg");
    fs::write(&svg, EXAMPLE).unwrap();
    let steps = r#"{"version":1,"mappings":{"intensity":{"source":"battery","map":{"kind":"threshold","stops":[{"at":0,"value":0},{"at":0.5,"value":1}]}}}}"#;
    for invalid in [
        steps.replace(r#"{"at":0,"value":0}"#, "[0,0]"),
        steps.replace("0.5", "100"),
        steps.replace("0.5", "0"),
        steps.replace("\"at\":0,", "\"at\":0,\"typo\":1,"),
        steps.replace("\"value\":1", "\"value\":2"),
        steps
            .replace("\"value\":1", "\"value\":true")
            .replace("\"value\":0", "\"value\":false"),
        steps
            .replace("\"value\":1", r#""value":"HIGH""#)
            .replace("\"value\":0", r#""value":"LOW""#),
        steps.replace(
            "\"map\":",
            r#""overrides":{"PLUGGED":"0;color:red"},"map":"#,
        ),
    ] {
        fs::write(svg.with_extension("json"), &invalid).unwrap();
        assert!(
            limits::sibling_error(&svg).contains("intensity"),
            "{invalid}"
        );
    }
}

#[test]
fn css_colors_are_strict_even_on_unused_branches() {
    let root = runtime();
    let svg = root.path().join("art.reactive.svg");
    fs::write(&svg, EXAMPLE).unwrap();
    for invalid in [
        PAIR.replace("#ff0000", " #ff0000"),
        PAIR.replace("#00ff00", "#00ff00 "),
        PAIR.replace("#ff0000", "#fff;display:none"),
        PAIR.replace(
            "\"battery\"",
            r##""battery","overrides":{"PLUGGED":"#123456 "}"##,
        ),
    ] {
        fs::write(svg.with_extension("json"), &invalid).unwrap();
        assert!(limits::sibling_error(&svg).contains("accent"), "{invalid}");
    }
}

#[test]
fn sibling_schema_combines_daylight_with_external_progress() {
    let root = runtime();
    let svg = root.path().join("sky.reactive.svg");
    fs::write(
        &svg,
        include_str!("../../../tests/aurora-user.reactive.svg"),
    )
    .unwrap();
    let schema = include_str!("../../../tests/aurora.signals.schema.json").replace(
        r#""$defs": {"#,
        r#""$defs": {"sky":{"x-kind":"data","type":"string","format":"color"},"#,
    );
    fs::write(root.path().join("aurora.signals.schema.json"), schema).unwrap();
    fs::write(svg.with_extension("json"), r##"{"version":1,"mappings":{
        "sky":{"source":"daylight","map":{"kind":"color_ramp","stops":[{"at":0,"value":"#081027"},{"at":1,"value":"#66bbff"}]}}
    }}"##).unwrap();
    let mut art = load_at(&svg, Some(root.path())).unwrap();
    let data = root.path().join("wallpaper/aurora/v1/data");
    fs::write(data.join("build_progress.json"), "0.75").unwrap();
    let samples = Samples {
        daylight: Some(50.),
        ..Samples::default()
    };
    let mut values = art.inputs.as_mut().unwrap().sample();
    mappings::apply(&art.mappings, &samples, &mut values);
    assert_eq!(
        css::stylesheet(&values),
        ":root{--build_progress:0.75 !important;--sky:#376693 !important;}"
    );
}
