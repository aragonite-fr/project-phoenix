use phoenix_ui_kit::a11y::A11yExt as _;
use std::cell::RefCell;

use gpui::{AnyElement, Context, Entity, FontWeight, ParentElement, SharedString, Styled, Window, div, img, prelude::*, px, svg};
use gpui_component::input::{Input, InputState};
use serde_json::Value;

use phoenix_model::ChannelKind;
use phoenix_theme::{Palette, c, ca, generated::idx, tok, z};
pub use phoenix_backend::rest::guild_template::{resolve_path, accept_body};

#[derive(Clone, Debug, PartialEq)]
pub enum Resolve {
    Loading,
    Ready(Template),
    Invalid,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Template {
    pub code: String,
    pub name: SharedString,
    pub description: Option<SharedString>,
    pub usage_count: u64,
    pub creator: Option<SharedString>,
    pub channels: Vec<TemplateChannel>,
    pub roles: Vec<TemplateRole>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TemplateChannel {
    pub id: u64,
    pub parent: Option<u64>,
    pub name: SharedString,
    pub kind: ChannelKind,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TemplateRole {
    pub name: SharedString,
    pub color: u32,
}

#[derive(Default)]
struct State {
    code: String,
    resolve: Option<Resolve>,
    name_input: Option<Entity<InputState>>,
    icon: Option<String>,
    error: Option<SharedString>,
    busy: bool,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

pub const MODAL_MIN_CONTAINER: f32 = 1080.;
pub const MODAL_MAX_W: f32 = 1280.;
pub const GUIDELINES_URL: &str = "https://discord.com/guidelines";

pub fn modal_width(viewport: f32) -> f32 {
    if viewport >= MODAL_MIN_CONTAINER { (viewport * 0.8).min(MODAL_MAX_W) } else { (viewport - 32.).max(320.) }
}

fn kind_of(t: u64) -> Option<ChannelKind> {
    Some(match t {
        0 => ChannelKind::Text,
        2 => ChannelKind::Voice,
        4 => ChannelKind::Category,
        5 => ChannelKind::Announcement,
        13 => ChannelKind::Stage,
        15 | 16 => ChannelKind::Forum,
        _ => return None,
    })
}

fn num(v: Option<&Value>) -> Option<u64> {
    v.and_then(|x| x.as_u64().or_else(|| x.as_str().and_then(|s| s.parse().ok())))
}

pub fn sort_channels(mut list: Vec<TemplateChannel>) -> Vec<TemplateChannel> {
    list.sort_by_key(|ch| match ch.parent {
        None => (ch.id, 0, 0),
        Some(p) => (p, 1, ch.id),
    });
    list
}

pub fn parse(code: &str, v: &Value) -> Option<Template> {
    let src = v.get("serialized_source_guild")?;
    let s = |x: Option<&Value>| x.and_then(Value::as_str).filter(|t| !t.is_empty()).map(|t| SharedString::from(t.to_owned()));
    let channels = src
        .get("channels")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|ch| {
                    Some(TemplateChannel {
                        id: num(ch.get("id"))?,
                        parent: num(ch.get("parent_id")),
                        name: s(ch.get("name")).unwrap_or_default(),
                        kind: kind_of(ch.get("type").and_then(Value::as_u64)?)?,
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let roles = src
        .get("roles")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter(|r| num(r.get("id")) != Some(0) && r.get("name").and_then(Value::as_str) != Some("@everyone"))
                .map(|r| TemplateRole {
                    name: s(r.get("name")).unwrap_or_default(),
                    color: num(r.get("color")).unwrap_or(0) as u32,
                })
                .rev()
                .collect()
        })
        .unwrap_or_default();
    Some(Template {
        code: code.to_owned(),
        name: s(v.get("name")).unwrap_or_default(),
        description: s(v.get("description")),
        usage_count: num(v.get("usage_count")).unwrap_or(0),
        creator: s(v.get("creator").and_then(|c| c.get("username"))),
        channels: sort_channels(channels),
        roles,
    })
}

pub fn usage_text(count: u64, creator: Option<&str>) -> SharedString {
    match (count, creator) {
        (0, None) => phoenix_i18n::t!("guild_template.usage_zero"),
        (1, None) => phoenix_i18n::t!("guild_template.usage_one"),
        (n, None) => phoenix_i18n::t!("guild_template.usage_other", count = phoenix_home_ui::discovery::group_digits(n)),
        (0, Some(c)) => phoenix_i18n::t!("guild_template.usage_zero_by", creator = c),
        (1, Some(c)) => phoenix_i18n::t!("guild_template.usage_one_by", creator = c),
        (n, Some(c)) => phoenix_i18n::t!("guild_template.usage_other_by", count = phoenix_home_ui::discovery::group_digits(n), creator = c),
    }
}

pub fn current_code() -> Option<String> {
    STATE.with(|s| {
        let s = s.borrow();
        s.resolve.as_ref().map(|_| s.code.clone())
    })
}

pub fn current() -> Option<Resolve> {
    STATE.with(|s| s.borrow().resolve.clone())
}

pub fn reset() {
    STATE.with(|s| *s.borrow_mut() = State::default());
}

pub trait TemplateHost: crate::Host + phoenix_host::SharedHost {
    fn default_server_name(&self) -> String;
    fn submit_template_guild(&mut self, cx: &mut Context<Self>);
}

pub fn begin(code: &str) {
    reset();
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.code = code.to_owned();
        s.resolve = Some(Resolve::Loading);
    });
}

pub fn is_current(code: &str) -> bool {
    STATE.with(|s| s.borrow().code == code)
}

pub fn set_ready(t: Template) {
    STATE.with(|s| s.borrow_mut().resolve = Some(Resolve::Ready(t)));
}

pub fn take_submit(cx: &gpui::App) -> Option<(String, String, Option<String>)> {
    let (code, name, icon, busy) = STATE.with(|s| {
        let s = s.borrow();
        let name = s.name_input.as_ref().map(|i| i.read(cx).value().to_string()).unwrap_or_default();
        (s.code.clone(), name, s.icon.clone(), s.busy)
    });
    if busy || code.is_empty() {
        return None;
    }
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.busy = true;
        s.error = None;
    });
    Some((code, name, icon))
}

pub fn finish_submit(error: Option<SharedString>) {
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.busy = false;
        if error.is_some() {
            s.error = error;
        }
    });
}

