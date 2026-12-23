use std::cell::Cell;
use std::ops::Range;

use gpui::{AnyElement, Anchor, App, Div, Entity, EntityId, InteractiveElement, IntoElement, MouseButton, ParentElement, StatefulInteractiveElement, Styled, Window, div, point, prelude::FluentBuilder, px};
use gpui_component::input::TextareaState;
use phoenix_theme::{c, generated::idx, tok, z};

thread_local! {
    static ARMED: Cell<Option<EntityId>> = const { Cell::new(None) };
}

const BTN: f32 = 32.;
const PAD: f32 = 4.;
const DIVIDER: f32 = 9.;
const GAP: f32 = 12.;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mark {
    Bold,
    Italic,
    Underline,
    Strike,
    Quote,
    Code,
    Spoiler,
}

impl Mark {
    const INLINE: [Mark; 4] = [Mark::Bold, Mark::Italic, Mark::Underline, Mark::Strike];
    const BLOCK: [Mark; 3] = [Mark::Quote, Mark::Code, Mark::Spoiler];

    fn syntax(self) -> &'static str {
        match self {
            Self::Bold => "**",
            Self::Italic => "*",
            Self::Underline => "__",
            Self::Strike => "~~",
            Self::Quote => "> ",
            Self::Code => "`",
            Self::Spoiler => "||",
        }
    }

    fn icon(self) -> &'static str {
        match self {
            Self::Bold => "settings/bold",
            Self::Italic => "settings/italic",
            Self::Underline => "settings/underline",
            Self::Strike => "settings/strike",
            Self::Quote => "settings/quote",
            Self::Code => "angle-brackets",
            Self::Spoiler => "settings/eye",
        }
    }

    fn label(self) -> gpui::SharedString {
        phoenix_i18n::t(
            match self {
                Self::Bold => "composer.fmt.bold",
                Self::Italic => "composer.fmt.italic",
                Self::Underline => "composer.fmt.underline",
                Self::Strike => "composer.fmt.strike",
                Self::Quote => "composer.fmt.quote",
                Self::Code => "composer.fmt.code",
                Self::Spoiler => "composer.fmt.spoiler",
            },
            &[],
        )
    }
}

fn arm(target: Option<EntityId>) {
    ARMED.with(|a| a.set(target));
}

fn armed() -> Option<EntityId> {
    ARMED.with(Cell::get)
}

fn disarm(w: &mut Window) {
    if armed().is_some() {
        arm(None);
        w.refresh();
    }
}

pub fn track(el: Div, area: &Entity<TextareaState>) -> Div {
    let id = area.entity_id();
    el.capture_any_mouse_down(|_, _, _| arm(None))
        .capture_any_mouse_up(move |ev, w, _| {
            if ev.button == MouseButton::Left {
                arm(Some(id));
                w.refresh();
            }
        })
        .capture_key_down(|_, w, _| disarm(w))
        .on_mouse_down_out(|_, w, _| disarm(w))
}

fn line_start(text: &str, at: usize) -> usize {
    text[..at].rfind('\n').map_or(0, |i| i + 1)
}

fn wrapped(text: &str, r: &Range<usize>, m: &str) -> bool {
    let inner = &text[r.clone()];
    if inner.len() >= 2 * m.len() && inner.starts_with(m) && inner.ends_with(m) {
        return !(m == "*" && inner.starts_with("**") && !inner.starts_with("***"));
    }
    text[..r.start].ends_with(m) && text[r.end..].starts_with(m) && !(m == "*" && text[..r.start].ends_with("**") && !text[..r.start].ends_with("***"))
}

pub fn active(text: &str, r: &Range<usize>, mark: Mark) -> bool {
    if r.start >= r.end || r.end > text.len() {
        return false;
    }
    if mark == Mark::Quote {
        return text[line_start(text, r.start)..].starts_with("> ");
    }
    wrapped(text, r, mark.syntax())
}

pub fn toggle(text: &str, r: Range<usize>, mark: Mark) -> (String, Range<usize>) {
    let (a, b) = (r.start.min(text.len()), r.end.min(text.len()));
    let m = mark.syntax();
    if mark == Mark::Quote {
        let ls = line_start(text, a);
        if text[ls..].starts_with(m) {
            let out = format!("{}{}", &text[..ls], &text[ls + m.len()..]);
            return (out, a.saturating_sub(m.len()).max(ls)..b - m.len());
        }
        let mut out = String::with_capacity(text.len() + m.len());
        out.push_str(&text[..ls]);
        out.push_str(m);
        out.push_str(&text[ls..]);
        return (out, a + m.len()..b + m.len());
    }
    let inner = &text[a..b];
    if inner.len() >= 2 * m.len() && inner.starts_with(m) && inner.ends_with(m) && wrapped(text, &(a..b), m) {
        let out = format!("{}{}{}", &text[..a], &inner[m.len()..inner.len() - m.len()], &text[b..]);
        return (out, a..b - 2 * m.len());
    }
    if wrapped(text, &(a..b), m) {
        let out = format!("{}{}{}", &text[..a - m.len()], inner, &text[b + m.len()..]);
        return (out, a - m.len()..b - m.len());
    }
    (format!("{}{m}{inner}{m}{}", &text[..a], &text[b..]), a + m.len()..b + m.len())
}

