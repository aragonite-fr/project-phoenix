use std::collections::HashMap;

use gpui::{AnyElement, App, Context, SharedString, Window};
use phoenix_backend::{slash, types::commands::SlashCommand};
use phoenix_model::Id;
use serde_json::{Value, json};

use crate::rich_input::set_value_at_end;
use crate::slash::{name_query, next_nonce};
use crate::slash_view;

pub trait SlashHost: phoenix_home_ui::slices::UiSlices + 'static + Sized {
    fn slash_legacy(&self) -> bool;
    fn slash_allow_nsfw(&self, ch: Id) -> bool;
    fn slash_builtins(&self) -> Vec<SlashCommand>;
    fn slash_set_error(&mut self, error: Option<SharedString>);
    fn slash_fetch(&self, ch: Id, cx: &mut Context<Self>);
    fn slash_autocomplete(&self, ch: Id, cmd: &SlashCommand, options: Value, nonce: u64, cx: &mut Context<Self>);
    fn slash_run(&mut self, cmd: SlashCommand, vals: Vec<Value>, ch: Id, window: &mut Window, cx: &mut Context<Self>);
}

#[derive(Default)]
pub struct SlashUi {
    cache: HashMap<Id, Vec<SlashCommand>>,
    loading: Option<Id>,
    selected: usize,
    dismissed: Option<String>,
    auto_nonce: Option<u64>,
    auto_key: String,
    auto_choices: Vec<(String, Value)>,
}

impl gpui::Global for SlashUi {}

fn state(cx: &mut App) -> &mut SlashUi {
    if cx.try_global::<SlashUi>().is_none() {
        cx.set_global(SlashUi::default());
    }
    cx.global_mut::<SlashUi>()
}

pub fn autocomplete_result(nonce: u64, choices: Vec<(String, Value)>, cx: &mut App) {
    let st = state(cx);
    if st.auto_nonce == Some(nonce) {
        st.auto_choices = choices;
    }
}

pub fn autocomplete_failed(nonce: u64, cx: &mut App) -> bool {
    let st = state(cx);
    if st.auto_nonce == Some(nonce) {
        st.auto_nonce = None;
        return true;
    }
    false
}

pub fn loaded(ch: Id, list: Vec<SlashCommand>, cx: &mut App) {
    let st = state(cx);
    st.loading = None;
    st.cache.insert(ch, list);
}

fn text<H: SlashHost>(app: &H, cx: &App) -> String {
    app.composer().read(cx).value().to_string()
}

pub fn ensure_loaded<H: SlashHost>(app: &H, cx: &mut Context<H>) {
    let Some(ch) = app.sel().channel else { return };
    let st = state(cx);
    if st.cache.contains_key(&ch) || st.loading == Some(ch) {
        return;
    }
    st.loading = Some(ch);
    app.slash_fetch(ch, cx);
}

pub fn cached_commands<H: SlashHost>(app: &H, cx: &App) -> Vec<SlashCommand> {
    let Some(ch) = app.sel().channel else { return vec![] };
    let nsfw = app.slash_allow_nsfw(ch);
    cx.try_global::<SlashUi>()
        .and_then(|s| s.cache.get(&ch))
        .map(|v| v.iter().filter(|c| nsfw || !c.nsfw).cloned().collect())
        .unwrap_or_default()
}

pub fn message_commands<H: SlashHost>(app: &H, cx: &App) -> Vec<SlashCommand> {
    context_commands(app, 3, cx)
}

pub fn user_commands<H: SlashHost>(app: &H, cx: &App) -> Vec<SlashCommand> {
    context_commands(app, 2, cx)
}

fn context_commands<H: SlashHost>(app: &H, kind: u8, cx: &App) -> Vec<SlashCommand> {
    let mut v: Vec<SlashCommand> = cached_commands(app, cx).into_iter().filter(|c| c.kind == kind).collect();
    v.sort_by(|a, b| a.app_name.cmp(&b.app_name).then(a.name.cmp(&b.name)));
    v
}

