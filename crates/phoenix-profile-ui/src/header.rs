use gpui::{AnyElement, Context, Div, Entity, FontWeight, IntoElement, ParentElement, Pixels, Point, SharedString, Styled, Window, div, img, prelude::*};

use phoenix_backend::backend::Backend as _;
use phoenix_backend::perms::{ADMINISTRATOR, MANAGE_GUILD, MANAGE_NICKNAMES, MANAGE_ROLES, MODERATE_MEMBERS};
use phoenix_backend::types::presence::{Activity, ActivityKind, Profile};
use phoenix_model::{Guild, Id, ImageRef, Role, User};
use phoenix_theme::{DEFAULT_AVATAR, Palette, c, generated::idx, tok, z};
use phoenix_ui_kit::tag::Tag as _;

use crate::card::{CardHost, TAB_FRIENDS, TAB_SERVERS};
use crate::parts::{Info, badges, banner_animates, mutual_guild_stack, sorts_before};

pub trait HeaderHost: CardHost {
    fn member_roles(&self, guild: Id, user: Id) -> Option<&[Id]>;
    fn list_nick(&self, guild: Id, user: Id) -> Option<SharedString>;
    fn guild_order(&self) -> Vec<Id>;
    fn deco_ambient() -> bool;
    fn name_text(text: SharedString, user: Option<&User>, size: f32) -> AnyElement;
    fn open_image_menu(url: SharedString, pos: Point<Pixels>, window: &mut Window);
    fn open_tag_popout(&mut self, guild: Id, tag: SharedString, badge: Option<SharedString>, pos: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>);
}

pub fn info<H: HeaderHost>(app: &H, uid: Id, guild: Option<Id>) -> Info<'_> {
    let user_cow = app.member_user(guild, uid);
    let user = user_cow.as_deref();
    let prof: Option<&Profile> = app.profile(uid);
    let presence = app.presence_of(uid);
    let acts = app.activities(uid).unwrap_or_default();
    let custom = if uid == app.me().id { app.custom_status().cloned() } else { None }
        .or_else(|| acts.iter().find(|a| a.kind == ActivityKind::Custom).map(Activity::headline));
    let nick = prof.and_then(|p| p.nick.clone()).or_else(|| guild.and_then(|g| app.list_nick(g, uid)));
    let display = nick.or_else(|| user.map(|u| u.display_name.clone())).unwrap_or_else(|| phoenix_i18n::t!("common.unknown_user"));
    let username = user.map(|u| u.name.clone()).unwrap_or_default();
    let fallback_accent = match user.map(|u| &u.avatar) {
        Some(ImageRef::Default(i)) => DEFAULT_AVATAR[*i as usize % DEFAULT_AVATAR.len()],
        _ => Palette::BLURPLE,
    };
    let avatar_colour = match user.map(|u| &u.avatar) {
        Some(ImageRef::Url(u)) if prof.is_none_or(|p| p.banner.is_none()) => phoenix_chat_ui::avatar_color::get(u),
        _ => None,
    };
    let accent = prof.and_then(|p| p.accent).or(avatar_colour).unwrap_or(fallback_accent);
    let mut role_ids: Vec<Id> = prof
        .map(|p| p.roles.clone())
        .filter(|r| !r.is_empty())
        .or_else(|| guild.and_then(|g| app.member_roles(g, uid)).map(<[Id]>::to_vec))
        .unwrap_or_default();
    let guild_roles = guild.map(|g| app.guild_roles(g));
    if let Some(gr) = guild_roles {
        role_ids.sort_by_key(|r| -gr.iter().find(|x| x.id == *r).map(|x| x.position).unwrap_or(0));
    }
    let roles = role_ids.iter().filter_map(|r| guild_roles?.iter().find(|x| x.id == *r).cloned()).collect();
    Info { user: user_cow, prof, presence, acts, custom, display, username, accent, roles }
}

pub fn banner<H: HeaderHost>(i: &Info, h: f32, radius: f32) -> gpui::Stateful<Div> {
    banner_gated::<H>(i, h, radius, false)
}

