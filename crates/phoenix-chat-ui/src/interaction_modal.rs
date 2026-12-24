use gpui::{AnyElement, App, Context, Entity, FontWeight, IntoElement, ParentElement, SharedString, Window, div, prelude::*, px};
use gpui_component::input::{Input, InputState, Textarea, TextareaState};
use phoenix_backend::types::commands_state::ModalSpec;
use phoenix_theme::{Palette, c};
use phoenix_ui_kit::message_controls::pill_button;

use crate::components_view::ComponentsHost;

pub enum Field {
    Line(Entity<InputState>),
    Area(Entity<TextareaState>),
}

impl Field {
    pub fn value(&self, cx: &App) -> String {
        match self {
            Field::Line(i) => i.read(cx).value().to_string(),
            Field::Area(i) => i.read(cx).value().to_string(),
        }
    }
}

pub struct ModalView {
    pub spec: ModalSpec,
    pub inputs: Vec<Field>,
    pub sending: bool,
    pub error: Option<SharedString>,
}

pub fn build_modal<H: 'static>(spec: ModalSpec, window: &mut Window, cx: &mut Context<H>) -> ModalView {
    let inputs = spec
        .inputs
        .iter()
        .map(|f| {
            let ph = f.placeholder.clone().unwrap_or_default();
            let val = f.value.clone().unwrap_or_default();
            if f.style == 2 {
                Field::Area(cx.new(|cx| TextareaState::new(window, cx).auto_grow(3, 8).placeholder(ph).default_value(val)))
            } else {
                Field::Line(cx.new(|cx| InputState::new(window, cx).placeholder(ph).default_value(val)))
            }
        })
        .collect::<Vec<_>>();
    if let Some(Field::Line(i)) = inputs.first() {
        i.update(cx, |s, cx| s.focus(window, cx));
    }
    ModalView { spec, inputs, sending: false, error: None }
}

pub fn collect_fields(m: &mut ModalView, cx: &App) -> Option<Vec<(String, String)>> {
    let mut fields = Vec::new();
    for (spec, f) in m.spec.inputs.iter().zip(&m.inputs) {
        let v = f.value(cx);
        if spec.required && v.trim().is_empty() {
            m.error = Some(phoenix_i18n::t!("form.required", label = spec.label));
            return None;
        }
        if let Some(min) = spec.min
            && !v.is_empty()
            && (v.chars().count() as u32) < min
        {
            m.error = Some(phoenix_i18n::t!("form.min_chars", label = spec.label, min = min));
            return None;
        }
        fields.push((spec.custom_id.clone(), v));
    }
    Some(fields)
}

pub fn modal_el<H: ComponentsHost>(app: &H, cx: &mut Context<H>) -> Option<AnyElement> {
    let m = app.interaction_modal()?;
    let close: phoenix_ui_kit::modal::Action = {
        let e = cx.entity();
        std::rc::Rc::new(move |_, cx| {
            e.update(cx, |a, cx| {
                a.close_interaction_modal();
                cx.notify();
            })
        })
    };
    let mut body = div().px(px(16.)).pb(px(16.)).flex().flex_col().gap(px(16.));
    for (spec, f) in m.spec.inputs.iter().zip(&m.inputs) {
        let field = match f {
            Field::Line(i) => Input::new(i).aria_label(spec.label.clone()).appearance(false).bordered(false).into_any_element(),
            Field::Area(i) => Textarea::new(i).aria_label(spec.label.clone()).appearance(false).bordered(false).into_any_element(),
        };
        body = body.child(
            div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(
                    div()
                        .flex()
                        .gap(px(4.))
                        .text_size(px(12.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(c(Palette::TEXT_MUTED))
                        .child(SharedString::from(spec.label.to_uppercase()))
                        .when(spec.required, |d| d.child(div().text_color(c(Palette::RED)).child("*"))),
                )
                .when_some(spec.description.clone(), |d, ds| {
                    d.child(div().text_size(px(14.)).text_color(c(Palette::TEXT_MUTED)).child(ds))
                })
                .child(
                    div()
                        .min_h(px(if spec.style == 2 { 80. } else { 40. }))
                        .px(px(10.))
                        .py(px(8.))
                        .rounded(px(8.))
                        .bg(c(Palette::INPUT_BG))
                        .border_1()
                        .border_color(c(Palette::BG_TERTIARY))
                        .text_size(px(16.))
                        .child(field),
                ),
        );
    }
    if let Some(err) = &m.error {
        body = body.child(div().text_size(px(14.)).text_color(c(Palette::TEXT_CRITICAL)).child(err.clone()));
    }
    let e = cx.entity();
    let close2 = close.clone();
    let card = div()
        .w(px(440.))
        .max_h(px(720.))
        .rounded(px(8.))
        .overflow_hidden()
        .bg(c(Palette::BG_PRIMARY))
        .shadow_lg()
        .flex()
        .flex_col()
        .child(
            div()
                .p(px(16.))
                .flex()
                .flex_col()
                .gap(px(4.))
                .when_some(m.spec.app_name.clone(), |d, n| {
                    d.child(div().text_size(px(12.)).text_color(c(Palette::TEXT_MUTED)).child(n))
                })
                .child(
                    div()
                        .text_size(px(20.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(c(Palette::TEXT_HEADER))
                        .child(SharedString::from(m.spec.title.clone())),
                ),
        )
        .child(div().id("modal-body").flex_1().min_h_0().overflow_y_scroll().child(body))
        .child(
            div()
                .p(px(16.))
                .rounded_b(px(8.))
                .bg(c(Palette::BG_SECONDARY))
                .flex()
                .justify_end()
                .items_center()
                .gap(px(16.))
                .child(
                    div()
                        .id("modal-cancel")
                        .cursor_pointer()
                        .text_size(px(14.))
                        .text_color(c(Palette::TEXT_NORMAL))
                        .hover(|s| s.underline())
                        .on_click(move |_, w, cx| close2(w, cx))
                        .child(phoenix_i18n::t!("common.cancel")),
                )
                .child(
                    pill_button(
                        "modal-submit",
                        if m.sending { phoenix_i18n::t!("form.submitting") } else { phoenix_i18n::t!("form.submit") },
                        true,
                        !m.sending,
                    )
                    .on_click(move |_, _, cx: &mut App| e.update(cx, |a, cx| a.submit_interaction_modal(cx))),
                ),
        );
    Some(phoenix_ui_kit::modal::frame("interaction-modal", close, card))
}