fn all_slash<H: SlashHost>(app: &H, cx: &App) -> Vec<SlashCommand> {
    let Some(ch) = app.sel().channel else { return vec![] };
    let cached = cx.try_global::<SlashUi>().and_then(|s| s.cache.get(&ch));
    let nsfw = app.slash_allow_nsfw(ch);
    app.slash_builtins()
        .into_iter()
        .chain(cached.into_iter().flatten().filter(|c| c.kind == 1 && (nsfw || !c.nsfw)).cloned())
        .collect()
}

fn matches<H: SlashHost>(app: &H, q: &str, cx: &App) -> Vec<SlashCommand> {
    let all = all_slash(app, cx);
    let q = q.trim();
    if q.is_empty() {
        let mut v = all;
        v.sort_by(|a, b| a.builtin().cmp(&b.builtin()).then(a.app_name.cmp(&b.app_name)).then(a.name.cmp(&b.name)));
        v.truncate(50);
        return v;
    }
    let mut scored: Vec<(u8, SlashCommand)> = all
        .into_iter()
        .filter_map(|c| slash::score(&c.name, &c.description, c.options(), q).map(|s| (s, c)))
        .collect();
    scored.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.name.cmp(&b.1.name)));
    scored.truncate(25);
    scored.into_iter().map(|(_, c)| c).collect()
}

fn find<H: SlashHost>(app: &H, text: &str, cx: &App) -> Option<(SlashCommand, String)> {
    let all = all_slash(app, cx);
    let (cmd, rest) = slash::match_command(text, &all, |c| c.name.as_str())?;
    Some((cmd.clone(), rest.to_owned()))
}

fn list_open<H: SlashHost>(app: &H, cx: &App) -> Option<(String, Vec<SlashCommand>)> {
    let t = text(app, cx);
    let q = name_query(&t)?;
    if cx.try_global::<SlashUi>().is_some_and(|s| s.dismissed.as_deref() == Some(t.as_str())) {
        return None;
    }
    let m = matches(app, q, cx);
    (!m.is_empty()).then(|| (t.clone(), m))
}

pub fn fill<H: SlashHost>(app: &mut H, cmd: &SlashCommand, window: &mut Window, cx: &mut Context<H>) {
    let first_req = cmd.options().iter().find(|o| slash::required(o)).map(slash::name);
    let v = match first_req {
        Some(o) => format!("/{} {}:", cmd.name, o),
        None => format!("/{} ", cmd.name),
    };
    app.composer().update(cx, |s, cx| {
        set_value_at_end(s, v, window, cx);
        s.focus(window, cx);
    });
    let st = state(cx);
    st.selected = 0;
    st.auto_choices.clear();
    st.auto_key.clear();
    cx.notify();
}

fn fill_option<H: SlashHost>(app: &mut H, cmd_name: &str, opt_name: &str, val: Option<&str>, window: &mut Window, cx: &mut Context<H>) {
    let cur = text(app, cx);
    let next = if let Some(v) = val {
        let prefix = format!("{opt_name}:");
        if let Some(pos) = cur.rfind(&prefix) {
            format!("{}{prefix}{v} ", &cur[..pos])
        } else {
            format!("{} {opt_name}:{v} ", cur.trim_end())
        }
    } else if cur.trim_end().ends_with(&format!("/{cmd_name}")) {
        format!("/{cmd_name} {opt_name}:")
    } else {
        format!("{} {opt_name}:", cur.trim_end())
    };
    app.composer().update(cx, |s, cx| {
        set_value_at_end(s, next, window, cx);
        s.focus(window, cx);
    });
    cx.notify();
}

