use gpui::{AnyElement, Context, Entity, IntoElement, ParentElement, SharedString, Styled, div, prelude::*};
use phoenix_backend::{backend::Backend as _, perms::has_perm, voice_start_time as start_time};
use phoenix_host::AppHost;
use phoenix_model::{Channel, ChannelKind, Id, Presence, User};
use phoenix_theme::{Palette, c, generated::idx, tok, z};
use phoenix_ui_kit::{
    icon::{Icon, icon},
    tooltip::Tipped as _,
};

use crate::{
    channel_list::{decorated_icon, dm_row_h, t},
    channel_row::ChannelRowParts,
    sidebar_list::SidebarListHost,
};

pub trait ChannelRowHost: SidebarListHost + crate::rail_model::RailSource + phoenix_chat_ui::rich_text_view::RichTextHost {
    fn typing_cutout(&self, content: AnyElement, size: f32) -> AnyElement;
    fn group_dm_lead(&self, id: Id, size: f32, ring: gpui::Hsla, typing: bool) -> AnyElement;
    fn dm_lead(&self, id: Id, user: Option<&User>, presence: Presence, selected: bool, typing: bool) -> AnyElement;
    fn row_nickname(&self, ch: &Channel) -> Option<SharedString>;
    fn dm_sub(&self, user: Id, selected: bool) -> Option<AnyElement>;
    fn wave_button(&self, entity: &Entity<Self>, id: Id) -> Option<AnyElement>;
    fn close_dm(&mut self, id: Id, cx: &mut Context<Self>);
    fn channel_a11y(&self, ch: &Channel, is_dm: bool, is_group: bool, unread: bool, name: &str) -> SharedString;
    fn dm_name(&self, id: Id, name: SharedString, user: Option<&User>, selected: bool) -> AnyElement;
    fn system_tag(&self) -> AnyElement;
    fn deco_guard(&self, id: Id) -> AnyElement;
}

pub fn is_rules_channel<H: AppHost>(app: &H, ch: &Channel) -> bool {
    app.guilds().iter().any(|guild| Some(guild.id) == ch.guild && guild.rules_channel == Some(ch.id))
}

fn typing_others<H: AppHost>(app: &H, id: Id) -> bool {
    app.compose().typing.get(&id).is_some_and(|v| v.iter().any(|(who, _)| *who != app.me().id))
}

