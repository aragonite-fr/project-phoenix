pub mod analytics;
pub mod automod;
pub mod boost_layer;
pub mod boost;
pub mod community;
pub mod community_page;
pub mod delete;
pub mod expr_upload;
pub mod guide;
pub mod guild_template;
pub mod guide_editors;
pub mod integrations;
pub mod onboarding;
pub mod onboarding_data;
pub mod pages;
pub mod presence;
pub mod safety;
pub mod tag;
pub mod tag_colors;
pub mod tag_popout;
pub mod template;
pub mod view_as;

pub use pages::{content, escape, modal, notice, open_sub, prepare};

use phoenix_ui_kit::a11y::A11yExt as _;
use std::{cell::RefCell, collections::HashMap};

use gpui::{AnyElement, App, Context, Entity, FontWeight, Hsla, IntoElement, ParentElement, SharedString, Styled, div, prelude::*};
use gpui_component::input::{InputState, TextareaState};
use phoenix_api::{
    models::Snowflake,
    rest::{guild_manage::AdminCall, guild_server::ServerCall},
};
use serde_json::Value;

use phoenix_backend::backend::Backend as _;
use phoenix_backend::types::actions::{ActionReply, ActionRequest};
use phoenix_model::Id;
use phoenix_theme::{c, generated::idx, tok, z};
use phoenix_ui_kit::tag::Tag as _;

