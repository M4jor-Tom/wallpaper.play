//! The GTK shell: one WebKit view per monitor on the Wayland background layer,
//! kept in step with the monitors as they come and go.

use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
};

use crate::{page::Content, plan::Plan};
use gtk::{gdk, gio, prelude::*};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};

use webkit6::prelude::WebViewExt;

type Surfaces = BTreeMap<gdk::Monitor, gtk::ApplicationWindow>;

/// Cover every monitor, now and after every hotplug.
pub fn cover_monitors(app: &gtk::Application, content: Content) {
    #[expect(
        clippy::expect_used,
        reason = "GTK opens the display before it emits `activate`"
    )]
    let monitors = gdk::Display::default()
        .expect("`activate` runs with a display")
        .monitors();
    // GTK quits when the last window closes, which would end us during a
    // transient zero-monitor state: every output asleep, or a lone monitor
    // unplugged. Never released: only a signal ends this process.
    std::mem::forget(app.hold());

    let (app, surfaces) = (app.clone(), RefCell::default());
    let resync = move |monitors: &gio::ListModel| {
        sync(&app, monitors, &content, &mut surfaces.borrow_mut());
    };
    resync(&monitors);
    monitors.connect_items_changed(move |monitors, _, _, _| resync(monitors));
}

fn sync(
    app: &gtk::Application,
    monitors: &gio::ListModel,
    content: &Content,
    surfaces: &mut Surfaces,
) {
    // A monitor's identity survives connector discovery and list reordering.
    let live: BTreeSet<_> = monitors.iter::<gdk::Monitor>().flatten().collect();
    let plan = Plan::between(&live, &surfaces.keys().cloned().collect());
    for monitor in plan.drop {
        if let Some(window) = surfaces.remove(&monitor) {
            window.destroy();
        }
    }
    for monitor in plan.add {
        let window = surface(app, &monitor, content);
        surfaces.insert(monitor, window);
    }
}

fn surface(
    app: &gtk::Application,
    monitor: &gdk::Monitor,
    content: &Content,
) -> gtk::ApplicationWindow {
    let view = content.view();
    view.set_can_target(false);
    view.connect_web_process_terminated(|_, reason| {
        eprintln!("WebKit web process terminated: {reason:?}");
        std::process::exit(1); // Let Restart=on-failure rebuild all surfaces.
    });

    let window = gtk::ApplicationWindow::builder()
        .application(app)
        .child(&view)
        .build();
    window.init_layer_shell();
    window.set_monitor(Some(monitor));
    window.set_layer(Layer::Background);
    // Anchoring all four edges is what stretches the surface over the output.
    for edge in [Edge::Left, Edge::Right, Edge::Top, Edge::Bottom] {
        window.set_anchor(edge, true);
    }
    // -1: ignore other surfaces' exclusive zones, so a bar does not shrink us.
    window.set_exclusive_zone(-1);
    window.set_keyboard_mode(KeyboardMode::None);
    window.present();
    window
}