fn ensure_name_input<H: TemplateHost>(app: &H, window: &mut Window, cx: &mut Context<H>) -> Entity<InputState> {
    if let Some(i) = STATE.with(|s| s.borrow().name_input.clone()) {
        return i;
    }
    let def = app.default_server_name();
    let input = cx.new(|cx| {
        let mut st = InputState::new(window, cx);
        st.set_value(def, window, cx);
        st
    });
    STATE.with(|s| s.borrow_mut().name_input = Some(input.clone()));
    input
}

fn text(size: f32, line: f32, weight: FontWeight, color: gpui::Hsla, s: impl Into<SharedString>) -> gpui::Div {
    div().text_size(z(size)).line_height(z(line)).font_weight(weight).text_color(color).child(s.into())
}

fn header_column(r: &Resolve) -> gpui::Div {
    let strong = c(tok(idx::TEXT_STRONG));
    let muted = c(tok(idx::TEXT_MUTED));
    let col = div().flex().flex_col().items_center().text_center().gap(z(8.));
    match r {
        Resolve::Loading => col.child(text(16., 20., FontWeight::NORMAL, muted, phoenix_i18n::t!("common.loading"))),
        Resolve::Invalid => col
            .child(text(24., 30., FontWeight::SEMIBOLD, strong, phoenix_i18n::t!("guild_template.whoops")))
            .child(text(16., 20., FontWeight::NORMAL, muted, phoenix_i18n::t!("guild_template.invalid"))),
        Resolve::Ready(t) => col
            .child(text(24., 30., FontWeight::SEMIBOLD, strong, phoenix_i18n::t!("guild_template.header")))
            .child(text(16., 20., FontWeight::NORMAL, muted, phoenix_i18n::t!("guild_template.based_on")))
            .child(text(24., 30., FontWeight::SEMIBOLD, strong, t.name.clone()))
            .children(t.description.clone().map(|d| text(16., 20., FontWeight::NORMAL, muted, d)))
            .child(
                div()
                    .mt(z(8.))
                    .px(z(12.))
                    .py(z(6.))
                    .rounded_full()
                    .bg(c(tok(idx::BACKGROUND_MOD_SUBTLE)))
                    .child(text(14., 18., FontWeight::MEDIUM, c(tok(idx::TEXT_DEFAULT)), usage_text(t.usage_count, t.creator.as_deref()))),
            ),
    }
}

