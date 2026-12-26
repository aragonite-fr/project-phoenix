use phoenix_ui_kit::a11y::A11yExt as _;
use gpui::{AnyElement, Context, Entity, FontWeight, IntoElement, ParentElement, SharedString, Styled, div, prelude::*};
use gpui_component::input::InputState;

use phoenix_i18n::t;
use phoenix_model::Id;
use phoenix_theme::{c, generated::idx, icons, tok, z};
use phoenix_ui_kit::{
    avatar::{avatar, avatar_with_status},
    blob_mask,
    controls::{BtnKind, button},
    icon::icon,
    scrollbar,
};

use crate::{
    card::{card, input_box},
    host::ModalsHost,
};

pub trait ForwardHost: ModalsHost {
    fn with_forward(f: &mut dyn FnMut(&mut Forward));
    fn forward_destinations(&self, query: &str, favorites: bool) -> Vec<(Id, SharedString, Option<SharedString>)>;
    fn is_group_dm(&self, channel: Id) -> bool;
    fn forward_channel(&self, id: Id) -> Option<&phoenix_model::Channel> {
        self.channel(id)
    }
    fn add_forward_favorites(&mut self, cx: &mut Context<Self>);
    fn send_forward(&mut self, cx: &mut Context<Self>);
}

pub const MAX_DESTINATIONS: usize = 5;
pub const MAX_FAVORITES: usize = 20;

pub struct Forward {
    pub channel: Id,
    pub msg: Id,
    pub search: Option<Entity<InputState>>,
    pub comment: Option<Entity<InputState>>,
    pub picked: Vec<Id>,
    pub sending: bool,
    pub favorites: bool,
}

impl Forward {
    pub fn new(channel: Id, msg: Id) -> Self {
        Self { channel, msg, search: None, comment: None, picked: Vec::new(), sending: false, favorites: false }
    }

    pub fn favorites() -> Self {
        Self { favorites: true, ..Self::new(Id(0), Id(0)) }
    }

    pub fn max(&self) -> usize {
        if self.favorites { MAX_FAVORITES } else { MAX_DESTINATIONS }
    }
}

pub fn toggle(picked: &mut Vec<Id>, id: Id) {
    toggle_max(picked, id, MAX_DESTINATIONS);
}

pub fn toggle_max(picked: &mut Vec<Id>, id: Id, max: usize) {
    if let Some(i) = picked.iter().position(|x| *x == id) {
        picked.remove(i);
    } else if picked.len() < max {
        picked.push(id);
    }
}

fn guild_channel_icon<H: ForwardHost>(app: &H, ch: &phoenix_model::Channel) -> AnyElement {
    let guild = ch.guild.and_then(|g| app.guilds().iter().find(|x| x.id == g));
    let face: AnyElement = match guild.map(|g| &g.icon) {
        Some(phoenix_model::ImageRef::Url(u)) => gpui::img(u.clone()).size(z(24.)).rounded(z(8.)).flex_none().into_any_element(),
        _ => {
            let acr = guild.map(|g| g.acronym.to_string()).unwrap_or_default();
            let size = [13., 11., 10., 10., 10., 10., 10.][acr.chars().count().saturating_sub(1).min(6)];
            div()
                .size(z(24.))
                .rounded(z(8.))
                .bg(c(tok(idx::BACKGROUND_MOD_STRONG)))
                .text_color(c(tok(idx::TEXT_DEFAULT)))
                .font_weight(FontWeight::MEDIUM)
                .text_size(z(size))
                .line_height(gpui::relative(1.2))
                .whitespace_nowrap()
                .flex()
                .items_center()
                .justify_center()
                .child(acr)
                .into_any_element()
        }
    };
    div()
        .relative()
        .w(z(32.))
        .h(z(29.))
        .child(blob_mask::cut(face, [blob_mask::channel_type_hole(24.)]))
        .child(
            div()
                .absolute()
                .left(z(12.))
                .top(z(9.))
                .p(z(4.))
                .rounded_full()
                .bg(c(tok(idx::BACKGROUND_MOD_STRONG)))
                .child(icon(H::channel_kind_icon(ch.kind), 12., c(tok(idx::TEXT_SUBTLE)))),
        )
        .into_any_element()
}

