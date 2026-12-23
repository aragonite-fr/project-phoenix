use gpui::{AnyElement, Context, Div, Entity, FontWeight, Hsla, InteractiveElement, ParentElement, StatefulInteractiveElement, Styled, div, prelude::FluentBuilder};
use phoenix_host::AppHost;
use phoenix_i18n::t;
use phoenix_model::{ChannelKind, Id};
use phoenix_theme::{Palette, c, generated::idx, z};
use phoenix_ui_kit::avatar::avatar;
use phoenix_ui_kit::controls::{BtnKind, button_icon, button_sm};
use phoenix_ui_kit::guild_icon::guild_icon;
use phoenix_ui_kit::icon::{Icon, icon};

use crate::tk;

pub trait IntroHost: AppHost {
    fn intro_welcome(&self, entity: &Entity<Self>, ch: Id) -> Option<Div>;
    fn intro_is_group(&self, ch: Id) -> bool;
    fn intro_group_avatar(&self, ch: Id, size: f32, ring: Hsla) -> AnyElement;
    fn intro_is_thread(&self, ch: Id) -> bool;
    fn intro_channel_icon(kind: ChannelKind) -> Icon;
    fn intro_is_friend(&self, user: Id) -> bool;
    fn intro_open_mutual(&mut self, user: Id, cx: &mut Context<Self>);
    fn intro_add_to_group(&mut self, ch: Id, cx: &mut Context<Self>);
    fn intro_edit_group(&mut self, ch: Id, cx: &mut Context<Self>);
    fn intro_toggle_friend(&mut self, user: Id, is_friend: bool, cx: &mut Context<Self>);
    fn intro_block(&mut self, user: Id, cx: &mut Context<Self>);
}