fn icon_picker<H: TemplateHost>(icon: Option<String>, cx: &mut Context<H>) -> AnyElement {
    let inner = match icon.as_deref().and_then(phoenix_modals_ui::file_pick::decode) {
        Some(image) => img(image).size(z(80.)).rounded_full().into_any_element(),
        None => div()
            .size(z(80.))
            .rounded_full()
            .border_2()
            .border_dashed()
            .border_color(c(tok(idx::INTERACTIVE_TEXT_DEFAULT)))
            .flex()
            .items_center()
            .justify_center()
            .child(text(12., 16., FontWeight::BOLD, c(tok(idx::INTERACTIVE_TEXT_DEFAULT)), phoenix_i18n::t!("add_server.upload")))
            .into_any_element(),
    };
    div()
        .flex()
        .justify_center()
        .pb(z(16.))
        .child(
            div()
                .id("template-icon")
                .relative()
                .cursor_pointer()
                .hover(|s| s.opacity(0.85))
                .child(inner)
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .right_0()
                        .size(z(24.))
                        .rounded_full()
                        .bg(c(Palette::BLURPLE))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(svg().path(phoenix_theme::icons::path("plus")).size(z(14.)).text_color(gpui::white())),
                )
                .a11y_button(|| phoenix_i18n::t!("a11y.server_icon"))
                .on_click(cx.listener(|_, _, _, cx| {
                    phoenix_modals_ui::file_pick::pick(&phoenix_backend::file_types::IMAGES, cx, |_, path, _| {
                        let uri = phoenix_modals_ui::file_pick::data_uri(&path);
                        STATE.with(|s| s.borrow_mut().icon = uri);
                    })
                })),
        )
        .into_any_element()
}

fn section(label: SharedString, helper: Option<SharedString>, body: AnyElement) -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .gap(z(8.))
        .child(text(16., 20., FontWeight::MEDIUM, c(tok(idx::TEXT_STRONG)), label))
        .children(helper.map(|h| text(14., 18., FontWeight::NORMAL, c(tok(idx::TEXT_DEFAULT)), h)))
        .child(body)
}

fn channel_list(t: &Template) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .p(z(8.))
        .rounded(z(8.))
        .bg(c(tok(idx::BACKGROUND_BASE_LOWER)))
        .children(t.channels.iter().map(|ch| {
            let cat = ch.kind == ChannelKind::Category;
            let icon = phoenix_modals_ui::channel_settings::channel_icon(ch.kind, false);
            div()
                .flex()
                .items_center()
                .gap(z(6.))
                .h(z(24.))
                .when(!cat && ch.parent.is_some(), |d| d.pl(z(12.)))
                .when(cat, |d| d.mt(z(8.)))
                .child(svg().path(phoenix_theme::icons::path(icon)).size(z(16.)).flex_none().text_color(c(tok(idx::CHANNEL_ICON))))
                .child(text(14., 18., FontWeight::NORMAL, c(tok(idx::CHANNELS_DEFAULT)), ch.name.clone()).truncate())
        }))
        .into_any_element()
}

