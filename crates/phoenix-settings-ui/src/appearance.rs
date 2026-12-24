use phoenix_ui_kit::a11y::A11yExt as _;
use gpui::{AnyElement, Context, Div, FontWeight, IntoElement, ParentElement, SharedString, Styled, div, prelude::*};
use phoenix_theme::{c, generated::idx, tok, z};
use phoenix_ui_kit::controls::{self, BtnKind};
use phoenix_ui_kit::tag::Tag as _;

use crate::blocks::{desc_text, eid, title_text, tr, update_local};
use crate::state::Prefs;
use crate::host::SettingsHost;
use phoenix_backend::backend::Backend;

pub const LOCAL_THEME: &str = "theme-local";

pub const LOCAL_CLIENT_THEME: &str = "client-theme-local";

pub fn client_source(prefs: &Prefs) -> Option<phoenix_theme::client_theme::Source> {
    use phoenix_theme::client_theme::{Source, by_id};
    let preset = |id: u64| u32::try_from(id).ok().and_then(by_id).map(Source::Preset);
    match prefs.local.ui.get(LOCAL_CLIENT_THEME) {
        Some(0) => None,
        Some(v) => preset(v - 1),
        None => match &prefs.synced.custom_theme {
            Some(t) => Some(Source::Custom(t.clone())),
            None => preset(*prefs.synced.proto.get("client-theme")?),
        },
    }
}

pub fn client_preset(prefs: &Prefs) -> Option<&'static phoenix_theme::client_theme::Preset> {
    match client_source(prefs)? {
        phoenix_theme::client_theme::Source::Preset(p) => Some(p),
        phoenix_theme::client_theme::Source::Custom(_) => None,
    }
}

pub fn effective_theme(prefs: &Prefs, os_dark: bool) -> phoenix_theme::AppTheme {
    if let Some(p) = client_preset(prefs) {
        return if p.light { phoenix_theme::AppTheme::Light } else { phoenix_theme::AppTheme::Dark };
    }
    let local = prefs.local.ui.get(LOCAL_THEME).and_then(|i| phoenix_theme::AppTheme::ALL.get(*i as usize)).copied();
    let base = match local {
        Some(t) if !prefs.local.flag("theme-devices", true) => t,
        _ => prefs.synced.theme,
    };
    if !prefs.local.flag("theme-sync", false) {
        return base;
    }
    match (os_dark, base) {
        (false, _) => phoenix_theme::AppTheme::Light,
        (true, phoenix_theme::AppTheme::Light) => phoenix_theme::AppTheme::Dark,
        (true, t) => t,
    }
}

pub const LIMITED_THEME_END_ALL: i64 = 1_797_184_800_000;
pub const LIMITED_THEME_END_NITRO: i64 = 1_803_146_400_000;

#[derive(Debug, PartialEq, Eq)]
pub enum TimeLeft {
    Days(i64),
    Hours(i64),
    UnderHour,
}

pub fn limited_time_left(now_ms: i64, end_ms: i64) -> Option<TimeLeft> {
    let secs = (end_ms - now_ms) / 1000;
    if secs <= 0 {
        return None;
    }
    let (mut d, mut h, mut m, sec) = (secs / 86_400, secs % 86_400 / 3600, secs % 3600 / 60, secs % 60);
    if sec > 0 {
        m += 1;
    }
    if m == 60 {
        h += 1;
        m = 0;
    }
    if h == 24 {
        d += 1;
        h = 0;
    }
    Some(if d > 0 {
        TimeLeft::Days(d + i64::from(h > 0))
    } else if h > 0 {
        let h = h + i64::from(m > 45);
        if h > 11 { TimeLeft::Days(1) } else { TimeLeft::Hours(h) }
    } else if m > 45 {
        TimeLeft::Hours(1)
    } else {
        TimeLeft::UnderHour
    })
}

pub fn time_left_label(t: TimeLeft) -> SharedString {
    match t {
        TimeLeft::Days(n) => phoenix_i18n::t!("sp.ap.limited_left", n = n),
        TimeLeft::Hours(n) => phoenix_i18n::t!("sp.ap.limited_left_h", n = n),
        TimeLeft::UnderHour => phoenix_i18n::t!("sp.ap.limited_left_m"),
    }
}

