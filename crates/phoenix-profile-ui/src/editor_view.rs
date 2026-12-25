use gpui::{AnyElement, Context, Div, FontWeight, IntoElement, ParentElement, SharedString, Styled, Window, div, img, prelude::*, px};
use gpui_component::input::{Input, InputState, Textarea, TextareaState};
use phoenix_backend::backend::Backend;
use phoenix_backend::types::collectibles;
use phoenix_host::AppHost;
use phoenix_i18n::t;
use phoenix_model::Id;
use phoenix_settings_ui::editor::EditorState;
use phoenix_settings_ui::{profile_activity, widget_add};
use phoenix_text::fonts;
use phoenix_theme::{c, generated::idx, icons, tok, z};
use phoenix_ui_kit::avatar::{avatar, avatar_with_status};
use phoenix_ui_kit::controls::{self, BtnKind};
use phoenix_ui_kit::guild_icon::guild_icon;
use phoenix_ui_kit::tooltip;
use phoenix_ui_kit::tag::Tag as _;

use crate::editor::*;
use crate::parts::{ModalBox, modal_box};
use crate::sections::{SectionsHost, format_date, member_since_section, wishlist_panel};
use crate::{board, fx, note, voice, widgets};

pub trait EditorHost: AppHost + SectionsHost {
    fn editor(&self) -> Option<&EditorState>;
    fn editor_mut(&mut self) -> Option<&mut EditorState>;
    fn editor_init(&mut self, cx: &mut Context<Self>);
    fn editor_switch_scope(&mut self, scope: Option<Id>, cx: &mut Context<Self>);
    fn editor_reset(&mut self, cx: &mut Context<Self>);
    fn editor_save(&mut self, cx: &mut Context<Self>);
    fn editor_name_text(&self, text: SharedString, size: f32) -> AnyElement;
    fn open_collectibles(&mut self, kind: collectibles::Kind, cx: &mut Context<Self>);
    fn editor_collectible_picker(&self, cx: &mut Context<Self>) -> Option<AnyElement>;
    fn editor_widget_add(&self, viewport_h: f32, cx: &mut Context<Self>) -> Option<AnyElement>;
    fn editor_game_drafts(&self, strong: gpui::Hsla, muted: gpui::Hsla, card: gpui::Hsla, cx: &mut Context<Self>) -> Vec<Div>;
    fn editor_effect(&self, c: &collectibles::Collectible, w: f32, cx: &mut Context<Self>) -> Option<AnyElement>;
    fn editor_roles(&self, scope: Option<Id>, cx: &mut Context<Self>) -> Option<Div>;
    fn editor_status(&self, scope: Option<Id>, themed: bool, cx: &mut Context<Self>) -> Option<AnyElement>;
    fn editor_current_activity(&self, scope: Option<Id>, col: voice::Colors, cx: &mut Context<Self>) -> Option<Div>;
    fn close_settings(&mut self);
    fn close_profile_page(&mut self);
    fn unsaved_block() -> bool;
    fn open_editor_menu(&mut self, banner: bool, pos: gpui::Point<gpui::Pixels>, window: &mut Window);
}

pub fn pick_image<H: EditorHost>(banner: bool, cx: &mut Context<H>) {
    let rx = cx.prompt_for_paths(gpui::PathPromptOptions { files: true, directories: false, multiple: false, prompt: None });
    cx.spawn(async move |this, cx| {
        if let Ok(Ok(Some(mut paths))) = rx.await
            && let Some(p) = paths.pop()
        {
            let _ = this.update(cx, |this, cx| {
                if let Some(e) = this.editor_mut() {
                    if banner {
                        e.banner = Some(p);
                        e.banner_cleared = false;
                    } else {
                        e.avatar = Some(p);
                        e.avatar_cleared = false;
                    }
                }
                cx.notify();
            });
        }
    })
    .detach();
}

pub fn ensure_inputs<H: EditorHost>(app: &H, window: &mut Window, cx: &mut Context<H>) {
    let Some(e) = app.editor() else { return };
    if !e.rebuild {
        return;
    }
    cx.defer_in(window, |a, window, cx| {
        let Some(e) = a.editor_mut() else { return };
        if !e.rebuild {
            return;
        }
        let o = e.original.clone();
        let name = cx.new(|cx| InputState::new(window, cx).default_value(o.name.clone()));
        let hint = if e.scope.is_some() { t!("pe.server_pronouns") } else { t!("pe.add_pronouns") };
        let pronouns = cx.new(|cx| InputState::new(window, cx).placeholder(hint).default_value(o.pronouns.clone()));
        let bio = cx.new(|cx| TextareaState::new(window, cx).auto_grow(1, 10).default_value(o.bio.clone()));
        let subs = vec![cx.observe(&name, |_, _, cx| cx.notify()), cx.observe(&pronouns, |_, _, cx| cx.notify()), cx.observe(&bio, |_, _, cx| cx.notify())];
        let Some(e) = a.editor_mut() else { return };
        e.name = Some(name);
        e.pronouns = Some(pronouns);
        e.bio = Some(bio);
        e.subs = subs;
        e.rebuild = false;
        cx.notify();
    });
}
fn scope_name<H: EditorHost>(app: &H, scope: Option<Id>) -> SharedString {
    match scope.and_then(|g| app.guilds().iter().find(|x| x.id == g)) {
        Some(g) => g.name.clone(),
        None => t!("sp.pf.main"),
    }
}

