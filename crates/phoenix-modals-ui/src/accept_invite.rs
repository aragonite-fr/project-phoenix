use phoenix_ui_kit::a11y::A11yExt as _;
use gpui::{AnyElement, Context, FontWeight, IntoElement, ParentElement, SharedString, Styled, div, img, prelude::*};

use phoenix_backend::types::home::{InviteKind, InvitePreview};
use phoenix_host::AppHost;
use phoenix_i18n::t;
use phoenix_model::ImageRef;
use phoenix_theme::{c, generated::idx, tok, z};
use phoenix_ui_kit::{
    controls::{BtnKind, button},
    guild_icon::guild_icon,
    modal::frame,
    spinner::spinner,
};

use crate::card::{card, close_action};

pub trait AcceptInviteHost: AppHost {
    fn accept_invite(&mut self, cx: &mut Context<Self>);
}

pub struct State {
    pub code: String,
    pub invite: Option<Result<InvitePreview, ()>>,
    pub busy: bool,
    pub error: Option<SharedString>,
}

fn text(size: f32, lh: f32, weight: FontWeight, col: usize, s: impl Into<SharedString>) -> gpui::Div {
    div().text_size(z(size)).line_height(z(lh)).font_weight(weight).text_color(c(tok(col))).child(s.into())
}

fn icon(p: &InvitePreview) -> AnyElement {
    let src = match p.kind {
        InviteKind::Guild => p.guild_icon.as_ref(),
        _ => p.channel_icon.as_ref().or(p.inviter_avatar.as_ref()),
    };
    match src {
        Some(ImageRef::Url(u)) => img(gpui::ImageSource::from(u.clone())).size(z(64.)).rounded(z(16.)).flex_none().into_any_element(),
        _ => guild_icon(None, &p.guild_name, 64.),
    }
}

fn pill(dot: usize, label: SharedString) -> gpui::Div {
    div()
        .flex()
        .items_center()
        .child(div().size(z(10.)).mr(z(4.)).rounded_full().bg(c(tok(dot))))
        .child(text(16., 20., FontWeight::NORMAL, idx::TEXT_DEFAULT, label).whitespace_nowrap())
}

fn counts(p: &InvitePreview) -> gpui::Div {
    div()
        .flex()
        .justify_center()
        .when(p.online > 0, |d| {
            d.child(pill(idx::ICON_FEEDBACK_POSITIVE, t!("invite.online", n = p.online)).mr(z(16.)))
        })
        .child(pill(idx::TEXT_DEFAULT, t!("invite.members", n = p.members)))
}

fn name(p: &InvitePreview) -> SharedString {
    match p.kind {
        InviteKind::Guild => p.guild_name.clone(),
        _ => p.channel_name.clone().filter(|n| !n.is_empty()).or_else(|| p.inviter.clone()).unwrap_or_default(),
    }
}

fn lead(p: &InvitePreview) -> SharedString {
    let unnamed_group = p.kind == InviteKind::GroupDm && p.channel_name.as_ref().is_none_or(|n| n.is_empty());
    match &p.inviter {
        _ if unnamed_group => t!("invite.accept.invited_group"),
        Some(i) => t!("invite.invited_you", i = i),
        None => t!("invite.accept.invited_to_join"),
    }
}

fn invalid<H: AcceptInviteHost>(cx: &mut Context<H>) -> AnyElement {
    let close = close_action(cx);
    let footer = button("accept-invite-got-it", t!("invite.accept.got_it"), BtnKind::Primary).on_click(move |_, w, cx| close(w, cx));
    card(
        440.,
        t!("invite.accept.invalid"),
        Some(t!("invite.accept.invalid_sub")),
        div().into_any_element(),
        Some(footer.into_any_element()),
        cx,
    )
}

fn root<H: AcceptInviteHost>(body: gpui::Div, cx: &mut Context<H>) -> AnyElement {
    let el = div()
        .relative()
        .w(z(440.))
        .rounded(z(12.))
        .bg(c(tok(idx::BACKGROUND_SURFACE_HIGH)))
        .border_1()
        .border_color(c(tok(idx::BORDER_SUBTLE)))
        .shadow(vec![gpui::BoxShadow {
            color: gpui::hsla(0., 0., 0., 0.24),
            offset: gpui::point(z(0.), z(12.)),
            blur_radius: z(24.),
            spread_radius: z(0.),
            inset: false,
        }])
        .child(body);
    frame("accept-invite-backdrop", close_action(cx), el)
}

pub fn render<H: AcceptInviteHost>(app: &H, s: &State, cx: &mut Context<H>) -> AnyElement {
    let p = match &s.invite {
        None => return root(div().h(z(200.)).flex().items_center().justify_center().child(spinner()), cx),
        Some(Err(())) => return invalid(cx),
        Some(Ok(p)) => p,
    };
    let me = app.me().display_name.clone();
    let me = if me.is_empty() { app.me().name.clone() } else { me };
    let header = div()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(z(8.))
        .w_full()
        .child(icon(p))
        .child(text(16., 20., FontWeight::NORMAL, idx::TEXT_DEFAULT, lead(p)))
        .child(text(24., 30., FontWeight::SEMIBOLD, idx::TEXT_STRONG, name(p)).flex().items_center().justify_center().text_center())
        .when(p.kind == InviteKind::Guild, |d| d.child(counts(p)))
        .when_some(s.error.clone(), |d, e| d.child(text(14., 18., FontWeight::NORMAL, idx::TEXT_FEEDBACK_CRITICAL, e)));
    let label = if p.kind == InviteKind::Guild { t!("invite.accept.accept_as", name = me) } else { t!("invite.accept.accept") };
    let actions = div()
        .flex()
        .flex_col()
        .items_center()
        .gap(z(8.))
        .w_full()
        .child(
            button("accept-invite-accept", if s.busy { t!("invite.joining") } else { label }, BtnKind::Primary)
                .w_full()
                .on_click(cx.listener(|a, _, _, cx| a.accept_invite(cx))),
        )
        .child(
            div()
                .id("accept-invite-no-thanks")
                .cursor_pointer()
                .px(z(8.))
                .py(z(2.))
                .text_size(z(14.))
                .line_height(z(18.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(c(tok(idx::TEXT_MUTED)))
                .hover(|d| d.text_color(c(tok(idx::TEXT_DEFAULT))).underline())
                .child(t!("invite.accept.no_thanks"))
                .a11y_button(|| t!("invite.accept.no_thanks"))
                .on_click(cx.listener(|a, _, _, cx| a.close_modal(cx))),
        );
    root(div().p(z(24.)).flex().flex_col().gap(z(24.)).child(header).child(actions), cx)
}
