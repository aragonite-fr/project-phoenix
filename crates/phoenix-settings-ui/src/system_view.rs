use phoenix_ui_kit::a11y::A11yExt as _;
use gpui::{AnyElement, Context, Div, FontWeight, IntoElement, ParentElement, SharedString, Styled, div, prelude::*};
use phoenix_backend::types::synced::SettingsPatch;
use phoenix_theme::{c, generated::idx, tok, z};
use phoenix_ui_kit::controls::{self, BtnKind};
use phoenix_ui_kit::tag::Tag as _;

use crate::blocks::{Bind, desc_text, eid, get_bool, title_text, tr};
use crate::dropdown::dropdown_with;
use crate::host::SettingsHost;

pub fn slider_row(title: &'static str, desc: &'static str, s: Div) -> AnyElement {
    let title = tr(title);
    let nid = phoenix_ui_kit::tag::id_for(|| {
        let n = format!("setting-row-{}", phoenix_ui_kit::tag::slug(&title));
        phoenix_ui_kit::tag::note_text(&n, &title);
        n
    });
    let sid = nid.as_ref().map(|n| format!("{n}-slider"));
    let tid = nid.as_ref().map(|n| format!("{n}-title"));
    if let Some(t) = &tid {
        phoenix_ui_kit::tag::note_text(t, &title);
    }
    div()
        .node_opt("setting-row", nid)
        .flex()
        .flex_col()
        .py(z(phoenix_theme::space::xs()))
        .gap(z(4.))
        .child(title_text(title).node_opt("title", tid))
        .child(desc_text(tr(desc)))
        .child(div().pt(z(4.)).h(z(52.)).child(s.node_opt("slider", sid)))
        .into_any_element()
}

pub fn hwaccel_banner<H: SettingsHost>(app: &H, _: &mut Context<H>) -> AnyElement {
    if get_bool(app, "hwaccel", Bind::Pref(true)) {
        return div().into_any_element();
    }
    div()
        .flex()
        .items_center()
        .p(z(8.))
        .rounded(z(phoenix_theme::generated::global::RADIUS_XS))
        .border_1()
        .border_color(c(tok(idx::ICON_FEEDBACK_WARNING)))
        .bg(c(tok(idx::BACKGROUND_FEEDBACK_MOD_WARNING)))
        .child(gpui::svg().path(phoenix_theme::icons::path("warning")).flex_none().size(z(20.)).mr(z(10.)).text_color(c(tok(idx::ICON_FEEDBACK_WARNING))))
        .child(div().flex_1().text_size(z(14.)).line_height(z(18.)).font_weight(FontWeight::MEDIUM).text_color(c(tok(idx::TEXT_DEFAULT))).child(tr("sp.sy.hwaccel_off")))
        .into_any_element()
}

pub fn language_row<H: SettingsHost>(app: &H, cx: &mut Context<H>) -> AnyElement {
    let local = phoenix_i18n::local_locale();
    let cur = phoenix_i18n::languages::normalize(local.as_deref().unwrap_or(&app.synced().locale));
    let langs = phoenix_i18n::languages::LANGUAGES;
    let ix = phoenix_i18n::languages::index_of(cur);
    let opts: Vec<SharedString> = langs.iter().map(|l| SharedString::from(l.native)).collect();
    let active = &langs[ix];
    let field = div()
        .id(eid("sel-language"))
        .h(z(40.))
        .pl(z(12.))
        .flex()
        .items_center()
        .rounded(z(8.))
        .border_1()
        .border_color(c(tok(idx::INPUT_BORDER_DEFAULT)))
        .hover(|s| s.border_color(c(tok(idx::INPUT_BORDER_HOVER))))
        .bg(c(tok(idx::INPUT_BACKGROUND_DEFAULT)))
        .cursor_pointer()
        .child(div().flex_1().min_w_0().truncate().text_size(z(16.)).line_height(z(20.)).text_color(c(tok(idx::TEXT_STRONG))).child(active.native))
        .child(div().text_size(z(16.)).line_height(z(20.)).text_color(c(tok(idx::TEXT_DEFAULT))).whitespace_nowrap().child(active.english))
        .child(
            div().w(z(36.)).h_full().flex().items_center().justify_center().pr(z(4.))
                .child(gpui::svg().path("icons/chevron.svg").size(z(20.)).text_color(c(tok(idx::TEXT_STRONG)))),
        );
    let dd = dropdown_with(
        app,
        "language",
        phoenix_i18n::t!("settings.page.language"),
        field,
        opts,
        ix,
        z(696.).into(),
        false,
        |a, i, cx| {
            if let Some(s) = a.settings_mut() {
                s.open_select = None;
            }
            let code = phoenix_i18n::languages::LANGUAGES[i].code;
            if phoenix_i18n::languages::is_local_only(code) {
                phoenix_i18n::set_local_locale(Some(code));
                cx.notify();
                return;
            }
            phoenix_i18n::set_local_locale(None);
            a.save_settings(SettingsPatch::Locale(code.into()), cx)
        },
        cx,
    );
    div()
        .flex()
        .flex_col()
        .pt(z(phoenix_theme::space::xs() + 1.))
        .pb(z(phoenix_theme::space::xs() + 3.))
        .gap(z(4.))
        .child(title_text(tr("sp.la.select")))
        .child(desc_text(tr("sp.la.select_d")))
        .child(div().pt(z(4.)).child(dd))
        .into_any_element()
}

