//! Positive and negative controls for the same fixed SVG. Never load a selected file here.
use super::*;
use gtk::gio;
use std::fs;

fn markers(base: &str) -> String {
    let path = private_session().join("white.svg");
    fs::write(&path, r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><rect width="10" height="10" fill="white"/></svg>"#).unwrap();
    let file = gio::File::for_path(path).uri();
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 40 10" preserveAspectRatio="none"
        onload="document.getElementById('event').setAttribute('fill','white')">
        <rect width="40" height="10" fill="black"/>
        <rect id="script" width="10" height="10" fill="black"/>
        <rect id="event" x="10" width="10" height="10" fill="black"/>
        <script>document.getElementById('script').setAttribute('fill','white')</script>
        <image x="20" width="10" height="10" href="{file}"/>
        <image x="30" width="10" height="10" href="data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' width='10' height='10'%3E%3Crect width='10' height='10' fill='white'/%3E%3C/svg%3E"/>
        <image width="1" height="1" href="{base}/image.svg"/>
        <style>@import url('{base}/import.css');</style>
    </svg>"#
    )
}

async fn probe(mode: &str, port: u16) {
    let base = format!("http://127.0.0.1:{port}/{mode}");
    let svg = glib::Bytes::from_owned(markers(&base).into_bytes());
    let view = if mode == "control" {
        let settings = Settings::builder()
            .allow_file_access_from_file_urls(true)
            .build();
        let view = WebView::builder().settings(&settings).build();
        view.load_bytes(&svg, Some("image/svg+xml"), Some("UTF-8"), Some("file:///"));
        view
    } else {
        Live::new(Artwork {
            svg,
            mappings: mappings::Mappings::new(),
            inputs: None,
        })
        .view()
    };
    let window = gtk::Window::builder().child(&view).build();
    window.fullscreen();
    window.present();
    loaded(&view).await;
    screenshot("HEADLESS-1", mode).await;
    view.load_uri(&format!("{base}/navigate"));
    loaded(&view).await;
    window.destroy();
}

#[test]
#[ignore = "use tests/wayland.sh with a private headless compositor"]
fn blocks_external_content() {
    private_session();
    gtk::init().unwrap();
    let port = std::env::var("TEST_HTTP_PORT").unwrap().parse().unwrap();
    for mode in ["control", "restricted"] {
        glib::MainContext::default().block_on(probe(mode, port));
    }
}