pub fn styles_panel<H: EditorHost>(app: &H, e: &EditorState, modal: Option<ModalBox>, cx: &mut Context<H>) -> Div {
    let nitro = app.backend().has_premium();
    let locked = !nitro;
    let me = app.me();
    let header = div()
        .flex()
        .items_center()
        .justify_between()
        .px(z(8.))
        .py(z(4.))
        .gap(z(4.))
        .border_b_1()
        .border_color(c(tok(idx::BORDER_SUBTLE)))
        .when(modal.is_some(), |d| d.flex_row_reverse())
        .when(modal.is_some(), |d| {
            d.child(
                div()
                    .id("pe-hide-styles")
                    .size(z(32.))
                    .flex_none()
                    .rounded(z(8.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(|s| s.bg(c(tok(idx::CONTROL_ICON_ONLY_BACKGROUND_HOVER))))
                    .child(gpui::svg().path(icons::path("double-chevron-right")).size(z(16.)).text_color(c(tok(idx::CONTROL_ICON_ONLY_ICON_DEFAULT))))
                    .tooltip(tooltip::tip(t!("pe.hide_styles")))
                    .on_click(cx.listener(|a, _, _, cx| {
                        if let Some(e) = a.editor_mut() {
                            e.collapsed = true;
                            e.slide = Some(std::time::Instant::now());
                            e.switcher_open = false;
                        }
                        cx.notify();
                    })),
            )
        })
        .child(
            div().py(z(4.)).child(
                div()
                    .tag(|| "pe-scope".into())
                    .id("pe-scope")
                    .flex()
                    .items_center()
                    .gap(z(4.))
                    .pt(z(8.))
                    .pr(z(4.))
                    .pb(z(4.))
                    .pl(z(8.))
                    .rounded(z(8.))
                    .cursor_pointer()
                    .when(e.switcher_open, |d| d.bg(c(tok(idx::BACKGROUND_MOD_NORMAL))))
                    .hover(|s| s.bg(c(tok(idx::BACKGROUND_MOD_SUBTLE))))
                    .text_size(z(16.))
                    .line_height(z(20.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(c(tok(idx::TEXT_STRONG)))
                    .children(e.scope.and_then(|g| app.guilds().iter().find(|x| x.id == g)).map(|g| {
                        div().flex_none().rounded(z(4.)).overflow_hidden().child(guild_icon(Some(&g.icon), &g.name, 20.))
                    }))
                    .child(div().max_w(z(150.)).truncate().child(scope_name(app, e.scope)))
                    .child(
                        gpui::svg()
                            .path(icons::path("chevron"))
                            .size(z(18.))
                            .text_color(c(tok(idx::ICON_STRONG)))
                            .when(e.switcher_open, |s| s.with_transformation(gpui::Transformation::rotate(gpui::radians(std::f32::consts::PI)))),
                    )
                    .on_click(cx.listener(|a, _, _, cx| {
                        if let Some(e) = a.editor_mut() {
                            e.switcher_open = !e.switcher_open;
                        }
                        cx.notify();
                    })),
            ),
        );

    let group = |label: Div, body: AnyElement| div().flex().flex_col().gap(z(8.)).child(label).child(body);
    let shown = crate::edit_menus::shown_me(me, e);
    let avatar_preview: AnyElement = match &e.avatar {
        Some(p) => img(p.clone()).size(px(72.)).rounded_full().into_any_element(),
        None => avatar(Some(&shown), 72.),
    };
    let banner_bg = e.theme.map(|t| t.0).or(e.profile.as_ref().and_then(|p| p.accent)).unwrap_or(0x5865F2);
    let banner_tile: AnyElement = match (&e.banner, crate::edit_menus::shown_banner(e)) {
        (Some(p), _) => img(p.clone()).size_full().into_any_element(),
        (None, Some(url)) => img(url).size_full().object_fit(gpui::ObjectFit::Cover).into_any_element(),
        (None, None) => plus_icon(24.).into_any_element(),
    };
    let swatch = |i: u8, col: u32| {
        div()
            .id(SharedString::from(format!("pe-sw-{i}")))
            .size(z(24.))
            .rounded(z(8.))
            .border_2()
            .border_color(gpui::white())
            .bg(hex(col))
            .cursor_pointer()
            .on_click(cx.listener(move |a, _, _, cx| {
                if !a.backend().has_premium() {
                    return;
                }
                if let Some(e) = a.editor_mut() {
                    e.palette = if e.palette == Some(i) { None } else { Some(i) };
                }
                cx.notify();
            }))
    };
    let theme = e.theme.unwrap_or((banner_bg, banner_bg));
    let theme_tile = div()
        .tag(|| "pe-tile-theme".into())
        .relative()
        .w(z(100.))
        .h(z(100.))
        .flex_none()
        .rounded(z(8.))
        .overflow_hidden()
        .bg(gpui::linear_gradient(180., gpui::linear_color_stop(hex(theme.0), 0.), gpui::linear_color_stop(hex(theme.1), 1.)))
        .flex()
        .flex_col()
        .items_center()
        .justify_between()
        .py(z(4.))
        .child(swatch(0, theme.0))
        .child(swatch(1, theme.1))
        .when(locked, |d| d.opacity(0.5));
    let palette = e.palette.map(|which| {
        div().flex().flex_wrap().gap(z(6.)).children(SWATCHES.iter().map(|&col| {
            div()
                .id(SharedString::from(format!("pe-pal-{col:06x}")))
                .size(z(24.))
                .rounded(z(8.))
                .bg(hex(col))
                .cursor_pointer()
                .when((if which == 0 { theme.0 } else { theme.1 }) == col, |d| d.border_2().border_color(gpui::white()))
                .on_click(cx.listener(move |a, _, _, cx| {
                    if let Some(e) = a.editor_mut() {
                        let (mut p, mut s) = e.theme.unwrap_or((col, col));
                        if which == 0 {
                            p = col
                        } else {
                            s = col
                        }
                        e.theme = Some((p, s));
                    }
                    cx.notify();
                }))
        }))
    });
    let plate = nameplate_url(app, e).map(|u| {
        div().absolute().top_0().left_0().size_full().rounded(z(8.)).overflow_hidden().child(img(u).absolute().top_0().right_0().h_full().w(z(48. * 213. / 40.)).opacity(0.6))
    });
    let nameplate = div().relative().flex().items_center().justify_between().w_full().px(z(8.)).children(plate).child(
        div().flex().items_center().gap(z(8.)).child(avatar(Some(me), 32.)).child(div().w(z(110.)).h(z(10.)).rounded_full().bg(c(tok(idx::BACKGROUND_MOD_STRONG)))),
    );
    let content = div()
        .flex()
        .flex_col()
        .gap(z(24.))
        .p(z(16.))
        .child(group(group_label("sp.pf.nameplate", false), tile("nameplate", 208., 42., false).child(nameplate.child(plus_icon(20.))).on_click(cx.listener(|a, _, _, cx| a.open_collectibles(collectibles::Kind::Nameplate, cx))).into_any_element()))
        .child(group(
            group_label("sp.pf.avatar", false),
            div()
                .flex()
                .gap(z(8.))
                .child(tile("avatar", 100., 100., false).child(avatar_preview).on_click(cx.listener(|_, _, _, cx| pick_image(false, cx))))
                .child(tile("decoration", 100., 100., false).map(|t| match decoration_url(e) {
                    Some(d) => t.child(div().relative().size(z(72.)).child(avatar(Some(me), 72.)).child(img(d).absolute().size(z(86.4)).left(z(-7.2)).top(z(-7.2)))),
                    None => t.child(plus_icon(24.)),
                }).on_click(cx.listener(|a, _, _, cx| a.open_collectibles(collectibles::Kind::Decoration, cx))))
                .into_any_element(),
        ))
        .child(group(
            group_label("sp.pf.name_style", true),
            tile("name-style", 208., 42., locked)
                .child(fonts::styled_name(div().text_size(z(24.)).line_height(z(32.)).font_weight(FontWeight::SEMIBOLD).text_color(c(tok(idx::TEXT_STRONG))), Some(me), true).child(app.editor_name_text(if e.original.name.is_empty() { me.display_name.clone() } else { SharedString::from(e.original.name.clone()) }, 24.)))
                .into_any_element(),
        ))
        .child(group(
            group_label("sp.pf.theme", true),
            div()
                .flex()
                .flex_col()
                .gap(z(8.))
                .child(
                    div().flex().gap(z(8.)).child(theme_tile).child(tile("banner", 100., 100., locked).child(banner_tile).on_click(cx.listener(|a, _, _, cx| {
                        if a.backend().has_premium() {
                            pick_image(true, cx)
                        }
                    }))),
                )
                .children(palette)
                .into_any_element(),
        ))
        .child(group(
            group_label("sp.pf.effect", false),
            div()
                .flex()
                .gap(z(8.))
                .child(tile("effect", 100., 100., false).child(plus_icon(24.)).on_click(cx.listener(|a, _, _, cx| a.open_collectibles(collectibles::Kind::Effect, cx))))
                .child(tile("frame", 100., 100., false).child(plus_icon(24.)).on_click(cx.listener(|a, _, _, cx| a.open_collectibles(collectibles::Kind::Frame, cx))))
                .into_any_element(),
        ));
    let panel = match modal {
        Some(mb) => div()
            .w(px(mb.panel))
            .pt(z(mb.system_bar))
            .bg(c(tok(idx::MODAL_BACKGROUND)))
            .rounded_l(z((mb.radius - 1.).max(0.)))
            .when(mb.border_block, |d| d.border_t_1().border_b_1())
            .border_l_1()
            .border_color(c(tok(idx::BORDER_NORMAL)))
            .child(div().absolute().top_0().bottom_0().right_0().w(px(1.)).bg(c(tok(idx::BORDER_SUBTLE)))),
        None => div().w(z(242.)).pt(z(32.)).bg(c(tok(idx::MODAL_BACKGROUND))).border_l_1().border_r_1().border_color(c(tok(idx::BORDER_SUBTLE))),
    };
    panel
        .tag(|| "pe-styles-panel".into())
        .relative()
        .h_full()
        .flex_none()
        .flex()
        .flex_col()
        .overflow_hidden()
        .child(header)
        .child(div().id("pe-styles").flex_1().min_h_0().overflow_y_scroll().children((e.scope.is_some() && !e.notice_hidden).then(|| {
            let notice = div()
                .flex()
                .p(z(8.))
                .rounded(z(8.))
                .border_1()
                .border_color(c(tok(idx::ICON_FEEDBACK_INFO)))
                .bg(c(tok(idx::BACKGROUND_FEEDBACK_MOD_INFO)))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .whitespace_normal()
                        .text_size(z(14.))
                        .line_height(z(18.))
                        .text_color(c(tok(idx::TEXT_DEFAULT)))
                        .child(t!("sp.pf.server_notice")),
                )
                .child(
                    div()
                        .id("pe-notice-x")
                        .flex_none()
                        .size(z(24.))
                        .mt(z(-2.))
                        .mr(z(-2.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .text_color(c(tok(idx::ICON_SUBTLE)))
                        .hover(|s| s.text_color(c(tok(idx::ICON_STRONG))))
                        .child(gpui::svg().path(icons::path("close")).size(z(20.)).text_color(c(tok(idx::ICON_SUBTLE))))
                        .on_click(cx.listener(|a, _, _, cx| {
                            if let Some(e) = a.editor_mut() {
                                e.notice_hidden = true;
                            }
                            cx.notify();
                        })),
                );
            div().px(z(16.)).pt(z(16.)).child(notice)
        })).child(content))
}

pub fn switcher<H: EditorHost>(app: &H, e: &EditorState, cx: &mut Context<H>) -> Div {
    let row = |id: SharedString, icon: AnyElement, name: SharedString, sub: Option<SharedString>, sel: bool| {
        let key = id.to_string();
        div()
            .tag(move || key)
            .id(id)
            .flex()
            .items_center()
            .flex_none()
            .min_h(z(40.))
            .p(z(4.))
            .pl(z(8.))
            .rounded(z(4.))
            .cursor_pointer()
            .hover(|s| s.bg(c(tok(idx::BACKGROUND_MOD_NORMAL))))
            .child(div().flex_none().size(z(32.)).ml(z(-8.)).flex().items_center().justify_center().child(icon))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(div().truncate().text_size(z(16.)).line_height(z(20.)).text_color(c(tok(idx::TEXT_STRONG))).child(name))
                    .children(sub.map(|s| div().truncate().text_size(z(12.)).line_height(z(16.)).text_color(c(tok(idx::TEXT_MUTED))).child(s))),
            )
            .when(sel, |d| d.child(div().flex_none().px(z(4.)).child(gpui::svg().path(icons::path("check")).size(z(20.)).text_color(c(tok(idx::ICON_STRONG))))))
    };
    let main = row(
        "pe-scope-main".into(),
        gpui::svg().path(icons::path("discord-logo")).size(z(20.)).text_color(c(tok(idx::ICON_STRONG))).into_any_element(),
        t!("sp.pf.main"),
        None,
        e.scope.is_none(),
    )
    .on_click(cx.listener(|a, _, _, cx| a.editor_switch_scope(None, cx)));
    let guilds = app.guilds().iter().map(|g| {
        let gid = g.id;
        row(
            format!("pe-scope-{}", g.id.0).into(),
            guild_icon(Some(&g.icon), &g.name, 20.).into_any_element(),
            g.name.clone(),
            Some(app.me().display_name.clone()),
            e.scope == Some(gid),
        )
        .on_click(cx.listener(move |a, _, _, cx| a.editor_switch_scope(Some(gid), cx)))
    });
    div()
        .absolute()
        .top(z(80.))
        .left(z(9.))
        .w(z(264.))
        .max_h(z(221.))
        .p(z(4.))
        .rounded(z(8.))
        .bg(c(tok(idx::BACKGROUND_SURFACE_HIGHER)))
        .border_1()
        .border_color(c(tok(idx::BORDER_SUBTLE)))
        .shadow(vec![gpui::BoxShadow { color: c(tok(idx::OPACITY_BLACK_16)), offset: gpui::point(z(0.), z(2.)), blur_radius: z(8.), spread_radius: z(0.), inset: false }])
        .child(div().tag(|| "pe-scope-list".into()).id("pe-scope-list").max_h(z(212.)).overflow_y_scroll().flex().flex_col().child(main).children(guilds))
}

pub fn card<H: EditorHost>(app: &H, e: &EditorState, bio_focused: bool, cx: &mut Context<H>) -> Div {
    let me = app.me();
    let banner_col = e.theme.map(|t| t.0).or(e.profile.as_ref().and_then(|p| p.accent)).unwrap_or(0x5865F2);
    let banner_box = div().w_full().h(z(140.)).flex_none().overflow_hidden().bg(hex(banner_col));
    let banner: AnyElement = match (&e.banner, crate::edit_menus::shown_banner(e)) {
        (Some(p), _) => banner_box.child(img(p.clone()).size_full().object_fit(gpui::ObjectFit::Cover)).into_any_element(),
        (None, Some(url)) => banner_box.child(img(url).size_full().object_fit(gpui::ObjectFit::Cover)).into_any_element(),
        _ => banner_box.into_any_element(),
    };
    let ring = match e.theme {
        Some(t) => hex(mix(t.0, 0, 0.6)),
        None => c(tok(idx::BACKGROUND_SURFACE_HIGH)),
    };
    let av: AnyElement = match &e.avatar {
        Some(p) => img(p.clone()).size(px(112.)).rounded_full().into_any_element(),
        None => avatar_with_status(Some(&crate::edit_menus::shown_me(me, e)), 112., app.presence_of(me.id), ring).into_any_element(),
    };
    let themed = e.theme.is_some();
    let card_layers: Vec<Div> = match e.theme {
        Some(t) => vec![
            div().absolute().top_0().left_0().right_0().h(z(140.)).bg(hex(t.0)),
            div()
                .absolute()
                .top(z(140.))
                .left_0()
                .right_0()
                .bottom_0()
                .bg(gpui::linear_gradient(180., gpui::linear_color_stop(hex(t.0), 0.), gpui::linear_color_stop(hex(t.1), 1.))),
            div().absolute().inset_0().bg(gpui::hsla(0., 0., 0., 0.6)),
        ],
        None => vec![div().absolute().inset_0().bg(c(tok(idx::BACKGROUND_SURFACE_HIGH)))],
    };
    let strong = if themed { white(0.96) } else { c(tok(idx::TEXT_STRONG)) };
    let heading = if themed { white(0.88) } else { c(tok(idx::TEXT_SUBTLE)) };
    let name: AnyElement = match &e.name {
        Some(i) => Input::new(i).aria_label(phoenix_i18n::t!("pe.display_name")).appearance(false).bordered(false).text_size(z(24.)).font_weight(FontWeight::SEMIBOLD).into_any_element(),
        None => SharedString::from(e.original.name.clone()).into_any_element(),
    };
    let pronouns: AnyElement = match &e.pronouns {
        Some(i) => div().w(z(if e.scope.is_some() { 201. } else { 134. })).child(Input::new(i).appearance(false).bordered(false).px(z(5.)).text_size(z(14.)).line_height(z(18.))).into_any_element(),
        None => SharedString::from(e.original.pronouns.clone()).into_any_element(),
    };
    let bio_text: SharedString = e.bio.as_ref().map(|i| i.read(cx).value().to_string()).unwrap_or_else(|| e.original.bio.clone()).into();
    let bio: AnyElement = match &e.bio {
        Some(i) if bio_focused || bio_text.is_empty() => Textarea::new(i).aria_label(phoenix_i18n::t!("pe.bio")).appearance(false).bordered(false).into_any_element(),
        Some(i) => {
            let fh = gpui::Focusable::focus_handle(i.read(cx), cx);
            div()
                .id("pe-bio-preview")
                .cursor_text()
                .on_click(move |_, window, cx| window.focus(&fh, cx))
                .child(bio_markup(bio_text))
                .into_any_element()
        }
        None => bio_markup(bio_text).into_any_element(),
    };
    let created = e.profile.as_ref().map(|p| p.created).unwrap_or_else(|| phoenix_backend::snowflake_time(me.id.0));
    let sec_btn = |id: &str, icon: &str| {
        div()
            .id(SharedString::from(format!("pe-btn-{id}")))
            .size(z(31.))
            .rounded(z(8.))
            .bg(c(tok(idx::CONTROL_SECONDARY_BACKGROUND_DEFAULT)))
            .flex()
            .items_center()
            .justify_center()
            .child(gpui::svg().path(icons::path(icon)).size(z(16.)).text_color(c(tok(idx::CONTROL_SECONDARY_TEXT_DEFAULT))))
    };
    let body = div()
        .flex()
        .flex_col()
        .gap(z(24.))
        .pt(z(4.))
        .pr(z(24.))
        .pb(z(32.))
        .pl(z(32.))
        .child(
            div()
                .flex()
                .flex_col()
                .child(inline_field(
                    fonts::styled_name(div().text_size(z(24.)).line_height(z(32.)).font_weight(FontWeight::SEMIBOLD).text_color(strong), Some(me), true)
                        .child(name)
                        .into_any_element(),
                ))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap_x(z(6.))
                        .gap_y(z(4.))
                        .min_h(z(32.))
                        .mt(z(4.))
                        .text_size(z(14.))
                        .line_height(z(18.))
                        .text_color(strong)
                        .child(me.name.clone())
                        .child(div().size(z(4.)).mx(z(1.)).rounded_full().bg(strong))
                        .child(div().flex_none().rounded(z(8.)).hover(|s| s.bg(c(tok(idx::BACKGROUND_MOD_SUBTLE)))).italic().child(pronouns))
                        .when_some(me.tag.clone(), |d, t| d.child(tag_select(t, strong)))
                        .when_some(badges_row(e.profile.as_ref()), |d, b| d.child(b)),
                ),
        )
        .child(
            div()
                .flex()
                .gap(z(8.))
                .child(
                    controls::button_icon_sm("pe-msg", "chat", t!("pe.send_message"), BtnKind::Primary)
                        .h(z(31.))
                        .opacity(0.5)
                        .when_some(e.theme, |b, t| b.bg(hex(gradient_button_color(t.0)))),
                )
                .child(sec_btn("shop", "shop"))
                .child(sec_btn("more", "chat/more")),
        )
        .child(bio_section(e.scope.is_some(), heading, inline_field(div().mt(z(-8.)).pt(z(5.)).pb(z(4.)).text_size(z(14.)).line_height(z(18.)).text_color(strong).child(bio).into_any_element())))
        .map(|d| match e.profile.as_ref() {
            Some(p) => d.child(member_since_section(app, p, e.scope)),
            None => d.child(section(
                "pe.member_since",
                heading,
                div().text_size(z(14.)).line_height(z(18.)).text_color(strong).child(format_date(created)),
            )),
        })
        .children(app.editor_roles(e.scope, cx))
        .child(section(
            "pe.connections",
            heading,
            div()
                .flex()
                .items_center()
                .gap(z(2.))
                .text_size(z(12.))
                .line_height(z(16.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(if themed { white(0.76) } else { c(tok(idx::TEXT_MUTED)) })
                .child(gpui::svg().path(icons::path("plus")).size(z(18.)).text_color(if themed { white(0.76) } else { c(tok(idx::TEXT_MUTED)) }))
                .child(t!("pe.add_connection")),
        ))
        .when(note::shown(note::Surface::FullProfile, true, false, app.streamer_hides_info()), |d| {
            d.child(section(
            "pe.note",
            heading,
            div()
                .mt(z(-4.))
                .ml(z(-7.))
                .px(z(7.))
                .rounded(z(8.))
                .hover(|s| s.bg(c(tok(idx::BACKGROUND_MOD_SUBTLE))))
                .text_size(z(14.))
                .line_height(z(18.))
                .map(|d| match e.profile.as_ref().map(|p| p.note.clone()).filter(|n| !n.is_empty()) {
                    Some(n) => d.text_color(strong).child(n),
                    None => d.text_color(if themed { white(0.6) } else { c(tok(idx::TEXT_MUTED)) }).child(t!("profile.note_placeholder")),
                }),
            ))
        });
    let effect = applied(app, e, collectibles::Kind::Effect, cx).and_then(|c| app.editor_effect(&c, 400., cx));
    let frame = applied(app, e, collectibles::Kind::Frame, cx).and_then(|c| c.frame);
    let inner = div()
        .w(z(400.))
        .h_full()
        .flex_none()
        .flex()
        .flex_col()
        .rounded_tl(z(16.))
        .rounded_tr(z(16.))
        .relative()
        .overflow_hidden()
        .children(card_layers)
        .shadow_md()
        .child(
            div()
                .relative()
                .h(z(220.))
                .flex_none()
                .child(div().id("pe-banner").group("pe-banner").relative().w_full().h(z(140.)).overflow_hidden().child(banner).child(
                    div().absolute().top(z(8.)).right(z(8.)).opacity(0.).group_hover("pe-banner", |s| s.opacity(1.)).child(overlay_button("banner", "pen").on_click(cx.listener(|a, ev: &gpui::ClickEvent, w, cx| {
                        cx.stop_propagation();
                        a.open_editor_menu(true, ev.position(), w);
                    }))),
                ))
                .child(
                    div()
                        .absolute()
                        .left(z(32.))
                        .top(z(80.))
                        .size(z(120.))
                        .rounded_full()
                        .bg(ring)
                        .group("pe-avatar")
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(av)
                        .children(decoration_url(e).map(|d| img(d).absolute().size(z(134.4)).left(z(-7.2)).top(z(-7.2))))
                        .child(
                            div().absolute().top(z(44.)).left(z(44.)).opacity(0.).group_hover("pe-avatar", |s| s.opacity(1.)).child(overlay_button("avatar", "pen").on_click(cx.listener(|a, ev: &gpui::ClickEvent, w, cx| {
                                cx.stop_propagation();
                                a.open_editor_menu(false, ev.position(), w);
                            }))),
                        ),
                ),
        )
        .children(
            app.editor_status(e.scope, themed, cx)
                .map(|s| div().absolute().left(z(172.)).top(z(132.)).child(s)),
        )
        .child(div().id("pe-card-body").flex_1().min_h_0().overflow_y_scroll().child(body))
        .children(effect);
    div()
        .relative()
        .w(z(400.))
        .h_full()
        .flex_none()
        .flex()
        .children(frame.as_ref().and_then(|f| fx::frame(f, 400., false, cx)))
        .child(inner)
        .children(frame.as_ref().and_then(|f| fx::frame(f, 400., true, cx)))
}

fn applied<H: EditorHost>(app: &H, e: &EditorState, kind: collectibles::Kind, cx: &mut Context<H>) -> Option<collectibles::Collectible> {
    use collectibles::Kind;
    let sku = match e.equipped.get(kind) {
        Some(s) => s?,
        None => match kind {
            Kind::Effect => e.profile.as_ref()?.effect_sku?,
            Kind::Frame => e.profile.as_ref()?.frame_sku?,
            _ => return None,
        },
    };
    applied_item(e, kind, sku).cloned().or_else(|| fx::product(app, sku, cx))
}

fn nameplate_url<H: EditorHost>(app: &H, e: &EditorState) -> Option<SharedString> {
    use collectibles::Kind;
    match e.equipped.get(Kind::Nameplate) {
        Some(Some(sku)) => applied_item(e, Kind::Nameplate, sku)?.preview.clone(),
        Some(None) => None,
        None => app.me().nameplate.as_ref().map(|n| n.0.clone()),
    }
}

pub(crate) fn applied_item(e: &EditorState, kind: collectibles::Kind, sku: u64) -> Option<&collectibles::Collectible> {
    let shop = e.shop.as_ref().into_iter().flat_map(|s| s.nitro.iter().chain(&s.shop));
    e.collectibles.iter().flatten().chain(shop).find(|c| c.sku == sku && c.kind == kind)
}

fn decoration_url(e: &EditorState) -> Option<SharedString> {
    use collectibles::Kind;
    match e.equipped.get(Kind::Decoration) {
        Some(Some(sku)) => applied_item(e, Kind::Decoration, sku)?.preview.clone(),
        Some(None) => None,
        None => e.profile.as_ref()?.decoration.clone(),
    }
}

pub fn tabs<H: EditorHost>(app: &H, e: &EditorState, cx: &mut Context<H>) -> Div {
    let themed = e.theme.is_some();
    let strong = if themed { white(0.96) } else { c(tok(idx::TEXT_STRONG)) };
    let dim = if themed { white(0.88) } else { c(tok(idx::TEXT_SUBTLE)) };
    let labels = ["pe.tab.board", "pe.tab.activity", "pe.tab.wishlist"];
    let bar = div().flex().gap(z(30.)).border_b_1().border_color(c(tok(idx::BORDER_SUBTLE))).children(labels.iter().enumerate().map(|(i, k)| {
        let sel = e.tab == i;
        div()
            .tag(|| format!("pe-tab-{i}"))
            .id(SharedString::from(format!("pe-tab-{i}")))
            .pb(z(16.))
            .border_b_2()
            .border_color(if sel { c(tok(idx::INTERACTIVE_TEXT_ACTIVE)) } else { gpui::transparent_black() })
            .text_size(z(14.))
            .line_height(z(14.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(if sel { strong } else { dim })
            .cursor_pointer()
            .child(t!(*k))
            .on_click(cx.listener(move |a, _, _, cx| {
                if let Some(e) = a.editor_mut() {
                    e.tab = i;
                }
                cx.notify();
            }))
    }));
    let wcol = widgets::WidgetColors {
        strong,
        muted: dim,
        card: if themed { gpui::hsla(240. / 360., 0.04, 0.61, 0.16) } else { c(tok(idx::BACKGROUND_MOD_SUBTLE)) },
        more: false,
    };
    let board: Vec<Div> = if e.tab == 0 {
                app.editor_game_drafts(strong, dim, wcol.card, cx).into_iter().chain(e.widgets.iter().map(|w| widgets::render(w, &wcol))).collect()
    } else {
        Vec::new()
    };
    let panel = match e.tab {
        0 => div()
            .flex()
            .items_center()
            .justify_between()
            .child(div().text_size(z(14.)).line_height(z(18.)).font_weight(FontWeight::SEMIBOLD).text_color(dim).child(t!("pe.widgets")))
            .child(
                controls::button_icon_sm_bg("pe-add-widget", "plus", t!("pe.add_widget"), BtnKind::Secondary, gpui::hsla(0., 0., 1., 0.08))
                    .h(z(31.))
                    .on_click(cx.listener(|a, _, _, cx| {
                        widget_add::open(a, cx);
                        cx.notify();
                    })),
            ),
        1 => {
            let current = app.editor_current_activity(e.scope, voice::Colors { header: strong, strong, subtle: dim, card: wcol.card, themed, popout: false, menu: true, header_size: 12. }, cx);
            let recent = (!e.recent.is_empty()).then(|| {
                profile_activity::render(
                    &e.recent,
                    true,
                    &profile_activity::Colors { strong, muted: dim, card: wcol.card, link: c(tok(idx::TEXT_LINK)) },
                )
            });
            if current.is_none() && recent.is_none() {
                div().text_size(z(14.)).text_color(c(tok(idx::TEXT_MUTED))).child(t!("pe.no_activity"))
            } else {
                div().flex().flex_col().gap(z(24.)).children(current).children(recent)
            }
        }
        _ => {
            let board = board::get(app, app.me().id, cx);
            wishlist_panel(app, app.me().id, &board.wishlist, cx)
        }
    };
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .pt(z(20.))
        .child(div().pl(z(32.)).pr(z(16.)).child(bar))
        .child(div().pt(z(15.)).pl(z(32.)).pr(z(16.)).flex().flex_col().gap(z(12.)).child(panel).children(board))
}

fn editor_unsaved_bar<H: EditorHost>(e: &EditorState, cx: &mut Context<H>) -> Div {
    unsaved_bar(
        e.error.clone(),
        e.saving,
        std::rc::Rc::new(cx.listener(|a, _, _, cx| a.editor_reset(cx))),
        std::rc::Rc::new(cx.listener(|a, _, _, cx| a.editor_save(cx))),
    )
}
fn editor_root() -> gpui::Stateful<gpui::Div> {
    let root = phoenix_ui_kit::a11y::named(div().id("profile-editor"), gpui::Role::Dialog, || phoenix_i18n::t!("a11y.user_settings"));
    phoenix_ui_kit::focus_ring::trap_modal(root, phoenix_ui_kit::hover::key("user-settings"))
}

pub fn render<H: EditorHost>(app: &H, window: &mut Window, cx: &mut Context<H>) -> AnyElement {
    if app.settings().is_none() {
        return div().into_any_element();
    }
    let Some(e) = app.editor() else {
        cx.defer_in(window, |a, window, cx| {
            a.editor_init(cx);
            phoenix_ui_kit::focus_ring::focus_key(phoenix_ui_kit::hover::key("user-settings"), window, cx);
        });
        return editor_root().absolute().inset_0().bg(c(tok(idx::BACKGROUND_SCRIM))).into_any_element();
    };
    ensure_inputs(app, window, cx);
    let dirty = e.dirty(cx);
    let bio_focused = e.bio.as_ref().is_some_and(|i| gpui::Focusable::focus_handle(i.read(cx), cx).is_focused(window));
    let close = div()
        .id("pe-close")
        .map(|d| phoenix_ui_kit::a11y::named(d, gpui::Role::Button, || phoenix_i18n::t!("common.close")))
        .absolute()
        .top(z(40.))
        .right(z(8.))
        .size(z(31.))
        .rounded(z(8.))
        .bg(gpui::hsla(0., 0., 1., 0.08))
        .tag(|| "pe-close".into())
        .hover(|s| s.bg(gpui::hsla(0., 0., 1., 0.16)))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .child(gpui::svg().path(icons::path("close")).size(z(16.)).text_color(c(tok(idx::CONTROL_SECONDARY_TEXT_DEFAULT))))
        .on_click(cx.listener(|a, _, _, cx| {
            a.close_profile_page();
            cx.notify();
        }));
    let backdrop: Vec<AnyElement> = match e.theme {
        Some(t) => {
            let m = hex(modal_bg(t));
            let banner = e.profile.as_ref().and_then(|p| p.banner.clone()).map(|u| SharedString::from(u.replace("size=600", "size=1536")));
            let mut v: Vec<AnyElement> = vec![div().absolute().inset_0().bg(m).into_any_element()];
            if let Some(u) = banner {
                v.push(div().absolute().top_0().left_0().right_0().h(z(376.)).opacity(0.3).child(img(u).w_full().h(z(376.)).grayscale(false)).into_any_element());
                v.push(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .right_0()
                        .h(z(376.))
                        .bg(gpui::linear_gradient(180., gpui::linear_color_stop(m.opacity(0.), 0.), gpui::linear_color_stop(m, 280. / 376.)))
                        .into_any_element(),
                );
            }
            v.push(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .right_0()
                    .h(z(300.))
                    .bg(gpui::linear_gradient(180., gpui::linear_color_stop(gpui::hsla(0., 0., 0., 0.48), 0.), gpui::linear_color_stop(gpui::hsla(0., 0., 0., 0.12), 1.)))
                    .into_any_element(),
            );
            v.push(div().absolute().top(z(300.)).left_0().right_0().bottom_0().bg(gpui::hsla(0., 0., 0., 0.12)).into_any_element());
            v
        }
        None => vec![div().absolute().inset_0().bg(c(tok(idx::BACKGROUND_BASE_LOW))).child(div().size_full().bg(c(tok(idx::BACKGROUND_SCRIM)))).into_any_element()],
    };
    if e.modal {
        let vp = window.viewport_size();
        let (vw, vh) = (f32::from(vp.width), f32::from(vp.height));
        let editing = !e.collapsed && vw > 928.;
        let open_box = modal_box(vw, vh, true);
        let closed_box = modal_box(vw, vh, false);
        let (frac, animating) = if vw > 928. { panel_open(e.collapsed, e.slide.map(|t| t.elapsed())) } else { (0., false) };
        if animating {
            window.request_animation_frame();
        }
        let panel_shown = frac > 0.;
        let mut mb = modal_box(vw, vh, editing);
        mb.w = closed_box.w + (open_box.w - closed_box.w) * frac;
        let pad = if vw >= 1025. { 48. } else { 32. };
        let r = (mb.radius - 1.).max(0.);
        let close = div()
            .id("pe-close")
            .map(|d| phoenix_ui_kit::a11y::named(d, gpui::Role::Button, || phoenix_i18n::t!("common.close")))
            .absolute()
            .top(z(8. + mb.system_bar))
            .right(z(8.))
            .size(z(32.))
            .rounded(z(8.))
            .border_1()
            .border_color(c(tok(idx::CONTROL_SECONDARY_BORDER_DEFAULT)))
            .bg(c(tok(idx::CONTROL_SECONDARY_BACKGROUND_DEFAULT)))
            .hover(|s| s.bg(c(tok(idx::CONTROL_SECONDARY_BACKGROUND_HOVER))))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .child(gpui::svg().path(icons::path("close")).size(z(16.)).text_color(c(tok(idx::CONTROL_SECONDARY_TEXT_DEFAULT))))
            .on_click(cx.listener(|a, _, _, cx| {
                if !H::unsaved_block() {
                    a.close_settings();
                }
                cx.notify();
            }));
        let right = div()
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_hidden()
            .rounded_r(z(r))
            .when(!panel_shown, |d| d.rounded_l(z(r)).when(mb.border_inline, |d| d.border_l_1()))
            .when(mb.border_block, |d| d.border_t_1().border_b_1())
            .when(mb.border_inline, |d| d.border_r_1())
            .border_color(c(tok(idx::BORDER_NORMAL)))
            .children(backdrop)
            .child(
                div()
                    .relative()
                    .size_full()
                    .pt(z(pad + mb.system_bar))
                    .pr(z(32.))
                    .pl(z(pad))
                    .flex()
                    .child(card(app, e, bio_focused, cx))
                    .child(tabs(app, e, cx)),
            )
            .when(dirty || e.error.is_some(), |d| d.child(editor_unsaved_bar(e, cx)))
            .child(close);
        let show_styles = (!editing && !panel_shown && vw > 928.).then(|| {
            div()
                .id("pe-show-styles")
                .absolute()
                .top(z(40.))
                .left(z(-30.))
                .w(z(40.))
                .h(z(40.))
                .pr(z(10.))
                .rounded_l(z(8.))
                .border_1()
                .border_color(c(tok(idx::BORDER_NORMAL)))
                .bg(c(tok(idx::MODAL_BACKGROUND)))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .child(gpui::svg().path(icons::path("paintbrush-thin")).size(z(16.)).text_color(c(tok(idx::INTERACTIVE_TEXT_DEFAULT))))
                .tooltip(tooltip::tip(t!("pe.show_styles")))
                .on_click(cx.listener(|a, _, _, cx| {
                    if let Some(e) = a.editor_mut() {
                        e.collapsed = false;
                        e.slide = Some(std::time::Instant::now());
                    }
                    cx.notify();
                }))
        });
        return editor_root()
            .absolute()
            .inset_0()
            .bg(c(tok(idx::BACKGROUND_SCRIM)))
            .occlude()
            .on_mouse_down(
                gpui::MouseButton::Left,
                cx.listener(|a, _, _, cx| {
                    if !H::unsaved_block() {
                        a.close_settings();
                    }
                    cx.notify();
                }),
            )
            .flex()
            .items_center()
            .justify_center()
            .child(
                div()
                    .id("profile-editor-modal")
                    .relative()
                    .w(px(mb.w))
                    .h(px(mb.h))
                    .flex()
                    .occlude()
                    .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .shadow_lg()
                    .children(show_styles)
                    .when(panel_shown, |d| {
                        d.child(
                            div()
                                .relative()
                                .flex_none()
                                .h_full()
                                .w(px(open_box.panel * frac))
                                .overflow_hidden()
                                .child(div().absolute().top_0().bottom_0().right_0().w(px(open_box.panel)).child(styles_panel(app, e, Some(open_box), cx))),
                        )
                    })
                    .child(right)
                    .when(e.switcher_open, |d| d.child(switcher(app, e, cx))),
            )
            .children(app.editor_collectible_picker(cx))
            .into_any_element();
    }
    let right = div()
        .relative()
        .flex_1()
        .min_w_0()
        .h_full()
        .overflow_hidden()
        .children(backdrop)
        .child(
            div()
                .relative()
                .size_full()
                .pt(z(80.))
                .pr(z(32.))
                .pl(z(48.))
                .flex()
                .child(card(app, e, bio_focused, cx))
                .child(tabs(app, e, cx)),
        )
        .when(dirty || e.error.is_some(), |d| d.child(editor_unsaved_bar(e, cx)));
    editor_root()
        .absolute()
        .inset_0()
        .bg(c(tok(idx::BACKGROUND_SCRIM)))
        .occlude()
        .flex()
        .justify_center()
        .child(
            div()
                .relative()
                .size_full()
                .max_w(z(1184.))
                .mx(z(48.))
                .flex()
                .child(styles_panel(app, e, None, cx))
                .child(right)
                .child(close)
                .when(e.switcher_open, |d| d.child(switcher(app, e, cx))),
        )
        .children(app.editor_collectible_picker(cx))
        .children(app.editor_widget_add(f32::from(window.viewport_size().height), cx))
        .into_any_element()
}