pub fn banner_gated<H: HeaderHost>(i: &Info, h: f32, radius: f32, only_hover: bool) -> gpui::Stateful<Div> {
    use phoenix_ui_kit::hover;
    let src = i.prof.and_then(|p| p.banner.clone());
    let k = hover::key(("profile-banner", src.as_deref().unwrap_or_default()));
    let plays = banner_animates(only_hover, phoenix_base::prefs::gif_autoplay(), hover::hovered(k), phoenix_media::emoji::window_focused());
    hover::track(div().id(("profile-banner", k)), k)
        .h(z(h))
        .w_full()
        .flex_none()
        .when(i.prof.is_none_or(|p| p.theme.is_none()), |d| d.bg(c(i.accent)))
        .rounded_t(z(radius))
        .overflow_hidden()
        .border_b_1()
        .border_color(c(tok(idx::BORDER_MUTED)))
        .node("banner", || "profile-banner".into())
        .when_some(src, |d, b| {
            let animated = phoenix_media::is_animated(&b);
            let shown = if plays || !animated { b.clone() } else { phoenix_media::static_variant(&b) };
            d.relative()
                .child(img(shown.clone()).id(phoenix_media::anim_id(&shown)).w_full().h(z(h)).rounded_t(z(radius)))
                .when(shows_gif_tag(animated, plays, hover::hovered(k)), |d| d.child(gif_tag()))
                .on_mouse_down(gpui::MouseButton::Right, image_menu::<H>(b))
        })
}

pub const GIF_TAG: &str = "https://discord.com/assets/9811b405dc8e999f.svg";

pub fn shows_gif_tag(animated: bool, plays: bool, hovered: bool) -> bool {
    animated && !plays && !hovered
}

fn gif_tag() -> gpui::Img {
    img(SharedString::from(GIF_TAG)).absolute().top(z(8.)).left(z(8.)).w(z(29.)).h(z(22.))
}

pub fn image_menu<H: HeaderHost>(url: SharedString) -> impl Fn(&gpui::MouseDownEvent, &mut Window, &mut gpui::App) + 'static {
    move |ev, w, cx| {
        cx.stop_propagation();
        H::open_image_menu(url.clone(), ev.position, w);
    }
}

pub fn avatar_block<H: HeaderHost>(i: &Info, size: f32, ring: f32, ring_color: u32) -> Div {
    use phoenix_ui_kit::deco;
    let src = i.user.as_deref().and_then(|u| match &u.avatar {
        ImageRef::Url(url) => Some(url.clone()),
        ImageRef::Default(_) => None,
    });
    let is_system = i.user.as_deref().is_some_and(User::is_system);
    let (cx, _, s) = phoenix_ui_kit::status_svg::geometry(size);
    let inner = phoenix_ui_kit::avatar::avatar_with_status_deco_hover(
        i.user.as_deref(),
        size,
        i.presence,
        c(ring_color),
        |d| d,
        i.prof.and_then(|p| p.decoration.clone()).map(|d| deco::src(&d, H::deco_ambient())),
        H::deco_ambient(),
    )
    .node("avatar", || "profile-avatar".into())
    .when(!is_system && phoenix_ui_kit::tag::enabled(), |d| {
        d.child(
            div()
                .absolute()
                .left(gpui::px(cx - s / 2.))
                .top(gpui::px(cx - s / 2.))
                .size(gpui::px(s))
                .node("badge", || "profile-status-dot".into()),
        )
    });
    div()
        .when_some(src, |d, url| d.on_mouse_down(gpui::MouseButton::Right, image_menu::<H>(url)))
        .p(z(ring))
        .rounded_full()
        .bg(c(ring_color))
        .child(inner)
}

fn copy_username(i: &Info) -> impl IntoElement {
    let name = i.username.clone();
    let uid = i.user.as_deref().map_or(0, |u| u.id.0);
    phoenix_ui_kit::a11y::named(div().id(("profile-username-copy", uid)), gpui::Role::Button, || phoenix_i18n::t!("profile.copy_username"))
        .flex()
        .items_center()
        .cursor_pointer()
        .text_color(c(tok(idx::TEXT_STRONG)))
        .tooltip(phoenix_ui_kit::tooltip::tip(phoenix_i18n::t!("profile.copy_username")))
        .on_click(move |_, _, cx| {
            cx.stop_propagation();
            cx.write_to_clipboard(gpui::ClipboardItem::new_string(name.to_string()));
            phoenix_ui_kit::a11y::announce(phoenix_i18n::t!("settings.footer.debug_copied"), false);
        })
        .node("text", || "profile-username".into())
        .child(i.username.clone())
}