pub fn nitro_app_icon<H: SettingsHost>(_: &H, _: &mut Context<H>) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap(z(4.))
        .child(
            div()
                .flex()
                .items_start()
                .justify_between()
                .child(div().flex().flex_col().gap(z(4.)).child(controls::section_title(tr("sp.ap.app_icon"))).child(desc_text(tr("sp.ap.app_icon_d"))))
                .child(controls::button(eid("icon-preview"), tr("sp.ap.icon_preview"), BtnKind::Secondary)),
        )
        .child(div().pt(z(20.)).flex().flex_wrap().gap(z(8.)).children(crate::art::app_icons().into_iter().enumerate().map(|(i, u)| app_icon_tile(i, u))))
        .child(div().pt(z(30.)).child(title_text(tr("sp.ap.limited_icon"))))
        .child(div().pt(z(72.)).child(app_icon_tile(99, crate::art::limited_app_icon())))
        .into_any_element()
}

fn app_icon_tile(i: usize, url: String) -> gpui::Stateful<Div> {
    div()
        .id(eid(format!("nitro-icon-{i}")))
        .size(z(48.))
        .rounded(z(8.))
        .overflow_hidden()
        .bg(c(tok(idx::BACKGROUND_MOD_SUBTLE)))
        .shadow(vec![gpui::BoxShadow {
            color: c(tok(idx::INTERACTIVE_TEXT_DEFAULT)),
            offset: gpui::point(gpui::px(0.), gpui::px(0.)),
            blur_radius: gpui::px(2.),
            spread_radius: gpui::px(0.),
            inset: false,
        }])
        .child(gpui::img(SharedString::from(url)).size_full().rounded(z(8.)))
}

pub fn theme_banner<H: SettingsHost>(_: &H, _: &mut Context<H>) -> AnyElement {
    div()
        .mt(z(phoenix_theme::space::md() + phoenix_theme::space::xs()))
        .min_h(z(104.))
        .flex()
        .items_center()
        .gap(z(16.))
        .py(z(16.))
        .px(z(25.))
        .rounded(z(8.))
        .bg(c(tok(idx::BACKGROUND_BASE_LOWEST)))
        .child(gpui::img(SharedString::from(crate::art::theme_banner())).w(z(117.)).h(z(69.)).flex_none())
        .child(
            div()
                .w(z(378.))
                .flex_none()
                .flex()
                .flex_col()
                .gap(z(4.))
                .child(div().text_size(z(20.)).line_height(z(24.)).font_weight(FontWeight::SEMIBOLD).text_color(c(tok(idx::TEXT_STRONG))).child(tr("sp.ap.banner")))
                .child(desc_text(tr("sp.ap.banner_d")).text_color(c(tok(idx::TEXT_DEFAULT)))),
        )
        .child(controls::button(eid("theme-banner-try"), tr("sp.ap.banner_try"), BtnKind::Primary))
        .into_any_element()
}

