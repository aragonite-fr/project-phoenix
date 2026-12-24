use phoenix_ui_kit::a11y::A11yExt as _;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use gpui::{AnyElement, Div, FontWeight, IntoElement, ParentElement, SharedString, Styled, Window, div, img, prelude::*, px};
use serde_json::Value;

use phoenix_theme::{c, generated::idx, tok};

pub const CONTAINER_FADE: Duration = Duration::from_millis(200);
pub const CONTENT_FADE: Duration = Duration::from_millis(150);
pub const PROBLEMS_AFTER: Duration = Duration::from_secs(10);
pub const PROBLEMS_SLIDE: Duration = Duration::from_millis(200);
pub const TIPS: usize = 58;
pub const EN_ONLY_TIP: usize = 58;
const MAIN_CAP: Duration = Duration::from_secs(5);
const TWITTER_SUPPORT: &str = "https://twitter.com/discord_support";
const STATUS_PAGE: &str = "https://discordstatus.com";
const STATUS_API: &str = "https://status.discord.com/api/v2";

static ENABLED: AtomicBool = AtomicBool::new(false);
static INCIDENT_CHECKED: AtomicBool = AtomicBool::new(false);
static INCIDENT: std::sync::Mutex<Option<Incident>> = std::sync::Mutex::new(None);

#[derive(Clone, Debug, PartialEq)]
pub struct Incident {
    pub name: String,
    pub body: String,
}

pub fn parse_incident(active: &Value, unresolved: &Value) -> Option<Incident> {
    let first = |v: &Value, key: &str| v.get(key).and_then(Value::as_array).and_then(|a| a.first()).cloned();
    let pick = first(unresolved, "incidents").or_else(|| first(active, "scheduled_maintenances"))?;
    let name = pick.get("name").and_then(Value::as_str)?.to_owned();
    let body = pick
        .get("incident_updates")
        .and_then(Value::as_array)
        .and_then(|u| u.first())
        .and_then(|u| u.get("body"))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    Some(Incident { name, body })
}

fn check_incidents(http_get: fn(&str) -> Option<Vec<u8>>) {
    if INCIDENT_CHECKED.swap(true, Ordering::Relaxed) {
        return;
    }
    std::thread::spawn(move || {
        let get = |path: &str| {
            http_get(&format!("{STATUS_API}/{path}")).and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        };
        let (Some(active), Some(unresolved)) = (get("scheduled-maintenances/active.json"), get("incidents/unresolved.json")) else {
            return;
        };
        if let Ok(mut slot) = INCIDENT.lock() {
            *slot = parse_incident(&active, &unresolved);
        }
    });
}

fn incident() -> Option<Incident> {
    INCIDENT.lock().ok()?.clone()
}

pub fn enable() {
    ENABLED.store(true, Ordering::Relaxed);
}

pub fn enabled() -> bool {
    ENABLED.load(Ordering::Relaxed) || std::env::var_os("PHX_BOOT_SCREEN").is_some_and(|v| v != "0")
}

fn hold() -> Option<Duration> {
    std::env::var("PHX_BOOT_HOLD_MS").ok().and_then(|v| v.parse().ok()).map(Duration::from_millis)
}

pub struct Boot {
    started: Instant,
    tip: usize,
    hide_at: Option<Instant>,
    main_since: Option<Instant>,
    done: bool,
    offline: bool,
    shown_at: Option<Instant>,
}

impl Boot {
    pub fn new(tip: usize) -> Self {
        Self { started: Instant::now(), tip, hide_at: None, main_since: None, done: !enabled(), offline: false, shown_at: None }
    }
}

pub trait BootHost {
    fn boot(&mut self) -> &mut Boot;
    fn boot_ready(&self) -> bool;
    fn boot_on_main(&self) -> bool;
    fn boot_fading_on_main(&mut self);
    fn boot_spinner() -> Option<std::sync::Arc<gpui::Image>>;
    fn boot_key_combo(keys: &'static str) -> Div;
    fn boot_http_get(url: &str) -> Option<Vec<u8>>;
    fn boot_font_family() -> &'static str;
}

pub fn ease_out(t: f32) -> f32 {
    phoenix_ui_kit::hover::cubic_bezier(0., 0., 0.58, 1.)(t.clamp(0., 1.))
}

pub struct Frame {
    pub container: f32,
    pub content: f32,
    pub spinner_scale: f32,
    pub problems: f32,
}

impl Boot {
    pub fn showing(&self) -> bool {
        !self.done
    }