fn maybe_autocomplete<H: SlashHost>(app: &H, cmd: &SlashCommand, args: &str, cx: &mut Context<H>) {
    if cmd.builtin() {
        return;
    }
    let Some((opt_name, raw_val)) = slash::option_at(args, args.len()) else { return };
    let Some(opt) = cmd.options().iter().find(|o| slash::name(o) == opt_name && slash::autocomplete(o)) else { return };
    let Some(ch) = app.sel().channel else { return };
    let key = format!("{}:{}:{opt_name}:{raw_val}", ch.0, cmd.id);
    if state(cx).auto_key == key {
        return;
    }
    let nonce = next_nonce();
    {
        let st = state(cx);
        st.auto_key = key;
        st.auto_nonce = Some(nonce);
    }
    let mut leaf_opts = Vec::new();
    for (k, v) in slash::pairs(args) {
        if k == opt_name {
            leaf_opts.push(json!({ "name": k, "type": slash::kind(opt), "value": raw_val, "focused": true }));
        } else if let Some(o) = cmd.options().iter().find(|o| slash::name(o) == k)
            && let Ok(tv) = slash::typed(o, &v, &[])
        {
            leaf_opts.push(json!({ "name": k, "type": slash::kind(o), "value": tv }));
        }
    }
    if !leaf_opts.iter().any(|o| o.get("name").and_then(Value::as_str) == Some(opt_name.as_str())) {
        leaf_opts.push(json!({ "name": opt_name, "type": slash::kind(opt), "value": raw_val, "focused": true }));
    }
    let options = slash::wrap(&cmd.path, leaf_opts);
    app.slash_autocomplete(ch, cmd, options, nonce, cx);
}

pub fn on_key<H: SlashHost>(app: &mut H, key: &str, window: &mut Window, cx: &mut Context<H>) -> bool {
    if app.slash_legacy() {
        return false;
    }
    let Some((t, items)) = list_open(app, cx) else { return false };
    let n = items.len();
    let sel = state(cx).selected.min(n - 1);
    match key {
        "up" => state(cx).selected = (sel + n - 1) % n,
        "down" => state(cx).selected = (sel + 1) % n,
        "tab" | "enter" => fill(app, &items[sel], window, cx),
        "escape" => state(cx).dismissed = Some(t),
        _ => return false,
    }
    cx.notify();
    true
}

pub fn command_active<H: SlashHost>(app: &H, cx: &App) -> bool {
    let t = text(app, cx);
    t.starts_with('/') && find(app, t.trim(), cx).is_some()
}

pub fn submit<H: SlashHost>(app: &mut H, window: &mut Window, cx: &mut Context<H>) -> bool {
    let t = text(app, cx);
    let Some((cmd, args)) = find(app, t.trim(), cx) else { return false };
    let Some(ch) = app.sel().channel else { return false };
    if app.slash_legacy() && !cmd.builtin() {
        return false;
    }
    let auto = cx.try_global::<SlashUi>().map(|s| s.auto_choices.clone()).unwrap_or_default();
    match slash::leaf_values(&cmd.leaf, &args, &auto) {
        Ok(vals) => app.slash_run(cmd, vals, ch, window, cx),
        Err(err) => {
            app.slash_set_error(Some(if err.option.is_empty() { err.message.into() } else { format!("{}: {}", err.option, err.message).into() }));
            cx.notify();
        }
    }
    true
}

pub fn render<H: SlashHost>(app: &H, cx: &mut Context<H>) -> Option<AnyElement> {
    let t = text(app, cx);
    if !t.starts_with('/') || app.slash_legacy() {
        return None;
    }
    ensure_loaded(app, cx);
    let ev = slash_view::Events::<H> { fill, fill_option };
    if let Some(q) = name_query(&t) {
        let loading = cx.try_global::<SlashUi>().is_some_and(|s| s.loading == app.sel().channel);
        let Some((_, items)) = list_open(app, cx) else {
            return loading.then(slash_view::loading);
        };
        let sel = cx.try_global::<SlashUi>().map_or(0, |s| s.selected).min(items.len() - 1);
        return Some(slash_view::command_list(q, &items, sel, ev, cx));
    }
    let (cmd, args) = find(app, t.trim_start(), cx)?;
    maybe_autocomplete(app, &cmd, &args, cx);
    let auto_choices = cx.try_global::<SlashUi>().map(|s| s.auto_choices.clone());
    Some(slash_view::options_bar(&cmd, &args, auto_choices, ev, cx))
}