pub fn full_size_avatar(url: &str) -> String {
    match url.find("size=") {
        Some(at) => {
            let end = url[at..].find('&').map_or(url.len(), |e| at + e);
            format!("{}size=4096{}", &url[..at], &url[end..])
        }
        None if url.contains('?') => format!("{url}&size=4096"),
        None => format!("{url}?size=4096"),
    }
}

pub fn view_avatar(i: &Info) -> Option<impl Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static> {
    avatar_viewer(i.user.as_deref()?, i.display.clone())
}

pub fn avatar_viewer(user: &phoenix_model::User, name: SharedString) -> Option<impl Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static> {
    let url = match &user.avatar {
        ImageRef::Url(url) => url.clone(),
        ImageRef::Default(_) => return None,
    };
    Some(move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut gpui::App| {
        cx.stop_propagation();
        let full = SharedString::from(full_size_avatar(&url));
        let filename = full.rsplit('/').next().and_then(|f| f.split('?').next()).map_or_else(|| name.clone(), |f| SharedString::from(f.to_string()));
        phoenix_media::open_viewer(
            phoenix_media::ViewerImage { url: full.clone(), original: full, filename, width: 1024, height: 1024, author: None, video: None },
            cx,
        );
    })
}

pub fn name_block<H: HeaderHost>(i: &Info, big: bool, trailing: Option<AnyElement>) -> Div {
    name_block_with::<H>(i, big, trailing, false)
}

pub fn name_block_with<H: HeaderHost>(i: &Info, big: bool, trailing: Option<AnyElement>, underline_on_hover: bool) -> Div {
    name_block_clickable::<H>(i, big, trailing, underline_on_hover, None)
}

pub fn name_block_clickable<H: HeaderHost>(i: &Info, big: bool, trailing: Option<AnyElement>, underline_on_hover: bool, entity: Option<Entity<H>>) -> Div {
    use phoenix_text::fonts;
    let tag = i.user.as_deref().and_then(|u| u.tag.clone());
    let tag_guild = i.user.as_deref().and_then(|u| u.tag_guild);
    let pronouns = i.prof.map(|p| p.pronouns.clone()).filter(|p| !p.is_empty());
    let bot = i.user.as_deref().is_some_and(|u| u.bot);
    div()
        .flex()
        .flex_col()
        .child(
            div()
                .group(crate::note::NAME_ROW_GROUP)
                .flex()
                .items_center()
                .gap(z(4.))
                .child(
                    fonts::styled_name(div(), i.user.as_deref(), true)
                        .id(("profile-name-text", i.user.as_deref().map_or(0, |u| u.id.0)))
                        .text_size(z(if big { 24. } else { 20. }))
                        .line_height(z(if big { 32. } else { 24. }))
                        .font_weight(FontWeight::SEMIBOLD)
                        .when(fonts::name_style(i.user.as_deref()).is_none_or(|s| s.2.is_empty()), |d| d.text_color(c(tok(idx::TEXT_STRONG))))
                        .when(underline_on_hover, |d| d.hover(|s| s.underline()))
                        .text_ellipsis()
                        .node("heading", || "profile-display-name".into())
                        .child(H::name_text(i.display.clone(), i.user.as_deref(), if big { 24. } else { 20. })),
                )
                .when(bot, |d| d.child(phoenix_members_ui::parts::bot_tag_px(i.user.as_deref())))
                .children(trailing),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .when(bot, |d| d.mt(z(8.)))
                .gap_x(z(if bot || pronouns.is_some() { 6. } else { 9.33 }))
                .gap_y(z(if big { 4. } else { 2. }))
                .text_size(z(14.))
                .line_height(z(18.))
                .child(copy_username(i))
                .when_some(pronouns, |d, p| {
                    d.child(div().size(z(4.)).mx(z(1.)).rounded_full().bg(c(tok(idx::TEXT_DEFAULT))))
                        .child(div().mr(z(2.)).text_ellipsis().text_color(c(tok(idx::TEXT_DEFAULT))).node("text", || "profile-pronouns".into()).child(p))
                })
                .when_some(tag, |d, (t, badge)| d.child(guild_tag_pill(t, badge, tag_guild, entity)))
                .when_some(badges(i), |d, b| d.child(b)),
        )
}

