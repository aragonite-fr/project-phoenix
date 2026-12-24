use phoenix_ui_kit::a11y::A11yExt as _;
use std::{cell::RefCell, collections::HashMap, rc::Rc};

use gpui::{AnyElement, App, Context, FontWeight, IntoElement, ParentElement, SharedString, Styled, Window, div, prelude::*};
use phoenix_api::rest::{
    guild_manage::{AdminCall, RoleEdit},
    guild_server::{SafetyEdit, ServerCall},
};
use serde_json::Value;

use super::{description, features, fetch, icon, label, page, sf, str_of, t, text, title};
use phoenix_backend::backend::Backend as _;
use phoenix_model::{ChannelKind, Id};
use phoenix_theme::{generated::idx, z};
use phoenix_ui_kit::controls::{BtnKind, button, button_sm};

pub const RISKY: [(u64, &str); 14] = [
    (1 << 3, "com2.p_admin"),
    (1 << 1, "com2.p_kick"),
    (1 << 2, "com2.p_ban"),
    (1 << 5, "com2.p_guild"),
    (1 << 4, "com2.p_channels"),
    (1 << 28, "com2.p_roles"),
    (1 << 13, "com2.p_messages"),
    (1 << 30, "com2.p_manage_emoji"),
    (1 << 43, "com2.p_create_emoji"),
    (1 << 33, "com2.p_events"),
    (1 << 44, "com2.p_create_events"),
    (1 << 40, "com2.p_timeout"),
    (1 << 17, "com2.p_mention"),
    (1 << 53, "com2.p_official"),
];

pub fn risky_mask() -> u64 {
    RISKY.iter().fold(0, |m, (b, _)| m | b)
}

pub fn locale_name(code: &str) -> String {
    let l = phoenix_i18n::languages::LANGUAGES.iter().find(|l| l.code == code);
    l.map(|l| l.native.to_owned()).unwrap_or_else(|| code.to_owned())
}

pub fn locale_options() -> Vec<(&'static str, &'static str)> {
    phoenix_i18n::languages::LANGUAGES.iter().filter(|l| l.code != "en-GB").map(|l| (l.code, l.native)).collect()
}

