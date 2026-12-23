use gpui::{AnyElement, App, ClickEvent, FontWeight, IntoElement, ParentElement, RenderOnce, SharedString, Styled, Window, div, prelude::*};
use phoenix_model::{Id, Reaction};
use phoenix_theme::{generated::idx, high_contrast, is_light, z};
use phoenix_ui_kit::hover::{EASE, fade_layer_pressed, set_hover};
use phoenix_ui_kit::tag::Tag as _;

use crate::icons::{ChatIcon, icon};
use crate::tk;

type Callback = Box<dyn Fn(&mut Window, &mut App)>;
type HoverCallback = Box<dyn Fn(bool, &mut Window, &mut App)>;

pub fn count_label(n: u32) -> gpui::Div {
    div().text_size(z(16.)).line_height(z(16.)).font_weight(FontWeight::SEMIBOLD).w(z(12. * n.to_string().len() as f32)).text_center()
}

#[derive(IntoElement)]
pub struct AddReaction {
    node_id: Option<String>,
    on_click: Callback,
}

impl AddReaction {
    pub fn new(on_click: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        Self { node_id: None, on_click: Box::new(on_click) }
    }

    pub fn node_id(mut self, id: Option<String>) -> Self {
        self.node_id = id;
        self
    }
}

impl RenderOnce for AddReaction {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let hc = high_contrast();
        let f = self.on_click;
        phoenix_ui_kit::a11y::named(div().id("reaction-add"), gpui::Role::Button, || phoenix_i18n::t!("msg.add_reaction"))
            .py(z(5.))
            .px(z(7.))
            .rounded(z(8.))
            .border_1()
            .border_color(if hc { tk(idx::BORDER_SUBTLE) } else { gpui::transparent_black() })
            .flex()
            .items_center()
            .bg(tk(idx::REACTION_BACKGROUND_DEFAULT))
            .node_opt("button", self.node_id)
            .cursor_pointer()
            .hover(move |s| s.bg(tk(idx::REACTION_BACKGROUND_HOVER)).border_color(tk(if hc { idx::BORDER_STRONG } else { idx::REACTION_BORDER_HOVER })))
            .active(|s| s.bg(tk(idx::REACTION_BACKGROUND_ACTIVE)).border_color(tk(idx::REACTION_BORDER_ACTIVE)))
            .child(icon(ChatIcon::AddReaction, 18., tk(idx::REACTION_TEXT_DEFAULT)))
            .on_click(move |_: &ClickEvent, w, cx| f(w, cx))
    }
}

#[derive(IntoElement)]
pub struct ReactionPill {
    ix: usize,
    node_id: Option<String>,
    reaction: Reaction,
    fade_key: u64,
    label: SharedString,
    probe: gpui::AnyElement,
    tip: Option<gpui::AnyElement>,
    read_only: bool,
    on_hover: HoverCallback,
    on_click: Callback,
}

impl ReactionPill {
    pub fn new(ix: usize, reaction: Reaction, fade_key: u64, label: SharedString, probe: gpui::AnyElement) -> Self {
        Self { ix, node_id: None, reaction, fade_key, label, probe, tip: None, read_only: false, on_hover: Box::new(|_, _, _| {}), on_click: Box::new(|_, _| {}) }
    }

    pub fn node_id(mut self, id: Option<String>) -> Self {
        self.node_id = id;
        self
    }

    pub fn tip(mut self, tip: Option<gpui::AnyElement>) -> Self {
        self.tip = tip;
        self
    }

    pub fn read_only(mut self, on: bool) -> Self {
        self.read_only = on;
        self
    }

    pub fn on_hover(mut self, f: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_hover = Box::new(f);
        self
    }

    pub fn on_click(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_click = Box::new(f);
        self
    }
}

impl RenderOnce for ReactionPill {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let r = self.reaction;
        let fade_key = self.fade_key;
        let hc = high_contrast();
        let label = self.label;
        let (on_hover, on_click) = (self.on_hover, self.on_click);
        div()
            .id(("reaction", self.ix))
            .map(|d| phoenix_ui_kit::a11y::named(d, gpui::Role::Button, move || label))
            .relative()
            .py(z(2.))
            .px(z(6.))
            .rounded(z(8.))
            .flex()
            .items_center()
            .gap(z(6.))
            .border_1()
            .when(r.me, |d| {
                if is_light() {
                    d.bg(tk(idx::BRAND_160)).border_color(tk(idx::BRAND_500))
                } else {
                    d.bg(tk(idx::REACTION_BACKGROUND_REACTED_DEFAULT)).border_color(tk(idx::REACTION_BORDER_REACTED_DEFAULT))
                }
            })
            .when(!r.me, |d| {
                d.child(fade_layer_pressed(
                    fade_key,
                    tk(idx::REACTION_BACKGROUND_DEFAULT),
                    tk(idx::REACTION_BACKGROUND_HOVER),
                    Some(("reaction", tk(idx::REACTION_BACKGROUND_ACTIVE))),
                    100,
                    EASE,
                    8.,
                ))
                .border_color(if hc { tk(idx::BORDER_SUBTLE) } else { gpui::transparent_black() })
                .hover(move |s| s.border_color(tk(if hc { idx::BORDER_STRONG } else { idx::REACTION_BORDER_HOVER })))
            })
            .active(|s| s.bg(tk(idx::REACTION_BACKGROUND_ACTIVE)).border_color(tk(idx::REACTION_BORDER_ACTIVE)))
            .node_opt("reaction", self.node_id)
            .map(|d| if self.read_only { d.cursor_not_allowed() } else { d.cursor_pointer() })
            .group("reaction")
            .child(self.probe)
            .child(div().my(z(2.)).child(phoenix_media::emoji::emoji_element(&r.emoji, 20.)))
            .child(
                count_label(r.count)
                    .text_color(tk(match (r.me, is_light()) {
                        (true, true) => idx::BRAND_560,
                        (true, false) => idx::REACTION_TEXT_REACTED_DEFAULT,
                        _ => idx::TEXT_SUBTLE,
                    }))
                    .group_hover("reaction", |s| s.text_color(tk(idx::REACTION_TEXT_HOVER)))
                    .id("count")
                    .group_active("reaction", |s| s.text_color(tk(idx::REACTION_TEXT_ACTIVE)))
                    .child(SharedString::from(r.count.to_string())),
            )
            .children(self.tip)
            .on_hover(move |on, window, cx| {
                if set_hover(fade_key, *on) {
                    window.refresh();
                    on_hover(*on, window, cx);
                }
            })
            .on_click(move |_: &ClickEvent, window, cx| on_click(window, cx))
    }
}

