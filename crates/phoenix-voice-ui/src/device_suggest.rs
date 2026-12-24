use phoenix_ui_kit::a11y::A11yExt as _;
use std::collections::BTreeMap;
use std::time::Duration;

use gpui::{AnyElement, Context, IntoElement, ParentElement, SharedString, Styled, WeakEntity, div, prelude::*};
use phoenix_backend::types::voice::VoiceStatus;
use phoenix_host::AppHost;
use phoenix_i18n::t;
use phoenix_theme::{c, generated::idx, tok, z};
use phoenix_ui_kit::controls::{BtnKind, button, radio_option};

pub trait DeviceSuggestHost: AppHost + phoenix_host::SharedHost {
    fn modal_open() -> bool;
    fn offer_device_suggest(&mut self, s: Suggest, cx: &mut Context<Self>);
    fn with_device_suggest(f: &mut dyn FnMut(&mut Suggest));
}

pub const PREF: &str = "vo-suggest";
pub const IGNORE_PREFIX: &str = "vo-suggest-ignore:";
pub const POLL: Duration = Duration::from_secs(3);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeviceType {
    Input,
    Output,
    InputAndOutput,
}

#[derive(Clone, Debug, Default)]
pub struct Tracker {
    initialized: bool,
    inputs: Vec<String>,
    outputs: Vec<String>,
    last: BTreeMap<String, DeviceType>,
    default_in: Option<String>,
    default_out: Option<String>,
    in_changed: bool,
    out_changed: bool,
}

const IGNORED_NAMES: [&str; 1] = ["DisplayPort"];

fn merge(prev: Option<DeviceType>, t: DeviceType) -> DeviceType {
    match (prev, t) {
        (Some(DeviceType::Input), DeviceType::Output) | (Some(DeviceType::Output), DeviceType::Input) => DeviceType::InputAndOutput,
        (Some(p), _) => p,
        (None, t) => t,
    }
}

impl Tracker {
    pub fn on_devices(&mut self, inputs: Vec<String>, outputs: Vec<String>, connected: bool) -> bool {
        if !self.initialized || self.inputs != inputs || self.outputs != outputs {
            let (din, dout) = (inputs.first().cloned(), outputs.first().cloned());
            self.in_changed = din != self.default_in;
            self.out_changed = dout != self.default_out;
            self.default_in = din;
            self.default_out = dout;
        }
        if !self.initialized {
            self.inputs = inputs;
            self.outputs = outputs;
            self.initialized = true;
            return false;
        }
        let removed = self.inputs.iter().any(|d| !inputs.contains(d)) || self.outputs.iter().any(|d| !outputs.contains(d));
        if removed {
            self.last.clear();
        }
        if connected {
            for d in inputs.iter().filter(|d| !self.inputs.contains(d)) {
                let t = merge(self.last.get(d).copied(), DeviceType::Input);
                self.last.insert(d.clone(), t);
            }
            for d in outputs.iter().filter(|d| !self.outputs.contains(d)) {
                let t = merge(self.last.get(d).copied(), DeviceType::Output);
                self.last.insert(d.clone(), t);
            }
        }
        let changed = self.inputs != inputs || self.outputs != outputs;
        self.inputs = inputs;
        self.outputs = outputs;
        changed
    }

    pub fn clear(&mut self) {
        self.last.clear();
    }

    pub fn pick(&self, never: bool, ignored: &dyn Fn(&str) -> bool, current_in: Option<&str>, current_out: Option<&str>) -> Option<(String, DeviceType)> {
        if never || self.last.is_empty() {
            return None;
        }
        if self.last.keys().any(|n| IGNORED_NAMES.contains(&n.as_str()) || Some(n.as_str()) == current_in || Some(n.as_str()) == current_out) {
            return None;
        }
        if (current_in.is_none() && self.in_changed) || (current_out.is_none() && self.out_changed) {
            return None;
        }
        self.last.iter().find(|(n, _)| !ignored(n)).map(|(n, t)| (n.clone(), *t))
    }
}

