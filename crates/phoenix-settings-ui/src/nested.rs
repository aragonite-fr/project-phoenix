use phoenix_ui_kit::a11y::A11yExt as _;
use gpui::{AnyElement, Context, Div, FontWeight, IntoElement, ParentElement, SharedString, Styled, div, prelude::*, relative};

use parking_lot::RwLock;
use phoenix_backend::backend::Backend as _;
use phoenix_backend::guard::GuardedWrite;
use phoenix_backend::types::family::{FamilyLink, MAX_LINKS};
use phoenix_model::User;
use phoenix_theme::{c, generated::idx, tok, z};
use phoenix_ui_kit::controls::{self, BtnKind};

use crate::blocks::set_proto_bool;
use crate::host::SettingsHost;
use crate::widgets::{bracket_runs, cat_header, links, subtitle, text};

pub use crate::state::Nested;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MfaFlow {
    RemoveTotp,
    DisableSms,
    BackupCodes,
}

pub trait NestedHost: SettingsHost {
    fn nested_toast(&mut self, msg: SharedString, cx: &mut Context<Self>);
    fn open_mfa_flow(&mut self, flow: MfaFlow, window: &mut gpui::Window, cx: &mut Context<Self>);
    fn security_key_menu_opened(id: &str) -> bool;
    fn open_security_key_menu(id: String, name: SharedString, last: bool, at: gpui::Point<gpui::Pixels>, window: &mut gpui::Window);
}

static STANDING: RwLock<Option<u64>> = RwLock::new(None);

pub fn account_standing() -> Standing {
    Standing::from_state(STANDING.read().unwrap_or(100))
}

pub fn fetch_sessions<H: SettingsHost>(app: &H, cx: &mut Context<H>) {
    crate::sessions::fetch(app, cx);
    let fut = app.backend().account_standing();
    cx.spawn(async move |this, cx| {
        if let Ok(Some(n)) = fut.await {
            *STANDING.write() = Some(n);
            let _ = this.update(cx, |_, cx| cx.notify());
        }
    })
    .detach();
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Standing {
    #[default]
    AllGood,
    Limited,
    VeryLimited,
    AtRisk,
    Suspended,
}

impl Standing {
    pub const ALL: [Self; 5] = [Self::AllGood, Self::Limited, Self::VeryLimited, Self::AtRisk, Self::Suspended];

    pub fn from_state(n: u64) -> Self {
        match n {
            200 => Self::Limited,
            300 => Self::VeryLimited,
            400 => Self::AtRisk,
            500 => Self::Suspended,
            _ => Self::AllGood,
        }
    }

    fn key(self) -> &'static str {
        match self {
            Self::AllGood => "all_good",
            Self::Limited => "limited",
            Self::VeryLimited => "very_limited",
            Self::AtRisk => "at_risk",
            Self::Suspended => "suspended",
        }
    }

    pub fn label(self) -> SharedString {
        phoenix_i18n::t!(&format!("settings.standing.{}", self.key()))
    }

    pub fn title(self) -> SharedString {
        phoenix_i18n::t!(&format!("settings.standing.{}_t", self.key()))
    }

    pub fn description(self) -> SharedString {
        match self {
            Self::AllGood => phoenix_i18n::t!("settings.account.standing_d"),
            s => phoenix_i18n::t!(&format!("settings.standing.{}_d", s.key())),
        }
    }

    fn color(self) -> gpui::Hsla {
        c(tok(match self {
            Self::AllGood => idx::STATUS_POSITIVE,
            Self::Limited => idx::STATUS_WARNING,
            Self::VeryLimited => idx::TEXT_FEEDBACK_WARNING,
            Self::AtRisk => idx::ICON_FEEDBACK_CRITICAL,
            Self::Suspended => idx::ICON_MUTED,
        }))
    }

    fn icon(self) -> &'static str {
        match self {
            Self::AllGood => "circle-check",
            Self::Suspended => "settings/circle-x",
            _ => "settings/circle-error",
        }
    }
}

fn divider() -> Div {
    div().my(z(crate::view::divider_gap())).h(z(1.)).bg(c(tok(idx::BORDER_SUBTLE)))
}


fn critical_secondary(id: &'static str, label: SharedString) -> gpui::Stateful<Div> {
    controls::button(id, label, BtnKind::Secondary)
        .text_color(c(tok(idx::CONTROL_CRITICAL_SECONDARY_TEXT_DEFAULT)))
        .bg(c(tok(idx::CONTROL_CRITICAL_SECONDARY_BACKGROUND_DEFAULT)))
        .border_color(c(tok(idx::CONTROL_CRITICAL_SECONDARY_BORDER_DEFAULT)))
}

pub fn open<H: NestedHost>(app: &mut H, n: Nested, cx: &mut Context<H>) {
    if let Some(s) = app.settings_mut() {
        s.nested = Some(n);
        s.scroll.set_offset(gpui::Point::default());
    }
    cx.notify();
}

