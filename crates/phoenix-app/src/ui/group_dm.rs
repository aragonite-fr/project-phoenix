use gpui::{AnyElement, Context, Hsla, IntoElement, ParentElement, SharedString, Styled, div, prelude::*};

use crate::{
    app::PhoenixApp,
    model::{Id, ImageRef, Member},
    theme::{Palette, c, m, z},
    ui::avatar,
};

pub fn members(app: &PhoenixApp, ch: Id) -> &[Id] {
    app.nav.extras.get(&ch).map(|e| e.members.as_slice()).unwrap_or_default()
}

pub fn group_avatar(app: &PhoenixApp, ch: Id, size: f32, ring: Hsla) -> AnyElement {
    let ex = app.nav.extras.get(&ch);
    if let Some(ImageRef::Url(u)) = ex.and_then(|e| e.group_icon.clone()) {
        return gpui::img(u).size(gpui::px(size)).rounded_full().flex_none().into_any_element();
    }
    let ids = ex.map(|e| e.members.as_slice()).unwrap_or_default();
    let users: Vec<_> = ids.iter().filter_map(|u| app.users.get(u)).take(2).collect();
    if users.len() < 2 {
        return avatar(users.first().copied().or(Some(&app.me)), size);
    }
    let s = size * 2. / 3.;
    let off = size / 3.;
    let gap = 3. * crate::theme::zoom();
    div()
        .relative()
        .flex_none()
        .size(gpui::px(size))
        .child(div().absolute().left_0().top_0().child(avatar(Some(users[0]), s)))
        .child(
            div()
                .absolute()
                .left(gpui::px(off - gap))
                .top(gpui::px(off - gap))
                .size(gpui::px(s + 2. * gap))
                .rounded_full()
                .bg(ring),
        )
        .child(div().absolute().left(gpui::px(off)).top(gpui::px(off)).child(avatar(Some(users[1]), s)))
        .into_any_element()
}

pub fn list_status(app: &PhoenixApp, ch: Id) -> Option<crate::model::Presence> {
    members(app, ch).iter().any(|u| app.presence_of(*u) == crate::model::Presence::Online).then_some(crate::model::Presence::Online)
}

pub fn group_avatar_with_status(app: &PhoenixApp, ch: Id, size: f32, ring: Hsla) -> AnyElement {
    let pile = group_avatar(app, ch, size, ring);
    let Some(p) = list_status(app, ch) else { return pile };
    let (cx, _, s) = crate::ui::status_svg::geometry(size);
    div()
        .relative()
        .flex_none()
        .size(gpui::px(size))
        .child(crate::ui::blob_mask::cut(pile, [crate::ui::blob_mask::status_hole(size)]))
        .child(div().absolute().left(gpui::px(cx - s / 2.)).top(gpui::px(cx - s / 2.)).child(crate::ui::status_dot(p, s, ring)))
        .into_any_element()
}

pub fn members_panel(app: &PhoenixApp, cx: &mut Context<PhoenixApp>) -> Option<AnyElement> {
    let ch = app.sel.channel?;
    if !app.view.show_members || app.channels.get(&ch).is_none_or(|c| c.guild.is_some()) || !crate::ui::dm_profile_panel::is_group_dm(app, ch) {
        return None;
    }
    let ex = app.nav.extras.get(&ch)?;
    let mut ids: Vec<Id> = ex.members.clone();
    if !ids.contains(&app.me.id) {
        ids.push(app.me.id);
    }
    let key = |u: &Id| app.users.get(u).map(|u| u.name.to_lowercase()).unwrap_or_default();
    ids.sort_by_key(key);
    let entity = cx.entity();
    let can_invite = ids.len() <= crate::ui::inbox::GROUP_DM_MAX;
    let header: SharedString = crate::t!("members.group_header", n = ids.len());
    let rows = ids.iter().map(|u| {
        let friend = app.nav.relationship(*u).is_some_and(|r| r.kind == phoenix_backend::types::home::RelationshipKind::Friend);
        let shared = friend || *u == app.me.id;
        let mem = Member {
            user: *u,
            roles: Vec::new(),
            presence: phoenix_members_ui::view::group_dm_presence(app.presence_of(*u), friend, *u, app.me.id),
            activity: if shared { app.nav.activities.get(u).cloned() } else { None },
            nick: None,
            avatar: None,
            decoration: None,
            nameplate: None,
            joined_at: None,
            rejoined: false,
            premium_since: None,
        };
        crate::ui::members::member_row_in(app, &entity, None, &mem, None, ex.owner == Some(*u))
    });
    Some(
        div()
            .flex_none()
            .h_full()
            .bg(c(Palette::BG_SECONDARY))
            .border_l_1()
            .border_color(c(Palette::DIVIDER))
            .child(
                div()
                    .id("group-members")
                    .w(z(m::member_list_w()))
                    .h_full()
                    .flex()
                    .flex_col()
                    .overflow_y_scroll()
                    .pr(z(8.))
                    .pb(z(10.))
                    .child(crate::ui::members::header(header))
                    .children(rows)
                    .children(can_invite.then(|| invite_button(ch, entity.clone()))),
            )
            .into_any_element(),
    )
}

fn invite_button(ch: Id, entity: gpui::Entity<PhoenixApp>) -> impl IntoElement {
    let fg = c(Palette::TEXT_HEADER);
    div().pt(z(16.)).pl(z(16.)).pr(z(8.)).child(
        phoenix_ui_kit::a11y::named(div().id(("group-invite", ch.0)), gpui::Role::Button, || crate::t!("groupdm.title_group"))
            .w_full()
            .h(z(39.))
            .px(z(15.))
            .rounded(z(8.))
            .bg(c(crate::theme::tok(crate::theme::generated::idx::BACKGROUND_MOD_SUBTLE)))
            .border_1()
            .border_color(c(Palette::DIVIDER))
            .hover(|s| s.bg(c(Palette::BG_MOD_SELECTED)))
            .cursor_pointer()
            .flex()
            .items_center()
            .justify_center()
            .gap(z(4.))
            .on_click(move |_, _, cx| entity.update(cx, |a, cx| a.open_add_to_dm(ch, cx)))
            .child(gpui::svg().path(crate::icons::path("add-to-dm")).size(z(20.)).flex_none().text_color(fg))
            .child(
                div()
                    .min_w_0()
                    .text_size(z(16.))
                    .line_height(z(20.))
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(fg)
                    .text_ellipsis()
                    .whitespace_nowrap()
                    .child(crate::t!("groupdm.title_group")),
            ),
    )
}
