use phoenix_ui_kit::a11y::A11yExt as _;
use std::cell::RefCell;
use std::collections::HashMap;

use gpui::{AnyElement, App, Context, Entity, FontWeight, IntoElement, ParentElement, SharedString, Styled, Subscription, Window, div, prelude::*};
use gpui_component::input::{InputEvent, InputState, Textarea, TextareaState};
use serde_json::Value;

use phoenix_backend::{backend::BackendError, types::home::{NavReply, NavRequest}};
use phoenix_model::{Guild, Id, ImageRef};
use phoenix_modals_ui::{card::input_box_named, host::ModalsHost, server_settings::access, settings_form::radio_group};
use phoenix_theme::{c, generated::{global, idx}, icons, tok, z};
use phoenix_ui_kit::{
    controls::{BtnKind, button},
    modal::{self, Action},
    shadow::shadow_high,
    tooltip,
};

use crate::application::*;

pub trait ApplicationHost: ModalsHost {
    fn application_nav(&mut self, req: NavRequest, cx: &mut Context<Self>, done: impl FnOnce(&mut Self, Result<NavReply, BackendError>, &mut Context<Self>) + 'static);
    fn application_guild_card(&self, guild: Id, members: Option<u64>, icon: Option<SharedString>) -> AnyElement;
    fn application_icon_palette(url: &str) -> Option<Vec<[u8; 3]>>;
    fn application_ensure_palette(url: &str, cx: &mut App);
}

struct Open {
    guild: Id,
    form: Form,
    preview: bool,
    answers: HashMap<usize, Answer>,
    inputs: HashMap<usize, Entity<InputState>>,
    areas: HashMap<usize, Entity<TextareaState>>,
    subs: Vec<Subscription>,
    focused: bool,
    busy: bool,
    error: Option<SharedString>,
}

thread_local! {
    static OPEN: RefCell<Option<Open>> = const { RefCell::new(None) };
}

pub fn open<H: ApplicationHost>(guild: Id, form: Form, preview: bool, cx: &mut Context<H>) {
    OPEN.with(|o| {
        *o.borrow_mut() = Some(Open { guild, form, preview, answers: HashMap::new(), inputs: HashMap::new(), areas: HashMap::new(), subs: Vec::new(), focused: false, busy: false, error: None });
    });
    cx.notify();
}

pub fn open_for_guild<H: ApplicationHost>(app: &mut H, guild: Id, cx: &mut Context<H>) {
    app.application_nav(NavRequest::FetchMemberVerification(guild), cx, move |_, res, cx| {
        if let Ok(NavReply::Json(v)) = res {
            open(guild, parse_form(&v), false, cx);
        }
    });
}

pub fn is_open() -> bool {
    OPEN.with(|o| o.borrow().is_some())
}

pub fn close(cx: &mut gpui::App) {
    OPEN.with(|o| o.borrow_mut().take());
    cx.refresh_windows();
}

pub fn preview_answer(i: usize, a: Answer) {
    OPEN.with(|o| {
        if let Some(o) = o.borrow_mut().as_mut() {
            o.answers.insert(i, a);
        }
    });
}

fn set_answer(i: usize, a: Answer) {
    preview_answer(i, a);
}

fn prepare<H: ApplicationHost>(window: &mut Window, cx: &mut Context<H>) {
    let want: Vec<(usize, Kind)> = OPEN.with(|o| {
        let o = o.borrow();
        let Some(o) = o.as_ref() else { return Vec::new() };
        o.form
            .fields
            .iter()
            .enumerate()
            .filter_map(|(i, f)| match Kind::of(f) {
                Some(k @ Kind::Text) if !o.inputs.contains_key(&i) => Some((i, k)),
                Some(k @ Kind::Paragraph) if !o.areas.contains_key(&i) => Some((i, k)),
                _ => None,
            })
            .collect()
    });
    for (i, k) in want {
        let ph = phoenix_i18n::t!("gs.access.pv_answer_ph");
        if k == Kind::Text {
            let e = cx.new(|cx| InputState::new(window, cx).placeholder(ph));
            let sub = cx.subscribe_in(&e, window, move |_, st, ev: &InputEvent, w, cx| {
                if let InputEvent::Change = ev {
                    let v = st.read(cx).value().to_string();
                    let cut: String = v.replace(['\n', '\r'], " ").chars().take(TEXT_MAX).collect();
                    if cut != v {
                        st.update(cx, |s, cx| s.set_value(cut.clone(), w, cx));
                    }
                    set_answer(i, Answer::Text(cut));
                    cx.notify();
                }
            });
            OPEN.with(|o| {
                if let Some(o) = o.borrow_mut().as_mut() {
                    o.subs.push(sub);
                    o.inputs.insert(i, e);
                }
            });
        } else {
            let e = cx.new(|cx| TextareaState::new(window, cx).auto_grow(3, 50).placeholder(ph));
            let sub = cx.subscribe_in(&e, window, move |_, st, ev: &InputEvent, w, cx| {
                if let InputEvent::Change = ev {
                    let v = st.read(cx).value().to_string();
                    let cut: String = v.chars().take(PARAGRAPH_MAX).collect();
                    if cut != v {
                        st.update(cx, |s, cx| s.set_value(cut.clone(), w, cx));
                    }
                    set_answer(i, Answer::Text(cut));
                    cx.notify();
                }
            });
            OPEN.with(|o| {
                if let Some(o) = o.borrow_mut().as_mut() {
                    o.subs.push(sub);
                    o.areas.insert(i, e);
                }
            });
        }
    }
    let first = OPEN.with(|o| {
        let mut o = o.borrow_mut();
        let o = o.as_mut()?;
        if o.focused || o.preview {
            return None;
        }
        o.focused = true;
        match o.form.fields.first().and_then(Kind::of) {
            Some(Kind::Text) => o.inputs.get(&0).cloned().map(Field::Input),
            Some(Kind::Paragraph) => o.areas.get(&0).cloned().map(Field::Area),
            _ => None,
        }
    });
    match first {
        Some(Field::Input(e)) => e.update(cx, |st, cx| st.focus(window, cx)),
        Some(Field::Area(e)) => e.update(cx, |st, cx| st.focus(window, cx)),
        None => {}
    }
}

enum Field {
    Input(Entity<InputState>),
    Area(Entity<TextareaState>),
}

fn text(t: impl Into<SharedString>, size: f32, line: f32, weight: FontWeight, color: usize) -> gpui::Div {
    div().text_size(z(size)).line_height(z(line)).font_weight(weight).text_color(c(tok(color))).child(t.into())
}

fn field_title(t: SharedString) -> gpui::Div {
    div().mb(z(12.)).overflow_hidden().child(text(t, 16., 20., FontWeight::NORMAL, idx::TEXT_STRONG))
}

fn input_frame(min_h: f32) -> gpui::Div {
    div()
        .relative()
        .min_h(z(min_h))
        .px(z(12.))
        .py(z(10.))
        .rounded(z(8.))
        .border_1()
        .border_color(c(tok(idx::INPUT_BORDER_DEFAULT)))
        .bg(c(tok(idx::INPUT_BACKGROUND_DEFAULT)))
        .text_size(z(16.))
        .line_height(z(20.))
}

fn render_field<H: ApplicationHost>(app: &H, i: usize, f: &Value, answers: &HashMap<usize, Answer>, inputs: &HashMap<usize, Entity<InputState>>, areas: &HashMap<usize, Entity<TextareaState>>, cx: &mut Context<H>) -> AnyElement {
    let label: SharedString = f.get("label").and_then(Value::as_str).unwrap_or_default().to_owned().into();
    let strings = |k: &str| f.get(k).and_then(Value::as_array).map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_owned)).collect::<Vec<_>>()).unwrap_or_default();
    let body: AnyElement = match Kind::of(f) {
        Some(Kind::Terms) => {
            let agree = matches!(answers.get(&i), Some(Answer::Agree(true)));
            let values = strings("values");
            let n = values.len();
            let rows = div().rounded(z(8.)).py(z(10.)).px(z(17.)).bg(c(tok(idx::BACKGROUND_MOD_SUBTLE))).flex().flex_col().children(values.into_iter().enumerate().map(|(k, v)| {
                div()
                    .flex()
                    .items_start()
                    .px(z(4.))
                    .pt(z(if k == 0 { 8. } else { 16. }))
                    .pb(z(if k + 1 == n { 8. } else { 16. }))
                    .when(k + 1 < n, |d| d.border_b_1().border_color(c(tok(idx::BORDER_SUBTLE))))
                    .child(text(format!("{}.", k + 1), 16., 20., FontWeight::NORMAL, idx::TEXT_MUTED).flex_none())
                    .child(div().flex_1().min_w_0().pl(z(12.)).child(app.markdown_md(&v)))
            }));
            let check = div()
                .id(("app-form-agree", i))
                .mt(z(16.))
                .flex()
                .items_center()
                .gap(z(8.))
                .cursor_pointer()
                .a11y_toggle(gpui::Role::CheckBox, agree, || phoenix_i18n::t!("a11y.accept_rules"))
                .on_click(cx.listener(move |_, _, _, cx| {
                    set_answer(i, Answer::Agree(!agree));
                    cx.notify();
                }))
                .child(
                    div()
                        .size(z(24.))
                        .flex_none()
                        .rounded(z(6.))
                        .border_1()
                        .border_color(c(tok(if agree { idx::CONTROL_BRAND_FOREGROUND_NEW } else { idx::INTERACTIVE_TEXT_DEFAULT })))
                        .when(agree, |d| d.bg(c(tok(idx::CONTROL_BRAND_FOREGROUND_NEW))).flex().items_center().justify_center().child(gpui::svg().path(icons::path("check")).size(z(16.)).text_color(gpui::white()))),
                )
                .child(text(phoenix_i18n::t!("gs.access.pv_agree"), 16., 20., FontWeight::NORMAL, idx::TEXT_DEFAULT));
            return div().mt(z(40.)).p(z(1.)).child(field_title(phoenix_i18n::t!("gs.access.pv_rules"))).child(rows).child(check).into_any_element();
        }
        Some(Kind::Paragraph) => match areas.get(&i) {
            Some(e) => {
                let left = PARAGRAPH_MAX.saturating_sub(e.read(cx).value().to_string().chars().count());
                input_frame(88.)
                    .child(Textarea::new(e).aria_label(label.clone()).appearance(false).bordered(false))
                    .child(div().absolute().right(z(10.)).bottom(z(6.)).child(text(left.to_string(), 12., 16., FontWeight::NORMAL, idx::TEXT_MUTED)))
                    .into_any_element()
            }
            None => input_frame(88.).child(text(phoenix_i18n::t!("gs.access.pv_answer_ph"), 16., 20., FontWeight::NORMAL, idx::INPUT_PLACEHOLDER_TEXT_DEFAULT)).into_any_element(),
        },
        Some(Kind::Choice) => {
            let picked = match answers.get(&i) {
                Some(Answer::Choice(k)) => *k,
                _ => usize::MAX,
            };
            let e = cx.entity();
            radio_group(
                "app-form-choice",
                strings("choices").into_iter().map(|o| (SharedString::from(o), None)).collect(),
                picked,
                std::rc::Rc::new(move |k, _, cx| {
                    set_answer(i, Answer::Choice(k));
                    e.update(cx, |_, cx| cx.notify());
                }),
            )
        }
        _ => match inputs.get(&i) {
            Some(e) => input_box_named(e, Some(label.clone())).into_any_element(),
            None => input_frame(40.).child(text(phoenix_i18n::t!("gs.access.pv_answer_ph"), 16., 20., FontWeight::NORMAL, idx::INPUT_PLACEHOLDER_TEXT_DEFAULT)).into_any_element(),
        },
    };
    div().mt(z(40.)).p(z(1.)).child(field_title(label)).child(body).into_any_element()
}

