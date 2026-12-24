//! One SVG snapshot and one user stylesheet shared by every monitor.
#[cfg(test)]
mod wayland;

use super::{Artwork, stylesheet};
use gtk::{glib, prelude::*};
use std::{cell::RefCell, rc::Rc};
use wallpaper_bind::{Sampler, Samples};
use webkit6::{
    NavigationPolicyDecision, NetworkSession, PolicyDecisionType, Settings,
    UserContentInjectedFrames, UserContentManager, UserStyleLevel, UserStyleSheet, WebView,
    prelude::*,
};

pub struct Live {
    art: Artwork,
    manager: UserContentManager,
    sheet: RefCell<Option<(String, UserStyleSheet)>>,
    inputs: RefCell<Option<super::inputs::Inputs>>,
}

fn sample(feed: &Rc<Live>) {
    let live = Rc::downgrade(feed);
    let mut sampler = Sampler::default();
    glib::timeout_add_seconds_local(1, move || {
        let Some(live) = live.upgrade() else {
            return glib::ControlFlow::Break;
        };
        if let Err(e) = live.update(&sampler.sample()) {
            eprintln!("wallpaper update: {e}");
        }
        glib::ControlFlow::Continue
    });
}

impl Live {
    fn new(mut art: Artwork) -> Rc<Self> {
        let inputs = art.inputs.take();
        Rc::new(Self {
            art,
            manager: UserContentManager::new(),
            sheet: RefCell::default(),
            inputs: RefCell::new(inputs),
        })
    }

    pub fn start(art: Artwork) -> Rc<Self> {
        let feed = Self::new(art);
        sample(&feed);
        feed
    }

    fn update(&self, samples: &Samples) -> Result<bool, String> {
        let mut inputs = self.inputs.borrow_mut();
        let values = inputs
            .as_mut()
            .map(super::inputs::Inputs::sample)
            .unwrap_or_default();
        let css = stylesheet(&self.art.bindings, &values, samples)?;
        let changed = self.install(css);
        if let Some(state) = inputs.as_mut() {
            state.ack();
        }
        Ok(changed)
    }

    fn install(&self, css: String) -> bool {
        let mut current = self.sheet.borrow_mut();
        if current.as_ref().map_or("", |(text, _)| text) == css {
            return false;
        }
        let old = current.take();
        if !css.is_empty() {
            let sheet = UserStyleSheet::new(
                &css,
                UserContentInjectedFrames::TopFrame,
                UserStyleLevel::User,
                &[],
                &[],
            );
            self.manager.add_style_sheet(&sheet);
            *current = Some((css, sheet));
        }
        if let Some((_, sheet)) = old {
            self.manager.remove_style_sheet(&sheet);
        }
        true
    }

    pub fn view(&self) -> WebView {
        let settings = Settings::builder()
            .enable_javascript(false)
            .enable_javascript_markup(false)
            .enable_media(false)
            .allow_file_access_from_file_urls(false)
            .allow_universal_access_from_file_urls(false)
            .build();
        let session = NetworkSession::new_ephemeral();
        session.connect_download_started(|_, download| download.cancel());
        let view = WebView::builder()
            .settings(&settings)
            .network_session(&session)
            .user_content_manager(&self.manager)
            .default_content_security_policy("default-src 'none'; script-src 'none'; style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'")
            .build();
        restrict(&view);
        view.load_bytes(&self.art.svg, Some("image/svg+xml"), Some("UTF-8"), None);
        view
    }
}

fn restrict(view: &WebView) {
    view.set_can_target(false);
    view.connect_permission_request(|_, request| {
        request.deny();
        true
    });
    let initial = std::cell::Cell::new(true);
    view.connect_decide_policy(move |_, decision, kind| {
        // load_bytes has no file origin. Only the initial blank URI is needed.
        let allowed = match kind {
            PolicyDecisionType::Response => true,
            PolicyDecisionType::NavigationAction => {
                decision
                    .downcast_ref::<NavigationPolicyDecision>()
                    .and_then(NavigationPolicyDecision::navigation_action)
                    .and_then(|action| action.request())
                    .and_then(|request| request.uri())
                    .as_deref()
                    == Some("about:blank")
                    && initial.replace(false)
            }
            _ => false,
        };
        if !allowed {
            decision.ignore();
        }
        !allowed
    });
}
