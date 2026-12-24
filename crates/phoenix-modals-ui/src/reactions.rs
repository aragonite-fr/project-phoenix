use phoenix_ui_kit::a11y::A11yExt as _;
use std::collections::HashMap;

use gpui::{AnyElement, Context, FontWeight, IntoElement, ParentElement, Rgba, SharedString, Styled, div, prelude::*};

use phoenix_i18n::t;
use phoenix_media::emoji::emoji_element;
use phoenix_model::{Id, Reaction};
use phoenix_theme::{c, generated::idx, icons, is_light, m, tok, z};
use phoenix_ui_kit::{
    avatar::avatar,
    scrollbar::{self, Bar},
    tooltip::tip,
};

use crate::{card::card_max, host::ModalsHost};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tint {
    pub on_bg: Rgba,
    pub on_border: Rgba,
    pub off_bg: Rgba,
    pub off_border: Rgba,
    pub text: Rgba,
}

pub trait ReactionsHost: ModalsHost {
    fn message_reactions(&self, channel: Id, msg: Id) -> Vec<Reaction>;
    fn can_manage_reactions(&self, guild: Option<Id>) -> bool;
    fn reaction_nick(&self, guild: Option<Id>, user: Id) -> Option<SharedString>;
    fn reaction_tab_label(r: &Reaction) -> String;
    fn burst_tint(colors: &[SharedString], dark: bool) -> Option<Tint>;
    fn burst_header(&self, r: &Reactions, x: &Reaction) -> AnyElement;
    fn select_reaction_tab(&mut self, tab: usize, cx: &mut Context<Self>);
    fn open_reactor_profile(&mut self, user: Id, cx: &mut Context<Self>);
    fn remove_reactor(&mut self, channel: Id, msg: Id, emoji: &Reaction, burst: bool, user: Id, cx: &mut Context<Self>);
}

