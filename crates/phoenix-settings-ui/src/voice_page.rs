use phoenix_ui_kit::a11y::A11yExt as _;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui::{
    AnyElement, Context, Div, ElementId, FontWeight, IntoElement, MouseButton, ParentElement, RenderImage, SharedString, Stateful,
    Styled, deferred, div, prelude::*, relative,
};
use phoenix_backend::backend::Backend as _;
use phoenix_backend::file_types;
use phoenix_backend::types::voice::MediaFailure;
use phoenix_i18n::t;
use phoenix_theme::{Palette, c, generated::idx, tok, z};
use phoenix_ui_kit::controls;
use phoenix_ui_kit::icon::{Icon, icon};
use phoenix_voice::audio::device::MicTest;
use phoenix_voice::media::VideoFrame;
use phoenix_voice_session::background;
use phoenix_voice_session::call::{self, PortalState, manager, portal_state};
use phoenix_voice_session::prefs::{InputMode, PROFILE_CUSTOM, PROFILE_STUDIO, VideoBackground, VoicePrefs, choose_video_background, prefs, update};

use crate::host::SettingsHost;
use crate::slider::{DB_MIN, TRACK, meter_bar, slider};
use crate::state::Page;
use crate::voice_video::{BLUR_IMG, NoiseMode, PRESETS, new_badge, tile_background, top_rows};

pub trait VoicePageHost: SettingsHost + phoenix_host::SharedHost {
    fn voice_connected(&self) -> bool;
    fn noise_popout_open(&self) -> bool;
    fn ptt_recording() -> bool;
    fn camera_image(frame: Option<VideoFrame>) -> Option<Arc<RenderImage>>;
    fn media_failure(failure: &MediaFailure);
    fn is_lurking(guild: phoenix_model::Id) -> bool;
    fn ensure_soundboard_loaded(&self, cx: &mut Context<Self>);
    fn sound_catalog(cx: &gpui::App) -> crate::voice_sounds::SoundCatalog<'_>;
}

const SENS_LOW: u32 = 0xF0B232;
const SENS_HIGH: u32 = 0x23A55A;

#[derive(Clone, Copy, PartialEq, Eq)]
enum MicTestPlace {
    Settings,
    NoisePopout,
}

thread_local! {
    static OPEN_SELECT: Cell<Option<&'static str>> = const { Cell::new(None) };
    static MIC_TEST: RefCell<Option<(MicTestPlace, MicTest)>> = const { RefCell::new(None) };
    static MIC_ERROR: RefCell<Option<(MicTestPlace, String)>> = const { RefCell::new(None) };
    static DEVICES: RefCell<Option<(Vec<String>, Vec<String>)>> = const { RefCell::new(None) };
    static LOADING: Cell<bool> = const { Cell::new(false) };
    static TICKING: Cell<bool> = const { Cell::new(false) };
}

fn eid(s: impl Into<String>) -> ElementId {
    ElementId::Name(SharedString::from(s.into()))
}

fn h1(t: SharedString) -> Div {
    controls::section_title(t)
}


