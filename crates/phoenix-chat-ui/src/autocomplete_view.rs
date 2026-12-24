use gpui::{AnyElement, Context, FontWeight, ParentElement, SharedString, Styled, Window, div, prelude::*};
use phoenix_theme::{generated::idx, z};
use phoenix_ui_kit::tag::Tag as _;

use crate::tk;

thread_local! {
    static SCROLL: gpui::ScrollHandle = gpui::ScrollHandle::new();
    static LAST_SELECTED: std::cell::Cell<Option<(usize, usize)>> = const { std::cell::Cell::new(None) };
}

pub struct Row {
    pub lead: AnyElement,
    pub main: SharedString,
    pub hint: Option<SharedString>,
    pub similar: Option<SharedString>,
    pub small: bool,
    pub sticker: bool,
}

pub type Accept<H> = fn(&mut H, usize, &mut Window, &mut Context<H>);

fn header(text: SharedString) -> gpui::Div {
    div()
        .px(z(8.))
        .py(z(12.))
        .text_size(z(14.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(tk(idx::INTERACTIVE_TEXT_DEFAULT))
        .child(text)
}

fn row<H: 'static>(i: usize, r: Row, selected: bool, accept: Accept<H>, cx: &mut Context<H>) -> AnyElement {
    let Row { lead, main, hint, similar, small, .. } = r;
    div()
        .px(z(8.))
        .child(
            div()
                .id(("ac", i))
                .tag({
                    let label = main.clone();
                    move || {
                        let tag = format!("autocomplete-item-{i}");
                        phoenix_ui_kit::tag::note_text(&tag, &label);
                        tag
                    }
                })
                .when(small, |d| d.px(z(8.)).py(z(4.)))
                .when(!small, |d| d.p(z(8.)))
                .rounded(z(3.))
                .flex()
                .items_center()
                .cursor_pointer()
                .when(selected, |d| d.bg(tk(idx::INTERACTIVE_BACKGROUND_HOVER)))
                .hover(|s| s.bg(tk(idx::INTERACTIVE_BACKGROUND_HOVER)))
                .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(move |a, _, w, cx| accept(a, i, w, cx)))
                .map(|d| {
                    phoenix_ui_kit::a11y::option(d, selected, || match &similar {
                        Some(q) => format!("{main}, {}", phoenix_i18n::t!("ac.similar", q = q.clone())).into(),
                        None => main.clone(),
                    })
                })
                .text_size(z(14.))
                .line_height(z(16.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(tk(idx::INTERACTIVE_TEXT_DEFAULT))
                .child(div().flex_none().mr(z(8.)).child(lead))
                .child(
                    div()
                        .flex_shrink(1.)
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .child(main)
                        .when_some(similar, |d, t| {
                            d.child(div().text_size(z(12.)).line_height(z(16.)).font_weight(FontWeight::NORMAL).child(phoenix_i18n::t!("ac.similar", q = t)))
                        }),
                )
                .when_some(hint, |d, h| d.child(div().flex_1().ml(z(16.)).min_w_0().overflow_hidden().whitespace_nowrap().flex().justify_end().child(h))),
        )
        .into_any_element()
}

pub fn popup<H: 'static>(title: SharedString, query: &str, items: Vec<Row>, selected: usize, max_h: f32, accept: Accept<H>, cx: &mut Context<H>) -> AnyElement {
    let count = items.len();
    let mut rows: Vec<AnyElement> = Vec::new();
    let mut selected_child = 0;
    let mut stickers_started = false;
    for (i, item) in items.into_iter().enumerate() {
        if item.sticker && !stickers_started {
            stickers_started = true;
            if i > 0 {
                rows.push(div().px(z(16.)).py(z(8.)).child(div().h(z(1.)).bg(tk(idx::BORDER_SUBTLE))).into_any_element());
            }
            rows.push(header(phoenix_i18n::t!("ac.stickers", q = query)).into_any_element());
        }
        if i == selected {
            selected_child = rows.len() + 1;
        }
        rows.push(row(i, item, i == selected, accept, cx));
    }
    let key = (count, selected);
    let handle = SCROLL.with(Clone::clone);
    if LAST_SELECTED.with(|l| l.replace(Some(key))) != Some(key) {
        handle.scroll_to_item(selected_child);
    }
    div()
        .tag(|| "autocomplete".into())
        .absolute()
        .left(z(8.))
        .right(z(16.))
        .bottom(gpui::relative(1.))
        .pb(z(8.))
        .child(
            div()
                .rounded(z(5.))
                .bg(tk(idx::BACKGROUND_SURFACE_HIGH))
                .shadow(phoenix_ui_kit::shadow::popout_shadow())
                .occlude()
                .overflow_hidden()
                .child(
                    div()
                        .id("ac-scroller")
                        .map(|d| phoenix_ui_kit::a11y::named(d, gpui::Role::ListBox, || title.clone()))
                        .max_h(z(max_h.max(0.)))
                        .overflow_y_scroll()
                        .track_scroll(&handle)
                        .flex()
                        .flex_col()
                        .pb(z(8.))
                        .child(header(title))
                        .children(rows),
                ),
        )
        .into_any_element()
}