pub struct BurstPillProps {
    pub channel: Id,
    pub msg: Id,
    pub ix: usize,
    pub reaction: Reaction,
    pub fade_key: u64,
    pub label: SharedString,
    pub probe: gpui::AnyElement,
    pub tip: Option<gpui::AnyElement>,
    pub read_only: bool,
}

pub fn burst_pill(p: BurstPillProps, on_hover: impl Fn(bool, bool, &mut Window, &mut App) + 'static, on_click: impl Fn(&mut Window, &mut App) + 'static) -> AnyElement {
    use crate::burst;
    let BurstPillProps { channel: ch, msg: id, ix, reaction, fade_key, label, probe, tip, read_only } = p;
    let r = &reaction;
    let hc = high_contrast();
    let pal = burst::palette(&r.burst_colors, !is_light());
    let key = burst::Key::new(ch, id, &r.emoji, r.emoji_id);
    if let Some(p) = pal {
        burst::seen(&key, &r.emoji, r.emoji_id, p.accent, r.burst_count);
    }
    let playing = burst::playing(&key);
    let hide = playing.is_some();
    let emoji_el = div()
        .my(z(2.))
        .children(playing.as_ref().map(|(img, at)| burst::overlay(img.clone(), *at, 20.)))
        .child(div().when(hide, |d| d.opacity(0.)).child(phoenix_media::emoji::emoji_element(&r.emoji, 20.)));
    let hovered = phoenix_ui_kit::hover::hovered(fade_key);
    let me_burst = r.me_burst;
    let shake = match playing.as_ref().map(|(_, at)| at.elapsed().as_secs_f32() / 0.5) {
        Some(t) if t < 1. && !phoenix_base::prefs::reduced_motion() => Some(burst::shake_at(t)),
        _ => None,
    };
    let (fill, edge): (gpui::Hsla, gpui::Hsla) = match pal {
        Some(p) => (
            p.background_rgba(p.opacity).into(),
            if me_burst {
                p.background_rgba(1.).into()
            } else if hovered {
                tk(if hc { idx::BORDER_STRONG } else { idx::REACTION_BORDER_HOVER })
            } else if hc {
                tk(idx::BORDER_SUBTLE)
            } else {
                gpui::transparent_black()
            },
        ),
        None if me_burst => (tk(idx::REACTION_BACKGROUND_REACTED_DEFAULT), tk(idx::REACTION_BORDER_REACTED_DEFAULT)),
        None if hovered => (tk(idx::REACTION_BACKGROUND_HOVER), tk(idx::REACTION_BORDER_HOVER)),
        None => (tk(idx::REACTION_BACKGROUND_DEFAULT), gpui::transparent_black()),
    };
    let pill = div()
        .id(("reaction-burst", ix))
        .map(|d| phoenix_ui_kit::a11y::named(d, gpui::Role::Button, move || label))
        .relative()
        .py(z(2.))
        .px(z(6.))
        .rounded(z(8.))
        .flex()
        .items_center()
        .gap(z(6.))
        .border_1()
        .map(|d| if read_only { d.cursor_not_allowed() } else { d.cursor_pointer() })
        .child(probe)
        .children(pal.map(|p| burst::glow(p.accent_rgba(0.35))))
        .map(|d| match shake {
            Some((_, _, deg)) => d.border_color(gpui::transparent_black()).child(burst::tilted(fill, edge, deg)),
            None => d.bg(fill).border_color(edge),
        })
        .node("reaction", move || format!("message-reaction-burst-{}-{ix}", id.0))
        .child(emoji_el)
        .child(
            count_label(r.burst_count)
                .map(|d| match pal {
                    Some(p) => d.text_color(p.accent_rgba(1.)),
                    None => d.text_color(tk(if me_burst { idx::REACTION_TEXT_REACTED_DEFAULT } else { idx::TEXT_SUBTLE })),
                })
                .child(SharedString::from(r.burst_count.to_string())),
        )
        .children(tip)
        .on_hover(move |on, window, cx| {
            let changed = set_hover(fade_key, *on);
            if changed {
                window.refresh();
            }
            on_hover(*on, changed, window, cx);
        })
        .on_click(move |_, window, cx| on_click(window, cx));
    match shake {
        Some((dx, dy, _)) => pill.left(z(dx)).top(z(dy)).into_any_element(),
        None => pill.into_any_element(),
    }
}
