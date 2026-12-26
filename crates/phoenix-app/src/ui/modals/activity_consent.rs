use std::cell::RefCell;
use std::rc::{Rc, Weak};

use futures::channel::oneshot;
use gpui::{AnyElement, Context, FontWeight, IntoElement, SharedString, div, img, prelude::*};
use phoenix_modals_ui::app_install::{Auth, WIDTH, scope_text, shield_text};
use phoenix_theme::{c, generated::idx, tok, z};
use phoenix_ui_kit::controls::{BtnKind, button};

use crate::actions::{Modal, close_modal, with_modal};
use crate::app::PhoenixApp;

type Slot = RefCell<Option<oneshot::Sender<bool>>>;

pub struct Consent {
    name: SharedString,
    icon: Option<SharedString>,
    scopes: Vec<String>,
    decision: Rc<Slot>,
}

pub fn open(auth: Auth, scopes: Vec<String>) -> oneshot::Receiver<bool> {
    let (sender, receiver) = oneshot::channel();
    let state = Consent { name: auth.name, icon: auth.icon, scopes, decision: Rc::new(RefCell::new(Some(sender))) };
    super::simple(state, render).exposed().open(None);
    receiver
}

fn current<R>(f: impl FnOnce(&Consent) -> R) -> Option<R> {
    with_modal(|m| match m {
        Some(Modal::View(v)) => v.state()?.downcast_ref::<Consent>().map(f),
        _ => None,
    })
}

pub fn close() {
    if current(|_| ()).is_some() {
        close_modal();
    }
}

#[cfg(test)]
pub fn shown() -> Option<(SharedString, Vec<String>)> {
    current(|s| (s.name.clone(), s.scopes.clone()))
}

#[cfg(test)]
pub fn decide(allow: bool) -> bool {
    let Some(decision) = current(|s| Rc::downgrade(&s.decision)) else { return false };
    answer(&decision, allow);
    close();
    true
}

fn answer(decision: &Weak<Slot>, allow: bool) {
    if let Some(sender) = decision.upgrade().and_then(|slot| slot.borrow_mut().take()) {
        let _ = sender.send(allow);
    }
}

fn text(t: impl Into<SharedString>, size: f32, line: f32, weight: FontWeight, color: usize) -> gpui::Div {
    div().text_size(z(size)).line_height(z(line)).font_weight(weight).text_color(c(tok(color))).child(t.into())
}

fn render(_: &PhoenixApp, s: &Consent, cx: &mut Context<PhoenixApp>) -> AnyElement {
    let choose = |id: &'static str, label: SharedString, kind: BtnKind, allow: bool, cx: &mut Context<PhoenixApp>| {
        let decision = Rc::downgrade(&s.decision);
        button(id, label, kind).debug_selector(move || id.into()).flex_1().on_click(cx.listener(move |_, _, _, cx| {
            answer(&decision, allow);
            close();
            cx.notify();
        }))
    };
    let footer = div()
        .flex_1()
        .flex()
        .gap(z(8.))
        .child(choose("activity-consent-deny", crate::t!("a11y.perm_deny"), BtnKind::Secondary, false, cx))
        .child(choose("activity-consent-allow", crate::t!("oauth.authorize"), BtnKind::Primary, true, cx));
    let asked: Vec<&str> = s.scopes.iter().map(String::as_str).collect();
    let rows = s.scopes.iter().map(|scope| {
        div()
            .flex()
            .mt(z(12.))
            .child(gpui::svg().path(phoenix_theme::icons::path("circle-check")).size(z(20.)).mr(z(12.)).flex_none().text_color(c(tok(idx::TEXT_MUTED))))
            .child(div().flex_1().child(text(scope_text(scope, &asked), 16., 20., FontWeight::NORMAL, idx::TEXT_DEFAULT)))
    });
    let icon = div().size(z(64.)).flex_none().rounded_full().overflow_hidden().child(match &s.icon {
        Some(url) => img(url.clone()).size_full().rounded_full().into_any_element(),
        None => div().size_full().bg(c(tok(idx::BACKGROUND_BASE_LOWER))).into_any_element(),
    });
    let body = div()
        .flex()
        .flex_col()
        .items_center()
        .gap(z(8.))
        .child(icon)
        .child(text(s.name.clone(), 20., 24., FontWeight::SEMIBOLD, idx::TEXT_STRONG))
        .child(text(crate::t!("oauth.header_account"), 16., 20., FontWeight::NORMAL, idx::TEXT_DEFAULT))
        .child(
            div()
                .id("activity-consent-scopes")
                .w_full()
                .max_h(z(260.))
                .overflow_y_scroll()
                .child(text(crate::t!("oauth.scopes_title", app = s.name.clone()), 12., 16., FontWeight::MEDIUM, idx::TEXT_DEFAULT))
                .children(rows),
        )
        .child(text(shield_text(&s.scopes), 12., 16., FontWeight::NORMAL, idx::TEXT_MUTED));
    let decision = Rc::downgrade(&s.decision);
    let owner = cx.entity();
    let dismiss: phoenix_ui_kit::modal::Action = Rc::new(move |_, cx| {
        answer(&decision, false);
        owner.update(cx, |_, cx| {
            close();
            cx.notify();
        });
    });
    super::card_with(WIDTH, SharedString::default(), None, body.into_any_element(), Some(footer.into_any_element()), dismiss)
}