    pub fn offline(&self) -> bool {
        self.offline
    }

    pub fn connection(&mut self, up: bool, now: Instant) {
        self.connection_with(up, now, enabled());
    }

    fn connection_with(&mut self, up: bool, now: Instant, screen: bool) {
        if up || self.offline {
            self.offline = !up && self.offline;
            return;
        }
        self.offline = true;
        if !screen {
            return;
        }
        if self.done || self.hide_at.is_some() {
            self.done = false;
            self.hide_at = None;
            self.started = now;
            self.shown_at = Some(now);
        }
    }

    pub fn frame(&mut self, ready: bool, now: Instant) -> Option<Frame> {
        if self.done {
            return None;
        }
        if ready && self.hide_at.is_none() {
            self.hide_at = Some(now);
            self.shown_at = None;
            phoenix_base::perf::mark("boot_screen_fade");
        }
        let (container, content) = match self.hide_at {
            Some(at) => {
                let t = now.duration_since(at);
                if t >= CONTAINER_FADE {
                    self.done = true;
                    phoenix_base::perf::mark("boot_screen_gone");
                    return None;
                }
                let k = ease_out(t.as_secs_f32() / CONTAINER_FADE.as_secs_f32());
                let j = ease_out(t.as_secs_f32() / CONTENT_FADE.as_secs_f32());
                (1. - k, 1. - j)
            }
            None => match self.shown_at {
                Some(at) => {
                    let t = now.duration_since(at);
                    if t >= CONTAINER_FADE {
                        self.shown_at = None;
                    }
                    let k = ease_out(t.as_secs_f32() / CONTAINER_FADE.as_secs_f32());
                    let j = ease_out(t.as_secs_f32() / CONTENT_FADE.as_secs_f32());
                    (k, j)
                }
                None => (1., 1.),
            },
        };
        let problems = match now.duration_since(self.started).checked_sub(PROBLEMS_AFTER) {
            Some(t) if self.hide_at.is_none() => ease_out(t.as_secs_f32() / PROBLEMS_SLIDE.as_secs_f32()),
            _ => 0.,
        };
        Some(Frame { container, content, spinner_scale: 1. - 0.5 * (1. - content), problems })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Seg {
    Text { text: String, bold: bool, strike: bool },
    Key(&'static str),
}

pub fn hook_keys(name: &str) -> Option<&'static str> {
    Some(match name {
        "tabHook" => "tab",
        "F6Hook" => "f6",
        "quickSwitcherHook" => "ctrl-k",
        "markUnreadHook" => "alt-click",
        "markServerUnreadHook" => "shift-escape",
        "navigateUnreadHook" => "shift-alt-up",
        "downHook" => "down",
        "keyboardShortcutsHook" => "ctrl-/",
        "messageNewlineHook" => "shift-enter",
        "shiftHook" => "shift",
        "upHook" => "up",
        _ => return None,
    })
}

fn arg(name: &str) -> &'static str {
    if name == "asterisks" { "**" } else { "" }
}

fn push_text(out: &mut Vec<Seg>, s: &str, bold: bool, strike: bool) {
    if s.is_empty() {
        return;
    }
    if let Some(Seg::Text { text, bold: b, strike: k }) = out.last_mut()
        && *b == bold
        && *k == strike
    {
        text.push_str(s);
        return;
    }
    out.push(Seg::Text { text: s.to_owned(), bold, strike });
}

pub fn parse_markup(s: &str) -> Vec<Seg> {
    let mut out = Vec::new();
    let (mut bold, mut strike) = (false, false);
    let mut rest = s;
    while !rest.is_empty() {
        let next = rest.find(['{', '<']).unwrap_or(rest.len());
        push_text(&mut out, &rest[..next], bold, strike);
        rest = &rest[next..];
        if rest.is_empty() {
            break;
        }
        let close = if rest.starts_with('{') { '}' } else { '>' };
        let Some(end) = rest.find(close) else {
            push_text(&mut out, rest, bold, strike);
            break;
        };
        let tag = &rest[1..end];
        match (close, tag) {
            ('}', name) => match hook_keys(name) {
                Some(k) => out.push(Seg::Key(k)),
                None => push_text(&mut out, arg(name), bold, strike),
            },
            (_, "b") => bold = true,
            (_, "/b") => bold = false,
            (_, "del") => strike = true,
            (_, "/del") => strike = false,
            _ => push_text(&mut out, &rest[..=end], bold, strike),
        }
        rest = &rest[end + 1..];
    }
    out
}

pub fn walk_ast(node: &Value, bold: bool, strike: bool, out: &mut Vec<Seg>) {
    match node {
        Value::String(s) => push_text(out, s, bold, strike),
        Value::Array(items) if items.first().and_then(Value::as_u64).is_some() => {
            let name = items.get(1).and_then(Value::as_str).unwrap_or("");
            match items[0].as_u64() {
                Some(1) => push_text(out, arg(name), bold, strike),
                Some(8) => match (name, hook_keys(name)) {
                    (_, Some(k)) => out.push(Seg::Key(k)),
                    ("$b", _) => walk_ast(items.get(2).unwrap_or(&Value::Null), true, strike, out),
                    ("$del", _) => walk_ast(items.get(2).unwrap_or(&Value::Null), bold, true, out),
                    _ => walk_ast(items.get(2).unwrap_or(&Value::Null), bold, strike, out),
                },
                _ => {}
            }
        }
        Value::Array(items) => items.iter().for_each(|i| walk_ast(i, bold, strike, out)),
        _ => {}
    }
}

pub fn tip_key(i: usize) -> String {
    format!("boot.tip_{:02}", i + 1)
}

pub fn tip_segments(i: usize) -> Vec<Seg> {
    let key = tip_key(i.min(EN_ONLY_TIP));
    let loc = phoenix_i18n::locale();
    if loc != "en-US"
        && let Some(m) = phoenix_i18n::messages::mappings().get(key.as_str())
        && let Some(table) = phoenix_i18n::remote::get(loc)
        && let Some(ast) = table.get(m.hash)
    {
        let mut out = Vec::new();
        walk_ast(ast, false, false, &mut out);
        return out;
    }
    parse_markup(&phoenix_i18n::t!(key.as_str()))
}

fn words(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for ch in text.chars() {
        cur.push(ch);
        if ch == ' ' {
            out.push(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn tip_line<H: BootHost>(segs: &[Seg], color: gpui::Hsla) -> Div {
    let mut row = div().max_w(px(300.)).flex().flex_wrap().justify_center().items_center().text_size(px(16.)).line_height(px(20.)).text_color(color);
    for s in segs {
        match s {
            Seg::Text { text, bold, strike } => {
                for w in words(text) {
                    let w = w.replace(' ', "\u{a0}");
                    row = row.child(
                        div()
                            .when(*bold, |d| d.font_weight(FontWeight::BOLD))
                            .when(*strike, |d| d.line_through())
                            .child(SharedString::from(w)),
                    );
                }
            }
            Seg::Key(k) => {
                row = row.child(div().mr(px(-2.)).relative().top(px(-1.)).child(H::boot_key_combo(k)));
            }
        }
    }
    row
}

fn link(label: SharedString, icon: Option<&'static str>, url: &'static str) -> gpui::Stateful<gpui::Div> {
    let color = c(tok(idx::TEXT_LINK));
    let spoken = label.clone();
    div()
        .id(url)
        .flex()
        .items_center()
        .text_size(px(16.))
        .line_height(px(16.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(color)
        .cursor_pointer()
        .hover(|d| d.opacity(0.8))
        .when_some(icon, |d, i| d.child(gpui::svg().path(phoenix_theme::icons::path(i)).w(px(16.)).h(px(16.)).mr(px(4.)).text_color(color)))
        .child(label)
        .a11y_named(gpui::Role::Link, || spoken.clone())
        .on_click(move |_, _, cx| cx.open_url(url))
}

pub fn render<H: BootHost>(app: &mut H, window: &mut Window) -> Option<AnyElement> {
    if app.boot().done {
        return None;
    }
    let on_main = app.boot_on_main();
    let ready = app.boot_ready();
    if on_main && app.boot().main_since.is_none() {
        app.boot().main_since = Some(Instant::now());
    }
    let boot = app.boot();
    let capped = boot.main_since.is_some_and(|t| t.elapsed() >= MAIN_CAP);
    let held = hold().is_some_and(|h| boot.started.elapsed() < h);
    let ready = (ready || capped) && !held && !boot.offline;
    let hiding = boot.hide_at.is_some();
    let f = boot.frame(ready, Instant::now());
    let fading = !hiding && boot.hide_at.is_some();
    let tip = boot.tip;
    if fading && on_main {
        app.boot_fading_on_main();
    }
    let f = f?;
    window.request_animation_frame();
    if f.problems > 0. {
        check_incidents(H::boot_http_get);
    }
    let incident = incident();
    let spinner = match H::boot_spinner() {
        Some(image) => img(image).size_full().into_any_element(),
        None => div().size_full().into_any_element(),
    };
    let spin_size = 200. * f.spinner_scale;
    let segs = tip_segments(tip);
    let text = div()
        .relative()
        .top(px(-20.))
        .opacity(f.content)
        .flex()
        .flex_col()
        .items_center()
        .map(|d| match &incident {
            Some(inc) => d
                .text_center()
                .child(
                    div()
                        .max_w(px(600.))
                        .mb(px(10.))
                        .text_size(px(16.))
                        .line_height(px(20.))
                        .font_weight(FontWeight::MEDIUM)
                        .italic()
                        .text_color(c(tok(idx::TEXT_STRONG)))
                        .child(SharedString::from(inc.name.clone())),
                )
                .child(
                    div()
                        .max_w(px(600.))
                        .text_size(px(14.))
                        .line_height(px(16.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(c(tok(idx::TEXT_DEFAULT)))
                        .child(SharedString::from(inc.body.clone())),
                ),
            None => d
                .child(
                    div()
                        .max_w(px(300.))
                        .mb(px(8.))
                        .text_size(px(16.))
                        .line_height(px(21.33))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(c(tok(idx::TEXT_SUBTLE)))
                        .child(phoenix_i18n::t!("boot.did_you_know")),
                )
                .child(tip_line::<H>(&segs, c(tok(idx::TEXT_DEFAULT)))),
        });
    let problems_h = 32. + 14. * 1.2 + 8. + 16.;
    let problems = div()
        .absolute()
        .left_0()
        .right_0()
        .bottom(px(-problems_h * (1. - f.problems)))
        .pb(px(32.))
        .flex()
        .flex_col()
        .items_center()
        .text_color(c(tok(idx::TEXT_STRONG)))
        .child(div().mb(px(8.)).text_size(px(14.)).text_color(c(tok(idx::TEXT_DEFAULT))).child(phoenix_i18n::t!("boot.problems")))
        .child(
            div()
                .flex()
                .child(link(phoenix_i18n::t!("boot.tweet_us"), Some("x-neutral"), TWITTER_SUPPORT))
                .child(div().ml(px(20.)).child(link(phoenix_i18n::t!("boot.server_status"), Some("boot/status"), STATUS_PAGE))),
        );
    Some(
        div()
            .id("boot-screen")
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .occlude()
            .overflow_hidden()
            .opacity(f.container)
            .bg(c(tok(idx::BACKGROUND_BASE_LOWEST)))
            .flex()
            .items_center()
            .justify_center()
            .font_family(H::boot_font_family())
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .child(div().size(px(200.)).flex().items_center().justify_center().child(div().size(px(spin_size)).opacity(f.content).child(spinner)))
                    .child(text),
            )
            .child(problems)
            .into_any_element(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markup_keeps_keys_bold_and_strike() {
        assert_eq!(
            parse_markup("{tabHook} to get started."),
            vec![Seg::Key("tab"), Seg::Text { text: " to get started.".into(), bold: false, strike: false }]
        );
        assert_eq!(
            parse_markup("type {asterisks} to make them <b>bold</b>."),
            vec![
                Seg::Text { text: "type ** to make them ".into(), bold: false, strike: false },
                Seg::Text { text: "bold".into(), bold: true, strike: false },
                Seg::Text { text: ".".into(), bold: false, strike: false },
            ]
        );
        assert_eq!(parse_markup("a <del>secret</del>")[1], Seg::Text { text: "secret".into(), bold: false, strike: true });
    }

    #[test]
    fn client_ast_walks_to_the_same_segments() {
        let ast = serde_json::json!(["Utilise ", [8, "keyboardShortcutsHook", []], " pour ", [8, "$b", ["gras"]]]);
        let mut out = Vec::new();
        walk_ast(&ast, false, false, &mut out);
        assert_eq!(out[1], Seg::Key("ctrl-/"));
        assert_eq!(out[3], Seg::Text { text: "gras".into(), bold: true, strike: false });
    }

    #[test]
    fn fade_runs_like_the_client_and_then_unmounts() {
        let mut b = Boot { started: Instant::now(), tip: 0, hide_at: None, main_since: None, done: false, offline: false, shown_at: None };
        let t0 = Instant::now();
        let f = b.frame(false, t0).unwrap();
        assert_eq!((f.container, f.content, f.spinner_scale), (1., 1., 1.));
        let f = b.frame(true, t0).unwrap();
        assert_eq!(f.container, 1.);
        let f = b.frame(true, t0 + CONTENT_FADE).unwrap();
        assert!(f.content.abs() < 1e-3 && (f.spinner_scale - 0.5).abs() < 1e-3 && f.container > 0.);
        assert!(b.frame(true, t0 + CONTAINER_FADE).is_none());
        assert!(!b.showing());
    }

    #[test]
    fn an_unresolved_incident_wins_over_an_active_maintenance() {
        let maint = serde_json::json!({"scheduled_maintenances":[{"name":"Maintenance","incident_updates":[{"body":"Planned"}]}]});
        let none = serde_json::json!({"incidents":[]});
        let inc = serde_json::json!({"incidents":[{"name":"API errors","incident_updates":[{"body":"Investigating"},{"body":"Older"}]}]});
        assert_eq!(parse_incident(&maint, &inc), Some(Incident { name: "API errors".into(), body: "Investigating".into() }));
        assert_eq!(parse_incident(&maint, &none), Some(Incident { name: "Maintenance".into(), body: "Planned".into() }));
        assert_eq!(parse_incident(&serde_json::json!({"scheduled_maintenances":[]}), &none), None);
    }

    #[test]
    fn problems_slide_in_after_ten_seconds() {
        let start = Instant::now();
        let mut b = Boot { started: start, tip: 0, hide_at: None, main_since: None, done: false, offline: false, shown_at: None };
        assert_eq!(b.frame(false, start + Duration::from_secs(9)).unwrap().problems, 0.);
        assert!((b.frame(false, start + PROBLEMS_AFTER + PROBLEMS_SLIDE).unwrap().problems - 1.).abs() < 1e-3);
    }

    #[test]
    fn a_reset_session_brings_the_screen_back_until_the_gateway_is_up() {
        let t0 = Instant::now();
        let mut b = Boot { started: t0, tip: 0, hide_at: None, main_since: None, done: true, offline: false, shown_at: None };
        b.connection_with(true, t0, true);
        assert!(!b.showing());
        b.connection_with(false, t0, true);
        assert!(b.showing() && b.offline());
        let f = b.frame(false, t0).unwrap();
        assert!(f.container.abs() < 1e-3 && f.content.abs() < 1e-3 && (f.spinner_scale - 0.5).abs() < 1e-3);
        let f = b.frame(false, t0 + CONTAINER_FADE).unwrap();
        assert!((f.container - 1.).abs() < 1e-3 && (f.content - 1.).abs() < 1e-3);
        assert!(b.frame(false, t0 + CONTAINER_FADE * 2).is_some_and(|f| f.container == 1.));
        assert_eq!(b.frame(false, t0 + Duration::from_secs(9)).unwrap().problems, 0.);
        assert!(b.frame(false, t0 + PROBLEMS_AFTER + PROBLEMS_SLIDE).unwrap().problems > 0.99);
        b.connection_with(false, t0 + Duration::from_secs(20), true);
        assert_eq!(b.started, t0);
        b.connection_with(true, t0 + Duration::from_secs(30), true);
        assert!(!b.offline());
        let t1 = t0 + Duration::from_secs(30);
        assert!((b.frame(true, t1).unwrap().container - 1.).abs() < 1e-3);
        assert!(b.frame(true, t1 + CONTAINER_FADE).is_none());
    }

    #[test]
    fn no_screen_when_the_boot_screen_is_off() {
        let t0 = Instant::now();
        let mut b = Boot { started: t0, tip: 0, hide_at: None, main_since: None, done: true, offline: false, shown_at: None };
        b.connection_with(false, t0, false);
        assert!(!b.showing() && b.offline());
    }

    #[test]
    fn going_offline_during_start_up_keeps_the_screen() {
        let t0 = Instant::now();
        let mut b = Boot { started: t0, tip: 0, hide_at: None, main_since: None, done: false, offline: false, shown_at: None };
        b.connection_with(false, t0, true);
        assert_eq!(b.shown_at, None);
        assert!(b.offline());
        assert_eq!(b.frame(false, t0).unwrap().container, 1.);
    }
}
