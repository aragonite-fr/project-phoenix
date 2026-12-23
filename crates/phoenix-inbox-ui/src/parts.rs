use gpui::{AnyElement, Context, FontWeight, ParentElement, SharedString, Styled, div, prelude::*};
use phoenix_host::AppHost;
use phoenix_ui_kit::tokens::{named, tk};
use phoenix_ui_kit::tag::Tag as _;
use phoenix_model::Id;
use phoenix_theme::{generated::idx, space, z};
use phoenix_ui_kit::shadow::{shadow_high, shadow_medium};

use crate::state::InboxTab;

pub type OnTab<H> = std::rc::Rc<dyn Fn(&mut H, InboxTab, &mut Context<H>)>;

pub fn sm_icon_button(id: impl Into<gpui::ElementId>, glyph: &str) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .size(z(32.))
        .flex_none()
        .rounded(z(8.))
        .border_1()
        .border_color(tk(idx::CONTROL_SECONDARY_BORDER_DEFAULT))
        .bg(tk(idx::CONTROL_SECONDARY_BACKGROUND_DEFAULT))
        .hover(|s| s.bg(tk(idx::CONTROL_SECONDARY_BACKGROUND_HOVER)).border_color(tk(idx::CONTROL_SECONDARY_BORDER_HOVER)))
        .active(|s| s.bg(tk(idx::CONTROL_SECONDARY_BACKGROUND_ACTIVE)).border_color(tk(idx::CONTROL_SECONDARY_BORDER_ACTIVE)))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .child(named(glyph, 16., tk(idx::CONTROL_SECONDARY_TEXT_DEFAULT)))
}

pub fn sm_text_button(id: impl Into<gpui::ElementId>, label: SharedString, primary: bool) -> gpui::Stateful<gpui::Div> {
    phoenix_ui_kit::a11y::named(div().id(id), gpui::Role::Button, || label.clone())
        .h(z(32.))
        .flex_none()
        .px(z(12.))
        .rounded(z(8.))
        .border_1()
        .when(primary, |d| {
            d.bg(tk(idx::CONTROL_PRIMARY_BACKGROUND_DEFAULT))
                .border_color(tk(idx::CONTROL_PRIMARY_BORDER_DEFAULT))
                .text_color(tk(idx::CONTROL_PRIMARY_TEXT_DEFAULT))
                .hover(|s| s.bg(tk(idx::CONTROL_PRIMARY_BACKGROUND_HOVER)).border_color(tk(idx::CONTROL_PRIMARY_BORDER_HOVER)).text_color(tk(idx::CONTROL_PRIMARY_TEXT_HOVER)))
                .active(|s| s.bg(tk(idx::CONTROL_PRIMARY_BACKGROUND_ACTIVE)).border_color(tk(idx::CONTROL_PRIMARY_BORDER_ACTIVE)).text_color(tk(idx::CONTROL_PRIMARY_TEXT_ACTIVE)))
        })
        .when(!primary, |d| {
            d.bg(tk(idx::CONTROL_SECONDARY_BACKGROUND_DEFAULT))
                .border_color(tk(idx::CONTROL_SECONDARY_BORDER_DEFAULT))
                .text_color(tk(idx::CONTROL_SECONDARY_TEXT_DEFAULT))
                .hover(|s| s.bg(tk(idx::CONTROL_SECONDARY_BACKGROUND_HOVER)).border_color(tk(idx::CONTROL_SECONDARY_BORDER_HOVER)).text_color(tk(idx::CONTROL_SECONDARY_TEXT_HOVER)))
                .active(|s| s.bg(tk(idx::CONTROL_SECONDARY_BACKGROUND_ACTIVE)).border_color(tk(idx::CONTROL_SECONDARY_BORDER_ACTIVE)).text_color(tk(idx::CONTROL_SECONDARY_TEXT_ACTIVE)))
        })
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .text_size(z(14.))
        .line_height(z(18.))
        .font_weight(FontWeight::MEDIUM)
        .whitespace_nowrap()
        .child(label)
}

