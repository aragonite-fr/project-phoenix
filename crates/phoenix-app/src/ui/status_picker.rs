use gpui::{AnyElement, Context, Window, prelude::*};
use gpui_component::input::{InputEvent, InputState};

pub use phoenix_profile_ui::{status_picker::*, status_view::{StatusViewHost, render}};

use crate::{app::PhoenixApp, model::Presence};

impl PhoenixApp {
    pub fn toggle_status_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let open = !self.people.status_picker;
        self.people.close_overlays();
        if open {
            let cur = self.people.custom_status.clone().unwrap_or_default();
            let input = cx.new(|cx| InputState::new(window, cx).placeholder(crate::t!("status.custom_placeholder")).default_value(cur));
            let sub = cx.subscribe_in(&input, window, |this, input, ev: &InputEvent, _, cx| {
                if let InputEvent::PressEnter { .. } = ev {
                    let t = input.read(cx).value().trim().to_owned();
                    this.set_custom_status((!t.is_empty()).then_some(t), cx);
                    this.people.close_overlays();
                }
            });
            self.people.custom_input = Some(input);
            self.people.custom_sub = Some(sub);
            self.people.status_picker = true;
            let me = self.me.id;
            if !self.people.profiles.contains_key(&me) {
                let fut = self.backend.user_profile(me, None);
                cx.spawn(async move |this, cx| {
                    let Ok(p) = fut.await else { return };
                    let _ = this.update(cx, |a, cx| {
                        a.people.profiles.insert(me, p);
                        cx.notify();
                    });
                })
                .detach();
            }
        }
        cx.notify();
    }

    pub fn set_custom_status(&mut self, text: Option<String>, cx: &mut Context<Self>) {
        self.people.custom_status = text.clone().map(Into::into);
        cx.background_spawn(self.backend.set_status(self.presence, text)).detach();
        cx.notify();
    }
}

impl StatusHost for PhoenixApp {
    fn set_own_status(&mut self, p: Presence, cx: &mut Context<Self>) {
        self.presence = p;
        let custom = self.people.custom_status.as_ref().map(|s| s.to_string());
        cx.background_spawn(self.backend.set_status(p, custom)).detach();
        self.people.close_overlays();
        cx.notify();
    }

    fn close_overlays(&mut self) {
        self.people.close_overlays();
    }

    fn switch_account(&mut self, id: u64, cx: &mut Context<Self>) {
        PhoenixApp::switch_account(self, id, cx)
    }

    fn open_switch_accounts(&mut self, cx: &mut Context<Self>) {
        PhoenixApp::open_switch_accounts(self, cx)
    }

    fn account_targets(&self) -> Vec<crate::model::User> {
        crate::demo_account::targets(self.me.id.0, &self.backend)
    }

    fn demo_account_id() -> u64 {
        crate::demo_account::ID
    }

    fn demo_badge_shown() -> bool {
        crate::demo_account::shown()
    }

    fn demo_badge() -> gpui::Div {
        crate::demo_account::badge()
    }
}

impl StatusViewHost for PhoenixApp {
    fn open_profile_settings(&mut self, cx: &mut Context<Self>) {
        crate::ui::settings::open(self, cx);
        if let Some(s) = self.settings.as_mut() {
            s.page = crate::ui::settings::Page::Profiles;
        }
    }

    fn open_status_badges(&mut self, cx: &mut Context<Self>) {
        self.stub(&crate::t!("status.badges"), cx)
    }

    fn own_activity_card(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let me = self.me.id;
        crate::ui::voice_row::stream_activity_card(self, me, cx.entity(), cx).or_else(|| crate::ui::voice_row::voice_activity_card(self, me, cx.entity()))
    }
}