pub fn close<H: NestedHost>(app: &mut H, cx: &mut Context<H>) {
    if let Some(s) = app.settings_mut() {
        s.nested = None;
        s.scroll.set_offset(gpui::Point::default());
    }
    reset();
    cx.notify();
}

pub fn render<H: NestedHost>(app: &H, n: Nested, cx: &mut Context<H>) -> Div {
    match n {
        Nested::Devices => devices(cx),
        Nested::Standing => standing(app),
        Nested::Mfa => mfa(app, cx),
        Nested::FamilyCenter => family_center(app, cx),
    }
}

fn devices<H: NestedHost>(cx: &mut Context<H>) -> Div {
    let list = crate::sessions::list().unwrap_or_default();
    let (current, others) = crate::sessions::split(&list, crate::sessions::current_hash().as_deref());
    let page = crate::devices::Devices::new(current, others, phoenix_backend::types::account::info().mfa, chrono::Utc::now().timestamp());
    let logout = cx.listener(|a, hashes: &Vec<String>, _, cx| crate::sessions::logout(a, hashes.clone(), cx));
    let old_hint = cx.listener(|a, _: &(), _, cx| close(a, cx));
    div().flex().flex_col().child(page.on_logout(move |h, w, cx| logout(h, w, cx)).on_old_hint(move |w, cx| old_hint(&(), w, cx)))
}

fn standing<H: NestedHost>(app: &H) -> Div {
    div().flex().flex_col().pt(z(11.)).pb(z(10.)).child(standing_card(account_standing(), Some(app.me())))
}