pub fn intro<H: IntroHost>(app: &H, entity: &Entity<H>, ch: Id, reached_start: bool) -> Div {
    let channel = app.channel(ch);
    let name = channel.map(|c| c.name.clone()).unwrap_or_default();
    if !reached_start {
        return crate::skeleton::for_channel(ch.0, app.synced().compact);
    }
    if let Some(checklist) = app.intro_welcome(entity, ch) {
        return checklist;
    }
    if let Some(chan) = channel.filter(|c| c.guild.is_none()) {
        let group = app.intro_is_group(chan.id);
        let peer = chan.voice_users.first().filter(|_| !group).and_then(|u| app.user(*u));
        let strong = name.clone();
        let desc = if group { t!("chat.group_start", name = strong) } else { t!("chat.dm_start", name = strong) };
        let bold = desc.find(&*name).filter(|_| !name.is_empty()).map(|i| i..i + name.len());
        let desc_el = gpui::StyledText::new(desc.clone()).with_highlights(
            bold.map(|r| (r, gpui::HighlightStyle { font_weight: Some(FontWeight::BOLD), ..Default::default() })),
        );
        let e1 = entity.clone();
        let e2 = entity.clone();
        return div()
            .m(z(20.))
            .flex()
            .flex_col()
            .child(if group { app.intro_group_avatar(chan.id, 80., c(Palette::BG_PRIMARY)) } else { avatar(peer, 80.) })
            .child(
                phoenix_text::fonts::styled_name(div(), peer, false)
                    .my(z(8.))
                    .text_size(z(32.))
                    .line_height(z(40.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(tk(idx::TEXT_STRONG))
                    .child(name.clone()),
            )
            .child(
                div()
                    .text_size(z(16.))
                    .line_height(z(20.))
                    .text_color(tk(idx::TEXT_DEFAULT))
                    .when_some(peer.map(|u| u.name.clone()), |d, uname| {
                        d.child(
                            div()
                                .mb(z(20.))
                                .text_size(z(24.))
                                .line_height(z(32.))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(tk(idx::TEXT_STRONG))
                                .child(uname),
                        )
                    })
                    .child(desc_el)
                    .when_some(peer.map(|u| u.id), |d, uid| d.child(dm_intro_actions(app, entity, uid))),
            )
            .when(group, |d| {
                d.child(
                    div()
                        .mt(z(16.))
                        .flex()
                        .gap(z(8.))
                        .child(
                            button_icon("gdm-intro-invite", "invite", t!("header.add_to_gdm"), BtnKind::Primary)
                                .on_click(move |_, _, cx| e1.update(cx, |a, cx| a.intro_add_to_group(ch, cx))),
                        )
                        .child(
                            button_icon("gdm-intro-edit", "pen", t!("menu.edit_group"), BtnKind::Secondary)
                                .on_click(move |_, _, cx| e2.update(cx, |a, cx| a.intro_edit_group(ch, cx))),
                        ),
                )
            });
    }
    let is_thread = app.intro_is_thread(ch);
    div()
        .m(z(16.))
        .flex()
        .flex_col()
        .gap(z(8.))
        .child(
            div()
                .mt(z(16.))
                .size(z(68.))
                .rounded_full()
                .bg(tk(idx::BACKGROUND_MOD_MUTED))
                .flex()
                .items_center()
                .justify_center()
                .child(icon(
                    if is_thread { Icon::Threads } else { channel.map_or(Icon::Hash, |c| H::intro_channel_icon(c.kind)) },
                    42.,
                    gpui::white(),
                )),
        )
        .child(
            div()
                .text_size(z(32.))
                .line_height(z(40.))
                .font_weight(FontWeight::BOLD)
                .text_color(c(Palette::TEXT_HEADER))
                .child(if is_thread { name.clone() } else { t!("chat.welcome", name = name) }),
        )
        .when(!is_thread, |d| d.child(div().text_size(z(16.)).text_color(tk(idx::TEXT_DEFAULT)).child(t!("chat.channel_start", name = name))))
}

fn dm_intro_actions<H: IntroHost>(app: &H, entity: &Entity<H>, uid: Id) -> Div {
    let profile = app.profile(uid);
    let mutual = profile.map(|p| p.mutual_guild_ids.as_slice()).unwrap_or_default();
    let is_friend = app.intro_is_friend(uid);
    let mut row = div().mt(z(8.)).flex().flex_wrap().items_center().gap(z(8.));
    if !mutual.is_empty() {
        let label = if mutual.len() == 1 { t!("chat.mutual_one") } else { t!("profile.mutual_servers", n = mutual.len()) };
        let icons = mutual
            .iter()
            .filter_map(|g| app.guilds().iter().find(|x| x.id == *g))
            .take(3)
            .map(|g| guild_icon(Some(&g.icon), &g.name, 24. * phoenix_theme::zoom()))
            .collect::<Vec<_>>();
        let e = entity.clone();
        row = row.child(
            phoenix_ui_kit::a11y::named(div().id("dm-intro-mutual"), gpui::Role::Button, || label.clone())
                .group("dm-intro-mutual")
                .flex()
                .items_center()
                .gap(z(8.))
                .cursor_pointer()
                .on_click(move |_, _, cx| e.update(cx, |a, cx| a.intro_open_mutual(uid, cx)))
                .child(div().flex().children(icons))
                .child(
                    div()
                        .text_size(z(14.))
                        .line_height(z(18.))
                        .text_color(tk(idx::INTERACTIVE_TEXT_DEFAULT))
                        .group_hover("dm-intro-mutual", |s| s.text_color(tk(idx::INTERACTIVE_TEXT_HOVER)))
                        .child(label),
                )
                .child(div().mx(z(4.)).size(z(4.)).rounded_full().bg(tk(idx::BORDER_STRONG))),
        );
    }
    if mutual.is_empty() && profile.is_some() {
        row = row.child(
            div()
                .flex()
                .items_center()
                .child(div().text_sm().text_color(tk(idx::TEXT_SUBTLE)).child(t!("profile.tab_no_mutual_servers")))
                .child(div().mx(z(4.)).size(z(4.)).rounded_full().bg(tk(idx::BORDER_STRONG))),
        );
    }
    let e1 = entity.clone();
    let e2 = entity.clone();
    let friend_label = if is_friend { t!("menu.remove_friend") } else { t!("chat.add_friend") };
    row.child(
        div()
            .flex()
            .gap(z(8.))
            .child(
                button_sm("dm-intro-friend", friend_label, if is_friend { BtnKind::Secondary } else { BtnKind::Primary })
                    .on_click(move |_, _, cx| e1.update(cx, |a, cx| a.intro_toggle_friend(uid, is_friend, cx))),
            )
            .child(
                button_sm("dm-intro-block", t!("menu.block"), BtnKind::Secondary).on_click(move |_, _, cx| e2.update(cx, |a, cx| a.intro_block(uid, cx))),
            ),
    )
}