pub struct Reactions {
    pub channel: Id,
    pub msg: Id,
    pub selected: usize,
    pub users: HashMap<Entry, Vec<Id>>,
    pub loading: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Entry {
    pub index: usize,
    pub burst: bool,
}

pub fn entries(list: &[Reaction]) -> Vec<Entry> {
    let mut out = Vec::new();
    for (index, r) in list.iter().enumerate() {
        if r.burst_count > 0 {
            out.push(Entry { index, burst: true });
        }
        if r.count > 0 {
            out.push(Entry { index, burst: false });
        }
    }
    out.sort_by_key(|e| std::cmp::Reverse(entry_count(list, *e)));
    out
}

pub fn entry_count(list: &[Reaction], e: Entry) -> u32 {
    list.get(e.index).map_or(0, |r| if e.burst { r.burst_count } else { r.count })
}

pub const MAX_H: f32 = 800.;

pub fn modal_height(viewport_h: f32) -> f32 {
    let room = viewport_h - 2. * (m::TITLE_BAR_H + 24.);
    if viewport_h > 0. { room.min(MAX_H) } else { MAX_H }
}

pub fn body_height(viewport_h: f32) -> f32 {
    (modal_height(viewport_h) - 8. - 48. - 8. - 9. - 16.).max(120.)
}

pub fn render<H: ReactionsHost>(app: &H, r: &Reactions, cx: &mut Context<H>) -> AnyElement {
    let list = app.message_reactions(r.channel, r.msg);
    let guild = app.channel(r.channel).and_then(|c| c.guild);
    let manage = app.can_manage_reactions(guild);
    let me = Some(app.me().id);
    let all = entries(&list);
    let current = all.get(r.selected).copied();
    let dark = !is_light();
    let mut tabs = div().flex().flex_col();
    for (i, en) in all.iter().copied().enumerate() {
        let Some(x) = list.get(en.index) else { continue };
        let on = i == r.selected;
        let pal = if en.burst { H::burst_tint(&x.burst_colors, dark) } else { None };
        let n = entry_count(&list, en);
        tabs = tabs.child(
            div()
                .id(("rx-tab", i))
                .mb(z(8.))
                .px(z(4.))
                .rounded(z(8.))
                .overflow_hidden()
                .flex()
                .items_center()
                .map(|d| match pal {
                    Some(p) if on => d.bg(p.on_bg).border_1().border_color(p.on_border),
                    Some(p) => d.cursor_pointer().bg(p.off_bg).border_1().border_color(p.off_border),
                    None if on => d.bg(c(tok(idx::BACKGROUND_MOD_NORMAL))).hover(|s| s.bg(c(tok(idx::BACKGROUND_MOD_STRONG)))),
                    None => d.cursor_pointer().hover(|s| s.bg(c(tok(idx::INTERACTIVE_BACKGROUND_HOVER)))),
                })
                .tooltip(tip(H::reaction_tab_label(x)))
                .a11y_selected(gpui::Role::Tab, on, || H::reaction_tab_label(x).into())
                .on_click(cx.listener(move |a, _, _, cx| a.select_reaction_tab(i, cx)))
                .child(div().flex_none().pt(z(4.)).pb(z(4.)).pl(z(4.)).pr(z(8.)).child(emoji_element(&x.emoji, 24.)))
                .child(
                    div()
                        .text_size(z(14.))
                        .line_height(z(18.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .map(|d| match pal {
                            Some(p) => d.text_color(p.text),
                            None => d.text_color(c(tok(idx::TEXT_DEFAULT))),
                        })
                        .child(n.to_string()),
                ),
        );
    }
    let mut users = div().flex().flex_col();
    match current.and_then(|e| r.users.get(&e)) {
        None => users = users.child(div().h(z(52.)).w_full().flex().items_center().justify_center()),
        Some(ids) => {
            for u in ids {
                let user = app.user(*u);
                let uid = *u;
                let nick = app.reaction_nick(guild, uid).map(|n| n.to_string()).or_else(|| user.map(|u| u.display_name.to_string())).unwrap_or_default();
                let removable = manage || me == Some(uid);
                let emoji = current.and_then(|e| list.get(e.index)).cloned();
                let burst = current.is_some_and(|e| e.burst);
                let (ch, msg) = (r.channel, r.msg);
                let grp = gpui::SharedString::from(format!("rx-user-{}", uid.0));
                users = users.child(
                    div()
                        .id(("rx-user", uid.0))
                        .group(grp.clone())
                        .h(z(52.))
                        .ml(z(16.))
                        .mr(z(2.))
                        .flex()
                        .items_center()
                        .child(
                            div()
                                .id(("rx-user-open", uid.0))
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .items_center()
                                .cursor_pointer()
                                .a11y_button(|| nick.clone().into())
                                .on_click(cx.listener(move |a, _, _, cx| a.open_reactor_profile(uid, cx)))
                                .child(div().flex_none().child(avatar(user, 32.)))
                                .child(
                                    div()
                                        .mx(z(10.))
                                        .min_w_0()
                                        .flex()
                                        .flex_col()
                                        .child(div().text_size(z(16.)).line_height(z(20.)).font_weight(FontWeight::MEDIUM).text_color(c(tok(idx::TEXT_DEFAULT))).truncate().child(nick))
                                        .child(div().text_size(z(12.)).line_height(z(14.)).text_color(c(tok(idx::TEXT_MUTED))).truncate().child(user.map(|u| u.name.clone()).unwrap_or_default())),
                                ),
                        )
                        .when(removable, |d| {
                            d.child(
                                div()
                                    .id(("rx-user-remove", uid.0))
                                    .flex_none()
                                    .size(z(32.))
                                    .rounded(z(8.))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .opacity(0.)
                                    .group_hover(grp, |s| s.opacity(1.))
                                    .hover(|s| s.bg(c(tok(idx::INTERACTIVE_BACKGROUND_HOVER))))
                                    .child(gpui::svg().path(icons::path("close-small")).size(z(20.)).text_color(c(tok(idx::INTERACTIVE_TEXT_DEFAULT))))
                                    .a11y_button(|| phoenix_i18n::t!("common.delete"))
                                    .on_click(cx.listener(move |a, _, _, cx| {
                                        if let Some(e) = emoji.as_ref() {
                                            a.remove_reactor(ch, msg, e, burst, uid, cx);
                                        }
                                    })),
                            )
                        }),
                );
            }
        }
    }
    let h = body_height(H::viewport_h_css());
    let tabs_el = scrollbar::host(Bar::ThinFade)
        .flex_none()
        .w(z(98.))
        .mt(z(16.))
        .border_r_1()
        .border_color(c(tok(idx::BORDER_SUBTLE)))
        .child(div().id("rx-tabs").size_full().overflow_y_scroll().track_scroll(&scrollbar::handle("rx-tabs")).pr(z(24.)).child(tabs))
        .children(scrollbar::bar_for("rx-tabs", Bar::ThinFade));
    let header = current.filter(|e| e.burst).and_then(|e| list.get(e.index)).map(|x| app.burst_header(r, x));
    let users_el = scrollbar::host(Bar::AutoFade)
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .children(header)
        .child(div().id("rx-users").flex_1().min_h_0().w_full().overflow_y_scroll().track_scroll(&scrollbar::handle("rx-users")).pt(z(12.)).pr(z(40.)).child(users))
        .children(scrollbar::bar_for("rx-users", Bar::AutoFade));
    let body = div()
        .mx(z(-24.))
        .mt(z(-8.))
        .mb(z(-16.))
        .flex()
        .flex_col()
        .child(div().pt(z(8.)).border_b_1().border_color(c(tok(idx::BORDER_SUBTLE))))
        .child(div().h(z(h)).pl(z(24.)).flex().child(tabs_el).child(users_el));
    card_max(480., MAX_H, t!("msg.reactions_title"), body.into_any_element(), cx)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn body_fills_the_modal_height() {
        assert_eq!(body_height(1200.), 800. - 89.);
        assert_eq!(body_height(800.), 800. - 112. - 89.);
        assert_eq!(body_height(0.), 800. - 89.);
    }

    #[test]
    fn super_reactions_get_their_own_tab() {
        let r = |e: &str, count, burst_count| Reaction { emoji: e.into(), count, burst_count, ..Default::default() };
        let list = vec![r("👍", 3, 0), r("🔥", 1, 5), r("😀", 0, 2)];
        let e = entries(&list);
        assert_eq!(
            e,
            vec![
                Entry { index: 1, burst: true },
                Entry { index: 0, burst: false },
                Entry { index: 2, burst: true },
                Entry { index: 1, burst: false },
            ]
        );
        assert_eq!(entry_count(&list, e[0]), 5);
        assert_eq!(entry_count(&list, e[3]), 1);
    }
}
