use std::rc::Rc;

use gpui::{AnyElement, Context, Entity, IntoElement, ParentElement, SharedString, Styled, Window, div, prelude::*};
use gpui_component::input::{InputState, TextareaState};

use phoenix_host::AppHost;
use phoenix_i18n::t;
use phoenix_media::fit;
use phoenix_theme::z;
use phoenix_ui_kit::controls::{BtnKind, button, checkbox_option, radio_option};
use phoenix_ui_kit::tag::Tag as _;

use crate::{
    card::{area_box_named, card, close_action, input_box_named},
    fields::{clamp_insert, field_label, truncate_utf16},
};

pub trait FormHost: AppHost {
    fn with_form(f: &mut dyn FnMut(&mut Form<Self>));
    fn take_form() -> Option<Form<Self>>;
    fn open_form(form: Form<Self>, window: Option<&mut Window>);
}

pub type Submit<H> = Rc<dyn Fn(&mut H, Vec<String>, Option<usize>, &mut Context<H>)>;

pub struct Field {
    pub label: SharedString,
    pub placeholder: SharedString,
    pub initial: String,
    pub input: Option<Entity<InputState>>,
    pub rows: usize,
    pub area: Option<Entity<TextareaState>>,
    pub max_len: Option<usize>,
    pub disabled: bool,
    pub required: bool,
    pub limit: Option<gpui::Subscription>,
}

impl Field {
    pub fn new(label: SharedString, placeholder: SharedString, initial: impl Into<String>) -> Self {
        Self { label, placeholder, initial: initial.into(), input: None, rows: 1, area: None, max_len: None, disabled: false, required: false, limit: None }
    }

    pub fn rows(mut self, rows: usize) -> Self {
        self.rows = rows.max(1);
        self
    }

    pub fn required(mut self) -> Self {
        self.required = true;
        self
    }

    pub fn disabled(mut self) -> Self {
        self.disabled = true;
        self
    }

    pub fn max_len(mut self, utf16_units: usize) -> Self {
        self.max_len = Some(utf16_units);
        self
    }

    pub fn value(&self, cx: &gpui::App) -> String {
        match (&self.area, &self.input) {
            (Some(a), _) => a.read(cx).value().to_string(),
            (None, Some(i)) => i.read(cx).value().to_string(),
            _ => String::new(),
        }
    }
}

pub struct Form<H> {
    pub title: SharedString,
    pub subtitle: Option<SharedString>,
    pub fields: Vec<Field>,
    pub choices: Vec<SharedString>,
    pub choice: Option<usize>,
    pub check: Option<(SharedString, bool)>,
    pub submit: SharedString,
    pub danger: bool,
    pub on_submit: Submit<H>,
    pub preview: Option<(gpui::ImageSource, u32, u32)>,
    pub width: f32,
}

impl<H: 'static> Form<H> {
    pub fn confirm(title: SharedString, body: SharedString, submit: SharedString, danger: bool, on_submit: Submit<H>) -> Self {
        Self { title, subtitle: Some(body), fields: Vec::new(), choices: Vec::new(), choice: None, check: None, submit, danger, on_submit, preview: None, width: 440. }
    }

    pub fn alert(title: SharedString, body: SharedString) -> Self {
        Self::confirm(title, body, t!("common.okay"), false, Rc::new(|_, _, _, _| {}))
    }

    pub fn edit_upload(fields: Vec<Field>, spoiler: bool, preview: Option<(gpui::ImageSource, u32, u32)>, on_submit: Submit<H>) -> Self {
        Self { title: t!("upload.modify"), subtitle: None, fields, choices: Vec::new(), choice: None, check: Some((t!("upload.mark_spoiler"), spoiler)), submit: t!("upload.save"), danger: false, on_submit, preview, width: 480. }
    }
}

pub fn description_field(initial: impl Into<String>) -> Field {
    Field::new(t!("upload.description"), t!("upload.description_ph"), initial).rows(3).max_len(1024)
}

