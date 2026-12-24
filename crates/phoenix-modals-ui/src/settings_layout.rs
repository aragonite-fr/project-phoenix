use phoenix_ui_kit::a11y::A11yExt as _;
use std::rc::Rc;

use gpui::{AnyElement, Context, FontWeight, IntoElement, ParentElement, SharedString, Styled, Window, div, prelude::*};

use phoenix_theme::{c, generated::idx, tok, z};
use phoenix_ui_kit::tag::Tag as _;

use crate::host::ModalsHost;

pub type Pick<H> = Rc<dyn Fn(usize, &mut H, &mut Context<H>)>;

thread_local!(static SHOWN_PAGE: std::cell::RefCell<std::collections::HashMap<&'static str, usize>> = std::cell::RefCell::new(std::collections::HashMap::new()));

pub enum SideItem {
    Header(SharedString),
    ChannelHeader { icon: &'static str, name: SharedString, category: Option<SharedString> },
    Item { label: SharedString, index: usize, danger: bool, icon: Option<&'static str>, external: bool },
    Separator,
}

#[allow(clippy::too_many_arguments)]
fn side_item<H: ModalsHost>(n: usize, label: SharedString, index: usize, danger: bool, icon: Option<&'static str>, external: bool, on: bool, pick: Pick<H>, cx: &mut Context<H>) -> AnyElement {
    let fg = if danger {
        idx::TEXT_FEEDBACK_CRITICAL
    } else if on {
        idx::TEXT_STRONG
    } else {
        idx::TEXT_SUBTLE
    };
    let hover_fg = if danger { idx::TEXT_FEEDBACK_CRITICAL } else { idx::TEXT_STRONG };
    let (hover_bg, active_bg) = if danger {
        (idx::BACKGROUND_FEEDBACK_MOD_CRITICAL, idx::BACKGROUND_FEEDBACK_MOD_CRITICAL)
    } else if on {
        (idx::BACKGROUND_MOD_STRONG, idx::BACKGROUND_MOD_STRONG)
    } else {
        (idx::BACKGROUND_MOD_SUBTLE, idx::BACKGROUND_MOD_STRONG)
    };
    div()
        .id(("settings-side", n))
        .group(SharedString::from(format!("settings-side-{n}")))
        .flex_none()
        .h(z(40.))
        .mb(z(4.))
        .p(z(10.))
        .rounded(z(8.))
        .flex()
        .items_center()
        .gap(z(10.))
        .overflow_hidden()
        .text_size(z(16.))
        .line_height(z(20.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(c(tok(fg)))
        .when(!on, |d| d.cursor_pointer())
        .when(on, |d| d.bg(c(tok(idx::BACKGROUND_MOD_STRONG))))
        .hover(move |s| s.bg(c(tok(hover_bg))).text_color(c(tok(hover_fg))))
        .active(move |s| {
            let s = s.bg(c(tok(active_bg)));
            if danger { s.text_color(c(tok(idx::WHITE))) } else { s }
        })
        .a11y_selected(gpui::Role::Tab, on, || label.clone())
        .on_click(cx.listener(move |a, _, _, cx| {
            pick(index, a, cx);
            cx.notify();
        }))
        .children(icon.map(|i| {
            gpui::svg()
                .path(phoenix_theme::icons::path(i))
                .flex_none()
                .size(z(20.))
                .text_color(c(tok(fg)))
                .group_hover(SharedString::from(format!("settings-side-{n}")), move |s| s.text_color(c(tok(hover_fg))))
        }))
        .child(div().flex_1().min_w_0().truncate().child(label))
        .when(external, |d| d.child(gpui::svg().path(phoenix_theme::icons::path("viewer/open")).flex_none().size(z(16.)).text_color(c(tok(fg)))))
        .into_any_element()
}

fn side_header(icon: Option<&'static str>, name: SharedString, category: Option<SharedString>) -> AnyElement {
    div()
        .flex_none()
        .pt(z(10.))
        .px(z(10.))
        .pb(z(8.))
        .overflow_hidden()
        .child(
            div()
                .w_full()
                .overflow_hidden()
                .flex()
                .items_baseline()
                .min_w_0()
                .text_size(z(14.))
                .line_height(z(18.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(c(tok(idx::TEXT_MUTED)))
                .children(icon.map(|i| gpui::svg().path(phoenix_theme::icons::path(i)).flex_none().self_center().mr(z(4.)).size(z(12.)).text_color(c(tok(idx::TEXT_MUTED)))))
                .child(div().flex_shrink(1.).min_w_0().truncate().child(name))
                .children(category.map(|cat| {
                    div()
                        .ml(z(4.))
                        .flex_shrink(1.)
                        .min_w_0()
                        .truncate()
                        .text_size(z(12.))
                        .line_height(z(16.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(c(tok(idx::TEXT_DEFAULT)))
                        .child(cat)
                })),
        )
        .into_any_element()
}

pub fn close_tools<H: ModalsHost>(cx: &mut Context<H>) -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .items_center()
        .group("settings-close")
        .child(
            div()
                .id("settings-close")
                .flex_none()
                .size(z(36.))
                .rounded_full()
                .border_2()
                .border_color(c(tok(idx::INTERACTIVE_TEXT_DEFAULT)))
                .text_color(c(tok(idx::INTERACTIVE_TEXT_DEFAULT)))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|s| s.bg(c(tok(idx::INTERACTIVE_BACKGROUND_HOVER))).border_color(c(tok(idx::INTERACTIVE_TEXT_HOVER))).text_color(c(tok(idx::INTERACTIVE_TEXT_HOVER))))
                .active(|s| s.bg(c(tok(idx::INTERACTIVE_BACKGROUND_ACTIVE))).border_color(c(tok(idx::INTERACTIVE_TEXT_ACTIVE))).text_color(c(tok(idx::INTERACTIVE_TEXT_ACTIVE))))
                .a11y_button(|| phoenix_i18n::t!("common.close"))
                .on_click(cx.listener(|h, _, _, cx| {
                    if !phoenix_ui_kit::unsaved::block() {
                        h.close_modal(cx);
                    }
                    cx.notify();
                }))
                .child(gpui::svg().path(phoenix_theme::icons::path("close-small")).size(z(18.)).text_color(c(tok(idx::INTERACTIVE_TEXT_DEFAULT))).group_hover("settings-close", |s| s.text_color(c(tok(idx::INTERACTIVE_TEXT_HOVER))))),
        )
        .child(
            div()
                .mt(z(6.))
                .text_size(z(12.))
                .line_height(z(16.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(c(tok(idx::INTERACTIVE_TEXT_DEFAULT)))
                .group_hover("settings-close", |s| s.text_color(c(tok(idx::INTERACTIVE_TEXT_HOVER))))
                .child("ESC"),
        )
}

pub fn page_title(t: SharedString) -> gpui::Div {
    div().text_size(z(20.)).line_height(z(24.)).font_weight(FontWeight::MEDIUM).text_color(c(tok(idx::TEXT_STRONG))).child(t)
}

#[allow(clippy::too_many_arguments)]
pub fn overlay<H: ModalsHost>(id: &'static str, side_items: Vec<SideItem>, selected: usize, pick: Pick<H>, title: SharedString, content: AnyElement, notice: Option<AnyElement>, cx: &mut Context<H>) -> AnyElement {
    overlay_ex(id, side_items, selected, pick, title, content, notice, false, None, false, cx)
}

#[allow(clippy::too_many_arguments)]
pub fn overlay_fixed<H: ModalsHost>(id: &'static str, side_items: Vec<SideItem>, selected: usize, pick: Pick<H>, content: AnyElement, notice: Option<AnyElement>, cx: &mut Context<H>) -> AnyElement {
    overlay_ex(id, side_items, selected, pick, SharedString::default(), content, notice, true, None, true, cx)
}

#[allow(clippy::too_many_arguments)]
pub fn overlay_with<H: ModalsHost>(id: &'static str, side_items: Vec<SideItem>, selected: usize, pick: Pick<H>, title: SharedString, content: AnyElement, notice: Option<AnyElement>, extra: Option<AnyElement>, cx: &mut Context<H>) -> AnyElement {
    overlay_ex(id, side_items, selected, pick, title, content, notice, false, extra, false, cx)
}

#[allow(clippy::too_many_arguments)]
pub fn overlay_wide<H: ModalsHost>(id: &'static str, side_items: Vec<SideItem>, selected: usize, pick: Pick<H>, content: AnyElement, notice: Option<AnyElement>, cx: &mut Context<H>) -> AnyElement {
    overlay_ex(id, side_items, selected, pick, SharedString::default(), content, notice, true, None, false, cx)
}

#[allow(clippy::too_many_arguments)]
fn overlay_ex<H: ModalsHost>(
    id: &'static str,
    side_items: Vec<SideItem>,
    selected: usize,
    pick: Pick<H>,
    title: SharedString,
    content: AnyElement,
    notice: Option<AnyElement>,
    wide: bool,
    extra: Option<AnyElement>,
    fixed: bool,
    cx: &mut Context<H>,
) -> AnyElement {
    let pick = guarded_pick(pick);
    if SHOWN_PAGE.with_borrow_mut(|m| m.insert(id, selected) != Some(selected)) && !fixed {
        phoenix_ui_kit::scrollbar::handle_n(id, 1).set_offset(gpui::point(gpui::px(0.), gpui::px(0.)));
    }
    phoenix_ui_kit::unsaved::end();
    let notice = notice.or_else(leaving_bar);
    let mut side = div().flex_1().min_w_0().overflow_hidden().flex().flex_col();
    for (n, it) in side_items.into_iter().enumerate() {
        side = side.child(match it {
            SideItem::Header(h) => side_header(None, h, None),
            SideItem::ChannelHeader { icon, name, category } => side_header(Some(icon), name, category),
            SideItem::Separator => div().flex_none().mx(z(10.)).my(z(8.)).h(z(1.)).bg(c(tok(idx::BORDER_SUBTLE))).into_any_element(),
            SideItem::Item { label, index, danger, icon, external } => side_item(n, label, index, danger, icon, external, index == selected, pick.clone(), cx),
        });
    }
    let narrow = is_narrow(phoenix_ui_kit::viewport::viewport_w_css());
    let column = |body: Option<AnyElement>| {
        div()
            .when(!narrow, |d| d.flex_grow(1.).flex_shrink(1.).min_w(z(460.)).when(!wide, |d| d.max_w(z(740.))))
            .when(narrow, |d| d.flex_none().w_full())
            .when_some(body, |d, b| if wide { d.child(b) } else { d.pt(z(60.)).px(z(40.)).pb(z(80.)).child(b) })
    };
    let body = if fixed {
        content
    } else {
        div().flex().flex_col().gap(z(24.)).when(!title.is_empty(), |d| d.child(page_title(title))).child(content).into_any_element()
    };
    let scroller = if fixed {
        div().id(SharedString::from(format!("{id}-scroll"))).size_full().flex().child(div().h_full().flex_1().min_w_0().child(body))
    } else {
        div()
            .id(SharedString::from(format!("{id}-scroll")))
            .size_full()
            .flex()
            .items_start()
            .overflow_y_scroll()
            .track_scroll(&phoenix_ui_kit::scrollbar::handle_n(id, 1))
            .when(narrow, |d| d.pr(z(16.)))
            .child(column(Some(body)))
            .when(!narrow, |d| d.child(div().flex_none().w(z(36.)).mr(z(21.))))
    };
    let tools = if narrow {
        div().absolute().top_0().right(z(16.)).w(z(36.)).pt(z(60.)).child(close_tools(cx))
    } else {
        div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .flex()
            .items_start()
            .child(column(None))
            .child(div().flex_none().w(z(36.)).mr(z(21.)).pt(z(60.)).child(close_tools(cx)))
    };
    let content_region = div()
        .id(SharedString::from(format!("{id}-main")))
        .relative()
        .flex_grow(1.)
        .flex_shrink(1.)
        .flex_basis(if narrow { gpui::Length::from(gpui::relative(0.7)) } else { gpui::Length::from(z(800.)) })
        .min_w_0()
        .h_full()
        .bg(c(tok(idx::BACKGROUND_BASE_LOW)))
        .child(scroller)
        .child(tools)
        .when(!fixed, |d| d.children(phoenix_ui_kit::scrollbar::bar_for_n(id, 1, phoenix_ui_kit::scrollbar::Bar::Auto)))
        .children(notice.map(|n| div().absolute().bottom_0().left_0().right(z(71.)).max_w(z(740.)).px(z(20.)).pb(z(20.)).child(n)));
    let sidebar_region = phoenix_ui_kit::scrollbar::host(phoenix_ui_kit::scrollbar::Bar::ThinFade)
        .flex_grow(1.)
        .when(!narrow, |d| d.flex_shrink_0().flex_basis(z(264.)))
        .when(narrow, |d| d.flex_shrink(1.).flex_basis(gpui::relative(0.3)).min_w_0())
        .h_full()
        .bg(c(tok(idx::BACKGROUND_BASE_LOWEST)))
        .child(
            div()
                .id(SharedString::from(format!("{id}-side")))
                .size_full()
                .flex()
                .justify_end()
                .items_start()
                .pr(z(8.))
                .overflow_y_scroll()
                .track_scroll(&phoenix_ui_kit::scrollbar::handle_n(id, 2))
                .child(div().flex_none().when(narrow, |d| d.w_full()).when(!narrow, |d| d.w(z(264.))).py(z(60.)).pl(z(20.)).pr(z(6.)).flex().child(side)),
        )
        .children(phoenix_ui_kit::scrollbar::bar_for_n(id, 2, phoenix_ui_kit::scrollbar::Bar::ThinFade));
    phoenix_media::lru::deferred_full(phoenix_ui_kit::popout_motion::layer(
        id,
        div()
            .id(id)
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .occlude()
            .flex()
            .bg(c(tok(idx::BACKGROUND_BASE_LOWEST)))
            .child(sidebar_region)
            .child(content_region)
            .children(extra),
    ))
    .with_priority(20)
    .into_any_element()
}

pub fn is_narrow(viewport_css: f32) -> bool {
    viewport_css > 0. && viewport_css < 780.
}

pub type Act<H> = Rc<dyn Fn(&mut H, &mut Window, &mut Context<H>)>;

pub fn unsaved_bar<H: ModalsHost>(reset: Act<H>, save: Act<H>, cx: &mut Context<H>) -> AnyElement {
    unsaved_bar_with(BarText::default(), reset, Some(save), cx)
}

#[derive(Default)]
pub struct BarText {
    pub message: Option<SharedString>,
    pub error: Option<SharedString>,
    pub save: Option<SharedString>,
    pub save_disabled: bool,
}

pub fn unsaved_bar_with<H: ModalsHost>(text: BarText, reset: Act<H>, save: Option<Act<H>>, cx: &mut Context<H>) -> AnyElement {
    let critical = text.error.is_some();
    let message = text.error.or(text.message).unwrap_or_else(|| phoenix_i18n::t!("admin.unsaved"));
    phoenix_ui_kit::unsaved::mark(message.clone());
    let save_label = text.save.unwrap_or_else(|| phoenix_i18n::t!("admin.save_changes"));
    let save_disabled = text.save_disabled;
    type Click = Rc<dyn Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App)>;
    let on_reset: Click = Rc::new(cx.listener(move |a, _, w, cx| {
        reset(a, w, cx);
        cx.notify();
    }));
    let on_save: Option<Click> = save.map(|save| {
        Rc::new(cx.listener(move |a, _, w, cx| {
            save(a, w, cx);
            cx.notify();
        })) as Click
    });
    let paint: phoenix_ui_kit::unsaved::Paint = Rc::new(move |p| {
        let on_reset = on_reset.clone();
        bar_frame(message.clone(), p)
            .child(
                div()
                    .flex_none()
                    .flex()
                    .justify_end()
                    .gap(z(10.))
                    .child(reset_link().id("unsaved-reset").cursor_pointer().hover(|s| s.underline()).a11y_button(|| phoenix_i18n::t!("admin.reset")).on_click(move |e, w, cx| on_reset(e, w, cx)))
                    .children(on_save.clone().map(|on_save| {
                        save_button(save_label.clone())
                            .id("unsaved-save")
                            .a11y_button(|| save_label.clone())
                            .cursor_pointer()
                            .hover(|s| s.bg(c(tok(idx::CONTROL_CONNECTED_BACKGROUND_HOVER))))
                            .active(|s| s.bg(c(tok(idx::CONTROL_CONNECTED_BACKGROUND_ACTIVE))))
                            .when(save_disabled, |d| d.opacity(0.5).cursor_not_allowed())
                            .when(!save_disabled, |d| d.on_click(move |e, w, cx| on_save(e, w, cx)))
                    })),
            )
            .into_any_element()
    });
    phoenix_ui_kit::unsaved::animate(paint, critical)
}

fn bar_frame(message: SharedString, p: phoenix_ui_kit::unsaved::Palette) -> gpui::Div {
    div()
        .pt(z(10.))
        .pb(z(10.))
        .pl(z(16.))
        .pr(z(10.))
        .rounded(z(8.))
        .border_1()
        .border_color(p.border)
        .overflow_hidden()
        .bg(p.bg)
        .shadow(vec![gpui::BoxShadow { color: gpui::hsla(0., 0., 0., 0.2), offset: gpui::point(z(0.), z(2.)), blur_radius: z(10.), spread_radius: z(0.), inset: false }])
        .flex()
        .items_center()
        .justify_between()
        .child(div().flex_shrink(1.).min_w_0().truncate().text_size(z(16.)).line_height(z(20.)).font_weight(FontWeight::MEDIUM).text_color(p.text).child(message))
}

fn reset_link() -> gpui::Div {
    div().h(z(32.)).flex().items_center().text_size(z(14.)).line_height(z(18.)).font_weight(FontWeight::MEDIUM).text_color(c(tok(idx::BRAND_360))).child(phoenix_i18n::t!("admin.reset"))
}

fn save_button(label: SharedString) -> gpui::Div {
    div()
        .h(z(32.))
        .px(z(12.))
        .rounded(z(8.))
        .border_1()
        .border_color(c(tok(idx::CONTROL_CONNECTED_BORDER_DEFAULT)))
        .bg(c(tok(idx::CONTROL_CONNECTED_BACKGROUND_DEFAULT)))
        .flex()
        .items_center()
        .text_size(z(14.))
        .line_height(z(18.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(c(tok(idx::WHITE)))
        .child(label)
}

fn leaving_bar() -> Option<AnyElement> {
    phoenix_ui_kit::unsaved::ghost(|message, p| bar_frame(message, p).child(div().flex_none().flex().justify_end().gap(z(10.)).child(reset_link()).child(save_button(phoenix_i18n::t!("admin.save_changes")))).into_any_element())
}

pub fn guarded_pick<H: ModalsHost>(pick: Pick<H>) -> Pick<H> {
    Rc::new(move |i, a, cx| {
        if phoenix_ui_kit::unsaved::block() {
            cx.notify();
            return;
        }
        pick(i, a, cx)
    })
}

pub fn eyebrow(t: SharedString) -> gpui::Div {
    div().pb(z(8.)).text_size(z(12.)).line_height(z(16.)).font_weight(FontWeight::BOLD).text_color(c(tok(idx::TEXT_SUBTLE))).child(t.to_uppercase())
}

pub fn divider() -> gpui::Div {
    div().my(z(20.)).h(z(1.)).bg(c(tok(idx::BORDER_SUBTLE))).node_opt("separator", phoenix_ui_kit::tag::seq("settings-separator"))
}

pub fn link_btn(id: impl Into<gpui::ElementId>, t: SharedString, danger: bool) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id.into())
        .px(z(8.))
        .py(z(4.))
        .rounded(z(4.))
        .text_size(z(14.))
        .font_weight(FontWeight::MEDIUM)
        .cursor_pointer()
        .text_color(c(tok(if danger { idx::TEXT_FEEDBACK_CRITICAL } else { idx::TEXT_LINK })))
        .hover(|s| s.bg(c(tok(idx::BACKGROUND_MOD_SUBTLE))))
        .map(|d| {
            d.a11y_button(|| t.clone()).child(t)
        })
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_split_layout_starts_below_780_css_px() {
        assert!(super::is_narrow(779.));
        assert!(super::is_narrow(640.));
        assert!(!super::is_narrow(780.));
        assert!(!super::is_narrow(1280.));
        assert!(!super::is_narrow(0.));
    }
}