fn apply(area: &Entity<TextareaState>, mark: Mark, window: &mut Window, cx: &mut App) {
    let (text, sel) = {
        let st = area.read(cx);
        (st.value().to_string(), st.selected_range())
    };
    if sel.start >= sel.end || sel.end > text.len() || !text.is_char_boundary(sel.start) || !text.is_char_boundary(sel.end) {
        return;
    }
    let (out, range) = toggle(&text, sel, mark);
    area.update(cx, |s, cx| {
        s.set_value(out, window, cx);
        s.set_selected_range(range, cx);
    });
    arm(Some(area.entity_id()));
    window.refresh();
}

fn width() -> f32 {
    2. * PAD + (Mark::INLINE.len() + Mark::BLOCK.len()) as f32 * BTN + DIVIDER
}

fn button(area: &Entity<TextareaState>, mark: Mark, on: bool) -> AnyElement {
    let area = area.clone();
    let fg = if on { tok(idx::TEXT_BRAND) } else { tok(idx::INTERACTIVE_TEXT_DEFAULT) };
    phoenix_ui_kit::a11y::named(div().id(("composer-format", mark as usize)), gpui::Role::Button, || mark.label())
        .size(z(BTN))
        .flex()
        .items_center()
        .justify_center()
        .rounded(z(4.))
        .cursor_pointer()
        .hover(|s| s.bg(c(tok(idx::BACKGROUND_MOD_SUBTLE))))
        .when(on, |d| d.bg(c(tok(idx::BACKGROUND_MOD_NORMAL))))
        .tooltip(phoenix_ui_kit::tooltip::tip(mark.label()))
        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
            cx.stop_propagation();
            apply(&area, mark, window, cx);
        })
        .child(gpui::svg().path(phoenix_theme::icons::path(mark.icon())).size(z(20.)).text_color(c(fg)))
        .into_any_element()
}

pub fn render(area: &Entity<TextareaState>, focused: bool, cx: &App) -> Option<AnyElement> {
    if armed() != Some(area.entity_id()) || !focused {
        return None;
    }
    let st = area.read(cx);
    let sel = st.selected_range();
    if sel.start >= sel.end {
        return None;
    }
    let text = st.value().to_string();
    let a = st.range_to_bounds(&(sel.start..sel.start))?;
    let b = st.range_to_bounds(&(sel.end..sel.end))?;
    let input_top = st.input_bounds().origin.y;
    let (x0, x1) = if a.origin.x == b.origin.x {
        (a.origin.x, a.origin.x)
    } else {
        (a.origin.x.min(b.origin.x), a.origin.x.max(b.origin.x))
    };
    let center = x0 + (x1 - x0) / 2.;
    let top = input_top.max(a.origin.y.min(b.origin.y));
    let w = width();
    let at = point(center - px(w / 2.), top - px(GAP));
    let mut bar = div()
        .id("composer-format-bar")
        .w(z(w))
        .p(z(PAD))
        .flex()
        .items_center()
        .rounded(z(8.))
        .bg(c(tok(idx::BACKGROUND_SURFACE_HIGHER)))
        .border_1()
        .border_color(c(tok(idx::BORDER_SUBTLE)))
        .shadow_lg()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
    for m in Mark::INLINE {
        bar = bar.child(button(area, m, active(&text, &sel, m)));
    }
    bar = bar.child(div().mx(z(4.)).w(z(1.)).h(z(20.)).bg(c(tok(idx::BORDER_SUBTLE))));
    for m in Mark::BLOCK {
        bar = bar.child(button(area, m, active(&text, &sel, m)));
    }
    let el = gpui::deferred(
        gpui::anchored()
            .position_mode(gpui::AnchoredPositionMode::Window)
            .anchor(Anchor::BottomLeft)
            .snap_to_window_with_margin(z(8.))
            .position(at)
            .child(bar),
    )
    .with_priority(3);
    Some(div().absolute().top_0().left_0().child(el).into_any_element())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wraps_and_unwraps_inline_marks() {
        let (t, r) = toggle("say hello now", 4..9, Mark::Bold);
        assert_eq!(t, "say **hello** now");
        assert_eq!(&t[r.clone()], "hello");
        assert!(active(&t, &r, Mark::Bold));
        assert!(!active(&t, &r, Mark::Italic));
        let (t, r) = toggle(&t, r, Mark::Bold);
        assert_eq!(t, "say hello now");
        assert_eq!(r, 4..9);
        let (t, _) = toggle("**x**", 0..5, Mark::Bold);
        assert_eq!(t, "x");
    }

    #[test]
    fn quote_toggles_the_line_prefix() {
        let (t, r) = toggle("a\nquote me", 4..7, Mark::Quote);
        assert_eq!(t, "a\n> quote me");
        assert!(active(&t, &r, Mark::Quote));
        let (t, r) = toggle(&t, r, Mark::Quote);
        assert_eq!(t, "a\nquote me");
        assert_eq!(r, 4..7);
    }

    #[test]
    fn spoiler_and_code_wrap() {
        assert_eq!(toggle("ab", 0..2, Mark::Spoiler).0, "||ab||");
        assert_eq!(toggle("ab", 0..2, Mark::Code).0, "`ab`");
    }
}
