use gpui::{AnyElement, Div, FontWeight, Pixels, Point, SharedString, div, img, prelude::*, px};
use phoenix_backend::types::presence::{Activity, ActivityKind, Badge, Profile};
use phoenix_model::{Id, ImageRef};
use phoenix_theme::{c, generated::idx, tok, z};

thread_local! {
    static ROW_ANCHORS: std::cell::RefCell<std::collections::HashMap<u64, gpui::Bounds<Pixels>>> = std::cell::RefCell::new(std::collections::HashMap::new());
}

pub const POPOUT_W: f32 = 300.;

pub const POPOUT_EDGE: f32 = 12.;

pub const THEMED_PAD: f32 = 2.;

pub fn popout_width(themed: bool) -> f32 {
    if themed { POPOUT_W + THEMED_PAD * 2. } else { POPOUT_W }
}

pub const POPOUT_SPACING: f32 = 16.;

pub const PROFILE_ATTEMPTS: u32 = 3;

pub fn profile_attempt_guild(guild: Option<Id>, attempt: u32) -> Option<Id> {
    if attempt + 1 == PROFILE_ATTEMPTS { None } else { guild }
}

pub fn note_row_anchor(user: Id, b: gpui::Bounds<Pixels>) {
    ROW_ANCHORS.with(|m| {
        let mut m = m.borrow_mut();
        if m.len() > 512 {
            m.clear();
        }
        m.insert(user.0, b);
    });
}

pub fn row_anchor(user: Id) -> Option<gpui::Bounds<Pixels>> {
    ROW_ANCHORS.with(|m| m.borrow().get(&user.0).copied())
}

pub fn popout_origin(at: Point<Pixels>, anchor: Option<gpui::Bounds<Pixels>>, w: f32) -> (Pixels, Pixels) {
    match anchor {
        Some(b) => ((b.left() - px(w + POPOUT_SPACING)).max(px(POPOUT_EDGE)), b.top().max(px(0.))),
        None => ((at.x - px(w + POPOUT_SPACING)).max(z(8.)), (at.y - z(50.)).max(z(8.))),
    }
}

pub const BESIDE_SPACING: f32 = 8.;

pub fn beside_origin(b: gpui::Bounds<Pixels>, viewport_w: Pixels, w: f32) -> (Pixels, Pixels) {
    let right = b.right() + px(BESIDE_SPACING);
    let x = if right + px(w + POPOUT_EDGE) <= viewport_w { right } else { (b.left() - px(w + BESIDE_SPACING)).max(px(POPOUT_EDGE)) };
    (x, b.top().max(px(0.)))
}

pub const MODAL_W: f32 = 962.;

pub const MODAL_H: f32 = 800.;

pub const EDIT_PANEL_INNER: f32 = 240.;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ModalBox {
    pub w: f32,
    pub h: f32,
    pub radius: f32,
    pub border_block: bool,
    pub border_inline: bool,
    pub system_bar: f32,
    pub panel: f32,
}

pub fn modal_box(vw: f32, vh: f32, editing: bool) -> ModalBox {
    let tall = vh >= 785.;
    let wide = vw >= 929.;
    let editing = editing && vw > 928.;
    let (w, panel) = match (editing, vw >= 1169.) {
        (true, true) => ((MODAL_W + EDIT_PANEL_INNER).min(vw - 96.), EDIT_PANEL_INNER + 2.),
        (true, false) => (vw, EDIT_PANEL_INNER + 1.),
        (false, _) if wide => (MODAL_W.min(vw - 96.), 0.),
        (false, _) => (vw, 0.),
    };
    let h = if tall { MODAL_H.min(vh - 96.) } else { vh }.max(550.);
    let rounded = tall && if editing { vw >= 1169. } else { wide };
    ModalBox { w, h, radius: if rounded { 16. } else { 0. }, border_block: tall, border_inline: wide, system_bar: if tall { 0. } else { 32. }, panel }
}