fn guild_tag_pill<H: HeaderHost>(t: SharedString, badge: Option<SharedString>, guild_id: Option<Id>, entity: Option<Entity<H>>) -> impl IntoElement {
    let tip = phoenix_i18n::t!("tag_popout.tooltip", tag = t.as_ref());
    let tag_s = t.clone();
    let badge_s = badge.clone();
    div()
        .id(SharedString::from(format!("guild-tag-{t}")))
        .debug_selector(|| "profile-server-tag".into())
        .h(z(24.))
        .px(z(8.))
        .flex()
        .items_center()
        .rounded(z(8.))
        .border_1()
        .border_color(c(tok(idx::BORDER_MUTED)))
        .bg(c(tok(idx::BACKGROUND_MOD_SUBTLE)))
        .hover(|s| s.bg(c(tok(idx::BACKGROUND_MOD_STRONG))))
        .cursor_pointer()
        .map(|d| match guild_id.zip(entity.as_ref()) {
            Some(_) => phoenix_ui_kit::a11y::named(d, gpui::Role::Button, || tip.clone()),
            None => d,
        })
        .tooltip(phoenix_ui_kit::tooltip::tip(tip))
        .when_some(guild_id.zip(entity), |d, (gid, ent)| {
            d.on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation()).on_click(move |ev, w, cx| {
                cx.stop_propagation();
                ent.update(cx, |a, cx| a.open_tag_popout(gid, tag_s.clone(), badge_s.clone(), ev.position(), w, cx));
            })
        })
        .text_size(z(12.))
        .line_height(z(16.))
        .text_color(c(tok(idx::TEXT_STRONG)))
        .whitespace_nowrap()
        .when_some(badge, |d, b| d.child(img(b).size(z(14.)).mr(z(2.)).flex_none()))
        .child(t)
}

pub fn can_manage_roles<H: HeaderHost>(app: &H, guild: Id) -> bool {
    app.backend().guild_permissions(guild) & (ADMINISTRATOR | MANAGE_ROLES) != 0
}

pub fn member_role_ids<H: HeaderHost>(app: &H, guild: Id, user: Id) -> Vec<Id> {
    app.member_roles(guild, user).map(<[Id]>::to_vec).or_else(|| app.profile(user).map(|p| p.roles.clone())).unwrap_or_default()
}

pub fn role_removable<H: HeaderHost>(app: &H, guild: Id, target: Id, role: &Role) -> bool {
    let me = app.me().id;
    if role.connection {
        return target == me;
    }
    if role.managed || app.backend().guild_permissions(guild) & (ADMINISTRATOR | MANAGE_ROLES) == 0 {
        return false;
    }
    if app.guilds().iter().any(|g| g.id == guild && g.owner == Some(me)) {
        return true;
    }
    let mine = member_role_ids(app, guild, me);
    let guild_roles = app.guild_roles(guild);
    let top = guild_roles.iter().filter(|r| mine.contains(&r.id)).reduce(|b, r| if sorts_before(guild, r, b) { r } else { b });
    top.is_some_and(|t| sorts_before(guild, t, role))
}

pub fn mod_view_allowed<H: HeaderHost>(app: &H, guild: Option<Id>) -> bool {
    const KICK_MEMBERS: u64 = 1 << 1;
    const BAN_MEMBERS: u64 = 1 << 2;
    let Some(g) = guild else { return false };
    let perms = app.backend().guild_permissions(g);
    perms & (ADMINISTRATOR | MANAGE_GUILD | BAN_MEMBERS | KICK_MEMBERS | MODERATE_MEMBERS | MANAGE_ROLES | MANAGE_NICKNAMES) != 0
}

pub fn bio_block<H: HeaderHost>(bio: SharedString, clamp: bool, full: Option<(Id, Entity<H>)>) -> Div {
    let long = clamp && crate::bio::bio_is_long(&bio);
    let color = if full.is_some() { idx::TEXT_STRONG } else { idx::TEXT_DEFAULT };
    div()
        .flex()
        .flex_col()
        .child(div().text_size(z(14.)).line_height(z(18.)).node("text", || "profile-bio".into()).child(crate::bio::bio(&bio, clamp, c(tok(color)))))
        .when(long, |d| {
            d.child(
                div()
                    .id("profile-view-full-bio")
                    .mt(z(18.))
                    .text_size(z(12.))
                    .line_height(z(16.))
                    .text_color(c(tok(idx::TEXT_STRONG)))
                    .when_some(full, |d, (uid, e)| {
                        d.when(phoenix_base::prefs::underline_links(), |d| d.underline())
                            .cursor_pointer()
                            .hover(|s| s.underline())
                            .on_click(move |_, _, cx| e.update(cx, |a, cx| a.open_profile_modal(uid, cx)))
                    })
                    .child(phoenix_i18n::t!("profile.view_full_bio")),
            )
        })
}