thread_local! {
    static TRACKER: std::cell::RefCell<Tracker> = std::cell::RefCell::new(Tracker::default());
    static WATCHING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

#[derive(Clone, Debug, PartialEq)]
pub struct Suggest {
    pub name: String,
    pub kind: DeviceType,
    pub choice: DeviceType,
}

pub fn ignored<H: AppHost>(app: &H, name: &str) -> bool {
    app.local_prefs().flag(&format!("{IGNORE_PREFIX}{name}"), false)
}

fn connected<H: AppHost>(app: &H) -> bool {
    app.voice_channel().is_some() && app.voice().status == VoiceStatus::Connected
}

pub fn on_devices<H: AppHost>(app: &H, inputs: Vec<String>, outputs: Vec<String>) -> Option<Suggest> {
    let live = connected(app);
    TRACKER.with_borrow_mut(|t| {
        t.on_devices(inputs, outputs, live);
        if !live {
            t.clear();
            return None;
        }
        let (cur_in, cur_out) = {
            let p = phoenix_voice_session::prefs::prefs().lock();
            (p.input_device.clone(), p.output_device.clone())
        };
        let never = !app.local_prefs().flag(PREF, true);
        t.pick(never, &|n| ignored(app, n), cur_in.as_deref(), cur_out.as_deref()).map(|(name, kind)| Suggest { name, kind, choice: kind })
    })
}

pub fn watch<H: DeviceSuggestHost>(app: WeakEntity<H>, cx: &mut gpui::App) {
    if WATCHING.with(|w| w.replace(true)) {
        return;
    }
    cx.spawn(async move |cx| {
        let mut was_live = false;
        loop {
            cx.background_executor().timer(POLL).await;
            let Ok(live) = app.read_with(cx, |a, _| connected(a)) else { break };
            if !live {
                break;
            }
            if !was_live {
                TRACKER.with_borrow_mut(|t| *t = Tracker::default());
                was_live = true;
            }
            let (inputs, outputs) = cx.background_executor().spawn(async { phoenix_voice_session::call::devices() }).await;
            let Ok(()) = app.update(cx, |a, cx| {
                let open = H::modal_open();
                if let Some(s) = on_devices(a, inputs, outputs)
                    && !open
                {
                    a.offer_device_suggest(s, cx);
                }
            }) else {
                break;
            };
        }
        WATCHING.with(|w| w.set(false));
    })
    .detach();
}

fn finish<H: DeviceSuggestHost>(app: &mut H, cx: &mut Context<H>) {
    TRACKER.with_borrow_mut(Tracker::clear);
    app.close_modal(cx);
}

fn switch<H: DeviceSuggestHost>(app: &mut H, s: &Suggest, cx: &mut Context<H>) {
    let name = s.name.clone();
    let choice = s.choice;
    phoenix_voice_session::prefs::update(
        move |p| {
            if matches!(choice, DeviceType::Input | DeviceType::InputAndOutput) {
                p.input_device = Some(name.clone());
            }
            if matches!(choice, DeviceType::Output | DeviceType::InputAndOutput) {
                p.output_device = Some(name);
            }
        },
        true,
    );
    finish(app, cx);
}

fn ignore<H: DeviceSuggestHost>(app: &mut H, name: String, cx: &mut Context<H>) {
    app.local_prefs_mut().ui.insert(format!("{IGNORE_PREFIX}{name}"), 1);
    app.local_prefs_changed(cx);
    finish(app, cx);
}

pub fn subtitle(s: &Suggest) -> SharedString {
    let key = match s.kind {
        DeviceType::Input => "voice.device_suggest.input",
        DeviceType::Output => "voice.device_suggest.output",
        DeviceType::InputAndOutput => "voice.device_suggest.both",
    };
    t!(key, name = s.name)
}

pub fn render<H: DeviceSuggestHost>(s: &Suggest, cx: &mut Context<H>) -> AnyElement {
    let mut body = div().flex().flex_col().gap(z(8.));
    if s.kind == DeviceType::InputAndOutput {
        for (n, (t, label)) in [
            (DeviceType::InputAndOutput, t!("voice.device_suggest.switch_both")),
            (DeviceType::Input, t!("voice.device_suggest.switch_input")),
            (DeviceType::Output, t!("voice.device_suggest.switch_output")),
        ]
        .into_iter()
        .enumerate()
        {
            body = body.child(radio_option(("devsuggest-choice", n), label, s.choice == t).on_click(cx.listener(move |_, _, _, cx| {
                H::with_device_suggest(&mut |s| s.choice = t);
                cx.notify();
            })));
        }
    }
    let name = s.name.clone();
    let current = s.clone();
    let footer = div()
        .flex()
        .items_center()
        .w_full()
        .gap(z(8.))
        .child(
            div()
                .id("devsuggest-ignore")
                .flex_1()
                .text_size(z(14.))
                .text_color(c(tok(idx::TEXT_LINK)))
                .cursor_pointer()
                .hover(|d| d.underline())
                .a11y_button(|| t!("voice.device_suggest.ignore", device = s.name))
                .on_click(cx.listener(move |a, _, _, cx| ignore(a, name.clone(), cx)))
                .child(t!("voice.device_suggest.ignore", device = s.name)),
        )
        .child(button("devsuggest-keep", t!("voice.device_suggest.dont_switch"), BtnKind::Secondary).on_click(cx.listener(|a, _, _, cx| finish(a, cx))))
        .child(button("devsuggest-switch", t!("voice.device_suggest.switch"), BtnKind::Primary).on_click(cx.listener(move |a, _, _, cx| switch(a, &current, cx))));
    phoenix_modals_ui::card::card(480., t!("voice.device_suggest.title"), Some(subtitle(s)), body.into_any_element(), Some(footer.into_any_element()), cx)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(x: &[&str]) -> Vec<String> {
        x.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn a_device_that_appears_during_a_call_is_suggested_once() {
        let mut t = Tracker::default();
        t.on_devices(v(&["Mic"]), v(&["Speakers"]), true);
        assert_eq!(t.pick(false, &|_| false, None, None), None);
        t.on_devices(v(&["Mic", "Headset"]), v(&["Speakers", "Headset"]), true);
        assert_eq!(t.pick(false, &|_| false, None, None), Some(("Headset".into(), DeviceType::InputAndOutput)));
        assert_eq!(t.pick(true, &|_| false, None, None), None);
        assert_eq!(t.pick(false, &|n| n == "Headset", None, None), None);
        assert_eq!(t.pick(false, &|_| false, Some("Headset"), None), None);
        t.on_devices(v(&["Mic", "Headset"]), v(&["Headset"]), true);
        assert_eq!(t.pick(false, &|_| false, None, None), None, "a removed device resets the suggestion like the client");
    }

    #[test]
    fn no_suggestion_when_the_system_default_just_moved_to_it() {
        let mut t = Tracker::default();
        t.on_devices(v(&["Mic"]), v(&["Speakers"]), true);
        t.on_devices(v(&["Headset", "Mic"]), v(&["Speakers"]), true);
        assert_eq!(t.pick(false, &|_| false, None, Some("Speakers")), None, "the default input followed the new device");
        assert_eq!(t.pick(false, &|_| false, Some("Mic"), Some("Speakers")), Some(("Headset".into(), DeviceType::Input)));
        t.on_devices(v(&["Headset", "Mic"]), v(&["Speakers"]), true);
        assert_eq!(t.pick(false, &|_| false, None, Some("Speakers")), None, "polling the same list keeps the flag like a single device event");
    }

    #[test]
    fn display_port_is_never_suggested() {
        let mut t = Tracker::default();
        t.on_devices(v(&[]), v(&["Speakers"]), true);
        t.on_devices(v(&[]), v(&["Speakers", "DisplayPort"]), true);
        assert_eq!(t.pick(false, &|_| false, None, None), None);
    }

    #[test]
    fn devices_plugged_outside_a_call_are_not_suggested() {
        let mut t = Tracker::default();
        t.on_devices(v(&["Mic"]), v(&[]), false);
        t.on_devices(v(&["Mic", "USB Mic"]), v(&[]), false);
        assert_eq!(t.pick(false, &|_| false, None, None), None);
        t.on_devices(v(&["Mic", "USB Mic", "Cam Mic"]), v(&[]), true);
        assert_eq!(t.pick(false, &|_| false, None, None), Some(("Cam Mic".into(), DeviceType::Input)));
    }
}