fn h5(t: impl Into<SharedString>) -> Div {
    div()
        .pb(z(8.))
        .text_size(z(16.))
        .line_height(z(20.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(c(tok(idx::TEXT_STRONG)))
        .child(t.into())
}


fn note(t: impl Into<SharedString>) -> Div {
    div().text_size(z(14.)).line_height(z(18.)).text_color(c(tok(idx::TEXT_SUBTLE))).child(t.into())
}


fn knob(id: ElementId, on: bool, disabled: bool) -> gpui::Stateful<Div> {
    controls::switch(id, on).when(disabled, |d| d.opacity(0.5))
}


fn switch_row<H: VoicePageHost>(
    id: &'static str,
    title: SharedString,
    desc: SharedString,
    on: bool,
    disabled: bool,
    f: impl Fn(&mut VoicePrefs) + 'static,
    cx: &mut Context<H>,
) -> Div {
    div().child(
        phoenix_ui_kit::a11y::switch(div().id(eid(format!("vs-switch-{id}"))), title.clone(), on)
            .when(!disabled, |d| d.group(controls::SWITCH_ROW))
            .flex()
            .gap(z(12.))
            .mx(z(-12.))
            .px(z(12.))
            .py(z(10.))
            .rounded(z(16.))
            .when(!disabled, |d| {
                d.cursor_pointer().on_click(cx.listener(move |_, _, _, cx| {
                    update(&f, true);
                    cx.notify();
                }))
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(z(4.))
                    .child(
                        div()
                            .text_size(z(16.))
                            .line_height(z(20.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(c(tok(if disabled { idx::TEXT_MUTED } else { idx::TEXT_STRONG })))
                            .child(title),
                    )
                    .when(!desc.is_empty(), |d| d.child(note(desc))),
            )
            .child(knob(eid(format!("vs-knob-{id}")), on, disabled)),
    )
}

type SetPref = Rc<dyn Fn(&mut VoicePrefs)>;

fn select<H: VoicePageHost>(
    id: &'static str,
    title: SharedString,
    current: Option<String>,
    options: Vec<String>,
    f: impl Fn(&mut VoicePrefs, Option<String>) + 'static,
    cx: &mut Context<H>,
) -> Div {
    let default_label: SharedString = match options.first() {
        Some(d) if phoenix_i18n::is_rtl() => format!("{d} - {}", t!("voice.system_default")).into(),
        Some(d) => format!("{}: {d}", t!("voice.system_default")).into(),
        None => t!("voice.default"),
    };
    let label: SharedString = current.clone().map(SharedString::from).unwrap_or_else(|| default_label.clone());
    let f = Rc::new(f);
    let mut entries: Vec<Option<String>> = vec![None];
    entries.extend(options.into_iter().map(Some));
    let entries = entries
        .into_iter()
        .map(|opt| {
            let text: SharedString = opt.clone().map(SharedString::from).unwrap_or_else(|| default_label.clone());
            let f = f.clone();
            let selected = opt == current;
            let set: SetPref = Rc::new(move |p: &mut VoicePrefs| f(p, opt.clone()));
            (text, selected, set)
        })
        .collect();
    select_box(id, title, label, entries, cx)
}

fn select_box<H: VoicePageHost>(id: &'static str, title: SharedString, label: SharedString, entries: Vec<(SharedString, bool, SetPref)>, cx: &mut Context<H>) -> Div {
    let open = OPEN_SELECT.with(Cell::get) == Some(id);
    let mut list = div()
        .id(eid(format!("{id}-list")))
        .absolute()
        .top(z(44.))
        .left_0()
        .w_full()
        .max_h(z(300.))
        .overflow_y_scroll()
        .p(z(4.))
        .rounded(z(8.))
        .border_1()
        .border_color(c(tok(idx::BORDER_SUBTLE)))
        .bg(c(tok(idx::BACKGROUND_SURFACE_HIGHER)))
        .shadow_lg()
        .occlude()
        .flex()
        .flex_col();
    for (ix, (text, selected, f)) in entries.into_iter().enumerate() {
        list = list.child(
            div()
                .id(eid(format!("{id}-opt-{ix}")))
                .a11y_selected(gpui::Role::ListBoxOption, selected, || text.clone())
                .h(z(40.))
                .px(z(8.))
                .rounded(z(4.))
                .flex()
                .items_center()
                .cursor_pointer()
                .text_size(z(16.))
                .line_height(z(20.))
                .text_color(c(tok(idx::TEXT_STRONG)))
                .when(selected, |d| d.bg(c(tok(idx::INTERACTIVE_BACKGROUND_SELECTED))))
                .hover(|s| s.bg(c(tok(idx::INTERACTIVE_BACKGROUND_HOVER))))
                .child(div().flex_1().min_w_0().overflow_hidden().whitespace_nowrap().text_ellipsis().child(text))
                .on_click(cx.listener(move |_, _, _, cx| {
                    OPEN_SELECT.with(|o| o.set(None));
                    let f = f.clone();
                    update(move |p| f(p), true);
                    restart_mic_test();
                    cx.notify();
                })),
        );
    }
    let spoken = label.clone();
    div()
        .relative()
        .child(
            div()
                .id(eid(format!("{id}-box")))
                .a11y_combo(|| phoenix_ui_kit::a11y::titled(&title, &spoken), || spoken.clone())
                .h(z(40.))
                .pl(z(12.))
                .pr(z(8.))
                .rounded(z(8.))
                .bg(c(tok(idx::INPUT_BACKGROUND_DEFAULT)))
                .border_1()
                .border_color(c(tok(if open { idx::INPUT_BORDER_ACTIVE } else { idx::INPUT_BORDER_DEFAULT })))
                .flex()
                .items_center()
                .cursor_pointer()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .mr(z(14.3))
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .text_size(z(16.))
                        .line_height(z(20.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(c(tok(idx::TEXT_STRONG)))
                        .child(label),
                )
                .child(icon(Icon::Chevron, 20., c(tok(idx::TEXT_STRONG))))
                .on_click(cx.listener(move |_, _, _, cx| {
                    OPEN_SELECT.with(|o| o.set(if open { None } else { Some(id) }));
                    cx.notify();
                })),
        )
        .when(open, |d| d.child(deferred(list).with_priority(2)))
}

fn button(id: &'static str, label: SharedString, bg: u32, _hover: u32) -> gpui::Stateful<Div> {
    let kind = if bg == Palette::BLURPLE { controls::BtnKind::Primary } else { controls::BtnKind::Secondary };
    controls::button(id, label, kind)
}

pub fn live_level() -> Option<(f32, bool)> {
    let t = MIC_TEST.with(|m| m.borrow().as_ref().map(|(_, t)| (t.level_db(), t.gate_open())));
    t.or_else(|| {
        let c = manager().control();
        (c.input_level_db() > DB_MIN).then(|| (c.input_level_db(), c.transmitting()))
    })
}

fn mic_test_place() -> Option<MicTestPlace> {
    MIC_TEST.with(|m| m.borrow().as_ref().map(|(place, _)| *place))
}

fn stop_mic_test(place: MicTestPlace) {
    if mic_test_place() == Some(place)
        && let Some((_, t)) = MIC_TEST.with(|m| m.borrow_mut().take())
    {
        std::thread::spawn(move || t.stop());
    }
}

pub fn stop_quick_mic_test() {
    stop_mic_test(MicTestPlace::NoisePopout);
    MIC_ERROR.with(|error| {
        let mut error = error.borrow_mut();
        if error.as_ref().is_some_and(|(place, _)| *place == MicTestPlace::NoisePopout) {
            *error = None;
        }
    });
}

fn start_mic_test(place: MicTestPlace) {
    if mic_test_place().is_some() {
        return;
    }
    let p = prefs().lock().clone();
    match MicTest::start(Arc::clone(manager().control()), p.input_device, p.output_device, true) {
        Ok(t) => {
            MIC_ERROR.with(|e| *e.borrow_mut() = None);
            MIC_TEST.with(|m| *m.borrow_mut() = Some((place, t)));
        }
        Err(e) => MIC_ERROR.with(|x| *x.borrow_mut() = Some((place, e.to_string()))),
    }
}

fn restart_mic_test() {
    if let Some((place, t)) = MIC_TEST.with(|m| m.borrow_mut().take()) {
        t.stop();
        start_mic_test(place);
    }
}

fn ensure_ticker<H: VoicePageHost>(cx: &mut Context<H>, settings_open: bool) {
    if TICKING.with(Cell::get) {
        return;
    }
    TICKING.with(|t| t.set(true));
    cx.spawn(async move |this, cx| {
        let mut settings_was_open = settings_open;
        loop {
            cx.background_executor().timer(Duration::from_millis(50)).await;
            let (settings_open, quick_open) = this
                .update(cx, |a, cx| {
                    let settings = a.settings().is_some_and(|s| s.page == Page::VoiceVideo);
                    let quick = a.noise_popout_open();
                    if settings || (quick && mic_test_place() == Some(MicTestPlace::NoisePopout)) {
                        cx.notify();
                    }
                    (settings, quick)
                })
                .unwrap_or_default();
            if settings_was_open && !settings_open {
                OPEN_SELECT.with(|o| o.set(None));
                H::set_ptt_recording(false);
            }
            if !settings_open {
                stop_mic_test(MicTestPlace::Settings);
            }
            if !quick_open {
                stop_quick_mic_test();
            }
            if !settings_open && (!quick_open || mic_test_place() != Some(MicTestPlace::NoisePopout)) {
                break;
            }
            settings_was_open = settings_open;
        }
        TICKING.with(|t| t.set(false));
    })
    .detach();
}

fn ensure_devices<H: VoicePageHost>(cx: &mut Context<H>) {
    if DEVICES.with(|d| d.borrow().is_some()) || LOADING.with(Cell::get) {
        return;
    }
    LOADING.with(|l| l.set(true));
    let task = cx.background_executor().spawn(async { call::devices() });
    cx.spawn(async move |this, cx| {
        let list = task.await;
        DEVICES.with(|d| *d.borrow_mut() = Some(list));
        LOADING.with(|l| l.set(false));
        let _ = this.update(cx, |_, cx| cx.notify());
    })
    .detach();
}

fn pct_slider<H: VoicePageHost>(
    id: &'static str,
    value: u32,
    max: u32,
    f: impl Fn(&mut VoicePrefs, u32) + 'static,
    cx: &mut Context<H>,
) -> Stateful<Div> {
    let f = Rc::new(f);
    slider(
        id,
        value as f32 / max as f32,
        format!("{value}%").into(),
        None,
        Rc::new(move |_, frac, done, _| {
            let v = (frac * max as f32).round() as u32;
            let f = f.clone();
            update(move |p| f(p, v), done);
        }),
        cx,
    )
}

fn column(children: impl IntoIterator<Item = AnyElement>) -> Div {
    div().flex_1().min_w_0().flex().flex_col().children(children)
}

fn keybind<H: VoicePageHost>(p: &VoicePrefs, cx: &mut Context<H>) -> Div {
    let recording = H::ptt_recording();
    let label: SharedString = match (&p.ptt_key, recording) {
        (_, true) => t!("voice.press_key"),
        (Some(k), false) => phoenix_voice_session::ptt::label(k).into(),
        (None, false) => t!("voice.no_keybind"),
    };
    let portal: Option<(SharedString, u32)> = match portal_state().lock().clone() {
        PortalState::Off => None,
        PortalState::Pending => Some((t!("voice.portal_pending"), Palette::TEXT_MUTED)),
        PortalState::Bound(d) if d.is_empty() => Some((t!("voice.portal_bound"), Palette::TEXT_MUTED)),
        PortalState::Bound(d) => Some((t!("voice.portal_active", d = d), Palette::TEXT_MUTED)),
        PortalState::Unavailable(_) => Some((t!("voice.portal_unavailable"), Palette::YELLOW)),
    };
    let delay = p.ptt_delay_ms;
    div()
        .flex()
        .gap(z(16.))
        .child(column([
            h5(t!("voice.shortcut")).into_any_element(),
            div()
                .h(z(40.))
                .pl(z(10.))
                .pr(z(4.))
                .rounded(z(8.))
                .bg(c(tok(idx::INPUT_BACKGROUND_DEFAULT)))
                .border_1()
                .border_color(c(tok(if recording { idx::BORDER_FEEDBACK_CRITICAL } else { idx::INPUT_BORDER_DEFAULT })))
                .flex()
                .items_center()
                .child(
                    div()
                        .flex_1()
                        .text_size(z(14.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(c(if p.ptt_key.is_some() || recording { Palette::TEXT_NORMAL } else { Palette::TEXT_MUTED }))
                        .child(label),
                )
                .child(
                    button(
                        "vs-record",
                        if recording { t!("voice.stop_recording") } else if p.ptt_key.is_some() { t!("voice.edit_keybind") } else { t!("voice.record_keybind") },
                        if recording { 0xDA373C } else { 0x4E5058 },
                        if recording { 0xA12D2F } else { 0x6D6F78 },
                    )
                    .min_w(z(0.))
                    .on_click(cx.listener(move |_, _, _, cx| {
                        H::set_ptt_recording(!recording);
                        cx.notify();
                    })),
                )
                .into_any_element(),
            div().when_some(portal, |d, (t, col)| d.mt(z(8.)).text_size(z(12.)).text_color(c(col)).child(t)).into_any_element(),
        ]))
        .child(column([
            h5(t!("voice.ptt_delay")).into_any_element(),
            slider(
                "ptt-delay",
                delay as f32 / 2000.,
                format!("{delay}ms").into(),
                None,
                Rc::new(|_, f, done, _| {
                    let v = (f * 2000.).round() as u32;
                    update(move |p| p.ptt_delay_ms = v, done);
                }),
                cx,
            )
            .mt(z(8.))
            .into_any_element(),
            div()
                .mt(z(8.))
                .text_size(z(12.))
                .text_color(c(Palette::TEXT_MUTED))
                .child(SharedString::from(format!("{delay}ms")))
                .into_any_element(),
        ]))
}

fn sensitivity<H: VoicePageHost>(p: &VoicePrefs, cx: &mut Context<H>) -> Div {
    let auto = p.auto_sensitivity;
    let level = live_level();
    let lvl_frac = level.map(|(db, _)| ((db - DB_MIN) / -DB_MIN).clamp(0., 1.)).unwrap_or(0.);
    let bar: AnyElement = if auto {
        let speaking = level.is_some_and(|(_, open)| open);
        div()
            .mt(z(4.))
            .h(z(8.))
            .rounded(z(4.))
            .bg(c(TRACK))
            .child(div().h_full().w(relative(lvl_frac)).rounded(z(4.)).bg(c(if speaking { SENS_HIGH } else { SENS_LOW })))
            .into_any_element()
    } else {
        let t = p.sensitivity_db;
        let frac = (t - DB_MIN) / -DB_MIN;
        div()
            .relative()
            .child(slider(
                "sensitivity",
                frac,
                format!("{t:.0}dB").into(),
                Some((SENS_LOW, SENS_HIGH)),
                Rc::new(|_, f, done, _| {
                    let db = (DB_MIN + f * -DB_MIN).round();
                    update(move |p| p.sensitivity_db = db, done);
                }),
                cx,
            ))
            .child(
                div()
                    .absolute()
                    .top(z(8.))
                    .left(relative(lvl_frac))
                    .right_0()
                    .h(z(8.))
                    .rounded_r(z(4.))
                    .bg(gpui::black().opacity(0.45)),
            )
            .into_any_element()
    };
    div()
        .flex()
        .flex_col()
        .child(h5(t!("voice.sensitivity")))
        .child(
            div()
                .id("vs-auto-sens")
                .a11y_toggle(gpui::Role::Switch, p.auto_sensitivity, || t!("voice.sensitivity"))
                .group(controls::SWITCH_ROW)
                .mb(z(16.))
                .flex()
                .items_center()
                .cursor_pointer()
                .child(
                    div()
                        .flex_1()
                        .text_size(z(16.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(c(Palette::TEXT_NORMAL))
                        .child(t!("voice.auto_sensitivity")),
                )
                .child(knob("vs-auto-knob".into(), auto, false))
                .on_click(cx.listener(move |_, _, _, cx| {
                    update(|p| p.auto_sensitivity = !auto, true);
                    cx.notify();
                })),
        )
        .child(bar)
        .when(auto && level.is_none(), |d| {
            d.child(div().mt(z(8.)).child(note(t!("voice.level_hint"))))
        })
}

fn mic_test_controls<H: VoicePageHost>(place: MicTestPlace, in_call: bool, cx: &mut Context<H>) -> Div {
    let compact = place == MicTestPlace::NoisePopout;
    let testing = mic_test_place() == Some(place);
    let level = live_level().map(|(db, _)| db).unwrap_or(DB_MIN);
    let err = MIC_ERROR.with(|e| e.borrow().as_ref().filter(|(p, _)| *p == place).map(|(_, e)| e.clone()));
    let label = if testing {
        t!("voice.stop_testing")
    } else if compact {
        t!("voice.quick_mic_test")
    } else {
        t!("voice.lets_check")
    };
    let button = if compact {
        let button = controls::button_sm("voice-noise-mic-test", label.clone(), controls::BtnKind::Secondary)
            .min_w(z(68.))
            .role(gpui::Role::Button)
            .aria_label(label);
        phoenix_ui_kit::focus_ring::ring(button, phoenix_ui_kit::hover::key("voice-noise-mic-test"), 8.)
    } else {
        button("vs-mic-test", label, if testing { 0x4E5058 } else { Palette::BLURPLE }, if testing { 0x6D6F78 } else { 0x4752C4 }).min_w(z(129.))
    };
    div()
        .flex()
        .flex_col()
        .child(
            div()
                .flex()
                .items_center()
                .gap(z(if compact { 10. } else { 16. }))
                .child(
                    button.flex_none().on_click(cx.listener(move |_, _, _, cx| {
                        if testing {
                            stop_mic_test(place);
                        } else {
                            start_mic_test(place);
                            if compact && mic_test_place() == Some(place) {
                                ensure_ticker(cx, false);
                            }
                        }
                        cx.notify();
                    })),
                )
                .child(meter_bar(level, testing || in_call, if compact { 18. } else { 28. }, idx::BACKGROUND_BASE_LOW)),
        )
        .when(compact && testing, |d| {
            d.child(
                div()
                    .mt(z(8.))
                    .text_size(z(12.))
                    .line_height(z(16.))
                    .text_color(c(tok(idx::TEXT_SUBTLE)))
                    .child(t!("voice.quick_mic_paused")),
            )
        })
        .when(!compact, |d| {
            d.child(
                div()
                    .mt(z(34.))
                    .flex()
                    .gap(z(4.))
                    .text_size(z(14.))
                    .line_height(z(18.))
                    .text_color(c(tok(idx::TEXT_SUBTLE)))
                    .when(phoenix_i18n::is_rtl(), |d| {
                        d.flex_row_reverse()
                            .child(t!("voice.help"))
                            .child(div().text_color(c(tok(idx::TEXT_LINK))).child(t!("voice.help_link")))
                            .child(div().mr(z(-4.)).text_color(c(tok(idx::TEXT_LINK))).child("."))
                    })
                    .when(!phoenix_i18n::is_rtl(), |d| {
                        d.child(t!("voice.help")).child(div().text_color(c(tok(idx::TEXT_LINK))).child(format!("{}.", t!("voice.help_link"))))
                    }),
            )
        })
        .when_some(err, |d, e| d.child(div().mt(z(8.)).text_size(z(12.)).text_color(c(Palette::RED)).child(SharedString::from(e))))
}

pub fn quick_mic_test<H: VoicePageHost>(cx: &mut Context<H>) -> Div {
    mic_test_controls(MicTestPlace::NoisePopout, false, cx)
}

pub fn render_top<H: VoicePageHost>(app: &H, cx: &mut Context<H>) -> Div {
    ensure_ticker(cx, true);
    ensure_devices(cx);
    let p = prefs().lock().clone();
    let (inputs, outputs) = DEVICES.with(|d| d.borrow().clone()).unwrap_or_default();
    let top = top_rows(&crate::blocks::query(app, cx));
    div()
        .on_mouse_down(MouseButton::Left, cx.listener(|_, _, _, cx| {
            if OPEN_SELECT.with(|o| o.take()).is_some() {
                cx.notify();
            }
        }))
        .when(top.iter().any(|v| *v), |d| d.child(h1(t!("sp.vo.t1"))))
        .when(top[0], |d| {
            d.child(
                div()
                    .mt(z(11.))
                    .flex()
                    .gap(z(16.))
                    .child(column([
                        h5(t!("voice.input_device")).into_any_element(),
                        select("input", t!("voice.input_device"), p.input_device.clone(), inputs, |p, v| p.input_device = v, cx).into_any_element(),
                    ]))
                    .child(column([
                        h5(t!("voice.output_device")).into_any_element(),
                        select("output", t!("voice.output_device"), p.output_device.clone(), outputs, |p, v| p.output_device = v, cx).into_any_element(),
                    ])),
            )
        })
        .when(top[1], |d| {
            d.child(
                div()
                    .mt(z(30.))
                    .flex()
                    .gap(z(16.))
                    .child(column([
                        h5(t!("voice.input_volume")).into_any_element(),
                        pct_slider("input-volume", p.input_volume, 100, |p, v| p.input_volume = v, cx).into_any_element(),
                    ]))
                    .child(column([
                        h5(t!("voice.output_volume")).into_any_element(),
                        pct_slider("output-volume", p.output_volume, 200, |p, v| p.output_volume = v, cx).into_any_element(),
                    ])),
            )
        })
        .when(top[2], |d| {
            d.child(div().mt(z(35.)).child(mic_test_controls(MicTestPlace::Settings, app.voice_connected(), cx)))
        })
        .when(top.iter().any(|v| *v), |d| d.child(div().mt(z(61.)).mb(z(41.)).h(z(1.)).bg(c(tok(idx::BORDER_SUBTLE)))))
}

pub fn adv_divider<H: VoicePageHost>(_: &H, _: &mut Context<H>) -> AnyElement {
    div().mt(z(40.)).mb(z(42.)).h(z(1.)).bg(c(tok(idx::BORDER_SUBTLE))).into_any_element()
}

pub fn profile_row<H: VoicePageHost>(_: &H, cx: &mut Context<H>) -> AnyElement {
    let p = prefs().lock().clone();
    let opts: [(&str, &str); 3] = [("sp.vo.iso", "sp.vo.iso_d"), ("sp.vo.studio", "sp.vo.studio_d"), ("sp.vo.custom", "sp.vo.custom_d")];
    let group = div().pt(z(17.)).flex().flex_col().gap(z(16.)).children(opts.iter().enumerate().map(|(i, (t, d))| {
        let sel = p.audio_profile == i as u32;
        div()
            .id(eid(format!("vo-profile-{i}")))
            .a11y_toggle(gpui::Role::RadioButton, sel, || t!(*t))
            .flex()
            .gap(z(12.))
            .cursor_pointer()
            .on_click(cx.listener(move |_, _, _, cx| {
                update(move |p| p.audio_profile = i as u32, true);
                cx.notify();
            }))
            .child(controls::radio_indicator(sel))
            .child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .gap(z(4.))
                    .child(div().text_size(z(16.)).line_height(z(20.)).text_color(c(tok(idx::TEXT_DEFAULT))).child(t!(*t)))
                    .child(note(t!(*d))),
            )
    }));
    let mut col = div().pt(z(19.)).pb(z(15.)).flex().flex_col().child(h5(t!("sp.vo.profile")).pb_0()).child(group);
    if p.audio_profile == PROFILE_CUSTOM {
        col = col
            .child(div().mt(z(24.)).child(sensitivity(&p, cx)))
            .child(div().mt(z(16.)).child(switch_row("echo", t!("voice.echo"), "".into(), p.echo_cancellation, false, |p| p.echo_cancellation = !p.echo_cancellation, cx)))
            .child(noise_row(&p, cx));
    }
    col.into_any_element()
}

fn noise_row<H: VoicePageHost>(p: &VoicePrefs, cx: &mut Context<H>) -> Div {
    let now = NoiseMode::effective(p);
    let entries = NoiseMode::ALL
        .iter()
        .map(|m| {
            let m = *m;
            let set: SetPref = Rc::new(move |p: &mut VoicePrefs| m.apply(p));
            (m.label(), m == now, set)
        })
        .collect();
    div()
        .py(z(10.))
        .flex()
        .items_center()
        .gap(z(16.))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(z(4.))
                .child(div().text_size(z(16.)).line_height(z(20.)).font_weight(FontWeight::MEDIUM).text_color(c(tok(idx::TEXT_STRONG))).child(t!("voice.noise")))
                .child(note(t!("voice.noise_select_note"))),
        )
        .child(
            div()
                .id("voice-noise-mode-selector")
                .w(z(220.))
                .flex_none()
                .when(now == NoiseMode::Rnnoise, |d| {
                    let engine = t!("voice.noise_krisp_engine");
                    d.aria_description(engine.clone()).tooltip(phoenix_ui_kit::tooltip::tip(engine))
                })
                .child(select_box("noise-mode", t!("voice.noise"), now.label(), entries, cx)),
        )
}

pub fn agc_row<H: VoicePageHost>(_: &H, cx: &mut Context<H>) -> AnyElement {
    let p = prefs().lock().clone();
    if p.audio_profile != PROFILE_CUSTOM {
        return div().into_any_element();
    }
    switch_row("agc", t!("voice.agc"), t!("voice.agc_note"), p.agc, false, |p| p.agc = !p.agc, cx).into_any_element()
}

pub fn vad_krisp_row<H: VoicePageHost>(_: &H, cx: &mut Context<H>) -> AnyElement {
    let p = prefs().lock().clone();
    if p.audio_profile != PROFILE_CUSTOM {
        return div().into_any_element();
    }
    let disabled = p.input_mode != InputMode::VoiceActivity || !p.auto_sensitivity;
    switch_row("vad-krisp", t!("voice.vad_krisp"), t!("voice.vad_krisp_note"), p.vad_use_krisp, disabled, |p| p.vad_use_krisp = !p.vad_use_krisp, cx)
        .into_any_element()
}

pub fn ptt_row<H: VoicePageHost>(_: &H, cx: &mut Context<H>) -> AnyElement {
    let p = prefs().lock().clone();
    if p.audio_profile == PROFILE_STUDIO {
        return div().into_any_element();
    }
    let on = p.input_mode == InputMode::PushToTalk;
    div()
        .pb(z(3.))
        .flex()
        .flex_col()
        .child(switch_row(
            "ptt",
            t!("sp.vo.ptt"),
            "".into(),
            on,
            false,
            move |p| p.input_mode = if on { InputMode::VoiceActivity } else { InputMode::PushToTalk },
            cx,
        ))
        .when(on, |d| d.child(div().pt(z(10.)).child(keybind(&p, cx))))
        .into_any_element()
}

pub fn video_test_surface() -> impl IntoElement {
    gpui::canvas(
        |_, window, cx| {
            window.use_keyed_state("video-test-surface", cx, |_, cx| {
                cx.on_release(|_, _| {
                    call::stop_video_test();
                })
                .detach();
            });
        },
        |_, _, window, _| window.request_animation_frame(),
    )
    .size_0()
}

pub fn camera_preview<H: VoicePageHost>(_: &H, cx: &mut Context<H>) -> AnyElement {
    if let Some(f) = call::take_video_test_failure() {
        H::media_failure(&f);
    }
    let live = call::camera_preview();
    let testing = live.is_none() && call::video_test_running();
    let frame = live.or_else(|| testing.then(call::video_test_frame).flatten());
    let showing = testing || frame.is_some();
    let image = H::camera_image(frame);
    let body = match image {
        Some(img) => gpui::img(gpui::ImageSource::Render(img)).size_full().object_fit(gpui::ObjectFit::Contain).debug_selector(|| "vo-preview".into()).into_any_element(),
        None if showing => div().into_any_element(),
        None => controls::button("vo-test-video", t!("sp.vo.test_video"), controls::BtnKind::Primary)
            .on_click(cx.listener(|_, _, _, cx| {
                call::start_video_test();
                cx.notify();
            }))
            .debug_selector(|| "vo-test-video".into())
            .into_any_element(),
    };
    div()
        .py(z(10.))
        .child(
            div()
                .h(z(220.))
                .rounded(z(4.))
                .overflow_hidden()
                .border_1()
                .border_color(gpui::black())
                .bg(gpui::black())
                .flex()
                .items_center()
                .justify_center()
                .child(body)
                .when(showing, |d| d.child(video_test_surface())),
        )
        .into_any_element()
}

pub fn backgrounds<H: VoicePageHost>(_: &H, cx: &mut Context<H>) -> AnyElement {
    let cur = prefs().lock().video_background;
    let label = |icon: &'static str, t: SharedString| {
        div()
            .absolute()
            .inset_0()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .child(div().h(z(24.)).flex().items_center().child(gpui::svg().path(phoenix_theme::icons::path(icon)).size(z(18.)).text_color(gpui::white())))
            .child(div().px(z(4.)).text_size(z(14.)).line_height(z(18.)).text_color(gpui::white()).child(t))
    };
    let tile = |i: usize, inner: Div, badge: bool, cx: &mut Context<H>| {
        let choice = tile_background(i);
        div()
            .id(eid(format!("vo-bg-{i}")))
            .a11y_button(|| phoenix_i18n::t!("a11y.background_n", n = i + 1))
            .debug_selector(move || format!("vo-bg-{i}"))
            .relative()
            .w(z(162.))
            .h(z(94.))
            .when_some(choice, |d, choice| {
                d.cursor_pointer().on_click(cx.listener(move |app, _, _, cx| {
                    if choice == VideoBackground::Custom {
                        pick_background(app, cx);
                    } else {
                        choose_video_background(choice);
                        cx.notify();
                    }
                }))
            })
            .child(inner.absolute().inset_0().rounded(z(4.)).overflow_hidden())
            .when(choice == Some(cur), |d| {
                d.child(div().absolute().top(z(-4.)).left(z(-4.)).w(z(170.)).h(z(102.)).rounded(z(4.)).border_2().border_color(c(0x5865F2)))
            })
            .when(badge, |d| d.child(new_badge()))
    };
    let mut tiles: Vec<AnyElement> = Vec::new();
    tiles.push(tile(0, div().bg(c(0x1E1F22)).child(label("deny", t!("sp.vo.bg_none"))), false, cx).into_any_element());
    tiles.push(
        tile(
            1,
            div().bg(c(0x1E1F22)).child(gpui::img(BLUR_IMG).absolute().inset_0().size_full().object_fit(gpui::ObjectFit::Cover)).child(label("blur", t!("sp.vo.bg_blur"))),
            false,
            cx,
        )
        .into_any_element(),
    );
    let custom = div()
        .bg(gpui::linear_gradient(90., gpui::linear_color_stop(c(0x8547C6), 0.), gpui::linear_color_stop(c(0xAB5D8A), 1.)))
        .child(div().absolute().inset_0().bg(c(0x5F606A)).opacity(0.2))
        .child(
            div()
                .absolute()
                .inset_0()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .child(div().h(z(24.)).flex().items_center().child(gpui::svg().path(phoenix_theme::icons::path("image-plus")).size(z(18.)).text_color(gpui::white())))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(z(4.))
                        .child(gpui::svg().path(phoenix_theme::icons::path("nitro")).size(z(14.)).text_color(gpui::white()))
                        .child(div().text_size(z(14.)).line_height(z(18.)).text_color(gpui::white()).child(t!("sp.vo.bg_custom"))),
                ),
        );
    tiles.push(tile(2, custom, true, cx).into_any_element());
    for (k, (name, img, badge)) in PRESETS.iter().enumerate() {
        let i = k + 3;
        let inner = match img {
            Some(u) => div().bg(c(0x1E1F22)).child(gpui::img(*u).size_full().object_fit(gpui::ObjectFit::Cover)),
            None => div()
                .bg(c(0x1E1F22))
                .child(
                    div().absolute().top(z(4.)).right(z(4.)).size(z(16.)).flex().items_center().justify_center().child(
                        gpui::svg().path(phoenix_theme::icons::path("play")).size(z(12.)).text_color(gpui::white()),
                    ),
                )
                .child(div().absolute().inset_0().flex().items_center().justify_center().px(z(4.)).text_size(z(14.)).line_height(z(18.)).text_color(gpui::white()).child(t!(*name))),
        };
        tiles.push(tile(i, inner, *badge, cx).into_any_element());
    }
    div()
        .py(z(10.))
        .flex()
        .flex_col()
        .child(h5(t!("sp.vo.bg")).pb_0())
        .child(div().pt(z(24.)).flex().flex_wrap().gap_x(z(16.)).gap_y(z(15.)).children(tiles))
        .into_any_element()
}

fn pick_background<H: VoicePageHost>(app: &mut H, cx: &mut Context<H>) {
    if !app.backend().has_premium() {
        app.open_nitro_settings(cx);
        return;
    }
    let choice = cx.prompt_for_paths(gpui::PathPromptOptions { files: true, directories: false, multiple: false, prompt: None });
    cx.spawn(async move |app, cx| {
        let Ok(Ok(Some(paths))) = choice.await else { return };
        let Some(path) = paths.into_iter().next() else { return };
        let imported = cx
            .background_executor()
            .spawn(async move { file_types::accepts(&path, &file_types::IMAGES) && background::import_custom(&path).inspect_err(|error| tracing::warn!(%error, "could not import the camera background")).is_ok() })
            .await;
        let _ = app.update(cx, |app, cx| {
            if imported {
                update(|p| p.video_background = VideoBackground::Custom, true);
            } else {
                app.toast(t!("eu.unsupported"), cx);
            }
            cx.notify();
        });
    })
    .detach();
}

pub fn stream_attenuation<H: VoicePageHost>(_: &H, cx: &mut Context<H>) -> AnyElement {
    let p = prefs().lock().clone();
    switch_row(
        "stream-att",
        t!("sp.vo.stream_att"),
        t!("sp.vo.stream_att_d"),
        p.attenuate_others,
        false,
        |p| p.attenuate_others = !p.attenuate_others,
        cx,
    )
    .into_any_element()
}

pub fn stream_strength<H: VoicePageHost>(_: &H, cx: &mut Context<H>) -> AnyElement {
    let p = prefs().lock().clone();
    div()
        .py(z(10.))
        .flex()
        .flex_col()
        .child(h5(t!("sp.vo.stream_att_force")))
        .child(pct_slider("attenuation", p.attenuation, 100, |p, v| p.attenuation = v, cx))
        .into_any_element()
}
