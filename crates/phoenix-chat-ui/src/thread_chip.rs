use gpui::{AnyElement, App, FontWeight, IntoElement, ParentElement, SharedString, Styled, Window, div, prelude::*};
use phoenix_model::{ImageRef, ThreadRef};
use phoenix_theme::{generated::idx, z};

use crate::tk;

pub fn thread_chip(t: &ThreadRef, system: bool, author_avatar: Option<ImageRef>, on_open: impl Fn(&mut Window, &mut App) + 'static) -> AnyElement {
    let recent = phoenix_model::thread_recent::get(t.id);
    let count = recent.as_ref().map_or(t.message_count, |_| t.message_count.max(1));
    let group = SharedString::from(format!("thread-card-{}", t.id.0));
    let one = if phoenix_i18n::locale() == "fr" { count < 2 } else { count == 1 };
    let cta = if one { phoenix_i18n::t!("thread.one_message_cta", n = count) } else { phoenix_i18n::t!("thread.messages_cta", n = count) };
    let bottom = recent.map(|r| {
        let img = author_avatar.unwrap_or_else(|| r.avatar.clone());
        let now = chrono::Utc::now().timestamp();
        div()
            .mt(z(2.))
            .h(z(18.))
            .flex()
            .items_center()
            .text_size(z(14.))
            .line_height(z(18.))
            .text_color(tk(idx::TEXT_DEFAULT))
            .child(
                div()
                    .flex_initial()
                    .min_w_0()
                    .overflow_hidden()
                    .flex()
                    .items_center()
                    .child(div().mr(z(8.)).child(phoenix_ui_kit::avatar::avatar_ref(img, 16.)))
                    .child(div().flex_none().mr(z(4.)).font_weight(FontWeight::MEDIUM).text_color(tk(idx::TEXT_STRONG)).opacity(0.64).child(r.name.clone()))
                    .child(div().min_w_0().text_ellipsis().whitespace_nowrap().child(SharedString::from(r.content.replace('\n', " ")))),
            )
            .child(div().flex_none().ml(z(8.)).text_color(tk(idx::TEXT_MUTED)).child(phoenix_model::thread_recent::ago(now - r.ts)))
    });
    phoenix_ui_kit::a11y::named(div().id(("thread-chip", t.id.0)), gpui::Role::Button, || t.name.clone())
        .group(group.clone())
        .when(!system, |d| d.mt(z(8.)))
        .max_w(z(480.))
        .p(z(8.))
        .rounded(z(4.))
        .bg(tk(idx::BACKGROUND_SURFACE_HIGH))
        .border_1()
        .border_color(tk(idx::BORDER_SUBTLE))
        .flex()
        .flex_col()
        .cursor_pointer()
        .child(
            div()
                .flex()
                .h(z(18.))
                .text_size(z(14.))
                .line_height(z(18.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(div().min_w_0().mr(z(8.)).text_ellipsis().whitespace_nowrap().text_color(tk(idx::TEXT_STRONG)).child(t.name.clone()))
                .child(div().flex_none().text_color(tk(idx::TEXT_LINK)).group_hover(group, |s| s.underline()).child(cta)),
        )
        .children(bottom)
        .on_click(move |_, w, cx| on_open(w, cx))
        .into_any_element()
}