pub trait Host: phoenix_modals_ui::host::ModalsHost {
    fn guild_deleted(&mut self, guild: Id, cx: &mut Context<Self>);
    fn profile_bio(bio: &str, clamp: bool, color: Hsla) -> gpui::Div;
    fn checkbox(on: bool) -> gpui::Div;
    fn tag_adopted(&self, guild: Id) -> bool;
    fn tag_chip(tag: &str, badge: Option<AnyElement>) -> gpui::Div;
    fn tag_message_row(face: AnyElement, name: SharedString, name_color: usize, message: SharedString, deco: Option<AnyElement>, focused: bool) -> gpui::Div;
    fn tag_preview(lily_chip: AnyElement) -> gpui::Div;
    fn open_boost_layer(guild: Id);
    fn onboarding_wizard(&self, guild: Id, onboarding: &Value, cx: &mut Context<Self>) -> AnyElement;
    fn open_onboarding_preview(&mut self, guild: Id, onboarding: Value, cx: &mut Context<Self>);
    fn field_label(label: SharedString, required: bool) -> gpui::Div;
    fn play_pcm(pcm: std::sync::Arc<phoenix_voice::audio::effects::Pcm>, volume: f32) -> Option<phoenix_voice::audio::effects::Handle>;
    fn open_expr_emoji_picker(&mut self, window: &mut gpui::Window, cx: &mut Context<Self>);
    fn open_guide_emoji_picker(&mut self, answer: bool, window: &mut gpui::Window, cx: &mut Context<Self>);
    fn volume_slider(id: &'static str, frac: f32, bubble: SharedString, on: OnSlide<Self>, cx: &mut Context<Self>) -> AnyElement;
}

pub type OnSlide<H> = std::rc::Rc<dyn Fn(&mut H, f32, bool, &mut Context<H>)>;

pub fn action<H: Host>(
    app: &mut H,
    req: ActionRequest,
    cx: &mut Context<H>,
    done: impl FnOnce(&mut H, Result<ActionReply, phoenix_backend::backend::BackendError>, &mut Context<H>) + 'static,
) {
    let fut = app.backend().action(req);
    cx.spawn(async move |this, cx| {
        let res = fut.await;
        let _ = this.update(cx, |this, cx| {
            done(this, res, cx);
            cx.notify();
        });
    })
    .detach();
}

#[derive(Clone, Debug, PartialEq, Default)]
pub enum Sub {
    #[default]
    Root,
    RaidCaptcha,
    DmSpam,
    Automod,
    Permissions,
    Webhooks,
    App(String),
}

#[derive(Clone, Debug)]
pub struct AutomodMenu {
    pub rule: phoenix_api::rest::guild_server::AutomodRule,
    pub pos: gpui::Point<gpui::Pixels>,
}

#[derive(Clone, Debug)]
pub enum Load {
    Pending,
    Ready(Value),
    Failed(String),
}

#[derive(Default)]
pub struct Store {
    pub data: HashMap<(Id, String), Load>,
    pub sub: HashMap<(Id, &'static str), Sub>,
    pub open: HashMap<Id, String>,
    pub flags: HashMap<(Id, String), bool>,
    pub text: HashMap<(Id, String), String>,
    pub modal: Option<(Id, &'static str)>,
    pub rule_draft: Option<(Id, phoenix_api::rest::guild_server::AutomodRule)>,
    pub menu: Option<(Id, AutomodMenu)>,
    pub inputs: HashMap<(Id, String), Entity<InputState>>,
    pub want: Vec<(Id, String, String)>,
    pub seeded: HashMap<(Id, String), String>,
    pub reseed: Vec<(Id, String, String)>,
    pub areas: HashMap<(Id, String), Entity<TextareaState>>,
    pub want_area: Vec<(Id, String, String, usize)>,
    pub subs: Vec<gpui::Subscription>,
}

thread_local!(static STORE: RefCell<Store> = RefCell::new(Store::default()));

pub fn with<R>(f: impl FnOnce(&mut Store) -> R) -> R {
    STORE.with(|s| f(&mut s.borrow_mut()))
}

pub fn sf(id: Id) -> Snowflake {
    Snowflake(id.0)
}

pub fn sub(guild: Id, section: &'static str) -> Sub {
    with(|s| s.sub.get(&(guild, section)).cloned().unwrap_or_default())
}

pub fn set_sub(guild: Id, section: &'static str, v: Sub) {
    with(|s| {
        s.sub.insert((guild, section), v);
    });
}

pub fn input<H: crate::Host>(guild: Id, key: &str, initial: &str, cx: &mut Context<H>) -> Option<Entity<InputState>> {
    let k = (guild, key.to_owned());
    if let Some(e) = with(|s| s.inputs.get(&k).cloned()) {
        let old = with(|s| s.seeded.get(&k).cloned()).filter(|old| old != initial);
        if let Some(old) = old {
            let current = e.read(cx).value().to_string();
            if current == old {
                with(|s| {
                    if !s.reseed.iter().any(|(g, kk, _)| *g == guild && kk == key) {
                        s.reseed.push((guild, key.to_owned(), initial.to_owned()));
                    }
                });
                cx.notify();
            } else if current == initial {
                with(|s| s.seeded.insert(k, initial.to_owned()));
            }
        }
        return Some(e);
    }
    with(|s| {
        if !s.want.iter().any(|(g, kk, _)| *g == guild && kk == key) {
            s.want.push((guild, key.to_owned(), initial.to_owned()));
        }
    });
    cx.notify();
    None
}

pub fn area<H: crate::Host>(guild: Id, key: &str, initial: &str, rows: usize, cx: &mut Context<H>) -> Option<Entity<TextareaState>> {
    let k = (guild, key.to_owned());
    if let Some(e) = with(|s| s.areas.get(&k).cloned()) {
        return Some(e);
    }
    with(|s| {
        if !s.want_area.iter().any(|(g, kk, _, _)| *g == guild && kk == key) {
            s.want_area.push((guild, key.to_owned(), initial.to_owned(), rows));
        }
    });
    cx.notify();
    None
}

pub fn area_value(guild: Id, key: &str, cx: &App) -> Option<String> {
    with(|s| s.areas.get(&(guild, key.to_owned())).cloned()).map(|e| e.read(cx).value().to_string())
}

pub fn forget_prefix(guild: Id, prefix: &str) {
    with(|s| {
        s.inputs.retain(|(g, k), _| !(*g == guild && k.starts_with(prefix)));
        s.seeded.retain(|(g, k), _| !(*g == guild && k.starts_with(prefix)));
        s.areas.retain(|(g, k), _| !(*g == guild && k.starts_with(prefix)));
    });
}

pub fn area_field<H: crate::Host>(guild: Id, key: &str, initial: &str, rows: usize, h: f32, cx: &mut Context<H>) -> gpui::Div {
    let shell = div()
        .relative()
        .min_h(z(h))
        .px(z(10.))
        .py(z(10.))
        .rounded(z(8.))
        .border_1()
        .border_color(t(idx::INPUT_BORDER_DEFAULT))
        .bg(t(idx::INPUT_BACKGROUND_DEFAULT))
        .text_size(z(16.))
        .line_height(z(20.));
    match area(guild, key, initial, rows, cx) {
        Some(e) => {
            let mut area = gpui_component::input::Textarea::new(&e).appearance(false).bordered(false);
            if let Some(name) = input_name(key) {
                area = area.aria_label(name);
            }
            shell.child(area)
        }
        None => shell.child(text(16., 20., FontWeight::NORMAL, idx::TEXT_DEFAULT, initial.to_owned())),
    }
}

pub fn split_list(v: &str, max: usize) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for w in v.split([',', '\n']).map(str::trim).filter(|w| !w.is_empty()) {
        if out.len() >= max {
            break;
        }
        if !out.iter().any(|x| x == w) {
            out.push(w.to_owned());
        }
    }
    out
}

pub fn value(guild: Id, key: &str, cx: &App) -> Option<String> {
    with(|s| s.inputs.get(&(guild, key.to_owned())).cloned()).map(|e| e.read(cx).value().to_string())
}

pub fn forget_input(guild: Id, key: &str) {
    with(|s| {
        s.seeded.remove(&(guild, key.to_owned()));
        s.inputs.remove(&(guild, key.to_owned()));
    });
}

fn input_name(key: &str) -> Option<gpui::SharedString> {
    let numbered = |prefix: &str| key.strip_prefix(prefix).and_then(|n| n.parse::<usize>().ok()).map(|n| n + 1);
    Some(match key {
        "vanity" => phoenix_i18n::t!("a11y.vanity_url"),
        "tpl-name" => phoenix_i18n::t!("a11y.template_name"),
        "tpl-desc" => phoenix_i18n::t!("a11y.template_description"),
        "delete-mfa-code" => phoenix_i18n::t!("a11y.mfa_code"),
        "delete-name" => phoenix_i18n::t!("a11y.server_name"),
        "pr-desc" | "com2-desc" => phoenix_i18n::t!("a11y.server_description"),
        "pr-about" => phoenix_i18n::t!("a11y.profile_about"),
        "eu-name" => phoenix_i18n::t!("a11y.name"),
        "eu-desc" => phoenix_i18n::t!("eu.description"),
        "obe-welcome" => phoenix_i18n::t!("obe.welcome_message"),
        "obe-task-title" => phoenix_i18n::t!("obe.task_what"),
        "obe-res-title" => phoenix_i18n::t!("obe.res_name"),
        "obe-res-desc" => phoenix_i18n::t!("obe.res_desc"),
        "obe-ans-title" => phoenix_i18n::t!("obe.answer_label"),
        "obe-ans-desc" => phoenix_i18n::t!("obe.answer_desc_placeholder"),
        "tag" => phoenix_i18n::t!("gs2.tag_name"),
        _ if key.starts_with("obw-q:") => phoenix_i18n::t!("a11y.question"),
        _ if key.starts_with("am-rx:") => phoenix_i18n::t!("gs2.am_regex"),
        _ if key.starts_with("am-kw") => phoenix_i18n::t!("a11y.keywords"),
        _ if key.starts_with("am-allow") => phoenix_i18n::t!("a11y.allowed_words"),
        _ if key.starts_with("pr-social-") => phoenix_i18n::t!("a11y.social_link", n = numbered("pr-social-")?),
        _ if key.starts_with("pr-reason-") => phoenix_i18n::t!("a11y.trait_reason", n = numbered("pr-reason-")?),
        _ => return None,
    })
}

pub fn field<H: crate::Host>(guild: Id, key: &str, initial: &str, cx: &mut Context<H>) -> gpui::Div {
    match input(guild, key, initial, cx) {
        Some(e) => phoenix_modals_ui::card::input_box_named(&e, input_name(key)),
        None => div()
            .h(z(40.))
            .px(z(12.))
            .rounded(z(8.))
            .bg(t(idx::INPUT_BACKGROUND_DEFAULT))
            .border_1()
            .border_color(t(idx::INPUT_BORDER_DEFAULT))
            .flex()
            .items_center()
            .child(text(16., 20., FontWeight::NORMAL, idx::TEXT_DEFAULT, initial.to_owned())),
    }
}

pub fn existing_input(guild: Id, key: &str) -> Option<Entity<InputState>> {
    with(|s| s.inputs.get(&(guild, key.to_owned())).cloned())
}

pub fn parse_sub(s: &str) -> Option<(&'static str, Sub)> {
    let (k, arg) = s.split_once(':').unwrap_or((s, ""));
    Some(match k {
        "raid" => (safety::SECTION, Sub::RaidCaptcha),
        "dm" => (safety::SECTION, Sub::DmSpam),
        "automod" => (safety::SECTION, Sub::Automod),
        "perms" => (safety::SECTION, Sub::Permissions),
        "webhooks" => (integrations::SECTION, Sub::Webhooks),
        "app" => (integrations::SECTION, Sub::App(arg.to_owned())),
        _ => return None,
    })
}

pub fn flag(guild: Id, key: &str) -> Option<bool> {
    with(|s| s.flags.get(&(guild, key.to_owned())).copied())
}

pub fn set_flag(guild: Id, key: &str, v: bool) {
    with(|s| {
        s.flags.insert((guild, key.to_owned()), v);
    });
}

pub fn update_cached(guild: Id, call: &ServerCall, f: impl FnOnce(&mut Value)) {
    let k = (guild, phoenix_api::rest::guild_server::build(call).path);
    with(|s| {
        if let Some(Load::Ready(v)) = s.data.get_mut(&k) {
            f(v);
        }
    });
}

pub fn merge_object(cur: &mut Value, reply: &Value) {
    if let (Some(c), Some(r)) = (cur.as_object_mut(), reply.as_object()) {
        for (k, v) in r {
            c.insert(k.clone(), v.clone());
        }
    }
}

pub fn upsert_by_id(list: &mut Value, item: &Value) {
    let Some(l) = list.as_array_mut() else { return };
    let id = item.get("id").cloned();
    match l.iter_mut().find(|x| id.is_some() && x.get("id") == id.as_ref()) {
        Some(x) => *x = item.clone(),
        None if item.is_object() => l.push(item.clone()),
        None => {}
    }
}

pub fn save_key(guild: Id, page: &str) -> String {
    format!("gs:{}:{page}", guild.0)
}

pub fn cached(guild: Id, call: &ServerCall) -> Option<Value> {
    let k = (guild, phoenix_api::rest::guild_server::build(call).path);
    with(|s| match s.data.get(&k) {
        Some(Load::Ready(v)) => Some(v.clone()),
        _ => None,
    })
}

pub fn fetch<H: crate::Host>(app: &H, guild: Id, call: ServerCall, cx: &mut Context<H>) -> Option<Value> {
    debug_assert!(call.is_read());
    let key = phoenix_api::rest::guild_server::build(&call).path;
    let k = (guild, key);
    let cur = with(|s| s.data.get(&k).cloned());
    match cur {
        Some(Load::Ready(v)) => return Some(v),
        Some(_) => return None,
        None => {}
    }
    with(|s| {
        s.data.insert(k.clone(), Load::Pending);
    });
    let fut = app.backend().action(ActionRequest::Admin(AdminCall::Server(call)));
    cx.spawn(async move |this, cx| {
        let r = fut.await;
        with(|s| {
            s.data.insert(
                k,
                match r {
                    Ok(ActionReply::Json(v)) => Load::Ready(v),
                    Ok(_) => Load::Ready(Value::Null),
                    Err(e) => Load::Failed(e.0),
                },
            );
        });
        let _ = this.update(cx, |_, cx| cx.notify());
    })
    .detach();
    None
}

pub fn failed(guild: Id, call: &ServerCall) -> Option<String> {
    let key = phoenix_api::rest::guild_server::build(call).path;
    with(|s| match s.data.get(&(guild, key)) {
        Some(Load::Failed(e)) => Some(e.clone()),
        _ => None,
    })
}

pub fn write<H: crate::Host>(app: &mut H, call: ServerCall, ok: Option<SharedString>, cx: &mut Context<H>) {
    app.admin_toast(AdminCall::Server(call), ok, cx);
}

pub fn open_modal(guild: Id, which: &'static str) {
    with(|s| s.modal = Some((guild, which)));
}

pub fn close_modal() {
    with(|s| s.modal = None);
}

pub fn t(i: usize) -> Hsla {
    c(tok(i))
}

pub fn text(size: f32, lh: f32, w: FontWeight, col: usize, s: impl Into<SharedString>) -> gpui::Div {
    div().text_size(z(size)).line_height(z(lh)).font_weight(w).text_color(t(col)).child(s.into())
}

pub fn title(s: impl Into<SharedString>) -> gpui::Div {
    text(20., 24., FontWeight::SEMIBOLD, idx::TEXT_STRONG, s)
}

pub fn lead(s: impl Into<SharedString>) -> gpui::Div {
    text(14., 18., FontWeight::NORMAL, idx::TEXT_DEFAULT, s)
}

pub fn label(s: impl Into<SharedString>) -> gpui::Div {
    text(16., 20., FontWeight::MEDIUM, idx::TEXT_STRONG, s)
}

pub fn description(s: impl Into<SharedString>) -> gpui::Div {
    text(14., 18., FontWeight::NORMAL, idx::TEXT_SUBTLE, s)
}

pub fn link(s: impl Into<SharedString>) -> gpui::Div {
    text(14., 18., FontWeight::MEDIUM, idx::TEXT_LINK, s).cursor_pointer().hover(|s| s.underline())
}

pub fn page() -> gpui::Div {
    div().w_full().flex().flex_col()
}

pub fn divider(my: f32) -> gpui::Div {
    div().my(z(my)).h(z(1.)).flex_none().bg(t(idx::BORDER_SUBTLE)).node_opt("separator", phoenix_ui_kit::tag::seq("guild-separator"))
}

pub fn card() -> gpui::Div {
    div().bg(t(idx::CARD_BACKGROUND_DEFAULT)).border_1().border_color(t(idx::BORDER_SUBTLE)).rounded(z(8.)).node_opt("card", phoenix_ui_kit::tag::seq("guild-card"))
}

pub fn icon(name: &str, size: f32, col: usize) -> gpui::Svg {
    gpui::svg().path(phoenix_theme::icons::path(name)).flex_none().size(z(size)).text_color(t(col))
}

pub fn pill(s: impl Into<SharedString>) -> gpui::Div {
    div()
        .mt(z(4.))
        .px(z(8.))
        .py(z(4.))
        .rounded(z(16.))
        .bg(t(idx::BACKGROUND_MOD_NORMAL))
        .flex()
        .items_center()
        .gap(z(4.))
        .child(text(12., 16., FontWeight::MEDIUM, idx::TEXT_SUBTLE, s))
}

pub fn back<H: crate::Host>(guild: Id, section: &'static str, cx: &mut Context<H>) -> impl IntoElement {
    div()
        .id(SharedString::from(format!("gs-back-{section}")))
        .a11y_button(|| phoenix_i18n::t!("common.back"))
        .h(z(24.))
        .mb(z(32.))
        .flex()
        .items_center()
        .gap(z(4.))
        .cursor_pointer()
        .on_click(cx.listener(move |_, _, _, cx| {
            set_sub(guild, section, Sub::Root);
            cx.notify();
        }))
        .child(icon("chevron-right", 24., idx::ICON_SUBTLE).with_transformation(gpui::Transformation::rotate(gpui::radians(std::f32::consts::PI))))
        .child(text(14., 18., FontWeight::SEMIBOLD, idx::TEXT_SUBTLE, phoenix_i18n::t!("gs2.back")))
}

pub fn loading() -> AnyElement {
    let err = with(|s| {
        s.data.values().find_map(|l| match l {
            Load::Failed(e) => Some(e.clone()),
            _ => None,
        })
    });
    match err {
        Some(e) => error(e),
        None => div().py(z(40.)).flex().justify_center().child(description(phoenix_i18n::t!("gs2.loading"))).into_any_element(),
    }
}

pub fn error(e: String) -> AnyElement {
    div().py(z(16.)).child(text(14., 18., FontWeight::MEDIUM, idx::TEXT_FEEDBACK_CRITICAL, e)).into_any_element()
}

pub fn str_of<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or("")
}

pub fn id_of(v: &Value, k: &str) -> Option<Id> {
    v.get(k).and_then(Value::as_str).and_then(|s| s.parse().ok()).map(Id)
}

pub fn features(v: &Value) -> Vec<String> {
    v.get("features").and_then(Value::as_array).into_iter().flatten().filter_map(|x| x.as_str().map(str::to_owned)).collect()
}

pub fn channel_label<H: crate::Host>(app: &H, ch: Option<Id>) -> SharedString {
    match ch.and_then(|i| app.channel(i)) {
        Some(c) => format!("#{}", c.name).into(),
        None => phoenix_i18n::t!("gs2.no_channel"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sub_pages() {
        let g = Id(77);
        assert_eq!(sub(g, "menu.gs.safety"), Sub::Root);
        set_sub(g, "menu.gs.safety", Sub::Automod);
        assert_eq!(sub(g, "menu.gs.safety"), Sub::Automod);
        assert_eq!(sub(g, "menu.gs.integrations"), Sub::Root);
        set_sub(g, "menu.gs.integrations", parse_sub("app:7").unwrap().1);
        assert_eq!(sub(g, "menu.gs.integrations"), Sub::App("7".into()));
        assert!(parse_sub("nope").is_none());
    }

    #[test]
    fn keys() {
        assert_eq!(features(&serde_json::json!({ "features": ["COMMUNITY", "NEWS"] })), vec!["COMMUNITY", "NEWS"]);
        assert_eq!(id_of(&serde_json::json!({ "x": "12" }), "x"), Some(Id(12)));
    }
}