fn guild_card<H: ApplicationHost>(app: &H, guild: Id) -> (AnyElement, gpui::Background) {
    let lower = c(tok(idx::BACKGROUND_BASE_LOWER));
    let lowest = c(tok(idx::BACKGROUND_BASE_LOWEST));
    let g = app.guilds().iter().find(|g| g.id == guild);
    let icon = g.and_then(|g| match &g.icon {
        ImageRef::Url(u) => Some(u.clone()),
        ImageRef::Default(_) => None,
    });
    let members = g.and_then(|g| g.member_count).map(u64::from);
    let palette = icon.as_ref().and_then(|u| H::application_icon_palette(u.as_ref()));
    let (from, to) = access::icon_gradient(palette.as_deref(), lower, lowest);
    (
        app.application_guild_card(guild, members, icon),
        gpui::linear_gradient(315., gpui::linear_color_stop(from, 0.), gpui::linear_color_stop(to, 1.)),
    )
}

fn submit<H: ApplicationHost>(a: &mut H, cx: &mut Context<H>) {
    let Some((guild, body, preview)) = OPEN.with(|o| {
        let mut o = o.borrow_mut();
        let o = o.as_mut()?;
        o.busy = !o.preview;
        o.error = None;
        Some((o.guild, submit_body(&o.form, &o.answers), o.preview))
    }) else {
        return;
    };
    if preview {
        close(cx);
        return;
    }
    a.application_nav(NavRequest::SubmitApplication { guild, body }, cx, |_, res, cx| match res {
        Ok(_) => close(cx),
        Err(e) => {
            OPEN.with(|o| {
                if let Some(o) = o.borrow_mut().as_mut() {
                    o.busy = false;
                    o.error = Some(e.0.into());
                }
            });
            cx.notify();
        }
    });
}

