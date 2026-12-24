use gtk::{gio, glib, prelude::*};
use std::{path::PathBuf, process::Command, time::Duration};
use webkit6::{WebView, prelude::*};

pub(super) async fn wait_js(view: &WebView, expression: &str) {
    let deadline = std::time::Instant::now() + Duration::from_secs(8);
    loop {
        if view
            .evaluate_javascript_future(expression, None, None)
            .await
            .is_ok_and(|v| v.to_boolean())
        {
            return;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "WebKit condition timed out: {expression}"
        );
        glib::timeout_future(Duration::from_millis(50)).await;
    }
}

pub(super) async fn views(app: &gtk::Application, count: usize) -> Vec<WebView> {
    for _ in 0..100 {
        let windows = app.windows();
        if windows.len() == count {
            return windows
                .iter()
                .map(|w| w.child().unwrap().downcast::<WebView>().unwrap())
                .collect();
        }
        glib::timeout_future(Duration::from_millis(50)).await;
    }
    unreachable!("monitor count did not become {count}")
}

pub(super) fn sway(args: &[&str]) {
    let out = Command::new("swaymsg").args(args).output().unwrap();
    assert!(out.status.success(), "{out:?}");
}

pub(super) fn private_session() -> PathBuf {
    let root = PathBuf::from(std::env::var_os("WALLPAPER_TEST_DIR").unwrap());
    assert_eq!(
        PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR").unwrap()),
        root.join("run")
    );
    assert!(PathBuf::from(std::env::var_os("SWAYSOCK").unwrap()).starts_with(root.join("run")));
    root
}

pub(super) fn application() -> gtk::Application {
    gtk::init().unwrap();
    let app = gtk::Application::builder()
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .build();
    app.register(gio::Cancellable::NONE).unwrap();
    app
}