fn role_list(t: &Template) -> AnyElement {
    div()
        .flex()
        .flex_wrap()
        .gap(z(4.))
        .children(t.roles.iter().map(|r| {
            let dot: gpui::Hsla = if r.color == 0 { c(tok(idx::TEXT_MUTED)) } else { gpui::rgb(r.color).into() };
            div()
                .flex()
                .items_center()
                .gap(z(4.))
                .h(z(24.))
                .px(z(6.))
                .rounded(z(4.))
                .bg(c(tok(idx::BACKGROUND_MOD_SUBTLE)))
                .child(div().size(z(12.)).rounded_full().bg(dot))
                .child(text(12., 16., FontWeight::MEDIUM, c(tok(idx::TEXT_DEFAULT)), r.name.clone()))
        }))
        .into_any_element()
}

fn button(id: &'static str, label: SharedString, primary: bool, disabled: bool) -> gpui::Stateful<gpui::Div> {
    let bg = if primary { c(Palette::BLURPLE) } else { c(tok(idx::BACKGROUND_MOD_NORMAL)) };
    let spoken = label.clone();
    div()
        .id(id)
        .a11y_button(|| spoken)
        .h(z(38.))
        .px(z(16.))
        .rounded(z(8.))
        .bg(bg)
        .text_color(if primary { gpui::white() } else { c(tok(idx::TEXT_DEFAULT)) })
        .text_size(z(14.))
        .font_weight(FontWeight::MEDIUM)
        .flex()
        .items_center()
        .justify_center()
        .when(!disabled, |d| d.cursor_pointer().hover(|s| s.opacity(0.88)))
        .when(disabled, |d| d.opacity(0.5))
        .child(label)
}