pub fn render<H: ApplicationHost>(app: &H, window: &mut Window, cx: &mut Context<H>) -> Option<AnyElement> {
    if !is_open() {
        return None;
    }
    prepare(window, cx);
    let (guild, form, answers, inputs, areas, busy, error) = OPEN.with(|o| {
        let o = o.borrow();
        let o = o.as_ref()?;
        Some((o.guild, o.form.clone(), o.answers.clone(), o.inputs.clone(), o.areas.clone(), o.busy, o.error.clone()))
    })?;
    let zoom = phoenix_theme::zoom();
    let vw = f32::from(window.viewport_size().width) / zoom;
    let vh = f32::from(window.viewport_size().height) / zoom;
    let manual = has_manual_fields(&form.fields);
    let (bad, bad_terms) = invalid(&form.fields, &answers);
    let disabled = bad || busy;
    let name = app.guilds().iter().find(|g| g.id == guild).map(|g| g.name.clone()).unwrap_or_default();
    let mut content = div()
        .w_full()
        .max_w(z(640.))
        .mb(z(20.))
        .flex()
        .flex_col()
        .child(text(if manual { phoenix_i18n::t!("gs.access.pv_title", guildName = name) } else { phoenix_i18n::t!("gs.access.pv_title_rules") }, 32., 40., FontWeight::MEDIUM, idx::TEXT_STRONG).my(z(8.)))
        .child(text(if manual { phoenix_i18n::t!("gs.access.pv_desc") } else { phoenix_i18n::t!("gs.access.pv_desc_rules") }, 14., 18., FontWeight::NORMAL, idx::TEXT_DEFAULT));
    for (i, f) in form.fields.iter().enumerate() {
        content = content.child(render_field(app, i, f, &answers, &inputs, &areas, cx));
    }
    let tip = (disabled && bad && manual).then(|| if bad_terms { phoenix_i18n::t!("gs.access.pv_need_rules") } else { phoenix_i18n::t!("gs.access.pv_need_answers") });
    let submit_btn = div()
        .id("app-form-submit-wrap")
        .flex_none()
        .ml(z(12.))
        .when_some(tip, |d, t| d.tooltip(tooltip::tip(t)))
        .child(button("app-form-submit", phoenix_i18n::t!("gs.access.pv_submit"), BtnKind::Primary).when(disabled, |b| b.opacity(0.5).cursor_not_allowed()).on_click(cx.listener(move |a, _, _, cx| {
            if !disabled {
                submit(a, cx);
            }
        })));
    let footer = div()
        .w_full()
        .flex_none()
        .flex()
        .flex_row_reverse()
        .items_center()
        .justify_between()
        .gap(z(16.))
        .py(z(8.))
        .child(submit_btn)
        .when_some(error.clone(), |d, e| d.child(text(e, 12., 16., FontWeight::NORMAL, idx::TEXT_FEEDBACK_CRITICAL)))
        .when(error.is_none() && manual, |d| {
            d.child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(z(4.))
                    .child(text(phoenix_i18n::t!("gs.access.pv_footer1"), 12., 16., FontWeight::NORMAL, idx::TEXT_DEFAULT))
                    .child(text(phoenix_i18n::t!("gs.access.pv_footer2"), 12., 16., FontWeight::NORMAL, idx::TEXT_DEFAULT)),
            )
        });
    if let Some(Guild { icon: ImageRef::Url(u), .. }) = app.guilds().iter().find(|g| g.id == guild) {
        H::application_ensure_palette(u.as_ref(), cx);
    }
    let (card, gradient) = guild_card(app, guild);
    let close_action: Action = std::rc::Rc::new(|_, cx| close(cx));
    let close2 = close_action.clone();
    let body = div()
        .relative()
        .w(z(access::modal_width(vw)))
        .min_h(z(400.))
        .max_h(z(vh * 0.95))
        .flex()
        .rounded(z(global::RADIUS_MD))
        .border_1()
        .border_color(c(tok(idx::BORDER_SUBTLE)))
        .bg(c(tok(idx::BACKGROUND_SURFACE_HIGH)))
        .shadow(shadow_high())
        .child(
            div()
                .relative()
                .flex_none()
                .w(gpui::relative(0.33))
                .min_w(z(400.))
                .my(z(8.))
                .mx(z(16.))
                .p(z(12.))
                .rounded(z(8.))
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .child(div().absolute().top_0().left_0().size_full().rounded(z(8.)).opacity(0.33).bg(gradient))
                .child(card),
        )
        .child(
            div().flex_1().min_w_0().flex().flex_col().items_center().child(
                div()
                    .w_full()
                    .max_w(z(720.))
                    .flex_1()
                    .min_h_0()
                    .pt(z(60.))
                    .px(z(24.))
                    .pb(z(36.))
                    .flex()
                    .flex_col()
                    .items_center()
                    .child(div().id("app-form-scroll").w_full().flex_1().min_h_0().overflow_y_scroll().flex().flex_col().items_center().child(content))
                    .child(footer),
            ),
        )
        .child(
            div()
                .id("app-form-close")
                .absolute()
                .top(z(32.))
                .right(z(32.))
                .size(z(24.))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .a11y_button(|| phoenix_i18n::t!("common.close"))
                .on_click(move |_, w, cx| close2(w, cx))
                .child(gpui::svg().path(icons::path("close")).size(z(24.)).text_color(c(tok(idx::INTERACTIVE_TEXT_DEFAULT)))),
        );
    Some(modal::frame("app-form-backdrop", close_action, body))
}