pub fn connection_tiles<H: SettingsHost>(_: &H, cx: &mut Context<H>) -> AnyElement {
    let tile = |(name, url, app): (&'static str, String, bool)| {
        let logo = if app { 28. } else { 32. };
        div()
            .id(eid(format!("conn-{name}")))
            .a11y_button(|| phoenix_i18n::t!("a11y.connect", name = name))
            .size(z(44.))
            .rounded(z(8.))
            .bg(c(tok(idx::BACKGROUND_MOD_SUBTLE)))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .hover(|d| d.bg(c(tok(idx::BACKGROUND_MOD_NORMAL))))
            .on_click(cx.listener(move |a, _, _, cx| a.connect_account(crate::platforms::platform_kind(name), cx)))
            .child(gpui::img(SharedString::from(url)).size(z(logo)).when(app, |i| i.rounded_full()).object_fit(gpui::ObjectFit::Contain))
    };
    div()
        .flex()
        .flex_col()
        .pt(z(10.))
        .pb(z(29.))
        .gap(z(16.))
        .child(title_text(tr("sp.cn.add")))
        .child(div().flex().flex_wrap().gap_x(z(8.)).gap_y(z(9.)).children(crate::art::connections().into_iter().map(tile)))
        .into_any_element()
}

pub fn a11y_preview<H: SettingsHost>(app: &H, _: &mut Context<H>) -> AnyElement {
    let me = app.me();
    let name: SharedString = if me.display_name.is_empty() { me.name.clone() } else { me.display_name.clone() };
    let msg = |body: AnyElement, extra: Option<Div>| {
        div()
            .relative()
            .pl(z(80.))
            .pr(z(30.))
            .py(z(2.))
            .child(div().absolute().left(z(20.)).top(z(4.)).child(phoenix_ui_kit::avatar::avatar(Some(me), 40.)))
            .child(
                div()
                    .flex()
                    .gap(z(8.))
                    .items_baseline()
                    .child(div().text_size(z(16.)).line_height(z(22.)).font_weight(FontWeight::MEDIUM).text_color(c(tok(idx::TEXT_STRONG))).child(name.clone()))
                    .child(div().text_size(z(12.)).font_weight(FontWeight::MEDIUM).text_color(c(tok(idx::TEXT_MUTED))).child("11:11")),
            )
            .child(div().text_size(z(16.)).line_height(z(22.)).text_color(c(tok(idx::TEXT_DEFAULT))).child(body))
            .children(extra)
    };
    let reaction = |emoji: &'static str, n: &'static str, me_: bool| {
        div()
            .flex()
            .items_center()
            .gap(z(6.))
            .px(z(6.))
            .py(z(2.))
            .rounded(z(8.))
            .border_1()
            .when(me_, |d| {
                d.bg(c(tok(idx::REACTION_BACKGROUND_REACTED_DEFAULT))).border_color(c(tok(idx::REACTION_BORDER_REACTED_DEFAULT)))
            })
            .when(!me_, |d| d.bg(c(tok(idx::REACTION_BACKGROUND_DEFAULT))).border_color(gpui::transparent_black()))
            .child(div().text_size(z(16.)).line_height(z(20.)).child(emoji))
            .child(div().text_size(z(16.)).line_height(z(16.)).font_weight(FontWeight::SEMIBOLD).text_color(c(tok(idx::TEXT_DEFAULT))).child(n))
    };
    let link_body = div()
        .flex()
        .gap(z(4.))
        .child(tr("sp.ac.sample2"))
        .child(div().text_color(c(tok(idx::TEXT_LINK))).child("https://discord.com/accessibility"))
        .into_any_element();
    let left = div()
        .flex_1()
        .min_w_0()
        .ml(z(-19.))
        .flex()
        .flex_col()
        .gap(z(16.))
        .child(msg(
            div().child(tr("sp.ac.sample1")).into_any_element(),
            Some(div().flex().gap(z(4.)).py(z(4.)).child(reaction("👍", "3", true)).child(reaction("🎉", "1", false))),
        ))
        .child(msg(link_body, None));
    let ring = c(tok(idx::BACKGROUND_BASE_LOW));
    let right = div()
        .flex_none()
        .flex()
        .flex_col()
        .items_end()
        .justify_between()
        .gap(z(20.))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(z(6.))
                .children([phoenix_model::Presence::Idle, phoenix_model::Presence::Dnd, phoenix_model::Presence::Online].map(|p| phoenix_ui_kit::avatar::avatar_with_status(Some(me), 32., p, ring))),
        )
        .child(controls::button_sm(eid("a11y-sample"), tr("sp.ac.sample_btn"), BtnKind::Primary));
    div()
        .tag(|| "a11y-preview".into())
        .mb(z(48. - phoenix_theme::space::xs()))
        .flex()
        .flex_col()
        .gap(z(8.))
        .child(title_text(tr("sp.ac.preview")).text_color(c(tok(idx::TEXT_MUTED))))
        .child(
            div()
                .flex()
                .gap(z(8.))
                .pt(z(24.))
                .pb(z(24.))
                .pl(z(24.))
                .pr(z(32.))
                .max_h(z({
                    let vh = phoenix_shell_ui::title_bar::viewport_h_css();
                    0.25 * if vh > 0. { vh } else { 700. }
                }))
                .overflow_hidden()
                .rounded(z(8.))
                .border_1()
                .border_color(c(tok(idx::BORDER_NORMAL)))
                .bg(c(tok(idx::BACKGROUND_BASE_LOW)))
                .child(left)
                .child(right),
        )
        .into_any_element()
}

