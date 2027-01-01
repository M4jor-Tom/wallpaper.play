use super::*;
use std::fs;
use wallpaper_bind::Event;

const SVG: &str = r#"<svg xmlns="http://www.w3.org/2000/svg">
  <metadata><signals xmlns="urn:wallpaper-play:signals:3"><schema>{
    "$schema":"https://json-schema.org/draft/2020-12/schema",
    "$id":"urn:wallpaper:probe:signals:1",
    "$defs":{"ink":{"x-kind":"data","type":"string","format":"color"},
      "flash":{"x-kind":"event","type":"null"}}
  }</schema></signals></metadata>
  <rect width="100%" height="100%" style="fill:var(--ink,#112233)"/>
  <rect x="50%" width="50%" height="100%" fill="white" style="opacity:var(--flash,0)"/>
</svg>"#;

async fn open(path: &Path) -> (Rc<Live>, gtk::Window) {
    let art = reactive::load(path).unwrap();
    assert_eq!(art.svg.as_ref(), SVG.as_bytes());
    let feed = Live::new(art);
    let view = feed.view();
    let window = gtk::Window::builder().child(&view).build();
    window.fullscreen();
    window.present();
    loaded(&view).await;
    (feed, window)
}

#[test]
#[ignore = "use tests/wayland.sh with a private headless compositor"]
fn same_art_three_producers() {
    let root = private_session();
    gtk::init().unwrap();
    let path = root.join("probe.reactive.svg");
    let json = path.with_extension("json");
    fs::write(&path, SVG).unwrap();
    let mut cable = serde_json::json!({"version":1,"mappings":{"ink":{"source":"cpu",
        "map":{"kind":"color_ramp","stops":[{"at":0,"value":"#ff0000"},{"at":1,"value":"#00ff00"}]}}}});
    let readings = Samples {
        cpu: Some(0.),
        battery_charge: Some(100.),
        ..Samples::default()
    };
    glib::MainContext::default().block_on(async {
        fs::write(&json, cable.to_string()).unwrap();
        let (cpu, window) = open(&path).await;
        assert!(cpu.update(&readings));
        screenshot("HEADLESS-1", "from-cpu").await;
        cable["mappings"]["ink"]["source"] = "battery".into();
        fs::write(&json, cable.to_string()).unwrap();
        assert!(!cpu.update(&readings));
        screenshot("HEADLESS-1", "held").await;
        window.destroy();

        let (battery, window) = open(&path).await;
        assert!(battery.update(&readings));
        screenshot("HEADLESS-1", "from-battery").await;
        window.destroy();

        fs::remove_file(json).unwrap();
        let (external, window) = open(&path).await;
        let ink = root.join("run/wallpaper/probe/v1/data/ink.json");
        fs::write(&ink, r##""#0000ff""##).unwrap();
        assert!(external.update(&readings));
        screenshot("HEADLESS-1", "published").await;
        window.destroy();
        fs::remove_file(ink).unwrap();
    });
}

#[test]
#[ignore = "use tests/wayland.sh with a private headless compositor"]
fn bound_event_paints_for_its_tick_only() {
    let root = private_session();
    gtk::init().unwrap();
    let path = root.join("event.reactive.svg");
    fs::write(&path, SVG).unwrap();
    fs::write(
        path.with_extension("json"),
        r#"{"version":1,"mappings":{"flash":{"event":"plug"}}}"#,
    )
    .unwrap();
    let plug = Samples {
        events: [Event::Plug].into(),
        ..Samples::default()
    };
    glib::MainContext::default().block_on(async {
        let (feed, window) = open(&path).await;
        screenshot("HEADLESS-1", "before-plug").await;
        assert!(feed.update(&plug));
        screenshot("HEADLESS-1", "plug").await;
        assert!(feed.update(&Samples::default()));
        screenshot("HEADLESS-1", "after-plug").await;
        window.destroy();
    });
}