pub fn limited_theme<H: SettingsHost>(app: &H, cx: &mut Context<H>) -> AnyElement {
    let selected = client_preset(app.prefs()).is_some_and(|p| p.id == phoenix_theme::client_theme::VICE_CITY.id);
    let end = if app.backend().premium_tier2() { LIMITED_THEME_END_NITRO } else { LIMITED_THEME_END_ALL };
    let left = limited_time_left(chrono::Utc::now().timestamp_millis(), end).map(time_left_label);
    div()
        .mt(z(phoenix_theme::space::md() + phoenix_theme::space::xs()))
        .flex()
        .flex_col()
        .gap(z(4.))
        .child(
            div()
                .flex()
                .items_center()
                .gap(z(8.))
                .child(title_text(tr("sp.ap.limited")).font_weight(FontWeight::SEMIBOLD))
                .children(left.map(|left| {
                    div()
                        .flex()
                        .items_center()
                        .gap(z(4.))
                        .px(z(8.))
                        .h(z(16.))
                        .rounded_full()
                        .bg(c(tok(idx::BACKGROUND_MOD_STRONG)))
                        .text_size(z(12.))
                        .line_height(z(16.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(c(tok(idx::TEXT_DEFAULT)))
                        .child(gpui::svg().path(phoenix_theme::icons::path("picker/clock")).size(z(12.)).text_color(c(tok(idx::TEXT_DEFAULT))))
                        .child(left)
                })),
        )
        .child(
            div()
                .text_size(z(14.))
                .line_height(z(18.))
                .text_color(c(tok(idx::TEXT_MUTED)))
                .child({
                    let (note, more) = (tr("sp.ap.limited_d"), tr("sp.ap.limited_more"));
                    let start = note.len() + 1;
                    let text = format!("{note} {more}");
                    let end = text.len();
                    gpui::StyledText::new(text).with_highlights([(start..end, gpui::HighlightStyle { color: Some(c(tok(idx::TEXT_LINK))), ..Default::default() })])
                }),
        )
        .child(
            div().pt(z(20.)).child(
                div()
                    .id("theme-vice-city")
                    .a11y_toggle(gpui::Role::RadioButton, selected, || "Vice City".into())
                    .relative()
                    .size(z(48.))
                    .rounded(z(8.))
                    .cursor_pointer()
                    .bg(gpui::linear_gradient(135., gpui::linear_color_stop(gpui::rgb(0x4645ff), 0.), gpui::linear_color_stop(gpui::rgb(0xf89a03), 1.)))
                    .child(
                        div()
                            .size_full()
                            .rounded(z(8.))
                            .bg(gpui::linear_gradient(135., gpui::linear_color_stop(gpui::rgba(0xaf01f380), 0.33), gpui::linear_color_stop(gpui::rgba(0xff669880), 0.67)))
                            .child(div().size_full().rounded(z(8.)).bg(gpui::rgba(0x00000033))),
                    )
                    .when(selected, |d| d.child(selected_ring()))
                    .hover(|s| s.opacity(0.9))
                    .on_click(cx.listener(|a, _, _, cx| {
                        update_local(a, |p| {
                            p.ui.insert(LOCAL_CLIENT_THEME.into(), u64::from(phoenix_theme::client_theme::VICE_CITY.id) + 1);
                        }, cx)
                    })),
            ),
        )
        .into_any_element()
}

pub fn theme_title<H: SettingsHost>(_: &H, _: &mut Context<H>) -> AnyElement {
    let title = tr("sp.ap.t1");
    let hid = phoenix_ui_kit::tag::id_for(|| format!("heading-{}", phoenix_ui_kit::tag::slug(&title)));
    div()
        .flex()
        .items_center()
        .justify_between()
        .pb(z(phoenix_theme::space::lg() - 9.))
        .child(div().node_opt("heading", hid).text_size(z(24.)).line_height(z(32.)).font_weight(FontWeight::MEDIUM).text_color(c(tok(idx::TEXT_STRONG))).child(title))
        .child(controls::button(eid("theme-preview"), tr("sp.ap.theme_preview"), BtnKind::Secondary))
        .into_any_element()
}

const THEME_SWATCHES: [(f32, u32, f32, u32, f32); 22] = [
    (180., 0xa7d9cd, 0.06, 0xcde3b0, 0.93),
    (180., 0xf9d796, 0.31, 0xf6c0a8, 0.67),
    (149., 0x99bbce, 0.06, 0xbcbcdb, 0.26),
    (38., 0xf7d3d7, 0.04, 0xd1eccf, 0.69),
    (154., 0xcd9cb7, 0.09, 0xd1c89a, 0.76),
    (180., 0xf9d3da, 0.09, 0xd6dffd, 0.94),
    (180., 0xd0defb, 0.07, 0xe6eecf, 0.96),
    (39., 0xf3ece7, 0.13, 0xefeacf, 0.52),
    (180., 0x48288c, 0.28, 0xdb7f4b, 0.71),
    (180., 0x0eb5bf, 0.04, 0xa308a7, 0.40),
    (180., 0x142215, 0.11, 0xa98e4b, 0.84),
    (180., 0x950909, 0.16, 0x000000, 0.72),
    (180., 0x5348ca, 0.11, 0x140730, 0.62),
    (180., 0x895240, 0.15, 0x8f4343, 0.75),
    (180., 0x665069, 0.13, 0x91a3d1, 0.86),
    (180., 0x647962, 0.02, 0x6a8482, 0.96),
    (180., 0x3a7ca1, 0.06, 0x58579a, 0.26),
    (180., 0x01a89e, 0.00, 0xb43898, 1.00),
    (180., 0xaf1a6c, 0.19, 0xe7a525, 0.81),
    (180., 0x062053, 0.10, 0x13929a, 0.48),
    (180., 0x857664, 0.14, 0x5b4421, 0.60),
    (180., 0x2c3fe7, 0.11, 0x261d83, 0.65),
];

fn selected_ring() -> gpui::Div {
    div().absolute().top(z(-2.)).left(z(-2.)).size(z(52.)).child(div().size_full().rounded(z(8.)).border(z(4.)).border_color(c(tok(idx::BRAND_500)))).child(
        div()
            .absolute()
            .top(z(-4.))
            .right(z(-4.))
            .size(z(20.))
            .rounded_full()
            .bg(c(tok(idx::BRAND_500)))
            .flex()
            .items_center()
            .justify_center()
            .child(gpui::svg().path(phoenix_theme::icons::path("check")).size(z(14.)).text_color(gpui::white())),
    )
}

pub fn nitro_themes<H: SettingsHost>(app: &H, cx: &mut Context<H>) -> AnyElement {
    let current = client_preset(app.prefs()).map(|p| p.id);
    let tile = |i: usize, (ang, a, pa, b, pb): (f32, u32, f32, u32, f32)| {
        let preset = phoenix_theme::client_theme::PRESETS.get(i).map(|p| p.id);
        let selected = preset.is_some() && preset == current;
        let face = div().size_full().rounded(z(8.)).bg(gpui::linear_gradient(
            ang,
            gpui::linear_color_stop(gpui::rgb(a), pa),
            gpui::linear_color_stop(gpui::rgb(b), pb),
        ));
        div()
            .id(eid(format!("nitro-theme-{i}")))
            .a11y_toggle(gpui::Role::RadioButton, selected, || phoenix_i18n::t!("a11y.theme_n", n = i + 1))
            .relative()
            .flex_none()
            .size(z(48.))
            .cursor_pointer()
            .child(face)
            .when(selected, |d| d.child(selected_ring()))
            .hover(|s| s.opacity(0.9))
            .when_some(preset, |d, id| {
                d.on_click(cx.listener(move |a, _, _, cx| {
                    update_local(a, |p| {
                        p.ui.insert(LOCAL_CLIENT_THEME.into(), u64::from(id) + 1);
                    }, cx)
                }))
            })
    };
    let custom = div()
        .id("nitro-theme-custom")
        .relative()
        .flex_none()
        .size(z(48.))
        .rounded(z(8.))
        .border_1()
        .border_color(c(tok(idx::BORDER_STRONG)))
        .flex()
        .items_center()
        .justify_center()
        .child(gpui::svg().path(phoenix_theme::icons::path("palette")).size(z(24.)).text_color(c(tok(idx::ICON_STRONG))))
        .child(
            div()
                .absolute()
                .top(z(-8.))
                .left(z(-12.))
                .w(z(72.))
                .flex()
                .justify_center()
                .child(
                    div()
                        .px(z(8.))
                        .rounded_full()
                        .bg(c(tok(idx::BACKGROUND_BRAND)))
                        .text_size(z(12.))
                        .line_height(z(16.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(gpui::white())
                        .child(tr("sp.ap.new")),
                ),
        );
    div()
        .flex()
        .flex_col()
        .pt(z(phoenix_theme::space::md() + phoenix_theme::space::xs()))
        .child(
            div()
                .flex()
                .items_center()
                .gap(z(4.))
                .child(title_text(tr("sp.ap.color_themes")).font_weight(FontWeight::SEMIBOLD))
                .child(gpui::svg().path(phoenix_theme::icons::path("nitro")).size(z(16.)).text_color(c(tok(idx::TEXT_STRONG)))),
        )
        .child(desc_text(tr("sp.ap.color_themes_d")))
        .child(
            div()
                .pt(z(24.))
                .flex()
                .flex_wrap()
                .gap(z(8.))
                .child(custom)
                .children(THEME_SWATCHES.iter().enumerate().map(|(i, s)| tile(i, *s))),
        )
        .into_any_element()
}

#[cfg(test)]
mod limited_tests {
    use super::*;

    #[test]
    fn time_left_rounds_like_the_client_pill() {
        let h = 3_600_000;
        let now = 1_795_617_000_000;
        assert_eq!(limited_time_left(now, LIMITED_THEME_END_NITRO), Some(TimeLeft::Days(88)));
        assert_eq!(limited_time_left(now, LIMITED_THEME_END_ALL), Some(TimeLeft::Days(19)));
        assert_eq!(limited_time_left(0, 2 * 24 * h), Some(TimeLeft::Days(2)));
        assert_eq!(limited_time_left(0, 2 * 24 * h + 1000), Some(TimeLeft::Days(2)));
        assert_eq!(limited_time_left(0, 2 * 24 * h + h), Some(TimeLeft::Days(3)));
        assert_eq!(limited_time_left(0, 5 * h + 50 * 60_000), Some(TimeLeft::Hours(6)));
        assert_eq!(limited_time_left(0, 11 * h + 50 * 60_000), Some(TimeLeft::Days(1)));
        assert_eq!(limited_time_left(0, 50 * 60_000), Some(TimeLeft::Hours(1)));
        assert_eq!(limited_time_left(0, 10 * 60_000), Some(TimeLeft::UnderHour));
        assert_eq!(limited_time_left(10, 10), None);
    }
}

#[cfg(test)]
mod prefs_tests {
    use super::*;
    use phoenix_backend::types::{local_prefs::LocalPrefs, synced::{SettingsPatch, SyncedSettings}};
    use phoenix_theme::AppTheme;
    use serde_json::json;

    #[test]
    fn local_prefs_roundtrip_and_clamp() {
        let p = LocalPrefs { font_size: 20., zoom: 125, desktop_notifications: false, ..Default::default() };
        assert_eq!(LocalPrefs::from_json(&p.to_json()), p);
        let c = LocalPrefs::from_json(&json!({"font_size": 99, "zoom": 10}));
        assert_eq!((c.font_size, c.zoom), (24., 50));
        assert_eq!(LocalPrefs::from_json(&json!(null)), LocalPrefs::default());
    }

    #[test]
    fn patches_apply() {
        let mut s = SyncedSettings::default();
        s.apply(&SettingsPatch::Theme(AppTheme::Onyx));
        s.apply(&SettingsPatch::DeveloperMode(true));
        assert_eq!(s.theme, AppTheme::Onyx);
        assert!(s.developer_mode);
    }

    #[test]
    fn device_theme_and_local_theme() {
        let mut p = Prefs::default();
        p.synced.theme = AppTheme::Onyx;
        assert_eq!(effective_theme(&p, false), AppTheme::Onyx);
        p.local.ui.insert("theme-sync".into(), 1);
        assert_eq!(effective_theme(&p, false), AppTheme::Light);
        assert_eq!(effective_theme(&p, true), AppTheme::Onyx);
        p.synced.theme = AppTheme::Light;
        assert_eq!(effective_theme(&p, true), AppTheme::Dark);
        p.local.ui.insert("theme-sync".into(), 0);
        p.local.ui.insert(LOCAL_THEME.into(), 1);
        assert_eq!(effective_theme(&p, true), AppTheme::Light);
        p.local.ui.insert("theme-devices".into(), 0);
        assert_eq!(effective_theme(&p, true), AppTheme::Ash);
    }
}
