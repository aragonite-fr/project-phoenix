use phoenix_ui_kit::a11y::A11yExt as _;
use std::rc::Rc;

use gpui::{AnyElement, App, Div, FontWeight, InteractiveElement, IntoElement, ParentElement, RenderOnce, StatefulInteractiveElement, Styled, Window, div};
use phoenix_theme::{c, generated::idx, tok, z};
use phoenix_ui_kit::controls::{self, BtnKind};

use crate::sessions::{self, Session};
use crate::widgets::{cat_header, group, links, session_row, subtitle, text};

type OnLogout = Rc<dyn Fn(&Vec<String>, &mut Window, &mut App)>;
type OnOldHint = Rc<dyn Fn(&mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct Devices {
    current: Option<Session>,
    others: Vec<Session>,
    mfa: bool,
    now: i64,
    on_logout: OnLogout,
    on_old_hint: OnOldHint,
}

impl Devices {
    pub fn new(current: Option<Session>, others: Vec<Session>, mfa: bool, now: i64) -> Self {
        Self { current, others, mfa, now, on_logout: Rc::new(|_, _, _| {}), on_old_hint: Rc::new(|_, _| {}) }
    }

    pub fn on_logout(mut self, f: impl Fn(&Vec<String>, &mut Window, &mut App) + 'static) -> Self {
        self.on_logout = Rc::new(f);
        self
    }

    pub fn on_old_hint(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_old_hint = Rc::new(f);
        self
    }
}

fn session(s: &Session, current: bool, now: i64, on_logout: &OnLogout) -> Div {
    let (os, kind) = sessions::os_label(s.os.as_deref());
    let desc = text(14., 18., FontWeight::NORMAL, idx::TEXT_MUTED, sessions::description(s, current, now)).into_any_element();
    let hash = s.id_hash.clone();
    let logout = (!current).then(|| {
        let f = on_logout.clone();
        div()
            .id(gpui::ElementId::Name(format!("session-logout-{hash}").into()))
            .a11y_button(|| phoenix_i18n::t!("settings.logout"))
            .group("session-logout")
            .ml_auto()
            .flex_none()
            .h(z(26.))
            .cursor_pointer()
            .on_click(move |_, w, cx| f(&vec![hash.clone()], w, cx))
            .child(
                gpui::svg()
                    .path(phoenix_theme::icons::path("close-small"))
                    .size(z(24.))
                    .text_color(c(tok(idx::INTERACTIVE_ICON_DEFAULT)))
                    .group_hover("session-logout", |st| st.text_color(c(tok(idx::INTERACTIVE_ICON_HOVER)))),
            )
            .into_any_element()
    });
    session_row(kind.icon(), false, os, s.platform.clone().filter(|p| !p.is_empty()).map(Into::into), desc, logout)
}

impl RenderOnce for Devices {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let now = self.now;
        let mut body = div().flex().flex_col().gap(z(10.));
        if let Some(s) = self.current.as_ref() {
            body = body.child(group(phoenix_i18n::t!("settings.devices.current"), vec![session(s, true, now, &self.on_logout).into_any_element()]));
        }
        if !self.others.is_empty() || !self.mfa {
            let mut rows: Vec<AnyElement> = self.others.iter().map(|s| session(s, false, now, &self.on_logout).into_any_element()).collect();
            if !self.mfa {
                let hint = links(phoenix_i18n::t!("settings.devices.old_hint_d"), idx::TEXT_MUTED, 14., 18.);
                let f = self.on_old_hint.clone();
                rows.push(
                    session_row("settings/laptop-phone", true, phoenix_i18n::t!("settings.devices.old_hint"), None, hint, None)
                        .id("session-old-hint")
                        .a11y_button(|| phoenix_i18n::t!("settings.devices.old_hint"))
                        .cursor_pointer()
                        .on_click(move |_, w, cx| f(w, cx))
                        .into_any_element(),
                );
            }
            body = body.child(group(phoenix_i18n::t!("settings.devices.others"), rows));
        }
        if !self.others.is_empty() {
            let hashes: Vec<String> = self.others.iter().map(|s| s.id_hash.clone()).collect();
            let f = self.on_logout.clone();
            body = body.child(
                div()
                    .py(z(10.))
                    .flex()
                    .flex_col()
                    .child(text(16., 20., FontWeight::MEDIUM, idx::TEXT_STRONG, phoenix_i18n::t!("settings.devices.logout_all")))
                    .child(div().mt(z(4.)).child(subtitle(phoenix_i18n::t!("settings.devices.logout_all_d"))))
                    .child(
                        div().mt(z(8.)).flex().child(
                            controls::button_sm("session-logout-all", phoenix_i18n::t!("settings.devices.logout_all_btn"), BtnKind::Critical)
                                .on_click(move |_, w, cx| f(&hashes, w, cx)),
                        ),
                    ),
            );
        }
        div()
            .flex()
            .flex_col()
            .child(cat_header(phoenix_i18n::t!("settings.devices.title"), Some(subtitle(phoenix_i18n::t!("settings.devices.subtitle"))), None))
            .child(div().h(z(1.)))
            .child(body)
    }
}