pub fn mutual_guilds_in_rail_order<'a, H: HeaderHost>(p: &Profile, app: &'a H) -> Vec<&'a Guild> {
    app.guild_order().into_iter().filter(|id| p.mutual_guild_ids.contains(id)).filter_map(|id| app.guilds().iter().find(|g| g.id == id)).collect()
}

pub fn mutuals_row<H: HeaderHost>(p: &Profile, uid: Id, app: &H, e: &Entity<H>) -> Option<Div> {
    let friends = p.mutual_friends_count;
    let servers = p.mutual_guilds;
    if friends == 0 && servers == 0 {
        return None;
    }
    let both = friends > 0 && servers > 0;
    let (fs, lh) = if both { (12., 16.) } else { (14., 18.) };
    let text = move |t: SharedString| div().text_size(z(fs)).line_height(z(lh)).text_color(c(tok(idx::INTERACTIVE_TEXT_DEFAULT))).child(t);
    let section = |tab: u8, label: SharedString| {
        let e = e.clone();
        phoenix_ui_kit::a11y::named(div().id(("profile-mutuals", uid.0.wrapping_mul(8).wrapping_add(tab as u64))), gpui::Role::Button, || label)
            .flex()
            .items_center()
            .gap(z(4.))
            .py(z(4.))
            .cursor_pointer()
            .hover(|s| s.underline())
            .on_click(move |_, _, cx| e.update(cx, |a, cx| a.open_profile_modal_at(uid, tab, cx)))
    };
    let guilds = mutual_guilds_in_rail_order(p, app);
    let mut friends_sorted = p.mutual_friends.clone();
    phoenix_home_ui::friends::active_now::sort_by_affinity(&mut friends_sorted);
    let shown = friends_sorted.len();
    let stack = div().flex().children(friends_sorted.into_iter().take(3).enumerate().map(|(n, u)| {
        div().when(n < 2.min(shown.saturating_sub(1)), |d| d.mr(z(-3.))).child(phoenix_ui_kit::avatar::avatar(Some(&u), 16.))
    }));
    Some(
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_x(z(6.))
            .gap_y(z(2.))
            .when(friends > 0, |d| {
                let label: SharedString = if friends == 1 {
                    phoenix_i18n::t!("profile.mutual_friends_one", n = friends)
                } else {
                    phoenix_i18n::t!("profile.mutual_friends", n = friends)
                };
                d.child(section(TAB_FRIENDS, label.clone()).when(!p.mutual_friends.is_empty(), |s| s.child(stack)).child(text(label)))
            })
            .when(both, |d| d.child(div().size(z(4.)).rounded_full().bg(c(tok(idx::INTERACTIVE_TEXT_DEFAULT)))))
            .when(servers > 0, |d| {
                let label: SharedString = if servers == 1 {
                    phoenix_i18n::t!("profile.mutual_servers_one", n = servers)
                } else {
                    phoenix_i18n::t!("profile.mutual_servers", n = servers)
                };
                d.child(section(TAB_SERVERS, label.clone()).when(friends == 0, |s| s.children(mutual_guild_stack(&guilds))).child(text(label)))
            }),
    )
}

pub fn ensure_avatar_colour<H: HeaderHost>(app: &H, uid: Id, cx: &mut gpui::App) {
    let prof = app.profile(uid);
    if prof.is_some_and(|p| p.banner.is_some() || p.accent.is_some()) {
        return;
    }
    if let Some(ImageRef::Url(u)) = app.cached_user(uid).map(|u| &u.avatar) {
        phoenix_chat_ui::avatar_color::ensure(u, cx);
    }
}

#[cfg(test)]
mod gif_tag_tests {
    use super::shows_gif_tag;

    #[test]
    fn gif_tag_marks_a_still_animated_banner_only() {
        assert!(shows_gif_tag(true, false, false));
        assert!(!shows_gif_tag(true, true, false));
        assert!(!shows_gif_tag(true, false, true));
        assert!(!shows_gif_tag(false, false, false));
    }
}