pub fn standing_card(state: Standing, user: Option<&User>) -> Div {
    let hook = gpui::HighlightStyle { color: Some(state.color()), font_weight: Some(FontWeight::SEMIBOLD), ..Default::default() };
    let raw = state.title();
    let (plain, hl) = bracket_runs(&raw, hook);
    let title = div()
        .text_size(z(20.))
        .line_height(z(24.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(c(tok(idx::TEXT_STRONG)))
        .child(gpui::StyledText::new(plain).with_highlights(hl));
    let n = Standing::ALL.len();
    let lefts = [0., 0.175, 0.425, 0.675, 0.85];
    let option = |i: usize, s: Standing| {
        let active = s == state;
        let marker = if active {
            div()
                .size(z(28.))
                .rounded_full()
                .bg(c(tok(idx::BACKGROUND_BASE_LOW)))
                .child(gpui::svg().path(phoenix_theme::icons::path(s.icon())).size(z(28.)).text_color(s.color()))
        } else {
            div()
                .size(z(28.))
                .rounded_full()
                .bg(c(tok(idx::BACKGROUND_BASE_LOW)))
                .flex()
                .items_center()
                .justify_center()
                .when(i == 0, |d| d.ml(z(-6.)))
                .when(i + 1 == n, |d| d.mr(z(-6.)))
                .child(div().size(z(16.)).rounded_full().bg(c(tok(idx::BACKGROUND_MOD_STRONG))))
        };
        let label = text(14., 18., FontWeight::NORMAL, idx::TEXT_DEFAULT, s.label()).max_w_full().overflow_hidden();
        let col = div().w(relative(0.15)).flex().flex_col().gap(z(8.));
        let col = match i {
            0 => col.items_start(),
            x if x + 1 == n => col.items_end().text_right(),
            _ => col.items_center().text_center(),
        };
        col.child(marker).child(label)
    };
    let sizer = div().invisible().w_full().flex().children(Standing::ALL.iter().enumerate().map(|(i, s)| option(i, *s)));
    let health = div()
        .relative()
        .w_full()
        .child(sizer)
        .child(div().absolute().top(z(12.)).left_0().w_full().h(z(4.)).bg(c(tok(idx::BACKGROUND_MOD_STRONG))))
        .children(Standing::ALL.iter().enumerate().map(|(i, s)| option(i, *s).absolute().top_0().left(relative(lefts[i]))));
    div()
        .pt(z(8.))
        .mb(z(32.))
        .flex()
        .gap(z(16.))
        .child(
            div().ml(z(16.)).flex().justify_center().child(
                div()
                    .size(z(92.))
                    .rounded_full()
                    .bg(c(tok(idx::BACKGROUND_MOD_STRONG)))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(phoenix_ui_kit::avatar::avatar(user, 80.)),
            ),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(z(24.))
                .child(div().flex().flex_col().gap(z(8.)).child(title).child(links(state.description(), idx::TEXT_DEFAULT, 14., 18.)))
                .child(health),
        )
}

fn mfa<H: NestedHost>(app: &H, cx: &mut Context<H>) -> Div {
    let info = phoenix_backend::types::account::info();
    let streamer = app.prefs().local.streamer_hides_info();
    let add_key = controls::button_icon("mfa-add-key", "plus", phoenix_i18n::t!("settings.mfa.add_key"), BtnKind::Secondary).on_click(cx.listener(|a, _, _, cx| {
        let fut = a.backend().guarded_write(GuardedWrite::start_webauthn_register());
        cx.spawn(async move |this, cx| {
            if fut.await.is_err() {
                let _ = this.update(cx, |a, cx| a.nested_toast(phoenix_i18n::t!("settings.mfa.key_error"), cx));
            }
        })
        .detach();
    }));
    let keys = security_keys(app, cx);
    let mut out = div()
        .flex()
        .flex_col()
        .child(cat_header(phoenix_i18n::t!("settings.mfa.keys"), Some(subtitle(phoenix_i18n::t!("settings.mfa.keys_d"))), Some(add_key.into_any_element())))
        .child(div().h(z(1.)))
        .child(keys)
        .child(divider())
        .child(cat_header(phoenix_i18n::t!("settings.mfa.app"), Some(subtitle(phoenix_i18n::t!("settings.mfa.app_d"))), None))
        .child(div().h(z(1.)));
    if info.mfa {
        out = out.child(
            div().child(controls::control_item(
                phoenix_i18n::t!("settings.account.mfa_on"),
                None,
                Some(
                    critical_secondary("mfa-app-remove", phoenix_i18n::t!("settings.mfa.remove"))
                        .on_click(cx.listener(|a, _, w, cx| a.open_mfa_flow(MfaFlow::RemoveTotp, w, cx)))
                        .into_any_element(),
                ),
            )),
        );
    }
    if info.mfa && info.sms {
        let shown = SHOW_PHONE.with(std::cell::Cell::get) && !streamer;
        let phone = info.phone.clone().unwrap_or_default();
        let digits: String = if shown { phone } else { phone.chars().rev().take(4).collect::<Vec<_>>().into_iter().rev().collect() };
        let line = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(z(4.))
            .child(text(14., 18., FontWeight::NORMAL, idx::TEXT_SUBTLE, phoenix_i18n::t!(if shown { "settings.mfa.sms_full" } else { "settings.mfa.sms_ending" }, phone = digits)))
            .child(
                div()
                    .id("mfa-sms-reveal")
                    .a11y_button(|| phoenix_i18n::t!("common.reveal"))
                    .text_size(z(16.))
                    .line_height(z(20.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(c(tok(idx::TEXT_LINK)))
                    .cursor_pointer()
                    .on_click(cx.listener(|_, _, _, cx| {
                        SHOW_PHONE.with(|c| c.set(!c.get()));
                        cx.notify();
                    }))
                    .child(if shown { phoenix_i18n::t!("common.hide") } else { phoenix_i18n::t!("common.reveal") }),
            );
        out = out
            .child(divider())
            .child(cat_header(phoenix_i18n::t!("settings.mfa.sms"), None, None))
            .child(div().h(z(1.)))
            .child(
                div()
                    .flex()
                    .gap(z(12.))
                    .mx(z(-12.))
                    .p(z(12.))
                    .rounded(z(16.))
                    .child(div().flex_1().min_w_0().flex().flex_col().gap(z(4.)).child(text(16., 20., FontWeight::MEDIUM, idx::TEXT_STRONG, phoenix_i18n::t!("settings.account.mfa_on"))).child(line))
                    .child(div().flex_none().flex().items_center().child(critical_secondary("mfa-sms-remove", phoenix_i18n::t!("settings.mfa.remove")).on_click(cx.listener(|a, _, w, cx| {
                        a.open_mfa_flow(MfaFlow::DisableSms, w, cx)
                    })))),
            );
    }
    if info.mfa {
        out = out
            .child(divider())
            .child(cat_header(phoenix_i18n::t!("settings.mfa.backup"), Some(subtitle(phoenix_i18n::t!("settings.mfa.backup_d"))), None))
            .child(div().h(z(1.)))
            .child(div().py(z(10.)).flex().child(controls::button_sm("mfa-backup", phoenix_i18n::t!("settings.mfa.backup_btn"), BtnKind::Secondary).on_click(cx.listener(|a, _, w, cx| {
                a.open_mfa_flow(MfaFlow::BackupCodes, w, cx)
            }))));
    }
    out
}

const FAMILY_ARTICLE: &str = "https://support.discord.com/hc/articles/14155043715735";
const FAMILY_HERO_ART: &str = "https://discord.com/assets/bc9100f5e54f39a8.svg";
const FAMILY_LINK_ART: &str = "https://cdn.discordapp.com/assets/content/bb4093f4ae937ad09bc359b162988c3cbb7d49d924073fee7d66a763e738fc67.svg";

fn family_box() -> Div {
    div().rounded(z(12.)).border_1().border_color(c(tok(idx::BORDER_SUBTLE))).bg(c(tok(idx::BACKGROUND_SURFACE_HIGH)))
}

fn family_tabs<H: NestedHost>(tab: usize, cx: &mut Context<H>) -> Div {
    let tabs = ["settings.family.tab_activity", "settings.family.tab_family", "settings.family.tab_settings"];
    div().mb(z(24.)).border_b_1().border_color(c(tok(idx::BORDER_SUBTLE))).flex().children(tabs.into_iter().enumerate().map(|(ix, key)| {
        let active = ix == tab;
        let bar = |color: usize| div().absolute().left_0().right_0().bottom(z(-1.)).h(z(2.)).rounded_t(z(2.)).bg(c(tok(color)));
        div()
            .id(("family-tab", ix))
            .a11y_selected(gpui::Role::Tab, active, || phoenix_i18n::t!(key))
            .group("family-tab")
            .relative()
            .when(ix > 0, |d| d.ml(z(30.)))
            .pb(z(16.))
            .text_size(z(14.))
            .line_height(z(14.))
            .font_weight(FontWeight::MEDIUM)
            .whitespace_nowrap()
            .text_color(c(tok(if active { idx::TEXT_BRAND } else { idx::TEXT_SUBTLE })))
            .when(!active, |d| d.cursor_pointer().hover(|s| s.text_color(c(tok(idx::TEXT_STRONG)))))
            .child(phoenix_i18n::t!(key))
            .when(active, |d| d.child(bar(idx::TEXT_BRAND)))
            .when(!active, |d| d.child(bar(idx::BRAND_500).invisible().group_hover("family-tab", |s| s.visible())))
            .on_click(cx.listener(move |_, _, _, cx| {
                FAMILY_TAB.with(|t| t.set(ix));
                cx.notify();
            }))
    }))
}

fn family_hero<H: NestedHost>(cx: &mut Context<H>) -> Div {
    let body = phoenix_i18n::t!("settings.family.hero_body");
    let link = phoenix_i18n::t!("settings.family.learn_more");
    let full = format!("{body} {link}");
    let range = body.len() + 1..full.len();
    let styled = gpui::StyledText::new(full).with_highlights([(range.clone(), gpui::HighlightStyle { color: Some(c(tok(idx::TEXT_LINK))), ..Default::default() })]);
    let text_block = div()
        .max_w(z(364.))
        .flex()
        .flex_col()
        .gap(z(6.))
        .child(text(24., 32., FontWeight::MEDIUM, idx::TEXT_STRONG, phoenix_i18n::t!("settings.family.hero_title")))
        .child(
            div()
                .text_size(z(14.))
                .line_height(z(18.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(c(tok(idx::TEXT_MUTED)))
                .child(gpui::InteractiveText::new("family-hero-body", styled).on_click(vec![range], |_, _, cx| cx.open_url(FAMILY_ARTICLE))),
        );
    let start = controls::button("family-get-started", phoenix_i18n::t!("settings.family.get_started"), BtnKind::Primary).on_click(cx.listener(|_, _, _, cx| {
        FAMILY_TAB.with(|t| t.set(1));
        cx.notify();
    }));
    let (row, wide) = family_breakpoints(phoenix_ui_kit::viewport::viewport_w_css());
    family_box()
        .p(z(if row { 32. } else { 24. }))
        .flex()
        .when(row, |d| d.items_start())
        .when(!row, |d| d.flex_col().items_center().text_center())
        .justify_between()
        .child(div().min_w_0().flex().flex_col().when(!row, |d| d.items_center()).child(text_block).child(div().mt(z(16.)).flex().when(!wide, |d| d.justify_center()).child(start)))
        .child(
            div()
                .self_center()
                .flex_none()
                .pl(z(16.))
                .when(!wide, |d| d.mt(z(32.)))
                .child(gpui::img(SharedString::from(FAMILY_HERO_ART)).w(z(188.)).h(z(136.)).object_fit(gpui::ObjectFit::Contain)),
        )
}

pub fn family_breakpoints(vw: f32) -> (bool, bool) {
    let known = vw > 0.;
    (!known || vw >= 485., !known || vw >= 900.)
}

fn family_feature(icon: &'static str, title: &str, desc: &str, wide: bool) -> Div {
    family_box()
        .flex_initial()
        .min_w_0()
        .p(z(20.))
        .flex()
        .when(wide, |d| d.flex_col().items_start())
        .when(!wide, |d| d.flex_row().items_center())
        .child(
            div()
                .flex_none()
                .size(z(36.))
                .mb(z(10.))
                .mr(z(12.))
                .rounded_full()
                .border_1()
                .border_color(c(tok(idx::BORDER_SUBTLE)))
                .bg(c(tok(idx::BACKGROUND_MOD_SUBTLE)))
                .flex()
                .items_center()
                .justify_center()
                .child(gpui::svg().path(phoenix_theme::icons::path(icon)).size(z(20.)).text_color(c(tok(idx::TEXT_STRONG)))),
        )
        .child(
            div()
                .min_w_0()
                .flex()
                .flex_col()
                .child(text(16., 20., FontWeight::SEMIBOLD, idx::TEXT_STRONG, phoenix_i18n::t!(title)).mb(z(6.)))
                .child(text(14., 18., FontWeight::MEDIUM, idx::TEXT_MUTED, phoenix_i18n::t!(desc))),
        )
}

fn family_section(title: &str, desc: Option<&str>, rows: &[(&'static str, &str, &str)]) -> Div {
    let last = rows.len().saturating_sub(1);
    let group = div().rounded(z(12.)).overflow_hidden().bg(c(tok(idx::BACKGROUND_SURFACE_HIGHER))).flex().flex_col().children(rows.iter().enumerate().map(|(ix, (icon, h, d))| {
        let color = if *icon == "close-small" { idx::TEXT_FEEDBACK_CRITICAL } else { idx::TEXT_STRONG };
        div()
            .relative()
            .p(z(12.))
            .flex()
            .items_center()
            .child(div().flex_none().ml(z(12.)).mr(z(16.)).child(gpui::svg().path(phoenix_theme::icons::path(icon)).size(z(20.)).text_color(c(tok(color)))))
            .child(
                div()
                    .min_w_0()
                    .child(text(14., 18., FontWeight::MEDIUM, idx::TEXT_STRONG, phoenix_i18n::t!(h)).mb(z(4.)))
                    .child(text(12., 16., FontWeight::MEDIUM, idx::TEXT_MUTED, phoenix_i18n::t!(d)).max_w(z(500.))),
            )
            .when(ix < last, |r| r.child(div().absolute().bottom_0().right_0().left(z(60.)).h(z(1.)).bg(c(tok(idx::BORDER_SUBTLE)))))
    }));
    div()
        .flex()
        .flex_col()
        .gap(z(8.))
        .child(
            div()
                .px(z(4.))
                .flex()
                .flex_col()
                .gap(z(4.))
                .child(text(14., 18., FontWeight::MEDIUM, idx::TEXT_STRONG, phoenix_i18n::t!(title)))
                .children(desc.map(|d| text(12., 16., FontWeight::MEDIUM, idx::TEXT_MUTED, phoenix_i18n::t!(d)))),
        )
        .child(group)
}

fn family_activity<H: NestedHost>(cx: &mut Context<H>) -> Div {
    let wide = family_breakpoints(phoenix_ui_kit::viewport::viewport_w_css()).1;
    let features = div()
        .mt(z(12.))
        .flex()
        .when(!wide, |d| d.flex_col())
        .gap(z(10.))
        .child(family_feature("chat-check", "settings.family.f1_t", "settings.family.f1_d", wide))
        .child(family_feature("chat/eye", "settings.family.f2_t", "settings.family.f2_d", wide))
        .child(family_feature("qr-code", "settings.family.f3_t", "settings.family.f3_d", wide));
    let sections = div()
        .flex()
        .flex_col()
        .gap(z(24.))
        .child(family_section(
            "settings.family.g1_t",
            Some("settings.family.g1_d"),
            &[
                ("invite", "settings.family.g1_i1_t", "settings.family.g1_i1_d"),
                ("server/server", "settings.family.g1_i2_t", "settings.family.g1_i2_d"),
                ("forum", "settings.family.g1_i3_t", "settings.family.g1_i3_d"),
                ("phone", "settings.family.g1_i4_t", "settings.family.g1_i4_d"),
                ("credit-card", "settings.family.g1_i5_t", "settings.family.g1_i5_d"),
                ("gift", "settings.family.g1_i6_t", "settings.family.g1_i6_d"),
                ("flag", "settings.family.g1_i7_t", "settings.family.g1_i7_d"),
            ],
        ))
        .child(family_section(
            "settings.family.g2_t",
            Some("settings.family.g2_d"),
            &[
                ("picker/clock", "settings.family.g2_i1_t", "settings.family.g2_i1_d"),
                ("piggy-bank", "settings.family.g2_i2_t", "settings.family.g2_i2_d"),
                ("gear", "settings.family.g2_i3_t", "settings.family.g2_i3_d"),
            ],
        ))
        .child(family_section("settings.family.g3_t", None, &[("close-small", "settings.family.g3_i1_t", "settings.family.g3_i1_d")]));
    div().max_w(z(800.)).flex().flex_col().gap(z(32.)).child(family_hero(cx)).child(features).child(sections)
}

fn family_step(n: usize, title: &str, desc: &str) -> Div {
    div()
        .flex()
        .items_center()
        .when(n < 3, |d| d.mb(z(16.)))
        .child(
            div()
                .flex_none()
                .size(z(32.))
                .mr(z(8.))
                .rounded_full()
                .border_1()
                .border_color(c(tok(idx::BORDER_MUTED)))
                .bg(c(tok(idx::BACKGROUND_MOD_SUBTLE)))
                .flex()
                .items_center()
                .justify_center()
                .child(text(16., 20., FontWeight::SEMIBOLD, idx::TEXT_BRAND, n.to_string())),
        )
        .child(
            div()
                .min_w_0()
                .child(text(14., 18., FontWeight::SEMIBOLD, idx::TEXT_STRONG, phoenix_i18n::t!(title)))
                .child(text(14., 18., FontWeight::MEDIUM, idx::TEXT_MUTED, phoenix_i18n::t!(desc))),
        )
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Family {
    #[default]
    Idle,
    Loading,
    Failed,
    Ready(Vec<FamilyLink>),
}

#[derive(Debug, PartialEq, Eq)]
pub struct FamilyView {
    pub title: Option<SharedString>,
    pub lines: Vec<SharedString>,
    pub retry: bool,
}

impl Family {
    pub fn view(&self) -> FamilyView {
        let (title, lines) = match self {
            Self::Idle | Self::Loading => (None, vec![phoenix_i18n::t!("common.loading")]),
            Self::Failed => (None, vec![phoenix_i18n::t!("settings.family.load_error")]),
            Self::Ready(links) => (
                Some(phoenix_i18n::t!("settings.family.connected", count = links.len(), max = MAX_LINKS)),
                if links.is_empty() {
                    vec![phoenix_i18n::t!("settings.family.none")]
                } else {
                    links.iter().map(|link| link.name.clone().into()).collect()
                },
            ),
        };
        FamilyView { title, lines, retry: *self == Self::Failed }
    }
}

#[derive(Default)]
struct FamilyCache {
    owner: u64,
    request: u64,
    state: Family,
}

impl FamilyCache {
    fn state_for(&self, owner: u64) -> Family {
        if self.owner == owner { self.state.clone() } else { Family::Idle }
    }

    fn start(&mut self, owner: u64) -> u64 {
        self.owner = owner;
        self.request = self.request.wrapping_add(1);
        self.state = Family::Loading;
        self.request
    }

    fn finish(&mut self, request: u64, links: Option<Vec<FamilyLink>>) {
        if self.request == request && self.state == Family::Loading {
            self.state = links.map_or(Family::Failed, Family::Ready);
        }
    }

    fn clear(&mut self) {
        self.request = self.request.wrapping_add(1);
        self.state = Family::Idle;
    }
}

fn load_family<H: NestedHost>(app: &H, cx: &mut Context<H>) {
    let request = FAMILY.with_borrow_mut(|family| family.start(app.me().id.0));
    let fut = app.backend().family_links();
    cx.spawn(async move |this, cx| {
        let links = fut.await.ok().flatten();
        let _ = this.update(cx, |_, cx| {
            FAMILY.with_borrow_mut(|family| family.finish(request, links));
            cx.notify();
        });
    })
    .detach();
}

fn family_members<H: NestedHost>(app: &H, cx: &mut Context<H>) -> Div {
    let owner = app.me().id.0;
    if FAMILY.with_borrow(|family| family.state_for(owner)) == Family::Idle {
        load_family(app, cx);
    }
    let view = FAMILY.with_borrow(|family| family.state_for(owner)).view();
    let banner = family_box()
        .p(z(32.))
        .overflow_hidden()
        .flex()
        .flex_col()
        .items_start()
        .child(
            div()
                .w_full()
                .flex()
                .items_start()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(text(24., 32., FontWeight::MEDIUM, idx::TEXT_STRONG, phoenix_i18n::t!("settings.family.link_title")).mb(z(8.)))
                        .child(text(14., 18., FontWeight::MEDIUM, idx::TEXT_MUTED, phoenix_i18n::t!("settings.family.link_body")).mb(z(20.))),
                )
                .child(gpui::img(SharedString::from(FAMILY_LINK_ART)).flex_none().w(z(224.)).h(z(224. * 192. / 288.)).object_fit(gpui::ObjectFit::Contain)),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .items_start()
                .child(family_step(1, "settings.family.step1_t", "settings.family.step1_d"))
                .child(family_step(2, "settings.family.step2_t", "settings.family.step2_d"))
                .child(family_step(3, "settings.family.step3_t", "settings.family.step3_d")),
        );
    let retry = view.retry.then(|| {
        controls::button("family-retry", phoenix_i18n::t!("common.retry"), BtnKind::Secondary).on_click(cx.listener(|a: &mut H, _, _, cx| {
            load_family(a, cx);
            cx.notify();
        }))
    });
    let connected = div()
        .when_some(view.title, |d, title| d.child(text(14., 18., FontWeight::MEDIUM, idx::TEXT_DEFAULT, title).mb(z(8.))))
        .child(
            div()
                .p(z(32.))
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(z(8.))
                .children(view.lines.into_iter().map(|line| text(14., 18., FontWeight::MEDIUM, idx::TEXT_MUTED, line)))
                .children(retry),
        );
    div().max_w(z(800.)).flex().flex_col().gap(z(32.)).child(banner).child(connected)
}

fn family_settings<H: NestedHost>(app: &H, cx: &mut Context<H>) -> Div {
    let synced = &app.prefs().synced;
    let row = |id: &'static str, setting: &'static str, title: &str, desc: &str, last: bool| {
        let on = synced.flag(setting);
        let spoken = phoenix_i18n::t!(title);
        phoenix_ui_kit::a11y::switch(div().id(id), spoken, on)
            .py(z(12.))
            .flex()
            .flex_col()
            .gap(z(8.))
            .group(controls::SWITCH_ROW)
            .cursor_pointer()
            .on_click(cx.listener(move |a: &mut H, _, _, cx| set_proto_bool(a, setting, !on, cx)))
            .when(!last, |d| d.border_b_1().border_color(c(tok(idx::BORDER_SUBTLE))))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(z(12.))
                    .child(text(16., 20., FontWeight::MEDIUM, idx::TEXT_STRONG, phoenix_i18n::t!(title)).flex_1().min_w_0())
                    .child(controls::switch(SharedString::from(format!("{id}-knob")), on)),
            )
            .child(text(14., 18., FontWeight::NORMAL, idx::TEXT_SUBTLE, phoenix_i18n::t!(desc)))
    };
    div()
        .pt(z(20.))
        .flex()
        .flex_col()
        .child(text(16., 20., FontWeight::SEMIBOLD, idx::TEXT_STRONG, phoenix_i18n::t!("settings.family.general")).mb(z(8.)))
        .child(row("family-tab-switch", "fc-tab", "settings.family.enable_tab", "settings.family.enable_tab_d", false))
        .child(row("family-digest-switch", "e-family", "settings.family.digest", "settings.family.digest_d", true))
}

fn family_center<H: NestedHost>(app: &H, cx: &mut Context<H>) -> Div {
    let tab = FAMILY_TAB.with(std::cell::Cell::get);
    let body = match tab {
        1 => family_members(app, cx),
        2 => family_settings(app, cx),
        _ => family_activity(cx),
    };
    div().pt(z(12.)).flex().flex_col().child(family_tabs(tab, cx)).child(body)
}

#[derive(Clone, Debug, PartialEq)]
pub struct SecurityKey {
    pub id: String,
    pub name: SharedString,
    pub last_used: Option<chrono::DateTime<chrono::Utc>>,
}

pub fn from_now_bucket(secs: i64) -> Option<(i64, i64)> {
    if secs < 3600 {
        return None;
    }
    let (m, h, d) = (secs as f64 / 60., secs as f64 / 3600., secs as f64 / 86400.);
    let r = |x: f64| x.round() as i64;
    Some(if m < 90. {
        (1, 3600)
    } else if h < 22. {
        (r(h), 3600)
    } else if h < 36. {
        (1, 86_400)
    } else if d < 26. {
        (r(d), 86_400)
    } else if d < 45. {
        (1, 2_592_000)
    } else if d < 319. {
        (r(d / 30.4375).max(2), 2_592_000)
    } else if d < 548. {
        (1, 31_536_000)
    } else {
        (r(d / 365.25).max(2), 31_536_000)
    })
}

pub fn last_used_label(secs: i64) -> SharedString {
    match from_now_bucket(secs) {
        None => phoenix_i18n::t!("settings.mfa.under_hour"),
        Some((n, unit)) => phoenix_i18n::relative_long(-(n * unit)).into(),
    }
}

pub fn parse_keys(v: &serde_json::Value) -> Vec<SecurityKey> {
    v.as_array()
        .into_iter()
        .flatten()
        .map(|k| SecurityKey {
            id: k.get("id").and_then(serde_json::Value::as_str).unwrap_or_default().to_owned(),
            name: k.get("name").and_then(serde_json::Value::as_str).unwrap_or_default().to_owned().into(),
            last_used: k.get("last_used").and_then(serde_json::Value::as_str).and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok()).map(|d| d.with_timezone(&chrono::Utc)),
        })
        .collect()
}

fn security_keys<H: NestedHost>(app: &H, cx: &mut Context<H>) -> AnyElement {
    let state = KEYS.with_borrow(Clone::clone);
    let Some(list) = state else {
        if !KEYS_LOADING.with(std::cell::Cell::get) {
            KEYS_LOADING.with(|l| l.set(true));
            let fut = app.backend().webauthn_credentials();
            cx.spawn(async move |this, cx| {
                let keys = fut.await.map(|v| parse_keys(&v)).unwrap_or_default();
                let _ = this.update(cx, |_, cx| {
                    KEYS.with_borrow_mut(|k| *k = Some(keys));
                    KEYS_LOADING.with(|l| l.set(false));
                    cx.notify();
                });
            })
            .detach();
        }
        return div().h(z(48.)).into_any_element();
    };
    let last = list.len() == 1;
    div()
        .flex()
        .flex_col()
        .gap(z(8.))
        .children(list.into_iter().map(|k| {
            let open = H::security_key_menu_opened(&k.id);
            let (id, name) = (k.id.clone(), k.name.clone());
            let used = k.last_used.map(|d| phoenix_i18n::t!("settings.mfa.key_last_used", last_used = last_used_label((chrono::Utc::now() - d).num_seconds())));
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .child(div().flex().flex_col().child(text(16., 20., FontWeight::NORMAL, idx::TEXT_DEFAULT, k.name.clone())).children(used.map(|u| text(14., 18., FontWeight::NORMAL, idx::TEXT_MUTED, u))))
                .child(
                    div()
                        .id(SharedString::from(format!("mfa-key-{}", k.id)))
                        .a11y_button(|| phoenix_i18n::t!("common.delete"))
                        .size(z(32.))
                        .rounded(z(8.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(|s| s.bg(c(tok(idx::CONTROL_SECONDARY_BACKGROUND_HOVER))))
                        .when(open, |d| d.bg(c(tok(idx::CONTROL_SECONDARY_BACKGROUND_ACTIVE))))
                        .child(gpui::svg().path(phoenix_theme::icons::path("more-horizontal")).size(z(20.)).text_color(c(tok(idx::INTERACTIVE_TEXT_DEFAULT))))
                        .on_click(move |ev, w, _| {
                            let p = ev.position();
                            H::open_security_key_menu(id.clone(), name.clone(), last, gpui::point(p.x, p.y + gpui::px(16.)), w)
                        }),
                )
        }))
        .into_any_element()
}

thread_local! {
    static KEYS: std::cell::RefCell<Option<Vec<SecurityKey>>> = const { std::cell::RefCell::new(None) };
    static KEYS_LOADING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static SHOW_PHONE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static FAMILY_TAB: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static FAMILY: std::cell::RefCell<FamilyCache> = std::cell::RefCell::default();
}

pub fn set_family_tab(ix: usize) {
    FAMILY_TAB.with(|t| t.set(ix.min(2)));
}

pub fn reset() {
    SHOW_PHONE.with(|c| c.set(false));
    FAMILY_TAB.with(|t| t.set(0));
    FAMILY.with_borrow_mut(FamilyCache::clear);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn family_answers_stay_with_the_account_that_asked() {
        let link = FamilyLink { user_id: "1".into(), name: "Teen".into() };
        let mut family = FamilyCache::default();
        let first = family.start(10);
        assert_eq!(family.state_for(11), Family::Idle);
        let second = family.start(11);
        family.finish(first, Some(vec![link]));
        assert_eq!(family.state_for(11), Family::Loading);
        family.finish(second, None);
        assert_eq!(family.state_for(11), Family::Failed);
        family.clear();
        assert_eq!(family.state_for(11), Family::Idle);
    }

    #[test]
    fn last_used_follows_moment_from_now() {
        assert_eq!(from_now_bucket(1_200), None);
        assert_eq!(from_now_bucket(4_000), Some((1, 3600)));
        assert_eq!(from_now_bucket(5 * 3600), Some((5, 3600)));
        assert_eq!(from_now_bucket(30 * 3600), Some((1, 86_400)));
        assert_eq!(from_now_bucket(3 * 86_400), Some((3, 86_400)));
        assert_eq!(from_now_bucket(30 * 86_400), Some((1, 2_592_000)));
        assert_eq!(from_now_bucket(100 * 86_400), Some((3, 2_592_000)));
        assert_eq!(from_now_bucket(400 * 86_400), Some((1, 31_536_000)));
        assert_eq!(from_now_bucket(1_000 * 86_400), Some((3, 31_536_000)));
    }

    #[test]
    fn family_center_follows_the_client_breakpoints() {
        assert_eq!(family_breakpoints(0.), (true, true));
        assert_eq!(family_breakpoints(480.), (false, false));
        assert_eq!(family_breakpoints(700.), (true, false));
        assert_eq!(family_breakpoints(900.), (true, true));
    }

    #[test]
    fn security_keys_parse_the_credentials_list() {
        let v = serde_json::json!([{ "id": "1", "name": "YubiKey", "type": 1, "last_used": "2026-11-20T10:00:00+00:00" }, { "id": "2", "name": "Pixel", "last_used": null }]);
        let k = parse_keys(&v);
        assert_eq!(k.len(), 2);
        assert_eq!(k[0].name.as_ref(), "YubiKey");
        assert!(k[0].last_used.is_some() && k[1].last_used.is_none());
        let w = GuardedWrite::start_webauthn_register();
        assert_eq!((w.method.as_str(), w.path.as_str()), ("POST", "/users/@me/mfa/webauthn/credentials"));
        assert!(!phoenix_backend::guard::read_only_write(&w));
    }

    #[test]
    fn standing_states_match_the_client_enum() {
        assert_eq!(Standing::from_state(100), Standing::AllGood);
        assert_eq!(Standing::from_state(200), Standing::Limited);
        assert_eq!(Standing::from_state(300), Standing::VeryLimited);
        assert_eq!(Standing::from_state(400), Standing::AtRisk);
        assert_eq!(Standing::from_state(500), Standing::Suspended);
        assert_eq!(Standing::from_state(7), Standing::AllGood);
    }

    #[test]
    fn hook_is_highlighted() {
        let (p, hl) = bracket_runs("Ton compte est [tout bon]", gpui::HighlightStyle::default());
        assert_eq!(p, "Ton compte est tout bon");
        assert_eq!(hl[0].0, 15..23);
    }
}