pub fn disable_features(feats: &[String]) -> Vec<String> {
    feats.iter().filter(|f| !matches!(f.as_str(), "COMMUNITY" | "DISCOVERABLE" | "PREVIEW_ENABLED")).cloned().collect()
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Edit {
    pub rules: Option<Option<String>>,
    pub updates: Option<Option<String>>,
    pub safety: Option<String>,
    pub locale: Option<String>,
    pub disable: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Wizard {
    pub guild: Id,
    pub step: usize,
    pub rules: Option<String>,
    pub updates: Option<String>,
    pub agreed: bool,
    pub verification_met: bool,
    pub filter_met: bool,
    pub notifications_met: bool,
    pub everyone_met: bool,
    pub saving: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Intro,
    Safety,
    Basics,
    Finish,
    Rules,
}

thread_local! {
    static EDITS: RefCell<HashMap<Id, Edit>> = RefCell::new(HashMap::new());
    static WIZARD: RefCell<Option<Wizard>> = const { RefCell::new(None) };
    static OPEN: RefCell<Option<&'static str>> = const { RefCell::new(None) };
    static WANT: RefCell<Option<usize>> = const { RefCell::new(None) };
    static PREVIEW_PLAIN: RefCell<Option<Id>> = const { RefCell::new(None) };
}

fn edit<R>(guild: Id, f: impl FnOnce(&mut Edit) -> R) -> R {
    EDITS.with(|e| f(e.borrow_mut().entry(guild).or_default()))
}

fn wizard<R>(f: impl FnOnce(&mut Wizard) -> R) -> Option<R> {
    WIZARD.with(|w| w.borrow_mut().as_mut().map(f))
}

fn is_open(key: &'static str) -> bool {
    OPEN.with(|o| *o.borrow() == Some(key))
}

fn toggle(key: &'static str) -> Rc<dyn Fn(&mut App)> {
    Rc::new(move |_: &mut App| OPEN.with(|o| {
        let mut o = o.borrow_mut();
        *o = if *o == Some(key) { None } else { Some(key) };
    }))
}

fn has(g: &Value, f: &str) -> bool {
    features(g).iter().any(|x| x == f)
}

fn everyone_perms(g: &Value) -> u64 {
    let gid = str_of(g, "id");
    g.get("roles")
        .and_then(Value::as_array)
        .and_then(|r| r.iter().find(|r| str_of(r, "id") == gid))
        .and_then(|r| r.get("permissions"))
        .and_then(|p| p.as_str().and_then(|s| s.parse().ok()).or_else(|| p.as_u64()))
        .unwrap_or(0)
}

fn level(g: &Value, k: &str) -> u64 {
    g.get(k).and_then(Value::as_u64).unwrap_or(0)
}

pub fn steps(w: &Wizard) -> Vec<Step> {
    let mut v = vec![Step::Intro];
    if !(w.verification_met && w.filter_met) {
        v.push(Step::Safety);
    }
    v.push(Step::Basics);
    if !w.notifications_met || !w.everyone_met {
        v.push(Step::Finish);
    }
    v.push(Step::Rules);
    v
}

pub fn new_wizard(guild: Id, g: &Value) -> Wizard {
    Wizard {
        guild,
        step: 0,
        rules: Some("1".into()),
        updates: g.get("public_updates_channel_id").and_then(Value::as_str).map(str::to_owned),
        agreed: false,
        verification_met: level(g, "verification_level") > 0,
        filter_met: level(g, "explicit_content_filter") == 2,
        notifications_met: level(g, "default_message_notifications") == 1,
        everyone_met: everyone_perms(g) & risky_mask() == 0,
        saving: false,
    }
}

pub fn enable_edit(w: &Wizard, g: &Value) -> SafetyEdit {
    let mut feats = features(g);
    if !feats.iter().any(|f| f == "COMMUNITY") {
        feats.push("COMMUNITY".into());
    }
    let snow = |v: &Option<String>| v.as_deref().and_then(|s| s.parse::<u64>().ok()).map(phoenix_api::models::Snowflake);
    SafetyEdit {
        features: Some(feats),
        rules_channel: Some(snow(&w.rules)),
        public_updates_channel: Some(snow(&w.updates)),
        verification_level: (!w.verification_met).then_some(1),
        explicit_content_filter: (!w.filter_met).then_some(2),
        default_message_notifications: (!w.notifications_met).then_some(1),
        ..Default::default()
    }
}

pub fn save_edit(e: &Edit, g: &Value, description: Option<String>) -> SafetyEdit {
    let cur = |k: &str| g.get(k).and_then(Value::as_str).map(str::to_owned);
    let snow = |v: Option<String>| v.and_then(|s| s.parse::<u64>().ok()).map(phoenix_api::models::Snowflake);
    let (rules, updates, feats) = if e.disable {
        (None, None, disable_features(&features(g)))
    } else {
        (e.rules.clone().unwrap_or_else(|| cur("rules_channel_id")), e.updates.clone().unwrap_or_else(|| cur("public_updates_channel_id")), features(g))
    };
    SafetyEdit {
        rules_channel: Some(snow(rules)),
        public_updates_channel: Some(snow(updates)),
        safety_alerts_channel: Some(snow(e.safety.clone().or_else(|| cur("safety_alerts_channel_id")))),
        preferred_locale: Some(e.locale.clone().unwrap_or_else(|| str_of(g, "preferred_locale").to_owned())),
        description: Some(description.unwrap_or_else(|| str_of(g, "description").to_owned())),
        features: Some(feats),
        ..Default::default()
    }
}

fn perms<H: crate::Host>(app: &H, guild: Id) -> (bool, bool) {
    let owner = app.guilds().iter().any(|g| g.id == guild && g.owner == Some(app.me().id));
    let p = app.backend().guild_permissions(guild);
    let admin = owner || phoenix_backend::perms::has_perm(p, phoenix_backend::perms::ADMINISTRATOR);
    (admin, admin || phoenix_backend::perms::has_perm(p, 1 << 5))
}

fn text_channels<H: crate::Host>(app: &H, guild: Id) -> Vec<(String, SharedString)> {
    app.guild_channels(guild)
        .map(|l| {
            l.iter()
                .filter_map(|id| app.channel(*id).filter(|c| c.kind == ChannelKind::Text).map(|c| (id.0.to_string(), SharedString::from(format!("#{}", c.name)))))
                .collect()
        })
        .unwrap_or_default()
}

fn guild_call(guild: Id) -> ServerCall {
    ServerCall::Guild { guild: sf(guild) }
}

fn patch_cache(guild: Id, f: impl FnOnce(&mut Value)) {
    let k = (guild, phoenix_api::rest::guild_server::build(&guild_call(guild)).path);
    super::with(|s| {
        if let Some(super::Load::Ready(v)) = s.data.get_mut(&k) {
            f(v);
        }
    });
}

fn apply_edit(v: &mut Value, e: &SafetyEdit) {
    let id = |x: &Option<phoenix_api::models::Snowflake>| x.map_or(Value::Null, |s| Value::String(s.0.to_string()));
    if let Some(x) = &e.rules_channel {
        v["rules_channel_id"] = id(x);
    }
    if let Some(x) = &e.public_updates_channel {
        v["public_updates_channel_id"] = id(x);
    }
    if let Some(x) = &e.safety_alerts_channel {
        v["safety_alerts_channel_id"] = id(x);
    }
    if let Some(x) = &e.preferred_locale {
        v["preferred_locale"] = Value::String(x.clone());
    }
    if let Some(x) = &e.description {
        v["description"] = Value::String(x.clone());
    }
    if let Some(x) = &e.features {
        v["features"] = serde_json::json!(x);
    }
    if let Some(x) = e.verification_level {
        v["verification_level"] = x.into();
    }
    if let Some(x) = e.explicit_content_filter {
        v["explicit_content_filter"] = x.into();
    }
    if let Some(x) = e.default_message_notifications {
        v["default_message_notifications"] = x.into();
    }
}

fn row(head: SharedString, desc: SharedString, ctrl: AnyElement, hint: Option<SharedString>, last: bool) -> gpui::Div {
    div()
        .py(z(24.))
        .when(!last, |d| d.border_b_1().border_color(t(idx::BORDER_SUBTLE)))
        .flex()
        .gap(z(24.))
        .child(div().w(z(388.)).flex_none().flex().flex_col().gap(z(4.)).child(label(head)).child(description(desc)))
        .child(div().flex_1().min_w_0().flex().flex_col().gap(z(8.)).child(ctrl).children(hint.map(|h| text(12., 16., FontWeight::NORMAL, idx::TEXT_SUBTLE, h))))
}

fn bold_text(size: f32, lh: f32, col: usize, s: SharedString) -> AnyElement {
    let (plain, ranges) = phoenix_modals_ui::card::strong_ranges(&s);
    let styled = gpui::StyledText::new(plain)
        .with_highlights(ranges.into_iter().map(|r| (r, gpui::HighlightStyle { font_weight: Some(FontWeight::SEMIBOLD), ..Default::default() })));
    div().text_size(z(size)).line_height(z(lh)).text_color(t(col)).child(styled).into_any_element()
}

fn picker<H: crate::Host>(
    key: &'static str,
    title: SharedString,
    options: Vec<(String, SharedString)>,
    value: Option<&str>,
    disabled: bool,
    pick: impl Fn(String) + 'static,
    cx: &mut Context<H>,
) -> AnyElement {
    let at = value.and_then(|v| options.iter().position(|(id, _)| id == v)).unwrap_or(usize::MAX);
    let ids: Vec<String> = options.iter().map(|o| o.0.clone()).collect();
    let labels: Vec<SharedString> = options.into_iter().map(|o| o.1).collect();
    let on_pick: phoenix_modals_ui::settings_form::OnPick = Rc::new(move |i: usize, _: &mut Window, _: &mut App| {
        if let Some(id) = ids.get(i) {
            pick(id.clone());
        }
        OPEN.with(|o| *o.borrow_mut() = None);
    });
    let el = phoenix_modals_ui::settings_form::dropdown(key, title, labels, at, !disabled && is_open(key), toggle(key), on_pick, cx);
    if disabled { div().opacity(0.5).child(el).into_any_element() } else { el }
}

pub fn render<H: crate::Host>(app: &H, guild: Id, cx: &mut Context<H>) -> AnyElement {
    if fetch(app, guild, guild_call(guild), cx).is_none() {
        return page().child(title(phoenix_i18n::t!("com2.title"))).child(super::loading()).into_any_element();
    }
    if PREVIEW_PLAIN.with(|p| p.borrow_mut().take_if(|g| *g == guild).is_some()) {
        patch_cache(guild, |v| v["features"] = serde_json::json!(disable_features(&features(v))));
    }
    let Some(g) = super::cached(guild, &guild_call(guild)) else { return page().into_any_element() };
    if let Some(step) = WANT.with(|w| w.borrow_mut().take()) {
        open_wizard(guild, &g);
        wizard(|w| w.step = step.min(steps(w).len() - 1));
    }
    if !has(&g, "COMMUNITY") {
        return intro(app, guild, cx);
    }
    settings(app, guild, &g, cx)
}

fn feature_card(ic: &str, col: usize, head: SharedString, body: SharedString) -> gpui::Div {
    div()
        .flex_1()
        .min_w_0()
        .p(z(16.))
        .rounded(z(8.))
        .bg(t(idx::BACKGROUND_MOD_SUBTLE))
        .flex()
        .flex_col()
        .gap(z(8.))
        .child(icon(ic, 24., col))
        .child(text(14., 18., FontWeight::SEMIBOLD, idx::TEXT_STRONG, head))
        .child(bold_text(14., 18., idx::TEXT_DEFAULT, body))
}

pub const INTRO_HOUSE: &str = "https://discord.com/assets/fc0ec9c0404d2552.svg";
pub const INTRO_SPARKLES: &str = "https://discord.com/assets/2990c2614b7e7388.svg";
pub const INTRO_CHIPS: [(&str, &str, f32, f32, bool, bool); 6] = [
    ("5e70ed2051446035.png", "Pokemon GO Paris", -230., -100., false, false),
    ("e2305dd90ed2d773.png", "Python", -180., -100., true, true),
    ("9cd9755971463bde.png", "Learn Latin", -280., -30., true, false),
    ("302a27a2e5cc3fb6.svg", "r/leagueoflegends", -320., -30., false, true),
    ("0923b872f4cfee13.png", "Sneaker Fans", -250., 40., false, false),
    ("3e2d34d476b5a17c.png", "Hogwarts School", -270., 40., true, true),
];

fn intro_art() -> AnyElement {
    let mut anchor = div().absolute().left(gpui::relative(0.5)).top(z(118.)).size_0();
    for (file, name, x, y, faded, right) in INTRO_CHIPS {
        let chip = div()
            .absolute()
            .top(z(y))
            .when(right, |d| d.right(z(x)))
            .when(!right, |d| d.left(z(x)))
            .when(faded, |d| d.opacity(0.4))
            .flex()
            .items_center()
            .py(z(4.))
            .pl(z(4.))
            .pr(z(8.))
            .rounded(z(4.))
            .bg(t(idx::BACKGROUND_BASE_LOWEST))
            .child(gpui::img(SharedString::from(format!("https://discord.com/assets/{file}"))).size(z(24.)).rounded(z(4.)).mr(z(8.)))
            .child(div().whitespace_nowrap().child(text(12., 16., FontWeight::SEMIBOLD, idx::TEXT_STRONG, name)));
        anchor = anchor.child(chip);
    }
    div()
        .relative()
        .w_full()
        .h(z(236.))
        .mb(z(20.))
        .child(anchor)
        .child(div().absolute().top_0().left_0().right_0().flex().justify_center().child(gpui::img(SharedString::from(INTRO_HOUSE)).w(z(256.)).h(z(256. * 264. / 290.))))
        .child(div().absolute().top_0().left_0().right_0().flex().justify_center().child(gpui::img(SharedString::from(INTRO_SPARKLES)).w(z(616.)).h(z(200.))))
        .into_any_element()
}

fn intro<H: crate::Host>(app: &H, guild: Id, cx: &mut Context<H>) -> AnyElement {
    let (admin, _) = perms(app, guild);
    let enable = button("com2-enable", phoenix_i18n::t!("com2.enable"), BtnKind::Primary);
    let enable = if admin {
        enable
            .on_click(cx.listener(move |a, _, _, cx| {
                if let Some(g) = fetch(a, guild, guild_call(guild), cx) {
                    open_wizard(guild, &g);
                }
                cx.notify();
            }))
            .into_any_element()
    } else {
        div().flex().flex_col().gap(z(4.)).child(enable.opacity(0.5)).child(text(12., 16., FontWeight::NORMAL, idx::TEXT_MUTED, phoenix_i18n::t!("com2.admin_only"))).into_any_element()
    };
    page()
        .items_center()
        .child(intro_art())
        .child(div().w_full().child(text(24., 30., FontWeight::SEMIBOLD, idx::TEXT_STRONG, phoenix_i18n::t!("com2.intro_title")).text_center()))
        .child(div().mt(z(8.)).w_full().child(text(16., 20., FontWeight::NORMAL, idx::TEXT_DEFAULT, phoenix_i18n::t!("com2.intro_lead")).text_center()))
        .child(div().mt(z(16.)).flex().justify_center().child(enable))
        .child(div().mt(z(32.)).mb(z(32.)).w_full().h(z(1.)).bg(t(idx::BORDER_SUBTLE)))
        .child(div().w_full().child(text(14., 18., FontWeight::NORMAL, idx::TEXT_DEFAULT, phoenix_i18n::t!("com2.intro_spaces"))))
        .child(div().mt(z(8.)).w_full().child(text(14., 18., FontWeight::NORMAL, idx::TEXT_DEFAULT, phoenix_i18n::t!("com2.intro_disc"))))
        .child(
            div()
                .mt(z(24.))
                .w_full()
                .flex()
                .gap(z(16.))
                .child(feature_card("picker/trending", idx::STATUS_POSITIVE, phoenix_i18n::t!("com2.card1_h"), phoenix_i18n::t!("com2.card1_b")))
                .child(feature_card("picker/trending", idx::TEXT_BRAND, phoenix_i18n::t!("com2.card2_h"), phoenix_i18n::t!("com2.card2_b")))
                .child(feature_card("info", idx::TEXT_FEEDBACK_CRITICAL, phoenix_i18n::t!("com2.card3_h"), phoenix_i18n::t!("com2.card3_b"))),
        )
        .into_any_element()
}

pub const ADMIN_SERVER: Id = Id(942_897_714_956_472_401);

pub fn admin_server_offer(community: bool, members: u32, eligible: bool, joined: bool) -> bool {
    community && members >= 1000 && eligible && !joined
}

fn admin_offer<H: crate::Host>(app: &H, guild: Id, g: &Value, cx: &mut Context<H>) -> bool {
    let members = app.guilds().iter().find(|x| x.id == guild).and_then(|x| x.member_count).unwrap_or(0);
    if !has(g, "COMMUNITY") || members < 1000 {
        return false;
    }
    let eligible = fetch(app, guild, ServerCall::AdminServerEligibility { guild: sf(guild) }, cx)
        .and_then(|v| v.get("eligible_for_admin_server").and_then(Value::as_bool))
        .unwrap_or(false);
    admin_server_offer(true, members, eligible, app.guilds().iter().any(|x| x.id == ADMIN_SERVER))
}

fn banner<H: crate::Host>(app: &H, guild: Id, g: &Value, cx: &mut Context<H>) -> Option<AnyElement> {
    let (disc, onboarding) = (has(g, "DISCOVERABLE"), has(g, "GUILD_ONBOARDING"));
    let admin = admin_offer(app, guild, g, cx);
    if !admin && ((disc && onboarding) || super::flag(Id(0), "community-upsell").unwrap_or(false)) {
        return None;
    }
    let goto = |key: &'static str| {
        move |a: &mut H, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<H>| {
            phoenix_modals_ui::server_settings::pick(phoenix_modals_ui::server_settings::section_index(key), a, cx);
            cx.notify();
        }
    };
    let mut buttons = div().mt(z(16.)).flex().gap(z(8.));
    if admin {
        buttons = buttons.child(button_sm("com2-admin", phoenix_i18n::t!("com2.admin_server"), BtnKind::Primary).on_click(cx.listener(move |a, _, _, cx| {
            a.blocked_write(phoenix_backend::guard::GuardedWrite::join_admin_server(guild.0), cx);
        })));
    }
    if !onboarding {
        buttons = buttons.child(button_sm("com2-ob", phoenix_i18n::t!("com2.setup_ob"), BtnKind::Primary).on_click(cx.listener(goto("menu.gs.onboarding"))));
    }
    if !disc {
        buttons = buttons.child(button_sm("com2-disc", phoenix_i18n::t!("com2.apply_disc"), BtnKind::Secondary).on_click(cx.listener(goto("menu.gs.access"))));
    }
    buttons = buttons.child(button_sm("com2-insights", phoenix_i18n::t!("com2.insights"), BtnKind::Secondary).on_click(cx.listener(goto("menu.gs.analytics"))));
    Some(
        div()
            .relative()
            .p(z(16.))
            .rounded(z(8.))
            .bg(t(idx::CARD_BACKGROUND_DEFAULT))
            .border_1()
            .border_color(t(idx::BORDER_SUBTLE))
            .flex()
            .flex_col()
            .child(div().pr(z(40.)).child(text(14., 18., FontWeight::SEMIBOLD, idx::TEXT_STRONG, phoenix_i18n::t!("com2.now"))))
            .child(div().mt(z(4.)).pr(z(40.)).child(text(14., 18., FontWeight::NORMAL, idx::TEXT_DEFAULT, phoenix_i18n::t!("com2.now_d"))))
            .child(buttons)
            .child(
                div()
                    .id("com2-dismiss")
                    .absolute()
                    .top(z(8.))
                    .right(z(8.))
                    .size(z(32.))
                    .rounded(z(8.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(|s| s.bg(t(idx::CONTROL_ICON_ONLY_BACKGROUND_HOVER)))
                    .a11y_button(|| phoenix_i18n::t!("common.close"))
                    .on_click(cx.listener(|_, _, _, cx| {
                        super::set_flag(Id(0), "community-upsell", true);
                        cx.notify();
                    }))
                    .child(icon("close", 20., idx::ICON_DEFAULT)),
            )
            .into_any_element(),
    )
}

fn effective(guild: Id, g: &Value) -> (Option<String>, Option<String>, Option<String>, String) {
    let e = edit(guild, |e| e.clone());
    let cur = |k: &str| g.get(k).and_then(Value::as_str).map(str::to_owned);
    if e.disable {
        return (None, None, e.safety.or_else(|| cur("safety_alerts_channel_id")), e.locale.unwrap_or_else(|| str_of(g, "preferred_locale").to_owned()));
    }
    (
        e.rules.unwrap_or_else(|| cur("rules_channel_id")),
        e.updates.unwrap_or_else(|| cur("public_updates_channel_id")),
        e.safety.or_else(|| cur("safety_alerts_channel_id")),
        e.locale.unwrap_or_else(|| str_of(g, "preferred_locale").to_owned()),
    )
}

fn settings<H: crate::Host>(app: &H, guild: Id, g: &Value, cx: &mut Context<H>) -> AnyElement {
    let (admin, manage) = perms(app, guild);
    let (rules, updates, safety, locale) = effective(guild, g);
    let chans = text_channels(app, guild);
    let with_none = |c: &[(String, SharedString)]| {
        let mut v = vec![("null".to_owned(), phoenix_i18n::t!("com2.none"))];
        v.extend(c.iter().cloned());
        v
    };
    let updates_hint = if updates.is_none() && safety.is_none() {
        SharedString::from(format!("{} {}", phoenix_i18n::t!("com2.optional"), phoenix_i18n::t!("com2.no_mod_ch")))
    } else {
        phoenix_i18n::t!("com2.optional")
    };
    let langs: Vec<(String, SharedString)> = locale_options().into_iter().map(|(c, n)| (c.to_owned(), SharedString::from(n))).collect();
    let desc0 = str_of(g, "description").to_owned();
    let desc_empty = super::area_value(guild, "com2-desc", cx).map_or(desc0.is_empty(), |v| v.is_empty());
    let desc_field = super::area_field(guild, "com2-desc", &desc0, 3, 88., cx);
    let desc_field = if desc_empty {
        div()
            .relative()
            .child(desc_field)
            .child(div().absolute().top(z(11.)).left(z(11.)).child(text(16., 20., FontWeight::NORMAL, idx::TEXT_MUTED, phoenix_i18n::t!("com2.desc_ph"))))
            .into_any_element()
    } else {
        desc_field.into_any_element()
    };
    let discoverable = has(g, "DISCOVERABLE");
    let disable = button_sm("com2-disable", phoenix_i18n::t!("com2.disable"), BtnKind::Critical);
    let disable = if admin {
        disable
            .on_click(cx.listener(move |_, _, _, cx| {
                if discoverable {
                    super::open_modal(guild, "community-disable");
                } else {
                    edit(guild, |e| e.disable = true);
                }
                cx.notify();
            }))
            .into_any_element()
    } else {
        disable.opacity(0.5).into_any_element()
    };
    page()
        .child(title(phoenix_i18n::t!("com2.title")))
        .child(div().mt(z(24.)).children(banner(app, guild, g, cx)))
        .child(row(
            phoenix_i18n::t!("com2.rules"),
            phoenix_i18n::t!("com2.rules_d"),
            picker("com2-rules", phoenix_i18n::t!("com2.rules"), with_none(&chans), Some(rules.as_deref().unwrap_or("null")), !manage, move |v| edit(guild, |e| e.rules = Some(Some(v).filter(|v| v != "null"))), cx),
            None,
            false,
        ))
        .child(row(
            phoenix_i18n::t!("com2.updates"),
            phoenix_i18n::t!("com2.updates_d"),
            picker("com2-updates", phoenix_i18n::t!("com2.updates"), with_none(&chans), Some(updates.as_deref().unwrap_or("null")), !admin, move |v| edit(guild, |e| e.updates = Some(Some(v).filter(|v| v != "null"))), cx),
            Some(updates_hint),
            false,
        ))
        .child(row(
            phoenix_i18n::t!("com2.safety"),
            phoenix_i18n::t!("com2.safety_d"),
            picker("com2-safety", phoenix_i18n::t!("com2.safety"), chans.clone(), safety.as_deref(), !manage, move |v| edit(guild, |e| e.safety = Some(v)), cx),
            None,
            false,
        ))
        .child(row(
            phoenix_i18n::t!("com2.lang"),
            phoenix_i18n::t!("com2.lang_d"),
            picker("com2-lang", phoenix_i18n::t!("com2.lang"), langs, Some(locale.as_str()), !manage, move |v| edit(guild, |e| e.locale = Some(v)), cx),
            None,
            false,
        ))
        .child(
            div()
                .py(z(24.))
                .border_b_1()
                .border_color(t(idx::BORDER_SUBTLE))
                .flex()
                .flex_col()
                .gap(z(4.))
                .child(label(phoenix_i18n::t!("com2.desc")))
                .child(description(phoenix_i18n::t!("com2.desc_d")))
                .child(div().mt(z(8.)).child(desc_field)),
        )
        .child(
            div()
                .py(z(24.))
                .flex()
                .justify_between()
                .gap(z(24.))
                .child(div().w(z(451.)).flex().flex_col().gap(z(4.)).child(label(phoenix_i18n::t!("com2.disable"))).child(description(phoenix_i18n::t!("com2.disable_d"))))
                .child(disable),
        )
        .into_any_element()
}

fn pending_description(guild: Id, g: &Value, cx: &App) -> Option<String> {
    super::area_value(guild, "com2-desc", cx).filter(|v| v.as_str() != str_of(g, "description"))
}

pub fn notice<H: crate::Host>(_app: &H, guild: Id, cx: &mut Context<H>) -> Option<AnyElement> {
    let g = super::cached(guild, &guild_call(guild))?;
    let e = edit(guild, |e| e.clone());
    let desc = pending_description(guild, &g, cx);
    if e == Edit::default() && desc.is_none() {
        return None;
    }
    let key = super::save_key(guild, "community");
    let reset_key = key.clone();
    let reset: phoenix_modals_ui::settings_layout::Act<H> = Rc::new(move |_, _, _| {
        phoenix_modals_ui::save_batch::clear(&reset_key);
        EDITS.with(|m| m.borrow_mut().remove(&guild));
        super::forget_prefix(guild, "com2-desc");
    });
    let save_key = key.clone();
    let save: phoenix_modals_ui::settings_layout::Act<H> = Rc::new(move |a, _, cx| {
        let Some(g) = super::cached(guild, &guild_call(guild)) else { return };
        let e = edit(guild, |e| e.clone());
        let body = save_edit(&e, &g, pending_description(guild, &g, cx));
        let call = AdminCall::Server(ServerCall::EditSafety { guild: sf(guild), edit: body.clone() });
        phoenix_modals_ui::save_batch::commit(
            a,
            &save_key,
            vec![call],
            move |_, r, _| {
                patch_cache(guild, |v| {
                    apply_edit(v, &body);
                    if let Some(reply) = r.first() {
                        super::merge_object(v, reply);
                    }
                });
                EDITS.with(|m| m.borrow_mut().remove(&guild));
                super::forget_prefix(guild, "com2-desc");
            },
            cx,
        );
    });
    let mut text = phoenix_modals_ui::save_batch::bar_text(&key);
    if let Some(err) = &text.error
        && err.contains("rules_channel_id")
    {
        text.error = Some(phoenix_i18n::t!("com2.bad_rules"));
    }
    Some(phoenix_modals_ui::settings_layout::unsaved_bar_with(text, reset, Some(save), cx))
}

pub fn disable_modal<H: crate::Host>(guild: Id, cx: &mut Context<H>) -> AnyElement {
    let (e1, e2) = (cx.entity(), cx.entity());
    phoenix_ui_kit::modal::confirm_labeled(
        phoenix_ui_kit::modal::Confirm {
            title: phoenix_i18n::t!("com2.sure"),
            body: vec![div().child(phoenix_i18n::t!("com2.sure_d")).into_any_element()],
            confirm_label: phoenix_i18n::t!("com2.confirm"),
            danger: true,
            on_confirm: Rc::new(move |_, cx| {
                edit(guild, |e| e.disable = true);
                super::close_modal();
                e1.update(cx, |_, cx| cx.notify());
            }),
            on_cancel: Rc::new(move |_, cx| {
                super::close_modal();
                e2.update(cx, |_, cx| cx.notify());
            }),
        },
        phoenix_i18n::t!("com2.never"),
        {
            let e3 = cx.entity();
            Rc::new(move |_, cx| {
                super::close_modal();
                e3.update(cx, |_, cx| cx.notify());
            })
        },
    )
}

pub fn preview_without_community(guild: Id) {
    PREVIEW_PLAIN.with(|p| *p.borrow_mut() = Some(guild));
}

pub fn preview_edit(guild: Id) {
    edit(guild, |e| e.rules = Some(None));
}

pub fn request_wizard(step: usize) {
    WANT.with(|w| *w.borrow_mut() = Some(step));
}

pub fn open_wizard(guild: Id, g: &Value) {
    OPEN.with(|o| *o.borrow_mut() = None);
    WIZARD.with(|w| *w.borrow_mut() = Some(new_wizard(guild, g)));
    super::open_modal(guild, "community-wizard");
}

fn close_wizard() {
    WIZARD.with(|w| *w.borrow_mut() = None);
    OPEN.with(|o| *o.borrow_mut() = None);
    super::close_modal();
}

fn check_row(head: SharedString, body: SharedString) -> gpui::Div {
    div()
        .flex()
        .gap(z(8.))
        .items_start()
        .child(icon("circle-check", 16., idx::STATUS_POSITIVE).mt(z(2.)))
        .child(div().flex_1().min_w_0().flex().flex_col().gap(z(4.)).child(bold_text(16., 20., idx::TEXT_DEFAULT, head)).child(text(12., 16., FontWeight::NORMAL, idx::TEXT_SUBTLE, body)))
}

fn risky_list(g: &Value) -> AnyElement {
    let perms = everyone_perms(g);
    let (on, off): (Vec<_>, Vec<_>) = RISKY.iter().partition(|(b, _)| perms & b != 0 || perms & (1 << 3) != 0);
    let list = |head: SharedString, items: &[&(u64, &str)], dot: usize, col: usize| {
        div()
            .flex()
            .flex_col()
            .gap(z(8.))
            .child(text(12., 16., FontWeight::SEMIBOLD, idx::TEXT_MUTED, head))
            .children(items.iter().map(|(_, k)| {
                div()
                    .flex()
                    .items_center()
                    .gap(z(8.))
                    .child(div().size(z(6.)).rounded_full().bg(t(dot)))
                    .child(text(14., 18., FontWeight::NORMAL, col, phoenix_i18n::t!(k)))
            }))
    };
    let off_head = if off.len() == RISKY.len() { phoenix_i18n::t!("com2.all_disabled") } else { phoenix_i18n::t!("com2.cur_disabled") };
    div()
        .mt(z(16.))
        .p(z(16.))
        .rounded(z(8.))
        .bg(t(idx::BACKGROUND_MOD_SUBTLE))
        .flex()
        .flex_col()
        .gap(z(16.))
        .when(!on.is_empty(), |d| d.child(list(phoenix_i18n::t!("com2.disabling"), &on, idx::TEXT_FEEDBACK_CRITICAL, idx::TEXT_DEFAULT)))
        .child(list(off_head, &off, idx::STATUS_POSITIVE, idx::TEXT_MUTED))
        .into_any_element()
}

fn wizard_body<H: crate::Host>(app: &H, w: &Wizard, step: Step, g: &Value, cx: &mut Context<H>) -> Option<AnyElement> {
    Some(match step {
        Step::Intro => return None,
        Step::Safety => div()
            .flex()
            .flex_col()
            .gap(z(12.))
            .when(!w.verification_met, |d| d.child(check_row(phoenix_i18n::t!("com2.email"), phoenix_i18n::t!("com2.email_d"))))
            .when(!w.filter_met, |d| d.child(check_row(phoenix_i18n::t!("com2.filter"), phoenix_i18n::t!("com2.filter_d"))))
            .into_any_element(),
        Step::Basics => {
            let mut opts = vec![("null".to_owned(), phoenix_i18n::t!("com2.none")), ("1".to_owned(), phoenix_i18n::t!("com2.create_one"))];
            opts.extend(text_channels(app, w.guild));
            let hint = if w.updates.is_none() && g.get("safety_alerts_channel_id").and_then(Value::as_str).is_none() {
                SharedString::from(format!("{} {}", phoenix_i18n::t!("com2.optional"), phoenix_i18n::t!("com2.no_mod_ch")))
            } else {
                phoenix_i18n::t!("com2.optional")
            };
            let field = |head: SharedString, desc: SharedString, ctrl: AnyElement, hint: Option<SharedString>| {
                div()
                    .flex()
                    .flex_col()
                    .gap(z(8.))
                    .child(label(head))
                    .child(description(desc))
                    .child(ctrl)
                    .children(hint.map(|h| text(12., 16., FontWeight::NORMAL, idx::TEXT_SUBTLE, h)))
            };
            div()
                .flex()
                .flex_col()
                .gap(z(16.))
                .child(field(
                    phoenix_i18n::t!("com2.rules_wiz"),
                    phoenix_i18n::t!("com2.rules_wiz_d"),
                    picker("com2-wiz-rules", phoenix_i18n::t!("com2.rules_wiz"), opts.clone(), Some(w.rules.as_deref().unwrap_or("null")), false, |v| {
                        wizard(|w| w.rules = Some(v).filter(|v| v != "null"));
                    }, cx),
                    None,
                ))
                .child(field(
                    phoenix_i18n::t!("com2.updates"),
                    phoenix_i18n::t!("com2.updates_d"),
                    picker("com2-wiz-updates", phoenix_i18n::t!("com2.updates"), opts, Some(w.updates.as_deref().unwrap_or("null")), false, |v| {
                        wizard(|w| w.updates = Some(v).filter(|v| v != "null"));
                    }, cx),
                    Some(hint),
                ))
                .into_any_element()
        }
        Step::Finish => div()
            .flex()
            .flex_col()
            .gap(z(12.))
            .when(!w.notifications_met, |d| d.child(check_row(phoenix_i18n::t!("com2.mentions"), phoenix_i18n::t!("com2.mentions_d"))))
            .when(!w.everyone_met, |d| d.child(check_row(phoenix_i18n::t!("com2.risky"), phoenix_i18n::t!("com2.risky_d"))).child(risky_list(g)))
            .into_any_element(),
        Step::Rules => div()
            .flex()
            .flex_col()
            .gap(z(8.))
            .child(label(phoenix_i18n::t!("com2.follow")))
            .child(description(phoenix_i18n::t!("com2.follow_d")))
            .child(
                phoenix_ui_kit::controls::checkbox_option("com2-agree", phoenix_i18n::t!("com2.agree"), w.agreed).on_click(cx.listener(|_, _, _, cx| {
                    wizard(|w| w.agreed = !w.agreed);
                    cx.notify();
                })),
            )
            .into_any_element(),
    })
}

fn finish_wizard<H: crate::Host>(a: &mut H, cx: &mut Context<H>) {
    let Some(w) = WIZARD.with(|w| w.borrow().clone()) else { return };
    if !w.agreed || w.saving {
        return;
    }
    let guild = w.guild;
    let Some(g) = super::cached(guild, &guild_call(guild)) else { return };
    wizard(|w| w.saving = true);
    let body = enable_edit(&w, &g);
    let guild_patch = move |a: &mut H, cx: &mut Context<H>| {
        let call = AdminCall::Server(ServerCall::EditSafety { guild: sf(guild), edit: body.clone() });
        a.admin(call, cx, move |a, r, cx| {
            match r {
                Ok(_) => {
                    patch_cache(guild, |v| apply_edit(v, &body));
                    close_wizard();
                }
                Err(e) => {
                    wizard(|w| w.saving = false);
                    a.parity_toast(e, cx);
                }
            }
            cx.notify();
        });
    };
    let perms = everyone_perms(&g);
    let stripped = perms & !risky_mask();
    if w.everyone_met || stripped == perms {
        guild_patch(a, cx);
        return;
    }
    let role = AdminCall::EditRole { guild: sf(guild), role: sf(guild), edit: RoleEdit { permissions: Some(stripped), ..Default::default() } };
    a.admin(role, cx, move |a, r, cx| match r {
        Ok(_) => guild_patch(a, cx),
        Err(e) => {
            wizard(|w| w.saving = false);
            a.parity_toast(e, cx);
            cx.notify();
        }
    });
}

pub fn wizard_modal<H: crate::Host>(app: &H, cx: &mut Context<H>) -> Option<AnyElement> {
    let w = WIZARD.with(|w| w.borrow().clone())?;
    let g = super::cached(w.guild, &guild_call(w.guild))?;
    let list = steps(&w);
    let step = list.get(w.step).copied().unwrap_or(Step::Rules);
    let (head, sub, next): (SharedString, Option<SharedString>, SharedString) = match step {
        Step::Intro => (phoenix_i18n::t!("com2.enable"), Some(phoenix_i18n::t!("com2.wiz_sub")), phoenix_i18n::t!("com2.get_started")),
        Step::Safety => (phoenix_i18n::t!("com2.safety_title"), Some(phoenix_i18n::t!("com2.safety_sub")), phoenix_i18n::t!("com2.enable_btn")),
        Step::Basics => (phoenix_i18n::t!("com2.basics_title"), Some(phoenix_i18n::t!("com2.basics_sub")), phoenix_i18n::t!("common.next")),
        Step::Finish => (phoenix_i18n::t!("com2.finish_title"), None, phoenix_i18n::t!("com2.enable_btn")),
        Step::Rules => (phoenix_i18n::t!("com2.rules_title"), None, phoenix_i18n::t!("com2.finish_setup")),
    };
    let last = w.step + 1 >= list.len();
    let enabled = !last || (w.agreed && !w.saving);
    let next_btn = button("com2-wiz-next", next.clone(), BtnKind::Primary);
    let next_btn = if enabled {
        next_btn
            .on_click(cx.listener(move |a, _, _, cx| {
                if last {
                    finish_wizard(a, cx);
                } else {
                    wizard(|w| w.step += 1);
                    OPEN.with(|o| *o.borrow_mut() = None);
                }
                cx.notify();
            }))
            .into_any_element()
    } else {
        next_btn.opacity(0.5).into_any_element()
    };
    let numbered = list.len() - 1;
    let counter = (w.step > 0).then(|| text(12., 16., FontWeight::SEMIBOLD, idx::TEXT_MUTED, format!("{} / {}", w.step, numbered)));
    let footer = div()
        .flex()
        .items_center()
        .justify_between()
        .gap(z(8.))
        .child(
            div().flex().items_center().gap(z(12.)).children((w.step > 0).then(|| {
                button("com2-wiz-back", phoenix_i18n::t!("common.back"), BtnKind::Secondary).on_click(cx.listener(|_, _, _, cx| {
                    wizard(|w| w.step = w.step.saturating_sub(1));
                    OPEN.with(|o| *o.borrow_mut() = None);
                    cx.notify();
                }))
            })).children(counter),
        )
        .child(next_btn);
    let body = wizard_body(app, &w, step, &g, cx).unwrap_or_else(|| div().into_any_element());
    let e = cx.entity();
    let close: phoenix_ui_kit::modal::Action = Rc::new(move |_, cx| {
        close_wizard();
        e.update(cx, |_, cx| cx.notify());
    });
    if step == Step::Intro {
        return Some(intro_card(head, sub.unwrap_or_default(), next, close, cx));
    }
    Some(phoenix_modals_ui::card::card_with(440., head, sub, body, Some(footer.into_any_element()), close))
}

pub const WIZARD_GRAPHIC: &str = "https://cdn.discordapp.com/assets/content/3956ff6cb15230c8f21653fee2a8cea719aebeb9dceda42ac326d0e4bccff159.svg";

fn intro_card<H: crate::Host>(head: SharedString, sub: SharedString, next: SharedString, close: phoenix_ui_kit::modal::Action, cx: &mut Context<H>) -> AnyElement {
    let backdrop = div()
        .absolute()
        .top_0()
        .left_0()
        .right_0()
        .h(z(260.))
        .child(div().absolute().inset_0().bg(gpui::linear_gradient(90., gpui::linear_color_stop(t(idx::EXPRESSIVE_GRADIENT_GREEN_START), 0.), gpui::linear_color_stop(t(idx::EXPRESSIVE_GRADIENT_GREEN_END), 1.))))
        .child(div().absolute().inset_0().bg(gpui::linear_gradient(180., gpui::linear_color_stop(gpui::transparent_black(), 0.), gpui::linear_color_stop(t(idx::BACKGROUND_SURFACE_HIGH), 1.))))
        .into_any_element();
    let body = div()
        .flex()
        .flex_col()
        .items_center()
        .gap(z(8.))
        .child(div().w_full().pt(z(20.)).pb(z(16.)).flex().justify_center().child(gpui::img(SharedString::from(WIZARD_GRAPHIC)).w(z(243.)).h(z(162.))))
        .child(div().w_full().child(text(24., 30., FontWeight::SEMIBOLD, idx::TEXT_STRONG, head).text_center()))
        .child(div().w_full().child(text(16., 20., FontWeight::NORMAL, idx::TEXT_SUBTLE, sub).text_center()))
        .into_any_element();
    let cancel = close.clone();
    let footer = div()
        .w_full()
        .flex()
        .gap(z(8.))
        .child(div().flex_1().child(button("com2-wiz-cancel", phoenix_i18n::t!("common.cancel"), BtnKind::Secondary).w_full().on_click(move |_, w, cx| cancel(w, cx))))
        .child(div().flex_1().child(button("com2-wiz-next", next, BtnKind::Primary).w_full().on_click(cx.listener(|_, _, _, cx| {
            wizard(|w| w.step += 1);
            OPEN.with(|o| *o.borrow_mut() = None);
            cx.notify();
        }))))
        .into_any_element();
    phoenix_modals_ui::card::card_bare(440., backdrop, body, Some(footer), close)
}

pub fn onboarding<H: crate::Host>(app: &H, guild: Id, cx: &mut Context<H>) -> AnyElement {
    let ob = fetch(app, guild, ServerCall::Onboarding { guild: sf(guild) }, cx);
    let Some(ob) = ob else { return page().child(super::loading()).into_any_element() };
    let wizard = super::flag(guild, "onboarding-wizard").unwrap_or(false);
    if wizard {
        return H::onboarding_wizard(app, guild, &ob, cx);
    }
    let enabled = ob.get("enabled").and_then(Value::as_bool).unwrap_or(false);
    let mut p = page()
        .items_center()
        .child(div().w(z(288.)).h(z(192.)).rounded(z(8.)).bg(t(idx::BACKGROUND_MOD_SUBTLE)))
        .child(div().mt(z(16.)).w_full().child(text(24., 32., FontWeight::SEMIBOLD, idx::TEXT_STRONG, phoenix_i18n::t!("gs2.ob_title")).text_center()))
        .child(div().mt(z(8.)).w_full().child(text(16., 20., FontWeight::NORMAL, idx::TEXT_DEFAULT, phoenix_i18n::t!("gs2.ob_lead")).text_center()))
        .child(div().mt(z(16.)).child(button("gs2-ob-start", phoenix_i18n::t!(if enabled { "gs2.ob_edit" } else { "gs2.ob_look" }), BtnKind::Primary).on_click(cx.listener(move |_, _, _, cx| {
            super::set_flag(guild, "onboarding-wizard", true);
            cx.notify();
        }))));
    p = p.child(
        div()
            .mt(z(64.))
            .w_full()
            .p(z(24.))
            .rounded(z(8.))
            .bg(t(idx::CARD_BACKGROUND_DEFAULT))
            .flex()
            .flex_col()
            .items_center()
            .gap(z(8.))
            .child(text(14., 18., FontWeight::MEDIUM, idx::TEXT_DEFAULT, phoenix_i18n::t!("gs2.ob_quote")).text_center())
            .child(text(14., 18., FontWeight::MEDIUM, idx::TEXT_DEFAULT, phoenix_i18n::t!("gs2.ob_quote_by"))),
    );
    let prompts = ob.get("prompts").and_then(Value::as_array).cloned().unwrap_or_default();
    let defaults = ob.get("default_channel_ids").and_then(Value::as_array).map_or(0, Vec::len);
    p.child(
        div()
            .mt(z(64.))
            .w_full()
            .flex()
            .gap(z(48.))
            .child(div().flex_1().min_w_0().flex().flex_col().gap(z(12.)).child(text(16., 20., FontWeight::SEMIBOLD, idx::TEXT_STRONG, phoenix_i18n::t!("gs2.ob_prompts_title"))).child(text(14., 18., FontWeight::NORMAL, idx::TEXT_DEFAULT, phoenix_i18n::t!("gs2.ob_prompts_desc"))).child(text(12., 16., FontWeight::NORMAL, idx::TEXT_MUTED, phoenix_i18n::t!("gs2.ob_n_prompts", n = prompts.len()))))
            .child(div().flex_1().min_w_0().flex().flex_col().gap(z(12.)).child(text(16., 20., FontWeight::SEMIBOLD, idx::TEXT_STRONG, phoenix_i18n::t!("gs2.ob_defaults_title"))).child(text(14., 18., FontWeight::NORMAL, idx::TEXT_DEFAULT, phoenix_i18n::t!("gs2.ob_defaults_desc"))).child(text(12., 16., FontWeight::NORMAL, idx::TEXT_MUTED, phoenix_i18n::t!("gs2.ob_n_defaults", n = defaults)))),
    )
    .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn admin_server_offer_follows_the_client() {
        assert!(admin_server_offer(true, 1000, true, false));
        assert!(!admin_server_offer(true, 999, true, false));
        assert!(!admin_server_offer(false, 5000, true, false));
        assert!(!admin_server_offer(true, 5000, false, false));
        assert!(!admin_server_offer(true, 5000, true, true));
        assert_eq!(phoenix_api::rest::guild_server::build(&ServerCall::AdminServerEligibility { guild: sf(Id(3)) }).path, "/guilds/3/admin-server-eligibility");
    }

    #[test]
    fn community_helpers() {
        assert_eq!(locale_name("fr"), "Français");
        let f = vec!["COMMUNITY".to_owned(), "NEWS".into(), "ANIMATED_ICON".into(), "DISCOVERABLE".into()];
        assert_eq!(disable_features(&f), vec!["NEWS", "ANIMATED_ICON"]);
    }

    fn wiz(g: &Value) -> Wizard {
        new_wizard(Id(1), g)
    }

    #[test]
    fn wizard_skips_met_steps_like_the_client() {
        let fresh = serde_json::json!({ "id": "1", "features": [], "verification_level": 0, "explicit_content_filter": 0, "default_message_notifications": 0, "roles": [{ "id": "1", "permissions": "2248473465835073" }] });
        assert_eq!(steps(&wiz(&fresh)), vec![Step::Intro, Step::Safety, Step::Basics, Step::Finish, Step::Rules]);
        let ready = serde_json::json!({ "id": "1", "features": [], "verification_level": 1, "explicit_content_filter": 2, "default_message_notifications": 1, "roles": [{ "id": "1", "permissions": "1024" }] });
        assert_eq!(steps(&wiz(&ready)), vec![Step::Intro, Step::Basics, Step::Rules]);
        let w = wiz(&fresh);
        assert_eq!(w.rules.as_deref(), Some("1"));
        let e = enable_edit(&w, &fresh);
        assert_eq!((e.verification_level, e.explicit_content_filter, e.default_message_notifications), (Some(1), Some(2), Some(1)));
        assert_eq!(e.features, Some(vec!["COMMUNITY".to_owned()]));
        assert_eq!(e.rules_channel, Some(Some(phoenix_api::models::Snowflake(1))));
        assert_eq!(e.public_updates_channel, Some(None));
    }

    #[test]
    fn disabling_clears_rules_and_updates() {
        let g = serde_json::json!({ "features": ["COMMUNITY", "DISCOVERABLE", "NEWS"], "rules_channel_id": "5", "public_updates_channel_id": "6", "preferred_locale": "fr", "description": "d" });
        let e = save_edit(&Edit { disable: true, ..Default::default() }, &g, None);
        assert_eq!((e.rules_channel, e.public_updates_channel), (Some(None), Some(None)));
        assert_eq!(e.features, Some(vec!["NEWS".to_owned()]));
        let kept = save_edit(&Edit::default(), &g, Some("new".into()));
        assert_eq!(kept.rules_channel, Some(Some(phoenix_api::models::Snowflake(5))));
        assert_eq!(kept.description.as_deref(), Some("new"));
    }
}