fn share_row<H: ForwardHost>(app: &H, id: Id, label: SharedString, sub: Option<SharedString>, on: bool, disabled: bool, cx: &mut Context<H>) -> AnyElement {
    let ch = app.forward_channel(id);
    let group = ch.is_some_and(|c| c.guild.is_none()) && app.is_group_dm(id);
    let peer = ch.filter(|c| c.guild.is_none() && !group).and_then(|c| c.voice_users.first().copied());
    let ring = c(tok(idx::BACKGROUND_SURFACE_HIGH));
    let icon: AnyElement = match (ch, peer) {
        (Some(ch), _) if ch.guild.is_some() => guild_channel_icon(app, ch),
        (_, Some(u)) => avatar_with_status(app.user(u), 32., app.presence_of(u), ring).into_any_element(),
        _ if group => app.group_avatar(id, 32., ring),
        _ => avatar(None, 32.),
    };
    let sub = sub.or_else(|| peer.and_then(|u| app.user(u)).map(|u| u.name.clone()));
    let label_col = if disabled { idx::TEXT_MUTED } else { idx::TEXT_STRONG };
    let (spoken, spoken_on) = (label.clone(), on);
    div()
        .id(("fwd-row", id.0))
        .flex_none()
        .min_h(z(48.))
        .mx(z(-8.))
        .px(z(8.))
        .rounded(z(8.))
        .flex()
        .items_center()
        .justify_between()
        .when(disabled, |d| d.cursor(gpui::CursorStyle::OperationNotAllowed))
        .when(!disabled, |d| {
            d.cursor_pointer().hover(|s| s.bg(c(tok(idx::INTERACTIVE_BACKGROUND_HOVER)))).a11y_toggle(gpui::Role::CheckBox, spoken_on, || spoken.clone()).on_click(cx.listener(move |_, _, _, cx| {
                H::with_forward(&mut |f| {
                    let max = f.max();
                    toggle_max(&mut f.picked, id, max);
                });
                cx.notify();
            }))
        })
        .child(
            div()
                .flex()
                .flex_shrink(1.)
                .min_w_0()
                .items_center()
                .gap(z(12.))
                .overflow_hidden()
                .child(div().flex_none().when(disabled, |d| d.opacity(0.5)).child(icon))
                .child(
                    div()
                        .my(z(4.))
                        .flex()
                        .flex_col()
                        .min_w_0()
                        .overflow_hidden()
                        .child(div().text_size(z(16.)).line_height(z(20.)).font_weight(FontWeight::SEMIBOLD).text_color(c(tok(label_col))).truncate().child(label))
                        .children(sub.map(|s| div().text_size(z(12.)).line_height(z(16.)).text_color(c(tok(idx::TEXT_MUTED))).truncate().child(s))),
                ),
        )
        .child(div().flex_none().ml(z(16.)).child(checkbox(on, disabled)))
        .into_any_element()
}

pub fn checkbox(on: bool, disabled: bool) -> gpui::Div {
    let (bg, border) = if on {
        (idx::CHECKBOX_BACKGROUND_SELECTED_DEFAULT, idx::CHECKBOX_BORDER_SELECTED_DEFAULT)
    } else {
        (idx::CHECKBOX_BACKGROUND_DEFAULT, idx::CHECKBOX_BORDER_DEFAULT)
    };
    div()
        .size(z(20.))
        .rounded(z(4.))
        .border_1()
        .border_color(c(tok(border)))
        .bg(c(tok(bg)))
        .when(disabled, |d| d.opacity(0.5).cursor(gpui::CursorStyle::OperationNotAllowed))
        .flex()
        .items_center()
        .justify_center()
        .when(on, |d| d.child(gpui::svg().path(icons::path("check")).size(z(16.)).text_color(c(tok(idx::CHECKBOX_ICON_ACTIVE)))))
}

pub fn render<H: ForwardHost>(app: &H, f: &Forward, cx: &mut Context<H>) -> AnyElement {
    let q = f.search.as_ref().map(|s| s.read(cx).value().to_string()).unwrap_or_default();
    let mut list = div().id("fwd-list").size_full().pl(z(8.)).pr(z(16.)).overflow_y_scroll().track_scroll(&scrollbar::handle("fwd-list")).flex().flex_col();
    let dest = app.forward_destinations(&q, f.favorites);
    if dest.is_empty() {
        let none = if f.favorites { t!("fav.add_none") } else { t!("fwd.none") };
        list = list.child(div().p(z(16.)).text_size(z(16.)).line_height(z(20.)).text_color(c(tok(idx::TEXT_MUTED))).child(none));
    }
    let full = f.picked.len() >= f.max();
    for (id, name, sub) in dest.into_iter().take(200) {
        let on = f.picked.contains(&id);
        list = list.child(share_row(app, id, name, sub, on, full && !on, cx));
    }
    let list = scrollbar::host(scrollbar::Bar::Auto)
        .h(z(320.))
        .child(list)
        .children(scrollbar::bar_for("fwd-list", scrollbar::Bar::Auto));
    let mut body = div().flex().flex_col().gap(z(12.));
    if let Some(s) = &f.search {
        body = body.child(input_box(s));
    }
    body = body.child(list);
    if let Some(cmt) = &f.comment {
        body = body.child(input_box(cmt));
    }
    let can = !f.picked.is_empty() && !f.sending;
    if f.favorites {
        let label = if f.picked.len() >= 2 { t!("fav.add_n", count = f.picked.len()) } else { t!("fav.add_title") };
        let add = button("fav-add-send", label, BtnKind::Primary)
            .w_full()
            .when(!can, |d| d.opacity(0.5).cursor_default())
            .on_click(cx.listener(|a, _, _, cx| a.add_forward_favorites(cx)));
        return card(480., t!("fav.add_title"), None, body.into_any_element(), Some(add.into_any_element()), cx);
    }
    let send = button("fwd-send", t!("fwd.send"), BtnKind::Primary)
        .when(!can, |d| d.opacity(0.5).cursor_default())
        .on_click(cx.listener(|a, _, _, cx| a.send_forward(cx)));
    card(
        480.,
        t!("fwd.title"),
        Some(t!("fwd.subtitle", n = MAX_DESTINATIONS)),
        body.into_any_element(),
        Some(send.into_any_element()),
        cx,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_disabled_checkbox_is_faded_and_not_allowed() {
        let mut off = checkbox(false, true);
        assert_eq!(off.style().opacity, Some(0.5));
        assert_eq!(off.style().mouse_cursor, Some(gpui::CursorStyle::OperationNotAllowed));
        let mut on = checkbox(false, false);
        assert_eq!(on.style().opacity, None);
        assert_eq!(on.style().mouse_cursor, None);
    }

    #[test]
    fn caps_at_five() {
        let mut p = Vec::new();
        for i in 0..7 {
            toggle(&mut p, Id(i));
        }
        assert_eq!(p.len(), MAX_DESTINATIONS);
        toggle(&mut p, Id(0));
        assert_eq!(p.len(), 4);
    }
}