pub fn prepare<H: 'static>(f: &mut Form<H>, window: &mut Window, cx: &mut Context<H>) {
    for fl in f.fields.iter_mut().filter(|fl| fl.rows > 1 && fl.area.is_none()) {
        let (ph, rows) = (fl.placeholder.clone(), fl.rows);
        let val = match fl.max_len {
            Some(max) => truncate_utf16(&fl.initial, max).to_owned(),
            None => fl.initial.clone(),
        };
        let area = cx.new(|cx| TextareaState::new(window, cx).auto_grow(rows, rows).placeholder(ph).default_value(val.clone()));
        if let Some(max) = fl.max_len {
            let last = Rc::new(std::cell::RefCell::new(val));
            fl.limit = Some(cx.subscribe_in(&area, window, move |_, st, ev: &gpui_component::input::InputEvent, window, cx| {
                if !matches!(ev, gpui_component::input::InputEvent::Change) {
                    return;
                }
                let now = st.read(cx).value().to_string();
                let clamped = clamp_insert(&last.borrow(), &now, max);
                match clamped {
                    Some((text, cursor)) => {
                        st.update(cx, |s, cx| {
                            s.set_value(text.clone(), window, cx);
                            s.set_selected_range(cursor..cursor, cx);
                        });
                        *last.borrow_mut() = text;
                    }
                    None => *last.borrow_mut() = now,
                }
            }));
        }
        fl.area = Some(area);
    }
    for (n, fl) in f.fields.iter_mut().enumerate() {
        if fl.rows == 1 && fl.input.is_none() {
            let i = cx.new(|cx| InputState::new(window, cx).placeholder(fl.placeholder.clone()));
            if !fl.initial.is_empty() {
                let v = fl.initial.clone();
                i.update(cx, |s, cx| s.set_value(v, window, cx));
            }
            if n == 0 && !fl.disabled {
                i.update(cx, |s, cx| s.focus(window, cx));
            }
            fl.input = Some(i);
        }
    }
}

fn disabled_input_box(i: &Entity<InputState>, name: SharedString) -> gpui::Div {
    input_box_named(i, Some(name)).opacity(0.5).child(div().absolute().inset_0().cursor(gpui::CursorStyle::OperationNotAllowed).on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())).relative()
}



pub fn label(t: SharedString) -> gpui::Div {
    field_label(t, false)
}

pub fn values<H>(f: &Form<H>, cx: &gpui::App) -> Vec<String> {
    let mut v: Vec<String> = f.fields.iter().map(|fl| fl.value(cx)).collect();
    if let Some((_, on)) = &f.check {
        v.push(if *on { "1" } else { "0" }.to_string());
    }
    v
}

pub fn render<H: FormHost>(f: &Form<H>, cx: &mut Context<H>) -> AnyElement {
    let mut body = div().flex().flex_col().gap(z(16.));
    if let Some((im, iw, ih)) = &f.preview {
        let (w, h) = fit(*iw, *ih, f.width - 80., 150.);
        body = body.child(div().mt(z(8.)).ml(z(16.)).child(gpui::img(im.clone()).w(z(w)).h(z(h)).object_fit(gpui::ObjectFit::Contain)));
    }
    for (n, fl) in f.fields.iter().enumerate() {
        let mut col = div().id(("aform-field", n)).flex().flex_col().child(field_label(fl.label.clone(), fl.required));
        if let Some(a) = &fl.area {
            col = col.child(area_box_named(a, fl.rows, Some(fl.label.clone())));
        } else if let Some(i) = &fl.input {
            col = col.child(if fl.disabled { disabled_input_box(i, fl.label.clone()) } else { input_box_named(i, Some(fl.label.clone())) });
        }
        body = body.child(col);
    }
    for (n, ch) in f.choices.iter().enumerate() {
        let on = f.choice == Some(n);
        body = body.child(radio_option(("aform-choice", n), ch.clone(), on).on_click(cx.listener(move |_, _, _, cx| {
            H::with_form(&mut |f| f.choice = Some(n));
            cx.notify();
        })));
    }
    if let Some((text, on)) = f.check.clone() {
        body = body.child(checkbox_option("aform-check", text, on).on_click(cx.listener(move |_, _, _, cx| {
            H::with_form(&mut |f| {
                if let Some((_, v)) = &mut f.check {
                    *v = !*v;
                }
            });
            cx.notify();
        })));
    }
    let alert = f.fields.is_empty() && f.choices.is_empty() && (f.submit == t!("common.okay") || f.submit == t!("forum.got_it"));
    let footer = div()
        .flex()
        .gap(z(8.))
        .when(!alert, |d| {
            d.child(button("aform-cancel", t!("common.cancel"), BtnKind::Secondary).node("button", || "modal-secondary-btn".into()).on_click({
                let close = close_action(cx);
                move |_, w, cx| close(w, cx)
            }))
        })
        .child(
            button("aform-submit", f.submit.clone(), if f.danger { BtnKind::Critical } else { BtnKind::Primary }).node("button", || "modal-primary-btn".into()).on_click(cx.listener(|a, _, _, cx| {
                if let Some(f) = H::take_form() {
                    let vals = values(&f, cx);
                    (f.on_submit)(a, vals, f.choice, cx);
                }
                cx.notify();
            })),
        );
    card(f.width, f.title.clone(), f.subtitle.clone(), body.into_any_element(), Some(footer.into_any_element()), cx)
}