pub fn render<H: TemplateHost>(app: &H, window: &mut Window, cx: &mut Context<H>) -> AnyElement {
    let resolve = current().unwrap_or(Resolve::Invalid);
    let (icon, error, busy) = STATE.with(|s| {
        let s = s.borrow();
        (s.icon.clone(), s.error.clone(), s.busy)
    });
    let width = modal_width(f32::from(window.viewport_size().width) / phoenix_theme::zoom());
    let mut right = div().flex().flex_col().gap(z(24.)).child(text(24., 30., FontWeight::SEMIBOLD, c(tok(idx::TEXT_STRONG)), phoenix_i18n::t!("guild_template.setup")));
    let ready = matches!(resolve, Resolve::Ready(_));
    if let Resolve::Ready(t) = &resolve {
        let input = ensure_name_input(app, window, cx);
        right = right
            .child(icon_picker(icon, cx))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(z(8.))
                    .child(text(14., 18., FontWeight::MEDIUM, c(tok(idx::TEXT_STRONG)), phoenix_i18n::t!("guild_template.name_label")))
                    .child(
                        div()
                            .h(z(40.))
                            .px(z(10.))
                            .rounded(z(8.))
                            .bg(c(tok(idx::INPUT_BACKGROUND_DEFAULT)))
                            .border_1()
                            .border_color(if error.is_some() { c(Palette::RED) } else { ca(0xFFFFFF1A) })
                            .flex()
                            .items_center()
                            .text_size(z(16.))
                            .child(Input::new(&input).aria_label(phoenix_i18n::t!("guild_template.name_label")).appearance(false).bordered(false)),
                    )
                    .children(error.clone().map(|e| text(12., 16., FontWeight::NORMAL, c(Palette::RED), e)))
                    .child(text(12., 16., FontWeight::NORMAL, c(tok(idx::TEXT_MUTED)), phoenix_i18n::t!("guild_template.terms"))),
            )
            .child(div().h(px(1.)).bg(c(tok(idx::BORDER_SUBTLE))))
            .child(section(phoenix_i18n::t!("guild_template.channels"), Some(phoenix_i18n::t!("guild_template.channels_hint")), channel_list(t)))
            .when(!t.roles.is_empty(), |d| d.child(section(phoenix_i18n::t!("guild_template.roles"), None, role_list(t))));
    }
    let card = div()
        .id("guild-template-card")
        .w(z(width))
        .max_h(z(f32::from(window.viewport_size().height) / phoenix_theme::zoom() - 64.))
        .rounded(z(12.))
        .bg(c(tok(idx::MODAL_BACKGROUND)))
        .border_1()
        .border_color(c(tok(idx::BORDER_NORMAL)))
        .shadow_lg()
        .overflow_hidden()
        .flex()
        .flex_col()
        .a11y_named(gpui::Role::Dialog, || phoenix_i18n::t!("guild_template.header"))
        .on_click(|_, _, cx| cx.stop_propagation())
        .child(
            div()
                .flex_1()
                .min_h_0()
                .flex()
                .child(
                    div()
                        .id("guild-template-left")
                        .flex_1()
                        .min_w_0()
                        .p(z(32.))
                        .bg(c(tok(idx::BACKGROUND_BASE_LOWER)))
                        .flex()
                        .items_center()
                        .justify_center()
                        .overflow_y_scroll()
                        .child(header_column(&resolve)),
                )
                .child(div().id("guild-template-right").flex_1().min_w_0().p(z(32.)).overflow_y_scroll().child(right)),
        )
        .child(
            div()
                .p(z(16.))
                .flex()
                .justify_end()
                .gap(z(8.))
                .border_t_1()
                .border_color(c(tok(idx::BORDER_SUBTLE)))
                .child(button("guild-template-close", phoenix_i18n::t!("common.close"), false, false).on_click(cx.listener(|a, _, _, cx| {
                    reset();
                    a.close_overlay(cx);
                })))
                .child(
                    button("guild-template-create", phoenix_i18n::t!("common.create"), true, !ready || busy)
                        .when(ready && !busy, |b| b.on_click(cx.listener(|a, _, _, cx| a.submit_template_guild(cx)))),
                ),
        );
    div()
        .id("guild-template-modal")
        .absolute()
        .inset_0()
        .bg(ca(0x000000B3))
        .flex()
        .items_center()
        .justify_center()
        .on_click(cx.listener(|a, _, _, cx| {
            reset();
            a.close_overlay(cx);
        }))
        .child(card)
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Value {
        serde_json::json!({
            "code": "hgM48av5Q69A",
            "name": "Friends",
            "description": "A place to hang out",
            "usage_count": 1234,
            "creator": { "username": "discord" },
            "serialized_source_guild": {
                "roles": [{ "id": 0, "name": "@everyone", "color": 0 }, { "id": 1, "name": "Admin", "color": 15158332 }, { "id": 2, "name": "Mod", "color": 0 }],
                "channels": [
                    { "id": 3, "parent_id": 1, "name": "general", "type": 0 },
                    { "id": 1, "parent_id": null, "name": "Text Channels", "type": 4 },
                    { "id": 5, "parent_id": 4, "name": "Lounge", "type": 2 },
                    { "id": 4, "parent_id": null, "name": "Voice Channels", "type": 4 },
                    { "id": 2, "parent_id": 1, "name": "clips", "type": 0 }
                ]
            }
        })
    }

    #[test]
    fn template_parses_and_sorts_like_the_client() {
        let t = parse("hgM48av5Q69A", &sample()).unwrap();
        assert_eq!(t.name, "Friends");
        assert_eq!(t.usage_count, 1234);
        assert_eq!(t.creator.as_deref(), Some("discord"));
        let names: Vec<&str> = t.channels.iter().map(|c| c.name.as_ref()).collect();
        assert_eq!(names, ["Text Channels", "clips", "general", "Voice Channels", "Lounge"]);
        assert_eq!(t.channels[0].kind, ChannelKind::Category);
        assert_eq!(t.channels[4].kind, ChannelKind::Voice);
        let roles: Vec<&str> = t.roles.iter().map(|r| r.name.as_ref()).collect();
        assert_eq!(roles, ["Mod", "Admin"]);
        assert!(parse("x", &serde_json::json!({ "name": "no source" })).is_none());
    }

    #[test]
    fn modal_width_follows_size_xxl() {
        assert_eq!(modal_width(1200.), 960.);
        assert_eq!(modal_width(2000.), 1280.);
        assert_eq!(modal_width(900.), 868.);
    }
}