pub fn channel_row_parts<H: ChannelRowHost>(app: &H, entity: &Entity<H>, id: Id) -> Option<ChannelRowParts> {
    let ch = app.channel(id)?;
    let selected = app.selected_channel() == Some(id);
    let is_dm = ch.guild.is_none();
    let voice = app.voice_channel();
    let connected = !is_dm && voice == Some(id);
    let extra = app.nav().extras.get(&id);
    let is_group = extra.is_some_and(|e| e.recipients > 1 || e.group_icon.is_some());
    let unread = ch.unread && !ch.muted && (is_dm || app.backend().unreads_all(id));
    let guild_dim = !is_dm && ch.muted && !selected;
    let dm_dim = is_dm && ch.muted && !selected;
    let fg = if (selected || connected) && !is_dm {
        tok(idx::TEXT_STRONG)
    } else if selected || connected || unread {
        tok(idx::INTERACTIVE_TEXT_ACTIVE)
    } else if ch.muted {
        tok(idx::TEXT_MUTED)
    } else {
        tok(idx::CHANNELS_DEFAULT)
    };
    let lead: AnyElement = if is_dm && is_group {
        let ex = extra.cloned().unwrap_or_default();
        match ex.group_icon {
            Some(phoenix_model::ImageRef::Url(u)) => {
                let pic = gpui::img(u).size(z(32.)).rounded_full().flex_none();
                if typing_others(app, id) {
                    app.typing_cutout(pic.into_any_element(), 32. * phoenix_theme::zoom())
                } else {
                    pic.into_any_element()
                }
            }
            _ if !ex.members.is_empty() => {
                let size = 32. * phoenix_theme::zoom();
                let ring = if selected { t(idx::INTERACTIVE_BACKGROUND_SELECTED) } else { c(Palette::BG_TERTIARY) };
                app.group_dm_lead(id, size, ring, typing_others(app, id))
            }
            _ => div()
                .size(z(32.))
                .flex_none()
                .rounded_full()
                .bg(c(phoenix_theme::DEFAULT_AVATAR[(id.0 % 5) as usize]))
                .flex()
                .items_center()
                .justify_center()
                .child(icon(Icon::Members, 18., gpui::white()))
                .into_any_element(),
        }
    } else if is_dm {
        let u = ch.voice_users.first().and_then(|u| app.user(*u));
        let p = ch.voice_users.first().map(|u| app.presence_of(*u)).unwrap_or_default();
        let typing = ch.voice_users.first().is_some_and(|r| app.compose().typing.get(&id).is_some_and(|v| v.iter().any(|(who, _)| who == r)));
        app.dm_lead(id, u, p, selected, typing)
    } else {
        let col = t(if voice == Some(id) {
            idx::TEXT_FEEDBACK_POSITIVE
        } else if selected {
            idx::ICON_STRONG
        } else if ch.muted {
            idx::ICON_MUTED
        } else if unread {
            idx::ICON_SUBTLE
        } else {
            idx::CHANNEL_ICON
        });
        decorated_icon(
            ch.kind,
            if is_rules_channel(app, ch) {
                Some("rules-channel")
            } else if ch.kind == ChannelKind::Forum && app.backend().is_media_channel(id) {
                Some("image")
            } else {
                None
            },
            col,
            extra.is_some_and(|e| e.locked),
            extra.is_some_and(|e| e.nsfw),
            if selected { t(idx::INTERACTIVE_BACKGROUND_SELECTED) } else { c(Palette::BG_TERTIARY) },
        )
    };
    let name: SharedString = extra.and_then(|e| e.group_name.clone()).filter(|_| is_dm).or_else(|| app.row_nickname(ch)).unwrap_or_else(|| ch.name.clone());
    let members: Option<SharedString> = (is_dm && is_group).then(|| phoenix_i18n::t!("invite.members", n = extra.map(|e| e.recipients + 1).unwrap_or(1)));
    let dm_user = (is_dm && !is_group).then(|| ch.voice_users.first().and_then(|u| app.user(*u))).flatten();
    let dm_sub = (is_dm && !is_group).then(|| ch.voice_users.first().and_then(|u| app.dm_sub(*u, selected))).flatten();
    let dm_tag = dm_user.and_then(|u| u.tag.clone());
    let dm_system = dm_user.is_some_and(User::is_system);
    let group = SharedString::from(format!("chrow{}", id.0));
    let plated = dm_user.is_some_and(|u| u.nameplate.is_some());
    let wave = (is_dm && !is_group).then(|| app.wave_button(entity, id)).flatten();
    let close = is_dm.then(|| {
        if let Some(button) = wave {
            return div().flex().flex_none().items_center().pl(z(4.)).child(button);
        }
        let e = entity.clone();
        let fg = if plated { gpui::hsla(0., 0., 1., 0.9) } else { c(fg) };
        let (plate_bg, plate_hover) = if phoenix_theme::is_light() {
            (gpui::hsla(0., 0., 1., 0.22), gpui::hsla(0., 0., 1., 0.33))
        } else {
            (gpui::hsla(0., 0., 0., 0.22), gpui::hsla(0., 0., 0., 0.33))
        };
        div()
            .flex()
            .flex_none()
            .justify_end()
            .items_center()
            .pl(z(4.))
            .when(plated && selected, |d| d.min_w(z(32.)))
            .when(plated && !selected, |d| d.group_hover(group.clone(), |s| s.min_w(z(32.))))
            .child(
                phoenix_ui_kit::a11y::named(div().id(("dm-close", id.0)), gpui::Role::Button, || if is_group { phoenix_i18n::t!("menu.leave_group") } else { phoenix_i18n::t!("menu.close_dm") })
                    .hidden()
                    .group_hover(group.clone(), |s| s.flex())
                    .size(z(24.))
                    .p(z(3.))
                    .mr(z(6.))
                    .when(!plated, |d| d.opacity(0.7).hover(|s| s.opacity(1.)))
                    .tip(if is_group { phoenix_i18n::t!("menu.leave_group") } else { phoenix_i18n::t!("menu.close_dm") })
                    .on_click(move |_, _, cx| {
                        cx.stop_propagation();
                        e.update(cx, |a, cx| a.close_dm(id, cx));
                    })
                    .child(div().p(z(1.)).rounded_full().when(plated, |d| d.bg(plate_bg).hover(|s| s.bg(plate_hover))).child(icon(Icon::Close, 16., fg))),
            )
    });
    let can_edit = ch.guild.is_some_and(|g| has_perm(app.backend().guild_permissions(g), 1 << 4));
    let vc_status = (ch.kind == ChannelKind::Voice).then(|| start_time::status(id.0)).flatten();
    let can_set_status = connected && app.backend().channel_permissions(id).is_none_or(|p| p & (1 << 48) != 0);
    let a11y_label = if phoenix_ui_kit::a11y::on() { app.channel_a11y(ch, is_dm, is_group, unread, &name) } else { SharedString::default() };
    let name_el = app.dm_name(id, name.clone(), dm_user, selected);
    let nameplate = dm_user
        .and_then(|u| {
            let fade = phoenix_ui_kit::nameplate::Fade::Measured { place: phoenix_ui_kit::nameplate::Place::Channel, id: id.0, offset: 32. + 12. - 5., fallback: 220. };
            phoenix_ui_kit::nameplate::layer_with_fade(u, dm_row_h(), phoenix_ui_kit::nameplate::Place::Channel, !selected, selected, fade)
        })
        .map(|l| {
            div()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .when(!selected, |w| w.opacity(0.).group_hover(SharedString::from(format!("chrow{}", id.0)), |s| s.opacity(1.)))
                .child(l)
                .into_any_element()
        });
    Some(ChannelRowParts {
        kind: ch.kind,
        guild: ch.guild,
        mentions: ch.mentions,
        voice_users: ch.voice_users.len() as u32,
        selected,
        is_dm,
        unread,
        guild_dim,
        dm_dim,
        fg: c(fg),
        lead,
        name: name_el,
        system_tag: dm_system.then(|| app.system_tag()),
        server_tag: dm_tag.map(|t| {
            phoenix_members_ui::parts::server_tag(&t)
                .ml(z(4.))
                .when(dm_dim, |d| d.opacity(0.3).group_hover(SharedString::from(format!("chrow{}", id.0)), |s| s.opacity(1.)))
                .into_any_element()
        }),
        width_probe: plated.then(|| phoenix_ui_kit::nameplate::width_probe(phoenix_ui_kit::nameplate::Place::Channel, id.0).into_any_element()),
        nameplate,
        deco_guard: is_dm.then(|| app.deco_guard(id)),
        dm_sub,
        members,
        close: close.map(|c| c.into_any_element()),
        status_text: vc_status.as_ref().map(|st| phoenix_chat_ui::rich_text_view::voice_status(app, entity, id, st, 12.)),
        has_status: vc_status.is_some(),
        can_set_status,
        can_edit,
        user_limit: (ch.kind == ChannelKind::Voice).then(|| app.backend().channel_user_limit(id)).flatten(),
        a11y_label,
    })
}