pub const TABS: [(InboxTab, &str, &str); 5] = [
    (InboxTab::Unreads, "inbox-tab-unreads", "inbox.tab_unreads"),
    (InboxTab::Mentions, "inbox-tab-mentions", "inbox.tab_mentions"),
    (InboxTab::Saved, "inbox-tab-saved", "inbox.tab_saved"),
    (InboxTab::Reminders, "inbox-tab-reminders", "inbox.tab_reminders"),
    (InboxTab::Scheduled, "inbox-tab-scheduled", "inbox.tab_scheduled"),
];

pub fn tab_bar<H: AppHost>(sel: InboxTab, on_tab: OnTab<H>, cx: &mut Context<H>) -> AnyElement {
    let mut bar = div()
        .mt(z(16.))
        .mx(z(-16.))
        .flex()
        .border_b_1()
        .border_color(tk(idx::BORDER_SUBTLE))
        .node("tablist", || "inbox-tabs".into());
    for (i, (t, id, key)) in TABS.into_iter().enumerate() {
        let on = t == sel;
        bar = bar.child(
            phoenix_ui_kit::a11y::named(div().id(id), gpui::Role::Tab, || phoenix_i18n::t!(key))
                .when(phoenix_ui_kit::a11y::on(), |d| d.aria_selected(on))
                .debug_selector(move || id.to_owned())
                .flex_1()
                .min_w_0()
                .when(i > 0, |d| d.ml(z(space::xs())))
                .relative()
                .px(z(8.))
                .pb(z(16.))
                .mb(z(-1.))
                .flex()
                .justify_center()
                .when(!on, |d| d.cursor_pointer())
                .text_size(z(14.))
                .line_height(z(20.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(tk(if on { idx::TEXT_BRAND } else { idx::TEXT_SUBTLE }))
                .node(if on { "tab-selected" } else { "tab" }, move || id.to_owned())
                .hover(|s| s.text_color(tk(idx::TEXT_STRONG)))
                .on_click({
                    let on_tab = on_tab.clone();
                    cx.listener(move |a, _, _, cx| on_tab(a, t, cx))
                })
                .child(div().min_w_0().whitespace_nowrap().overflow_hidden().text_ellipsis().child(phoenix_i18n::t!(key)))
                .when(on, |d| {
                    d.child(div().absolute().left_0().right_0().bottom_0().h(z(2.)).rounded_t(z(2.)).bg(tk(idx::TEXT_BRAND)))
                }),
        );
    }
    bar.into_any_element()
}

pub fn caught_up(tip: Option<SharedString>) -> AnyElement {
    div()
        .min_h(z(360.))
        .px(z(16.))
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .node("region", || "inbox-caught-up".into())
        .child(
            div()
                .mb(z(16.))
                .size(z(80.))
                .rounded_full()
                .bg(tk(idx::BACKGROUND_BASE_LOW))
                .flex()
                .items_center()
                .justify_center()
                .child(named("inbox", 36., tk(idx::TEXT_MUTED))),
        )
        .child(
            div()
                .mb(z(8.))
                .text_size(z(24.))
                .line_height(z(32.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(tk(idx::TEXT_STRONG))
                .child(phoenix_i18n::t!("inbox.caught_up")),
        )
        .when_some(tip, |d, tip| {
            d.child(
                div()
                    .text_center()
                    .text_size(z(12.))
                    .line_height(z(16.))
                    .text_color(tk(idx::TEXT_DEFAULT))
                    .child(
                        gpui::StyledText::new(format!("{} {tip}", phoenix_i18n::t!("inbox.protip"))).with_highlights([(
                            0..phoenix_i18n::t!("inbox.protip").len(),
                            gpui::HighlightStyle { color: Some(tk(idx::TEXT_FEEDBACK_POSITIVE)), font_weight: Some(FontWeight::MEDIUM), ..Default::default() },
                        )]),
                    ),
            )
        })
        .into_any_element()
}

pub fn bold_middle(a: SharedString, b: SharedString, c2: SharedString) -> gpui::StyledText {
    let start = a.len();
    let end = start + b.len();
    gpui::StyledText::new(format!("{a}{b}{c2}"))
        .with_highlights([(start..end, gpui::HighlightStyle { font_weight: Some(FontWeight::SEMIBOLD), ..Default::default() })])
}

pub fn demo_menu_row(glyph: &str, label: SharedString, hi: bool) -> gpui::Div {
    div()
        .px(z(8.))
        .py(z(6.))
        .rounded(z(4.))
        .flex()
        .items_center()
        .gap(z(8.))
        .when(hi, |d| d.bg(tk(idx::BACKGROUND_MOD_NORMAL)))
        .child(named(glyph, 16., tk(if hi { idx::INTERACTIVE_TEXT_ACTIVE } else { idx::INTERACTIVE_TEXT_DEFAULT })))
        .child(div().text_size(z(14.)).line_height(z(18.)).font_weight(FontWeight::MEDIUM).text_color(tk(idx::TEXT_DEFAULT)).child(label))
}

pub fn demo_menu(rows: Vec<gpui::Div>) -> gpui::Div {
    div()
        .p(z(4.))
        .rounded(z(8.))
        .border_1()
        .border_color(tk(idx::BORDER_SUBTLE))
        .bg(tk(idx::BACKGROUND_SURFACE_HIGHEST))
        .shadow(shadow_high())
        .flex()
        .flex_col()
        .children(rows)
}

pub fn wumpus_demo(hi_second: bool, time: SharedString) -> AnyElement {
    let line = |t: SharedString| {
        div().pl(z(80.)).pr(z(30.)).py(z(2.)).text_size(z(16.)).line_height(z(22.)).text_color(tk(idx::TEXT_DEFAULT)).whitespace_nowrap().overflow_hidden().child(t)
    };
    div()
        .relative()
        .my(z(16.))
        .py(z(8.))
        .w_full()
        .rounded(z(12.))
        .border_1()
        .border_color(tk(idx::BORDER_NORMAL))
        .bg(tk(idx::BACKGROUND_BASE_LOWEST))
        .child(
            div()
                .relative()
                .pl(z(80.))
                .pr(z(30.))
                .py(z(2.))
                .child(div().absolute().left(z(20.)).top(z(4.)).child(phoenix_ui_kit::avatar::avatar(None, 40.)))
                .child(
                    div()
                        .flex()
                        .items_baseline()
                        .child(div().mr(z(4.)).text_size(z(16.)).line_height(z(22.)).font_weight(FontWeight::MEDIUM).text_color(tk(idx::TEXT_STRONG)).child("Wumpus"))
                        .child(div().ml(z(4.)).text_size(z(12.)).font_weight(FontWeight::MEDIUM).text_color(tk(idx::CHAT_TEXT_MUTED)).child(time)),
                )
                .child(div().text_size(z(16.)).line_height(z(22.)).text_color(tk(idx::TEXT_DEFAULT)).whitespace_nowrap().overflow_hidden().child(phoenix_i18n::t!("inbox.demo_1"))),
        )
        .child(line(phoenix_i18n::t!("inbox.demo_2")))
        .child(line(phoenix_i18n::t!("inbox.demo_3")))
        .child(
            div().absolute().left(z(300.)).top(z(49.)).child(demo_menu(vec![
                demo_menu_row("inbox/bookmark", phoenix_i18n::t!("inbox.demo_save"), !hi_second),
                demo_menu_row("inbox/clock", phoenix_i18n::t!("inbox.demo_remind"), hi_second),
            ])),
        )
        .into_any_element()
}

pub fn upsell(glyph: &str, title: SharedString, body: gpui::StyledText, demo: AnyElement) -> AnyElement {
    div()
        .h(z(480.))
        .p(z(16.))
        .flex()
        .flex_col()
        .justify_center()
        .items_center()
        .child(
            div().mb(z(24.)).w(z(140.)).h(z(93.)).flex().items_center().justify_center().child(named(glyph, 72., tk(idx::TEXT_BRAND))),
        )
        .child(
            div()
                .mb(z(8.))
                .text_center()
                .text_size(z(24.))
                .line_height(z(32.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(tk(idx::TEXT_DEFAULT))
                .child(title),
        )
        .child(
            div()
                .mb(z(16.))
                .w_full()
                .text_center()
                .text_size(z(14.))
                .line_height(z(18.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(tk(idx::TEXT_SUBTLE))
                .child(body),
        )
        .child(demo)
        .into_any_element()
}

pub fn scheduled_demo() -> AnyElement {
    div()
        .mt(z(16.))
        .w_full()
        .flex()
        .flex_col()
        .child(div().ml(z(12.)).mb(z(-5.)).flex().child(demo_menu(vec![
            demo_menu_row("chat/upload", phoenix_i18n::t!("inbox.demo_upload"), false),
            demo_menu_row("inbox/schedule", phoenix_i18n::t!("inbox.demo_schedule"), true),
        ])))
        .child(
            div()
                .px(z(12.))
                .py(z(8.))
                .rounded(z(8.))
                .border_1()
                .border_color(tk(idx::BORDER_SUBTLE))
                .bg(tk(idx::BACKGROUND_BASE_LOWEST))
                .flex()
                .items_center()
                .gap(z(8.))
                .child(div().size(z(24.)).rounded(z(8.)).bg(tk(idx::BACKGROUND_MOD_STRONG)).flex().items_center().justify_center().child(named("plus", 16., tk(idx::INTERACTIVE_TEXT_ACTIVE))))
                .child(div().text_size(z(14.)).line_height(z(18.)).text_color(tk(idx::TEXT_MUTED)).child(phoenix_i18n::t!("inbox.demo_placeholder"))),
        )
        .into_any_element()
}

pub const STUCK_GAP: f32 = 8.;

#[derive(Clone, Copy, Default)]
pub struct Stick {
    pub shift: gpui::Pixels,
    pub top: gpui::Pixels,
    pub bottom: gpui::Pixels,
}

pub fn stick_at(card_top: gpui::Pixels, card_h: gpui::Pixels, head_h: gpui::Pixels, edge: gpui::Pixels, radius: gpui::Pixels) -> Stick {
    let inner = (radius - edge).max(gpui::px(0.));
    let max = (card_h - edge - edge - head_h).max(gpui::px(0.));
    let shift = (-(card_top + edge)).clamp(gpui::px(0.), max);
    Stick { shift, top: (inner - shift).max(gpui::px(0.)), bottom: (inner - (max - shift)).max(gpui::px(0.)) }
}

pub fn sticky_head(head: gpui::Stateful<gpui::Div>, s: Stick) -> gpui::Stateful<gpui::Div> {
    head.flex_none().relative().top(s.shift).block_mouse_except_scroll()
}

pub fn inbox_box() -> gpui::Div {
    div()
        .flex_none()
        .mb(z(16.))
        .rounded(z(12.))
        .border_1()
        .border_color(tk(idx::BORDER_SUBTLE))
        .bg(tk(idx::BACKGROUND_SURFACE_HIGHER))
        .overflow_hidden()
        .flex()
        .flex_col()
}

pub fn unread_jump_button(id: Id) -> gpui::Stateful<gpui::Div> {
    phoenix_ui_kit::a11y::named(div().id(("inbox-unread-jump", id.0)), gpui::Role::Button, || phoenix_i18n::t!("inbox.jump"))
        .group("inbox-unread-jump")
        .flex()
        .items_center()
        .py(z(4.))
        .px(z(8.))
        .rounded(z(4.))
        .border_1()
        .border_color(tk(idx::BORDER_SUBTLE))
        .bg(tk(idx::BACKGROUND_SURFACE_HIGH))
        .shadow(shadow_medium())
        .hover(|s| s.bg(tk(idx::BACKGROUND_SURFACE_HIGHER)))
        .cursor_pointer()
        .child(
            div()
                .id(("inbox-unread-jump-text", id.0))
                .text_size(z(12.))
                .line_height(z(16.))
                .font_weight(FontWeight::MEDIUM)
                .whitespace_nowrap()
                .text_color(tk(idx::TEXT_DEFAULT))
                .group_hover("inbox-unread-jump", |s| s.text_color(tk(idx::INTERACTIVE_TEXT_HOVER)))
                .group_active("inbox-unread-jump", |s| s.text_color(tk(idx::INTERACTIVE_TEXT_ACTIVE)))
                .child(phoenix_i18n::t!("inbox.jump")),
        )
}

pub fn day_divider(label: SharedString) -> gpui::Div {
    div()
        .mx(z(16.))
        .mt(z(8.))
        .h(z(1.))
        .flex_none()
        .bg(tk(idx::BORDER_SUBTLE))
        .flex()
        .justify_center()
        .items_center()
        .child(
            div()
                .flex_none()
                .bg(tk(idx::BACKGROUND_BASE_LOWER))
                .rounded(z(8.))
                .mt(z(-1.))
                .px(z(4.))
                .py(z(2.))
                .text_size(z(12.))
                .line_height(z(13.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(tk(idx::TEXT_MUTED))
                .child(label),
        )
}

pub const fn hdr_right(buttons_after: f32) -> f32 {
    8. + 248. + buttons_after * 42.
}

pub const HDR_RIGHT_THREADS: f32 = hdr_right(3.) + 10.;

pub fn loading_spinner(empty: bool) -> AnyElement {
    phoenix_ui_kit::spinner::centered(if empty { 120. } else { 32. })
}

pub fn inbox_scroll_frames(spec: &str) -> Vec<f32> {
    let mut it = spec.split(':').filter_map(|v| v.trim().parse::<f32>().ok());
    let (Some(a), Some(b), Some(step)) = (it.next(), it.next(), it.next()) else { return Vec::new() };
    if step <= 0. {
        return Vec::new();
    }
    (0..).map(|i| a + step * i as f32).take_while(|y| *y <= b).collect()
}

#[cfg(test)]
mod tests {
    use super::{inbox_scroll_frames, stick_at};

    #[test]
    fn channel_head_sticks_then_leaves_with_its_card() {
        use gpui::px;
        let (head, edge, r) = (px(60.67), px(0.67), px(12.));
        let at = |top: f32, h: f32| stick_at(px(top), px(h), head, edge, r);
        let rest = at(16., 634.72);
        assert_eq!(rest.shift, px(0.));
        assert_eq!(rest.top, px(11.33));
        let stuck = at(-184., 634.72);
        assert!((stuck.shift - px(183.33)).abs() < px(0.01));
        assert_eq!(stuck.top, px(0.));
        let pushed = at(-584., 634.72);
        assert!((pushed.shift + px(-584.) + edge - px(-10.61)).abs() < px(0.02));
        assert_eq!(pushed.bottom, px(11.33));
        let collapsed = at(-30., 62.);
        assert_eq!(collapsed.shift, px(0.));
    }

    #[test]
    fn scroll_frame_ranges() {
        assert_eq!(inbox_scroll_frames("0:30:10"), vec![0., 10., 20., 30.]);
        assert!(inbox_scroll_frames("0:30:0").is_empty());
        assert!(inbox_scroll_frames("oops").is_empty());
    }
}
