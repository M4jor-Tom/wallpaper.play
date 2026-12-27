//! Controlled fixture only: never enable instrumentation on user input.
#![expect(clippy::future_not_send, reason = "GTK views stay on the main context")]
use super::*;
use crate::{page::Content, reactive, surface};
use helpers::{application, private_session, sway, views, wait_js};
use std::{path::Path, process::Command, time::Duration};

mod helpers;
mod isolation;

fn sample(charge: Option<f64>) -> Samples {
    Samples {
        battery_charge: charge,
        ram: Some(100.),
        ..Samples::default()
    }
}

async fn pause() {
    glib::timeout_future(Duration::from_millis(450)).await;
}

async fn screenshot(output: &str, label: &str) {
    pause().await;
    assert!(
        Command::new("grim")
            .args(["-o", output, "-t", "ppm"])
            .arg(private_session().join(label))
            .status()
            .unwrap()
            .success()
    );
}

async fn loaded(view: &WebView) {
    for _ in 0..20 {
        pause().await;
        if !view.is_loading() {
            return;
        }
    }
    unreachable!("WebKit did not finish loading");
}

fn connector(view: &WebView) -> glib::GString {
    let window = view
        .root()
        .unwrap()
        .downcast::<gtk::ApplicationWindow>()
        .unwrap();
    gtk4_layer_shell::LayerShell::monitor(&window)
        .unwrap()
        .connector()
        .unwrap()
}

async fn paint(app: &gtk::Application, feed: &Live) {
    let first = views(app, 1).await.remove(0);
    assert!(!first.can_target());
    let settings = WebViewExt::settings(&first).unwrap();
    assert!(!settings.enables_javascript());
    assert!(!settings.enables_javascript_markup());
    loaded(&first).await;
    assert!(feed.update(&sample(Some(0.))).unwrap());
    screenshot("HEADLESS-1", "empty").await;
    assert!(feed.update(&sample(Some(100.))).unwrap());
    screenshot("HEADLESS-1", "full").await;
    assert!(!feed.update(&sample(Some(100.))).unwrap());
    // Only the controlled fixture gets host instrumentation, after the pixel checks.
    settings.set_enable_javascript(true);
    wait_js(&first, WATCH).await;
    sway(&["create_output"]);
    let displays = views(app, 2).await;
    let second = displays.iter().find(|v| **v != first).unwrap();
    loaded(second).await;
    let output = connector(second);
    screenshot(&output, "steady").await;
    assert!(feed.update(&sample(None)).unwrap());
    screenshot(&output, "fallback").await;
    assert!(feed.update(&Samples::default()).unwrap());
    WebViewExt::settings(second)
        .unwrap()
        .set_enable_javascript(true);
    wait_js(
        second,
        "getComputedStyle(document.querySelector('#glow stop')).stopColor==='rgb(94, 234, 212)'",
    )
    .await;
    assert!(feed.update(&sample(Some(100.))).unwrap());
    wait_js(second, GREEN).await;
    wait_js(&first, GREEN).await;
    sway(&["output", &output, "disable"]);
    assert_eq!(views(app, 1).await.remove(0), first);
    clocks(&first, feed).await;
}

const GREEN: &str =
    "getComputedStyle(document.querySelector('#glow stop')).stopColor==='rgb(0, 255, 0)'";
const WATCH: &str = r"(() => {
    const nodes = ['light','haze','mist'].map(id=>document.getElementById(id));
    const clocks = nodes.map(n=>n.getAnimations()[0]);
    if (!clocks.every((c,i)=>c?.playState==='running' && c.effect.getTiming().duration===[47000,61000,83000][i])) return false;
    const origins = clocks.map(c=>c.currentTime-document.timeline.currentTime);
    const start = document.timeline.currentTime;
    window.sameClocks = ms => document.timeline.currentTime-start>=ms && clocks.every((c,i)=>nodes[i].isConnected && nodes[i].getAnimations()[0]===c &&
        c.playState==='running' && Math.abs(c.currentTime-document.timeline.currentTime-origins[i])<40);
    return true;
})()";

async fn clocks(view: &WebView, feed: &Live) {
    wait_js(view, "window.sameClocks?.(0)").await;
    view.load_uri("about:blank");
    loaded(view).await;
    wait_js(view, "window.sameClocks?.(300)").await;
    let ticks = if std::env::var_os("LONG_RUN").is_some() {
        87
    } else {
        3
    };
    for tick in 0..ticks {
        let level = if tick % 2 == 0 { 50. } else { 100. };
        feed.update(&sample(Some(level))).unwrap();
        glib::timeout_future(Duration::from_secs(1)).await;
        let color = if tick % 2 == 0 {
            "getComputedStyle(document.querySelector('#glow stop')).stopColor==='rgb(128, 128, 0)'"
        } else {
            GREEN
        };
        let elapsed = (tick + 1) * 1000 - 200;
        wait_js(view, &format!("window.sameClocks?.({elapsed}) && {color}")).await;
    }
    let replace = "const n=document.getElementById('light');n.replaceWith(n.cloneNode(true));!window.sameClocks(0)";
    let reset = view
        .evaluate_javascript_future(replace, None, None)
        .await
        .unwrap();
    assert!(reset.to_boolean());
}

#[test]
#[ignore = "tests/wayland.sh checks that a dead WebKit process exits with status 1"]
fn web_process_death_fails_the_player() {
    private_session();
    let app = application();
    let html = crate::page::html(Path::new("tests/aurora.reactive.svg"));
    surface::cover_monitors(&app, Content::File(html));
    glib::MainContext::default().block_on(async {
        let plain = views(&app, 1).await.remove(0);
        assert!(!plain.can_target());
        loaded(&plain).await;
        plain.terminate_web_process();
        glib::timeout_future(Duration::from_secs(5)).await;
        unreachable!("player stayed up with a dead web process");
    });
}

#[test]
#[ignore = "use tests/wayland.sh with a private headless compositor"]
fn changes_css_without_reloading() {
    private_session();
    let app = application();
    let art = reactive::load(Path::new("tests/aurora.reactive.svg")).unwrap();
    let live = Live::new(art);
    surface::cover_monitors(&app, Content::Reactive(live.clone()));
    glib::MainContext::default().block_on(paint(&app, &live));
}
