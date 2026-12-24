use phoenix_ui_kit::a11y::A11yExt as _;
use gpui::{App, ClickEvent, FontWeight, IntoElement, ParentElement, SharedString, Styled, Window, div, prelude::*, svg};
use phoenix_i18n::t;
use phoenix_theme::{Palette, c, ca, icons, z};

use crate::join::VerificationGate;

type Handler = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

fn noop() -> Handler {
    Box::new(|_, _, _| {})
}

#[derive(IntoElement)]
pub struct NsfwGate {
    on_nope: Handler,
    on_continue: Handler,
    spoiler: Option<(SharedString, Option<SharedString>)>,
}

impl Default for NsfwGate {
    fn default() -> Self {
        Self::new()
    }
}

impl NsfwGate {
    pub fn new() -> Self {
        Self { on_nope: noop(), on_continue: noop(), spoiler: None }
    }

    pub fn spoiler(title: SharedString, topic: Option<SharedString>) -> Self {
        Self { spoiler: Some((title, topic)), ..Self::new() }
    }

    pub fn on_nope(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_nope = Box::new(f);
        self
    }

    pub fn on_continue(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_continue = Box::new(f);
        self
    }
}

impl RenderOnce for NsfwGate {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let (nope, go) = (self.on_nope, self.on_continue);
        let spoiler = self.spoiler.is_some();
        let (title, topic) = self.spoiler.unwrap_or_else(|| (t!("join_flow.nsfw_title"), None));
        let (desc, nope_label, go_label) = if spoiler {
            (t!("spoiler_gate.desc"), t!("spoiler_gate.back"), t!("spoiler_gate.continue"))
        } else {
            (t!("join_flow.nsfw_desc"), t!("join_flow.nsfw_nope"), t!("join_flow.nsfw_continue"))
        };
        let accent = if spoiler { c(Palette::BLURPLE) } else { c(Palette::RED) };
        div()
            .id(if spoiler { "spoiler-channel-gate" } else { "nsfw-age-gate" })
            .absolute()
            .inset_0()
            .occlude()
            .bg(c(Palette::BG_PRIMARY))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .p(z(24.))
            .child(
                div()
                    .w(z(420.))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(z(12.))
                    .child(
                        div()
                            .size(z(56.))
                            .rounded_full()
                            .bg(accent.opacity(0.15))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(svg().path(icons::path(if spoiler { "settings/eye" } else { "warning" })).size(z(28.)).text_color(accent)),
                    )
                    .child(
                        div()
                            .text_size(z(22.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(c(Palette::TEXT_HEADER))
                            .text_center()
                            .child(title),
                    )
                    .children(topic.map(|t| div().text_size(z(14.)).text_color(c(Palette::TEXT_MUTED)).text_center().line_clamp(3).child(t)))
                    .child(
                        div()
                            .text_size(z(14.))
                            .text_color(c(Palette::TEXT_MUTED))
                            .text_center()
                            .child(desc),
                    )
                    .child(
                        div()
                            .mt(z(8.))
                            .flex()
                            .items_center()
                            .gap(z(12.))
                            .child(
                                div()
                                    .id("nsfw-nope")
                                    .h(z(38.))
                                    .px(z(20.))
                                    .rounded(z(4.))
                                    .bg(c(Palette::BG_SECONDARY))
                                    .text_color(c(Palette::TEXT_HEADER))
                                    .text_size(z(14.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .flex()
                                    .items_center()
                                    .cursor_pointer()
                                    .hover(|s| s.bg(c(Palette::BG_MOD_HOVER)))
                                    .a11y_button(|| nope_label.clone())
                                    .on_click(move |e, w, cx| nope(e, w, cx))
                                    .child(nope_label),
                            )
                            .child(
                                div()
                                    .id("nsfw-continue")
                                    .h(z(38.))
                                    .px(z(20.))
                                    .rounded(z(4.))
                                    .bg(accent)
                                    .text_color(gpui::white())
                                    .text_size(z(14.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .flex()
                                    .items_center()
                                    .cursor_pointer()
                                    .hover(|s| s.opacity(0.88))
                                    .a11y_button(|| go_label.clone())
                                    .on_click(move |e, w, cx| go(e, w, cx))
                                    .child(go_label),
                            ),
                    ),
            )
    }
}

pub fn verification_message(gate: VerificationGate) -> Option<SharedString> {
    Some(match gate {
        VerificationGate::Email => t!("join_flow.verify_email"),
        VerificationGate::Wait5Min => t!("join_flow.verify_5m"),
        VerificationGate::Wait10Min => t!("join_flow.verify_10m"),
        VerificationGate::Phone => t!("join_flow.verify_phone"),
        VerificationGate::None => return None,
    })
}

#[derive(IntoElement)]
pub struct VerificationBanner {
    pub message: SharedString,
}

impl RenderOnce for VerificationBanner {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        div()
            .id("verification-level-banner")
            .flex_none()
            .px(z(16.))
            .py(z(8.))
            .bg(c(Palette::BG_SECONDARY))
            .border_b_1()
            .border_color(ca(0xFFFFFF14))
            .flex()
            .items_center()
            .gap(z(8.))
            .child(svg().path(icons::path("warning")).size(z(16.)).text_color(c(Palette::YELLOW)))
            .child(div().text_size(z(13.)).text_color(c(Palette::TEXT_NORMAL)).child(self.message))
    }
}

pub struct LurkerProps {
    pub guild_name: SharedString,
    pub pending: bool,
    pub left: f32,
    pub height: f32,
}

#[derive(IntoElement)]
pub struct LurkerBanner {
    props: LurkerProps,
    on_back: Handler,
    on_join: Handler,
}

impl LurkerBanner {
    pub fn new(props: LurkerProps) -> Self {
        Self { props, on_back: noop(), on_join: noop() }
    }

    pub fn on_back(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_back = Box::new(f);
        self
    }

    pub fn on_join(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_join = Box::new(f);
        self
    }
}

impl RenderOnce for LurkerBanner {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let p = self.props;
        let pending = p.pending;
        let (back, join) = (self.on_back, self.on_join);
        let button = |id: &'static str| {
            div().id(id).flex_none().px(z(10.)).py(z(3.)).rounded(z(6.))
                .border_1().border_color(gpui::white()).text_size(z(13.)).font_weight(FontWeight::SEMIBOLD)
                .when(pending, |d| d.opacity(0.6))
                .when(!pending, |d| d.cursor_pointer().hover(|s| s.bg(ca(0xFFFFFF26))))
        };
        div()
            .id("lurker-preview-banner")
            .absolute()
            .top_0()
            .left(z(p.left))
            .right_0()
            .h(z(p.height))
            .rounded_tl(z(8.))
            .px(z(10.))
            .bg(c(Palette::BLURPLE))
            .text_color(gpui::white())
            .flex()
            .items_center()
            .gap(z(12.))
            .child(button("lurker-back-btn").on_click(move |e, w, cx| back(e, w, cx)).child(t!("join_flow.preview_back")))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_center()
                    .text_size(z(14.))
                    .font_weight(FontWeight::MEDIUM)
                    .child(t!("join_flow.preview_banner")),
            )
            .child(
                button("lurker-join-btn")
                    .on_click(move |e, w, cx| join(e, w, cx))
                    .child(t!("join_flow.preview_join", name = p.guild_name)),
            )
    }
}
