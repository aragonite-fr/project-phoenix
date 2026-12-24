use phoenix_ui_kit::a11y::A11yExt as _;
use gpui::{AnyElement, Context, Div, ElementId, InteractiveElement, IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled, div, prelude::FluentBuilder};
use phoenix_theme::{c, generated::idx, tok, z};
use phoenix_ui_kit::controls;

use crate::host::SettingsHost;

fn eid(s: impl Into<String>) -> ElementId {
    ElementId::Name(SharedString::from(s.into()))
}

#[allow(clippy::too_many_arguments)]
pub fn dropdown<H: SettingsHost>(
    app: &H,
    id: &'static str,
    title: SharedString,
    opts: Vec<SharedString>,
    cur: usize,
    width: f32,
    on_pick: impl Fn(&mut H, usize, &mut Context<H>) + Clone + 'static,
    cx: &mut Context<H>,
) -> AnyElement {
    let field = controls::select_field(eid(format!("sel-{id}")), title.clone(), opts.get(cur).cloned().unwrap_or_default());
    dropdown_with(app, id, title, field, opts, cur, z(width).into(), false, on_pick, cx)
}

#[allow(clippy::too_many_arguments)]
pub fn dropdown_with<H: SettingsHost>(
    app: &H,
    id: &'static str,
    title: SharedString,
    field: gpui::Stateful<Div>,
    opts: Vec<SharedString>,
    cur: usize,
    width: gpui::Length,
    open_above: bool,
    on_pick: impl Fn(&mut H, usize, &mut Context<H>) + Clone + 'static,
    cx: &mut Context<H>,
) -> AnyElement {
    let open = app.settings().is_some_and(|s| s.open_select == Some(id));
    let current: SharedString = opts.get(cur).cloned().unwrap_or_else(|| phoenix_i18n::t!("a11y.choose_option"));
    let field = field
        .w_full()
        .when(open, |d| {
            d.relative().child(
                div().absolute().top(z(-1.)).bottom(z(-1.)).left(z(-1.)).right(z(-1.)).rounded(z(8.)).border_2().border_color(c(tok(idx::INPUT_BORDER_ACTIVE))),
            )
        })
        .a11y_combo(|| phoenix_ui_kit::a11y::titled(&title, &current), || current.clone())
        .on_click(cx.listener(move |a, _, _, cx| {
            if let Some(s) = a.settings_mut() {
                s.open_select = if s.open_select == Some(id) { None } else { Some(id) };
            }
            cx.notify();
        }));
    let mut wrap = div().relative().w(width).max_w_full().child(field);
    if open {
        let list = div()
            .id(eid(format!("sel-{id}-list")))
            .absolute()
            .when_else(open_above, |d| d.bottom(z(44.)), |d| d.top(z(44.)))
            .left_0()
            .w_full()
            .max_h(z(320.))
            .overflow_y_scroll()
            .p(z(4.))
            .rounded(z(8.))
            .border_1()
            .border_color(c(tok(idx::BORDER_SUBTLE)))
            .bg(c(tok(idx::BACKGROUND_SURFACE_HIGHER)))
            .shadow(vec![gpui::BoxShadow { color: gpui::hsla(0., 0., 0., 0.16), offset: gpui::point(z(0.), z(2.)), blur_radius: z(8.), spread_radius: z(0.), inset: false }])
            .occlude()
            .children(opts.into_iter().enumerate().map(|(i, o)| {
                let f = on_pick.clone();
                div()
                    .id(eid(format!("sel-{id}-{i}")))
                    .a11y_selected(gpui::Role::ListBoxOption, i == cur, || o.clone())
                    .h(z(40.))
                    .pl(z(8.))
                    .pr(z(4.))
                    .gap(z(4.))
                    .rounded(z(4.))
                    .flex()
                    .items_center()
                    .justify_between()
                    .cursor_pointer()
                    .hover(|s| s.bg(c(tok(idx::BACKGROUND_MOD_NORMAL))))
                    .on_click(cx.listener(move |a, _, _, cx| f(a, i, cx)))
                    .child(div().text_size(z(16.)).line_height(z(20.)).text_color(c(tok(idx::TEXT_STRONG))).child(o))
                    .when(i == cur, |d| {
                        d.child(gpui::svg().path(phoenix_theme::icons::path("check")).size(z(20.)).flex_none().text_color(c(tok(idx::TEXT_STRONG))))
                    })
            }));
        wrap = wrap.child(gpui::deferred(list).with_priority(2));
    }
    wrap.into_any_element()
}
