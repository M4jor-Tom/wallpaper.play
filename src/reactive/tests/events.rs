use super::*;
use wallpaper_bind::{Event, Source};

const CHARGER: &str = r#"{"version":1,"mappings":{
    "charger_in":{"event":"plug"},"spark":{"event":"plug"},"charger_out":{"event":"unplug"}
}}"#;

fn declaring(defs: &str) -> String {
    EXAMPLE.replace(r#""$defs": {"#, &format!(r#""$defs": {{{defs},"#))
}

fn charger() -> String {
    declaring(
        r#""charger_in":{"x-kind":"event","type":"null"},
        "spark":{"x-kind":"event","type":"null"},
        "charger_out":{"x-kind":"event","type":"null"}"#,
    )
}

fn bind(name: &str, entry: &str) -> String {
    format!(r#"{{"version":1,"mappings":{{"{name}":{entry}}}}}"#)
}

#[test]
fn bound_events_supply_the_null_value_for_their_tick_only() {
    let routes = mapped(&charger(), CHARGER);
    for (events, want) in [
        (vec![], ""),
        (
            vec![Event::Plug],
            ":root{--charger_in:1 !important;--spark:1 !important;}",
        ),
        (vec![Event::Unplug], ":root{--charger_out:1 !important;}"),
    ] {
        let samples = Samples {
            events: events.into_iter().collect(),
            ..Samples::default()
        };
        assert_eq!(render(&routes, &samples), want);
    }
}

#[test]
fn bound_events_leave_the_external_contract_but_still_need_a_sampler() {
    let root = runtime();
    let svg = root.path().join("art.reactive.svg");
    fs::write(&svg, charger()).unwrap();
    fs::write(
        svg.with_extension("json"),
        bind("charger_in", r#"{"event":"plug"}"#),
    )
    .unwrap();
    let mut art = load_at(&svg, Some(root.path())).unwrap();
    assert!(art.sampler().is_some());
    assert_eq!(mappings::needs(&art.mappings).1, [Event::Plug]);
    // Listing an event is what makes the library ask the charger.
    let state = |mut sampler: Sampler| sampler.sample().battery_state;
    assert_eq!(
        state(art.sampler().unwrap()),
        state(Sampler::default().only(&[Source::Battery], &[]))
    );
    let queues = root.path().join("wallpaper/aurora/v1/events");
    assert!(!queues.join("charger_in").exists());
    fs::create_dir(queues.join("charger_in")).unwrap();
    let publish = |name: &str| {
        let file = queues
            .join(name)
            .join("11111111-1111-1111-1111-111111111111.json");
        fs::write(&file, "null").unwrap();
        file
    };
    let (ignored, consumed) = (publish("charger_in"), publish("charger_out"));
    let inputs = art.inputs.as_mut().unwrap();
    let mut values = inputs.sample();
    mappings::apply(&art.mappings, &Samples::default(), &mut values);
    assert_eq!(
        css::stylesheet(&values),
        ":root{--charger_out:1 !important;}"
    );
    inputs.ack();
    assert!(ignored.exists() && !consumed.exists());
}

#[test]
fn event_bindings_are_one_named_event() {
    let root = runtime();
    let svg = root.path().join("art.reactive.svg");
    fs::write(&svg, charger()).unwrap();
    for invalid in [
        r#"{"event":"boot"}"#,
        r#"{"event":"Plug"}"#,
        r#"{"event":{"plug":null}}"#,
        r#"{"event":["plug"]}"#,
        r#"{"event":null}"#,
        r#"{"event":0}"#,
        r#"{"event":"plug","bounds":null}"#,
        r#"{"event":"plug","source":"cpu","map":{"kind":"range","out":[0,1]}}"#,
        r#"{"event":"plug","event":"unplug"}"#,
        r#"["plug"]"#,
        r#""plug""#,
        "{}",
    ] {
        fs::write(svg.with_extension("json"), bind("charger_in", invalid)).unwrap();
        let error = limits::sibling_error(&svg);
        assert!(error.contains("charger_in"), "{invalid}: {error}");
    }
    assert!(!root.path().join("wallpaper").exists());
}

#[test]
fn bound_events_target_only_event_signals_that_accept_null() {
    let root = runtime();
    let svg = root.path().join("art.reactive.svg");
    let refuses = |target: &str, entry: &str| {
        fs::write(&svg, declaring(&format!(r#""target":{{{target}}}"#))).unwrap();
        fs::write(svg.with_extension("json"), bind("target", entry)).unwrap();
        let error = limits::sibling_error(&svg);
        assert!(
            error.contains("target: incompatible mapping target"),
            "{target}: {error}"
        );
    };
    for target in [
        r#""x-kind":"data","type":"number""#,
        r#""x-kind":"data","type":"boolean","default":false"#,
        r#""x-kind":"event","type":"number""#,
        r#""x-kind":"event","type":"boolean""#,
        r#""x-kind":"event","type":"string","enum":["start","stop"]"#,
        r#""x-kind":"event","type":"string","format":"color""#,
        r#""x-kind":"event","type":"null","enum":[0]"#,
    ] {
        refuses(target, r#"{"event":"plug"}"#);
    }
    refuses(
        r#""x-kind":"event","type":"null""#,
        r#"{"source":"cpu","map":{"kind":"range","out":[0,1]}}"#,
    );
    assert!(!root.path().join("wallpaper").exists());
}

#[test]
fn needs_are_exactly_the_mapped_sources_and_events() {
    let svg = declaring(
        r#""flash":{"x-kind":"event","type":"null"},
        "spark":{"x-kind":"event","type":"null"},
        "load":{"x-kind":"data","type":"number"},
        "unmapped":{"x-kind":"data","type":"number"}"#,
    );
    let routes = mapped(
        &svg,
        r##"{"version":1,"mappings":{
        "accent":{"source":"battery","map":{"kind":"color_ramp","stops":[{"at":0,"value":"#000000"},{"at":1,"value":"#ffffff"}]}},
        "intensity":{"source":"cpu","map":{"kind":"range","out":[0,1]}},
        "load":{"source":"cpu","map":{"kind":"range","out":[0,1]}},
        "flash":{"event":"unplug"},
        "spark":{"event":"unplug"}
    }}"##,
    );
    assert_eq!(
        mappings::needs(&routes),
        (
            vec![Source::Battery, Source::Cpu, Source::Cpu],
            vec![Event::Unplug, Event::Unplug]
        )
    );
}

#[test]
fn the_sampler_reads_nothing_the_mapping_file_does_not_name() {
    let root = runtime();
    let svg = root.path().join("art.reactive.svg");
    fs::write(&svg, EXAMPLE).unwrap();
    // The moon needs only the clock, so it has a reading on any machine.
    for (source, moon) in [("moon", true), ("ram", false)] {
        fs::write(svg.with_extension("json"), CPU.replace("cpu", source)).unwrap();
        let art = load_at(&svg, Some(root.path())).unwrap();
        let samples = art.sampler().unwrap().sample();
        assert_eq!(samples.moon.is_some(), moon);
        assert!(samples.uptime.is_none());
    }
}