pub fn modal_profile_w(vw: f32, editing: bool) -> f32 {
    let off = if editing && vw >= 1169. {
        (EDIT_PANEL_INNER + 2. + 96.) * 0.455
    } else if editing && vw > 928. {
        (EDIT_PANEL_INNER + 1.) * 0.455
    } else if vw >= 929. {
        48. * 0.91
    } else {
        0.
    };
    (vw * 0.455 - off).clamp(300., 400.)
}

pub fn section_title(t: SharedString) -> Div {
    div()
        .text_size(z(12.))
        .line_height(z(16.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(c(tok(idx::TEXT_STRONG)))
        .mb(z(4.))
        .child(t)
}

pub fn activity_header(a: &Activity) -> Option<SharedString> {
    Some(match a.kind {
        ActivityKind::Custom => return None,
        ActivityKind::Playing => phoenix_i18n::t!("activity.playing"),
        ActivityKind::Streaming if ["twitch", "youtube"].contains(&a.name.to_lowercase().as_str()) => phoenix_i18n::t!("activity.streaming_platform", name = a.name),
        ActivityKind::Streaming => phoenix_i18n::t!("activity.live"),
        ActivityKind::Listening => phoenix_i18n::t!("activity.listening", name = a.name),
        ActivityKind::Watching => phoenix_i18n::t!("activity.watching", name = a.name),
        ActivityKind::Competing => phoenix_i18n::t!("activity.competing"),
    })
}

pub fn activity_block(a: &Activity, big: bool, bot: bool) -> Option<AnyElement> {
    let title = activity_header(a)?;
    let spotify = a.is_spotify();
    let line1 = if spotify { a.details.clone() } else if a.kind == ActivityKind::Streaming { a.details.clone().or_else(|| Some(a.name.clone())) } else { Some(a.name.clone()) };
    let mut lines: Vec<SharedString> = Vec::new();
    if spotify {
        if let Some(s) = &a.state {
            lines.push(phoenix_i18n::t!("activity.by", s = s));
        }
    } else {
        lines.extend(a.details.clone().filter(|_| a.kind != ActivityKind::Streaming));
        lines.extend(a.state.clone());
    }
    if let Some(start) = a.start.filter(|_| !bot) {
        let mins = (chrono::Utc::now().timestamp_millis() - start).max(0) / 60_000;
        lines.push(if mins >= 60 { format!("{}:{:02}:00", mins / 60, mins % 60) } else { format!("{mins}:00") }.into());
    }
    let s = if big { 60. } else { 48. };
    let art: Option<AnyElement> = (!bot).then(|| match &a.image {
        Some(u) => img(u.clone()).size(z(s)).rounded(z(8.)).flex_none().into_any_element(),
        None => div().size(z(s)).rounded(z(8.)).flex_none().bg(c(tok(idx::BACKGROUND_MOD_NORMAL))).into_any_element(),
    });
    Some(
        div()
            .flex()
            .flex_col()
            .gap(z(8.))
            .p(z(if big { 12. } else { 8. }))
            .rounded(z(if big { 12. } else { 8. }))
            .bg(c(tok(idx::USER_PROFILE_OVERLAY_BACKGROUND_HOVER)))
            .border_1()
            .border_color(c(tok(idx::BORDER_SUBTLE)))
            .child(
                div()
                    .text_size(z(12.))
                    .line_height(z(16.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(c(tok(idx::TEXT_DEFAULT)))
                    .text_ellipsis()
                    .child(title),
            )
            .child(
                div()
                    .flex()
                    .gap(z(if big { 12. } else { 8. }))
                    .items_center()
                    .children(art)
                    .child(
                        div()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(z(4.))
                            .when_some(line1, |d, l| {
                                d.child(
                                    div()
                                        .text_size(z(14.))
                                        .line_height(z(18.))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(c(tok(idx::TEXT_STRONG)))
                                        .text_ellipsis()
                                        .child(l),
                                )
                            })
                            .children(lines.into_iter().map(|l| {
                                div()
                                    .text_size(z(12.))
                                    .line_height(z(16.))
                                    .text_color(c(tok(idx::TEXT_DEFAULT)))
                                    .text_ellipsis()
                                    .child(l)
                            })),
                    ),
            )
            .into_any_element(),
    )
}

pub fn section_heading(t: SharedString) -> Div {
    div()
        .text_size(z(12.))
        .line_height(z(16.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(c(tok(idx::TEXT_SUBTLE)))
        .child(phoenix_ui_kit::bidi::label(t))
}

pub struct Info<'a> {
    pub user: Option<std::borrow::Cow<'a, phoenix_model::User>>,
    pub prof: Option<&'a Profile>,
    pub presence: phoenix_model::Presence,
    pub acts: &'a [Activity],
    pub custom: Option<SharedString>,
    pub display: SharedString,
    pub username: SharedString,
    pub accent: u32,
    pub roles: Vec<phoenix_model::Role>,
}

pub fn banner_animates(only_hover: bool, gif_autoplay: bool, hovered: bool, focused: bool) -> bool {
    if only_hover || !gif_autoplay { hovered } else { focused }
}

pub fn badges(i: &Info) -> Option<Div> {
    let b = i.prof.map(|p| p.badges.as_slice()).unwrap_or_default();
    let managed = !i.user.as_deref().is_some_and(|u| u.bot);
    (!b.is_empty()).then(|| {
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(z(2.))
            .my(z(1.))
            .when(managed, |d| d.px(z(2.)).rounded(z(8.)).bg(c(tok(idx::BACKGROUND_MOD_SUBTLE))).border_1().border_color(c(tok(idx::BORDER_MUTED))))
            .children({
                let (shown, hidden) = crate::bio::split_badges(b, i.user.as_deref().is_some_and(|u| u.bot));
                shown
                    .iter()
                    .enumerate()
                    .map(|(n, b)| badge_icon(b, n).into_any_element())
                    .chain((hidden > 0).then(|| crate::bio::overflow_slot(hidden).into_any_element()))
                    .collect::<Vec<_>>()
            })
    })
}

pub fn badge_tip(b: &Badge) -> phoenix_ui_kit::tooltip::BadgeTip {
    let Some(t) = &b.tip else {
        return phoenix_ui_kit::tooltip::BadgeTip { icon: b.icon.clone(), eyebrow: None, title: b.description.clone(), body: None, animated: false, nitro: false };
    };
    let animated = t.animated_icon.clone().filter(|_| !phoenix_base::prefs::reduced_motion());
    phoenix_ui_kit::tooltip::BadgeTip {
        icon: animated.clone().or_else(|| t.static_icon.clone()).unwrap_or_else(|| b.icon.clone()),
        eyebrow: t.eyebrow.clone(),
        title: t.title.clone(),
        body: t.body.clone(),
        animated: animated.is_some(),
        nitro: t.nitro,
    }
}

pub fn badge_icon(b: &Badge, n: usize) -> gpui::Stateful<Div> {
    use phoenix_ui_kit::tooltip::Tipped as _;
    let link = b.link.clone();
    phoenix_ui_kit::a11y::named(div().id(("profile-badge", n as u64)), gpui::Role::Button, || badge_tip(b).title)
        .flex_none()
        .size(z(20.))
        .when(link.is_some(), |d| d.cursor_pointer())
        .child(img(b.icon.clone()).size_full())
        .tip_badge(badge_tip(b))
        .on_click(move |_, _, cx| {
            if let Some(l) = &link {
                cx.stop_propagation();
                cx.open_url(l);
            }
        })
}

pub fn role_pill_w(text: f32, r: &phoenix_model::Role, removable: bool) -> f32 {
    2. + 2. + 12. + 8. + (if r.connection { 16. } else { 0. }) + text + (if r.icon.is_some() { 16. } else { 0. }) + (if removable { 23. } else { 8. })
}

pub fn roles_fit(widths: &[f32], second_row: f32) -> (usize, usize) {
    let mut shown = 0;
    let mut row2 = 0;
    for row in 0..2 {
        if row == 1 {
            row2 = shown;
        }
        let cap = if row == 1 { second_row } else { ROLE_ROW_W };
        let mut used = 0.;
        while shown < widths.len() {
            let w = widths[shown].min(cap);
            if used + w > cap {
                break;
            }
            used += w + 4.;
            shown += 1;
        }
    }
    (shown, row2)
}

pub fn sorts_before(guild: Id, a: &phoenix_model::Role, b: &phoenix_model::Role) -> bool {
    let everyone = |r: &phoenix_model::Role| r.id == guild;
    match (everyone(a), everyone(b)) {
        (true, _) => false,
        (false, true) => true,
        _ if a.position != b.position => a.position > b.position,
        _ => a.id < b.id,
    }
}

pub fn mutual_guild_icon(g: &phoenix_model::Guild, notched: bool) -> gpui::AnyElement {
    const SIZE: f32 = 16.;
    match &g.icon {
        ImageRef::Url(u) if notched => phoenix_ui_kit::squircle::notched_image(u.clone(), SIZE).size(z(SIZE)).into_any_element(),
        ImageRef::Url(u) => phoenix_ui_kit::squircle::image(u.clone(), SIZE).size(z(SIZE)).into_any_element(),
        _ => div()
            .relative()
            .size(z(SIZE))
            .flex()
            .items_center()
            .justify_center()
            .child(if notched {
                phoenix_ui_kit::squircle::notched_fill(c(tok(idx::BACKGROUND_SURFACE_HIGH)), SIZE).absolute().top_0().left_0().size_full().into_any_element()
            } else {
                phoenix_ui_kit::squircle::shape().absolute().top_0().left_0().size_full().text_color(c(tok(idx::BACKGROUND_SURFACE_HIGH))).into_any_element()
            })
            .child(div().text_size(z(6.)).line_height(z(8.)).font_weight(gpui::FontWeight::MEDIUM).text_color(c(tok(idx::TEXT_DEFAULT))).child(g.acronym.clone()))
            .into_any_element(),
    }
}

pub fn mutual_guild_stack(guilds: &[&phoenix_model::Guild]) -> Option<Div> {
    if guilds.is_empty() {
        return None;
    }
    let shown = guilds.len().min(3);
    Some(div().flex().flex_none().items_center().children(guilds.iter().take(shown).enumerate().map(|(n, g)| {
        let last = n + 1 == shown;
        div().flex_none().when(!last, |d| d.mr(z(-3.))).child(mutual_guild_icon(g, !last))
    })))
}

pub fn mana_button(id: impl Into<gpui::ElementId>, label: impl Into<SharedString>, primary: bool, md: bool) -> gpui::Stateful<Div> {
    mana_button_icon(id, label, None, primary, md)
}

pub fn mana_button_icon(id: impl Into<gpui::ElementId>, label: impl Into<SharedString>, icon: Option<&str>, primary: bool, md: bool) -> gpui::Stateful<Div> {
    let (bg, hover, fg, border) = if primary {
        (
            idx::CONTROL_PRIMARY_BACKGROUND_DEFAULT,
            idx::CONTROL_PRIMARY_BACKGROUND_HOVER,
            idx::CONTROL_PRIMARY_TEXT_DEFAULT,
            idx::CONTROL_PRIMARY_BORDER_DEFAULT,
        )
    } else {
        (
            idx::CONTROL_SECONDARY_BACKGROUND_DEFAULT,
            idx::CONTROL_SECONDARY_BACKGROUND_HOVER,
            idx::CONTROL_SECONDARY_TEXT_DEFAULT,
            idx::CONTROL_SECONDARY_BORDER_DEFAULT,
        )
    };
    let label: SharedString = label.into();
    let root = div().id(id);
    let root = if label.is_empty() { root } else { phoenix_ui_kit::a11y::named(root, gpui::Role::Button, || label.clone()) };
    root
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .h(z(if md { 40. } else { 32. }))
        .min_w(z(if md { 100. } else { 60. }))
        .px(z(if md { 16. } else { 12. }))
        .rounded(z(8.))
        .border_1()
        .border_color(c(tok(border)))
        .bg(c(tok(bg)))
        .hover(move |s| s.bg(c(tok(hover))))
        .cursor_pointer()
        .text_size(z(14.))
        .line_height(z(16.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(c(tok(fg)))
        .whitespace_nowrap()
        .when_some(icon, |d, i| d.gap(z(8.)).child(gpui::svg().path(phoenix_theme::icons::path(i)).size(z(16.)).flex_none().text_color(c(tok(fg)))))
        .child(label)
}

pub fn banner_button(id: impl Into<gpui::ElementId>, icon: &str) -> gpui::Stateful<Div> {
    div()
        .id(id)
        .size(z(32.))
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .cursor_pointer()
        .bg(c(tok(idx::CONTROL_OVERLAY_SECONDARY_BACKGROUND_DEFAULT)))
        .hover(|s| s.bg(c(tok(idx::CONTROL_OVERLAY_SECONDARY_BACKGROUND_ACTIVE))))
        .border_1()
        .border_color(c(tok(idx::OPACITY_WHITE_8)))
        .child(gpui::svg().path(phoenix_theme::icons::path(icon)).size(z(16.)).text_color(c(tok(idx::WHITE))))
}

pub fn theme_backdrop(t: (u32, u32), footer: f32) -> [Div; 3] {
    theme_backdrop_at(t, 105., footer, 8., 8.)
}

pub fn theme_backdrop_at((primary, secondary): (u32, u32), banner: f32, footer: f32, top_r: f32, bottom_r: f32) -> [Div; 3] {
    [
        div().absolute().top_0().left_0().right_0().h(z(banner)).rounded_t(z(top_r)).bg(c(primary)),
        div()
            .absolute()
            .top(z(banner))
            .left_0()
            .right_0()
            .bottom(z(footer))
            .when(banner <= 0., |d| d.rounded_t(z(top_r)))
            .when(footer <= 0., |d| d.rounded_b(z(bottom_r)))
            .bg(gpui::linear_gradient(
                180.,
                gpui::linear_color_stop(c(primary), 0.),
                gpui::linear_color_stop(c(secondary), 1.),
            )),
        div().absolute().left_0().right_0().bottom_0().h(z(footer)).rounded_b(z(bottom_r)).bg(c(secondary)),
    ]
}

pub fn popout_shadow() -> Vec<gpui::BoxShadow> {
    vec![
        gpui::BoxShadow {
            color: gpui::hsla(0., 0., 1., 0.08),
            offset: gpui::point(z(0.), z(0.)),
            blur_radius: z(0.),
            spread_radius: z(1.),
            inset: false,
        },
        gpui::BoxShadow {
            color: gpui::hsla(0., 0., 0., 0.24),
            offset: gpui::point(z(0.), z(12.)),
            blur_radius: z(24.),
            spread_radius: z(0.),
            inset: false,
        },
    ]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModalActions {
    Own,
    Hidden,
    Others,
}

pub fn modal_actions(me: bool, rel: phoenix_backend::types::home::RelationshipKind) -> ModalActions {
    if rel == phoenix_backend::types::home::RelationshipKind::Blocked {
        ModalActions::Hidden
    } else if me {
        ModalActions::Own
    } else {
        ModalActions::Others
    }
}

pub fn mutual_tab_label<N: PartialEq + Default + std::fmt::Display>(n: N, none: &str, some: &str) -> SharedString {
    if n == N::default() { phoenix_i18n::t!(none) } else { phoenix_i18n::t!(some, n = n) }
}

pub const ROLE_ROW_W: f32 = 268.;
pub const FULL_ROLE_ROW_W: f32 = 336.;

#[cfg(test)]
mod modal_box_tests {
    use super::{modal_box, modal_profile_w};

    #[test]
    fn modal_follows_the_client_media_queries() {
        let b = modal_box(1536., 788., false);
        assert_eq!((b.w, b.h, b.radius, b.system_bar), (962., 692., 16., 0.));
        let b = modal_box(1280., 700., false);
        assert_eq!((b.w, b.h, b.radius, b.system_bar, b.border_block), (962., 700., 0., 32., false));
        let b = modal_box(900., 900., false);
        assert_eq!((b.w, b.radius, b.border_inline), (900., 0., false));
        let b = modal_box(1536., 788., true);
        assert_eq!((b.w, b.h, b.panel, b.radius), (1202., 692., 242., 16.));
        let b = modal_box(1000., 800., true);
        assert_eq!((b.w, b.panel, b.radius), (1000., 241., 0.));
        assert_eq!(modal_box(1536., 500., false).h, 550.);
        assert_eq!(modal_profile_w(1536., true), 400.);
        assert_eq!(modal_profile_w(700., false), 318.5);
    }
}

#[cfg(test)]
mod popout_origin_tests {
    use super::{POPOUT_W, beside_origin, popout_origin, popout_width};
    use gpui::{Bounds, point, px, size};

    #[test]
    fn themed_popout_is_four_pixels_wider_and_keeps_its_right_edge() {
        assert_eq!(popout_width(false), 300.);
        assert_eq!(popout_width(true), 304.);
        let row = Bounds { origin: point(px(1020.), px(318.)), size: size(px(244.), px(44.)) };
        assert_eq!(popout_origin(point(px(1100.), px(340.)), Some(row), popout_width(true)).0, px(700.));
    }

    #[test]
    fn member_popout_sits_left_of_the_row_at_its_top_like_the_client_layer() {
        let row = Bounds { origin: point(px(1020.), px(318.)), size: size(px(244.), px(44.)) };
        assert_eq!(popout_origin(point(px(1100.), px(340.)), Some(row), POPOUT_W), (px(704.), px(318.)));
        let left = Bounds { origin: point(px(200.), px(40.)), size: size(px(244.), px(44.)) };
        assert_eq!(popout_origin(point(px(210.), px(50.)), Some(left), POPOUT_W).0, px(12.));
    }

    #[test]
    fn message_author_popout_opens_right_of_the_name_and_flips_near_the_edge() {
        let name = Bounds { origin: point(px(447.), px(539.)), size: size(px(49.), px(21.)) };
        assert_eq!(beside_origin(name, px(1280.), POPOUT_W), (px(504.), px(539.)));
        let far = Bounds { origin: point(px(1100.), px(200.)), size: size(px(60.), px(21.)) };
        assert_eq!(beside_origin(far, px(1280.), POPOUT_W), (px(792.), px(200.)));
    }
}

#[cfg(test)]
mod role_order_tests {
    use super::sorts_before;
    use phoenix_model::{Id, Role};

    fn role(id: u64, position: i32) -> Role {
        Role { id: Id(id), name: "r".into(), color: None, position, hoist: false, icon: None, managed: false, connection: false }
    }

    #[test]
    fn higher_role_matches_the_client_comparator() {
        let g = Id(1);
        assert!(sorts_before(g, &role(10, 5), &role(11, 3)));
        assert!(!sorts_before(g, &role(11, 3), &role(10, 5)));
        assert!(sorts_before(g, &role(10, 4), &role(11, 4)));
        assert!(!sorts_before(g, &role(11, 4), &role(10, 4)));
        assert!(sorts_before(g, &role(10, 0), &role(1, 0)));
        assert!(!sorts_before(g, &role(1, 0), &role(10, 0)));
        assert!(!sorts_before(g, &role(10, 4), &role(10, 4)));
    }
}

#[cfg(test)]
mod role_fit_tests {
    use super::{role_pill_w, roles_fit};
    use phoenix_model::{Id, Role};

    #[test]
    fn role_pill_reserves_dot_link_name_icon_and_remove_like_the_client() {
        let mut r = Role { id: Id(2), name: "r".into(), color: None, position: 1, hoist: false, icon: None, managed: false, connection: false };
        assert_eq!(role_pill_w(40., &r, false), 2. + 2. + 12. + 8. + 40. + 8.);
        r.icon = Some("https://cdn.discordapp.com/role-icons/2/a.webp".into());
        assert_eq!(role_pill_w(40., &r, false), 2. + 2. + 12. + 8. + 40. + 16. + 8.);
        r.connection = true;
        assert_eq!(role_pill_w(40., &r, true), 2. + 2. + 12. + 8. + 16. + 40. + 16. + 23.);
    }

    #[test]
    fn roles_fill_two_rows_like_the_client() {
        assert_eq!(roles_fit(&[100., 100., 100.], 230.), (3, 2));
        assert_eq!(roles_fit(&[100., 100., 100., 100., 100.], 230.), (4, 2));
        assert_eq!(roles_fit(&[300., 300., 300.], 230.), (2, 1));
        assert_eq!(roles_fit(&[], 230.), (0, 0));
    }
}

#[cfg(test)]
mod activity_header_tests {
    use super::activity_header;
    use phoenix_backend::types::presence::{Activity, ActivityKind};

    fn streaming(name: &str) -> Activity {
        Activity {
            kind: ActivityKind::Streaming,
            name: name.to_owned().into(),
            details: None,
            state: None,
            emoji: None,
            url: None,
            display_type: None,
            image: None,
            start: None,
            application_id: None,
            party: None,
            platform: None,
            flags: 0,
            ..Default::default()
        }
    }

    #[test]
    fn own_profile_modal_shows_the_disabled_message_row_like_the_client() {
        use super::{ModalActions, modal_actions};
        use phoenix_backend::types::home::RelationshipKind as R;
        assert_eq!(modal_actions(true, R::None), ModalActions::Own);
        assert_eq!(modal_actions(true, R::Friend), ModalActions::Own);
        assert_eq!(modal_actions(false, R::Friend), ModalActions::Others);
        assert_eq!(modal_actions(false, R::None), ModalActions::Others);
        assert_eq!(modal_actions(false, R::Blocked), ModalActions::Hidden);
    }

    #[test]
    fn empty_mutual_tabs_use_the_client_none_label() {
        assert_eq!(super::mutual_tab_label(0u32, "profile.tab_no_mutual_friends", "profile.mutual_friends"), phoenix_i18n::t!("profile.tab_no_mutual_friends"));
        assert_eq!(super::mutual_tab_label(3usize, "profile.tab_no_mutual_servers", "profile.mutual_servers"), phoenix_i18n::t!("profile.mutual_servers", n = 3));
    }

    #[test]
    fn streaming_header_names_only_known_platforms() {
        assert_eq!(activity_header(&streaming("Twitch")), Some(phoenix_i18n::t!("activity.streaming_platform", name = "Twitch")));
        assert_eq!(activity_header(&streaming("youtube")), Some(phoenix_i18n::t!("activity.streaming_platform", name = "youtube")));
        assert_eq!(activity_header(&streaming("J'aime bien ce point violet.")), Some(phoenix_i18n::t!("activity.live")));
        let mut custom = streaming("x");
        custom.kind = ActivityKind::Custom;
        assert_eq!(activity_header(&custom), None);
    }
}

#[cfg(test)]
mod banner_gate_tests {
    use super::banner_animates;

    #[test]
    fn banner_follows_the_client_can_animate_rule() {
        assert!(banner_animates(false, true, false, true));
        assert!(!banner_animates(false, true, true, false));
        assert!(!banner_animates(false, false, false, true));
        assert!(banner_animates(false, false, true, false));
        assert!(!banner_animates(true, true, false, true));
        assert!(banner_animates(true, true, true, true));
    }
}
