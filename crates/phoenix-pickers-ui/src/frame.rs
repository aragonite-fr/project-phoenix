use gpui::{AnyElement, App, Context, FontWeight, IntoElement, ParentElement, Pixels, SharedString, Styled, Window, div, prelude::*, px};
use phoenix_theme::generated::idx;
use phoenix_ui_kit::tag::Tag as _;

use crate::{
    host::PickerHost,
    parts::{search_box, tk},
    state::{EmojiTarget, Pickers, Tab, placeholder},
};

pub const PICKER_W: f32 = 498.;
pub const PICKER_H: f32 = 486.;
pub const PICKER_H_NO_TABS: f32 = 440.;

thread_local! {
    static STATUS_ANCHOR: std::cell::Cell<Option<gpui::Bounds<Pixels>>> = const { std::cell::Cell::new(None) };
    static EMBED_ANCHOR: std::cell::Cell<Option<gpui::Bounds<Pixels>>> = const { std::cell::Cell::new(None) };
}

pub fn is_open(cx: &App) -> bool {
    cx.try_global::<Pickers>().is_some_and(|p| p.open.is_some())
}

pub fn open_tab(cx: &App) -> Option<(Tab, EmojiTarget)> {
    cx.try_global::<Pickers>()?.open.as_ref().map(|o| (o.tab, o.target))
}

pub fn query(cx: &App) -> String {
    cx.global::<Pickers>().open.as_ref().map(|o| o.input.read(cx).value().to_string()).unwrap_or_default()
}

pub fn cacheable(t: EmojiTarget) -> bool {
    matches!(t, EmojiTarget::Composer | EmojiTarget::Edit | EmojiTarget::Reaction { .. })
}

pub fn detach<T: Send + 'static>(fut: phoenix_backend::backend::BoxFuture<T>, cx: &mut App) {
    cx.background_spawn(async move {
        let _ = fut.await;
    })
    .detach();
}

pub fn switch_tab<H: PickerHost>(app: &mut H, tab: Tab, window: &mut Window, cx: &mut Context<H>) {
    let Some(op) = cx.global_mut::<Pickers>().open.as_mut() else { return };
    op.tab = tab;
    op.selected = 0;
    op.hovered = None;
    op.tone_open = false;
    let input = op.input.clone();
    input.update(cx, |s, cx| {
        s.set_value("", window, cx);
        s.set_placeholder(placeholder(tab, false, false), window, cx);
        s.focus(window, cx);
    });
    crate::control::ensure_tab_data(app, tab, cx);
    cx.notify();
}

pub fn picker_key<H: PickerHost>(app: &mut H, key: &str, shift: bool, window: &mut Window, cx: &mut Context<H>) -> bool {
    if key == "escape" {
        crate::control::close(app, window, cx);
        return true;
    }
    let Some(op) = cx.global_mut::<Pickers>().open.as_mut() else { return false };
    if op.tab != Tab::Emoji {
        return false;
    }
    let n = op.grid.items.len();
    if n == 0 {
        return false;
    }
    let next = match key {
        "left" => op.selected.saturating_sub(1),
        "right" => (op.selected + 1).min(n - 1),
        "up" => op.grid.vertical(op.selected, false),
        "down" => op.grid.vertical(op.selected, true),
        "enter" => {
            pick_selected(app, shift, window, cx);
            return true;
        }
        _ => return false,
    };
    op.selected = next;
    op.hovered = None;
    if let Some(row) = op.grid.row_of(next) {
        op.list.scroll_to_reveal_item(row);
    }
    cx.notify();
    true
}

pub fn pick_selected<H: PickerHost>(app: &mut H, keep_open: bool, window: &mut Window, cx: &mut Context<H>) {
    let Some(op) = cx.global::<Pickers>().open.as_ref() else { return };
    if op.tab != Tab::Emoji {
        return;
    }
    if let Some(item) = op.grid.items.get(op.selected).cloned() {
        crate::control::pick(app, item, keep_open, window, cx);
    }
}

pub fn embed_anchor_probe() -> impl IntoElement {
    gpui::canvas(
        |b, window, _| {
            if EMBED_ANCHOR.with(|a| a.replace(Some(b))) != Some(b) {
                window.refresh();
            }
        },
        |_, _, _, _| {},
    )
    .absolute()
    .inset_0()
}

pub fn status_anchor_probe() -> impl IntoElement {
    gpui::canvas(|b, _, _| STATUS_ANCHOR.with(|a| a.set(Some(b))), |_, _, _, _| {}).absolute().inset_0()
}

pub fn status_picker_origin(button: gpui::Bounds<Pixels>, vw: f32, vh: f32, ph: f32) -> (f32, f32) {
    let before = f32::from(button.origin.x) - PICKER_W - 8.;
    let after = f32::from(button.origin.x + button.size.width) + 8.;
    let x = (if before >= 8. || after + PICKER_W + 8. > vw { before } else { after }).clamp(8., (vw - PICKER_W - 8.).max(8.));
    let y = f32::from(button.origin.y).clamp(8., (vh - ph - 8.).max(8.));
    (x, y)
}

fn picker_height(ph: f32, top: f32, vh: f32) -> f32 {
    ph.min(vh - top - 8.).max(PICKER_MIN_H)
}

const PICKER_MIN_H: f32 = 200.;

pub fn render_picker<H: PickerHost>(app: &H, window: &mut Window, cx: &mut Context<H>) -> Option<AnyElement> {
    let op = cx.global::<Pickers>().open.as_ref()?;
    let (tab, target, anchor, input, burst) = (op.tab, op.target, op.anchor, op.input.clone(), op.burst);
    let has_tabs = matches!(target, EmojiTarget::Composer);
    let ph = if has_tabs { PICKER_H } else { PICKER_H_NO_TABS };
    let vp = window.viewport_size();
    let (vw, vh) = (f32::from(vp.width), f32::from(vp.height));
    let status_anchor = (target == EmojiTarget::Status).then(|| STATUS_ANCHOR.with(|a| a.get())).flatten();
    let embed = (target == EmojiTarget::RoleIcon).then(|| EMBED_ANCHOR.with(|a| a.get())).flatten();
    let (left, top) = match (embed.or(status_anchor), anchor) {
        (Some(b), _) if embed.is_some() => (f32::from(b.origin.x), f32::from(b.origin.y)),
        (Some(b), _) => status_picker_origin(b, vw, vh, ph),
        (None, Some(p)) => {
            let x = (f32::from(p.x) - PICKER_W - 8.).clamp(8., (vw - PICKER_W - 8.).max(8.));
            let y = (f32::from(p.y) - 40.).clamp(8., (vh - ph - 8.).max(8.));
            (x, y)
        }
        (None, None) => {
            let right = 34. + app.picker_side_width();
            ((vw - right - PICKER_W).max(8.), (vh - 75. - ph).max(8.))
        }
    };
    let ph = if embed.is_some() { ph } else { picker_height(ph, top, vh) };
    let nav = has_tabs.then(|| {
        div()
            .flex_none()
            .h(px(30.))
            .px(px(16.))
            .flex()
            .gap(px(8.))
            .node("tablist", || "picker-tabs".into())
            .id("picker-tabs")
            .map(|d| phoenix_ui_kit::a11y::role(d, gpui::Role::TabList))
            .child(tab_button(phoenix_i18n::t!("picker.gifs"), Tab::Gif, tab, cx))
            .child(tab_button(phoenix_i18n::t!("picker.stickers"), Tab::Sticker, tab, cx))
            .child(tab_button(phoenix_i18n::t!("picker.emoji"), Tab::Emoji, tab, cx))
    });
    let mut header = div()
        .flex_none()
        .px(px(16.))
        .pb(px(12.))
        .border_b_1()
        .border_color(tk(idx::BORDER_SUBTLE))
        .flex()
        .items_center()
        .gap(px(12.))
        .child(search_box(&input, placeholder(tab, matches!(target, EmojiTarget::Reaction { .. }), burst)));
    if tab == Tab::Emoji {
        if matches!(target, EmojiTarget::Reaction { .. }) {
            header = header.child(crate::emoji_view::burst_toggle(app, burst, top > 120., window, cx));
        }
        header = header.child(crate::grid::tone_button(cx));
        if has_tabs {
            header = header.child(add_emoji_button());
        }
    }
    let body = match tab {
        Tab::Emoji => crate::emoji_view::render_body(cx),
        Tab::Gif => crate::control::gif_body(cx),
        Tab::Sticker => crate::sticker_view::render_body(app, cx),
    };
    Some(
        div()
            .id("picker-layer")
            .absolute()
            .inset_0()
            .occlude()
            .on_mouse_down(gpui::MouseButton::Left, cx.listener(|a, _, w, cx| crate::control::close(a, w, cx)))
            .child(
                div()
                    .id("picker")
                    .absolute()
                    .left(px(left))
                    .top(px(top))
                    .w(px(PICKER_W))
                    .h(px(ph))
                    .rounded(px(8.))
                    .bg(tk(idx::BACKGROUND_SURFACE_HIGH))
                    .border_1()
                    .border_color(tk(if nav.is_none() && phoenix_theme::high_contrast() {
                        idx::BORDER_NORMAL
                    } else {
                        idx::BORDER_SUBTLE
                    }))
                    .shadow(vec![gpui::BoxShadow {
                        color: gpui::hsla(0., 0., 0., 0.24),
                        offset: gpui::point(px(0.), px(12.)),
                        blur_radius: px(24.),
                        spread_radius: px(0.),
                        inset: false,
                    }])
                    .when(burst, |d| {
                        d.shadow(vec![
                            gpui::BoxShadow { color: tk(idx::BACKGROUND_BRAND), offset: gpui::point(px(0.), px(0.)), blur_radius: px(0.), spread_radius: px(2.), inset: false },
                            gpui::BoxShadow { color: tk(idx::BACKGROUND_BRAND).opacity(0.5), offset: gpui::point(px(0.), px(0.)), blur_radius: px(100.), spread_radius: px(0.), inset: false },
                        ])
                    })
                    .when(embed.is_some(), |d| d.rounded(px(0.)).border_0().shadow(Vec::new()).bg(tk(idx::BACKGROUND_BASE_LOWER)))
                    .overflow_hidden()
                    .pt(px(16.))
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .node("dialog", || "expression-picker".into())
                    .map(|d| {
                        phoenix_ui_kit::a11y::named(d, gpui::Role::Dialog, || match tab {
                            Tab::Gif => phoenix_i18n::t!("picker.gifs"),
                            Tab::Sticker => phoenix_i18n::t!("picker.stickers"),
                            Tab::Emoji => phoenix_i18n::t!("picker.emoji"),
                        })
                    })
                    .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .children(nav)
                    .child(
                        div()
                            .flex_1()
                            .min_h_0()
                            .flex()
                            .flex_col()
                            .child(header)
                            .child(div().flex_1().min_h_0().flex().child(body)),
                    ),
            )
            .into_any_element(),
    )
}

fn add_emoji_button() -> impl IntoElement {
    div()
        .id("picker-add-emoji")
        .flex_none()
        .h(px(40.))
        .px(px(15.))
        .rounded(px(8.))
        .bg(tk(idx::CONTROL_SECONDARY_BACKGROUND_DEFAULT))
        .border_1()
        .border_color(tk(idx::CONTROL_SECONDARY_BORDER_DEFAULT))
        .hover(|s| s.bg(tk(idx::CONTROL_SECONDARY_BACKGROUND_HOVER)))
        .cursor_pointer()
        .flex()
        .items_center()
        .text_size(px(16.))
        .line_height(px(20.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(tk(idx::TEXT_STRONG))
        .child(phoenix_i18n::t!("picker.add_emoji"))
        .map(|d| phoenix_ui_kit::a11y::named(d, gpui::Role::Button, || phoenix_i18n::t!("picker.add_emoji")))
}

fn tab_button<H: PickerHost>(label: SharedString, tab: Tab, current: Tab, cx: &mut Context<H>) -> impl IntoElement {
    let active = tab == current;
    div()
        .id(label.clone())
        .h(px(30.))
        .px(px(12.))
        .rounded(px(8.))
        .flex()
        .items_center()
        .cursor_pointer()
        .text_size(px(14.))
        .line_height(px(14.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(tk(if active { idx::TEXT_STRONG } else { idx::TEXT_DEFAULT }))
        .when(active, |d| d.bg(tk(idx::BACKGROUND_MOD_NORMAL)).hover(|s| s.bg(tk(idx::BACKGROUND_MOD_STRONG))))
        .when(phoenix_theme::high_contrast(), |d| {
            d.border_1().border_color(tk(if active { idx::BORDER_NORMAL } else { idx::BORDER_SUBTLE }))
        })
        .when(!active, |d| {
            d.hover(|s| s.bg(tk(idx::CONTROL_SECONDARY_BACKGROUND_HOVER)).text_color(tk(idx::INTERACTIVE_TEXT_HOVER)))
        })
        .node(if active { "tab-selected" } else { "tab" }, move || format!("picker-tab-{}", match tab { Tab::Gif => "gif", Tab::Sticker => "sticker", Tab::Emoji => "emoji" }))
        .on_click(cx.listener(move |a, _, w, cx| switch_tab(a, tab, w, cx)))
        .map(|d| phoenix_ui_kit::a11y::named(d, gpui::Role::Tab, || label.clone()))
        .when(phoenix_ui_kit::a11y::on(), |d| d.aria_selected(active))
        .child(label)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::placeholder_key;

    #[test]
    fn reaction_pickers_use_the_client_search_placeholders() {
        assert_eq!(placeholder_key(false, false), "picker.search_emoji");
        assert_eq!(placeholder_key(true, false), "picker.search_reaction");
        assert_eq!(placeholder_key(true, true), "picker.search_super_reaction");
        assert_eq!(placeholder_key(false, true), "picker.search_emoji");
    }

    #[test]
    fn picker_shrinks_to_stay_inside_a_short_window() {
        assert_eq!(picker_height(PICKER_H, 8., 840.), PICKER_H);
        assert_eq!(picker_height(PICKER_H, 8., 400.), 384.);
        assert_eq!(picker_height(PICKER_H, 8., 100.), PICKER_MIN_H);
    }

    #[test]
    fn status_picker_sits_left_of_the_emoji_button() {
        let b = gpui::Bounds::new(gpui::point(px(700.), px(460.)), gpui::size(px(42.), px(46.)));
        assert_eq!(status_picker_origin(b, 1536., 840., PICKER_H_NO_TABS), (700. - PICKER_W - 8., 840. - PICKER_H_NO_TABS - 8.));
        let top = gpui::Bounds::new(gpui::point(px(700.), px(100.)), gpui::size(px(42.), px(46.)));
        assert_eq!(status_picker_origin(top, 1536., 840., PICKER_H_NO_TABS).1, 100.);
        assert_eq!(status_picker_origin(gpui::Bounds::new(gpui::point(px(100.), px(100.)), gpui::size(px(42.), px(46.))), 1536., 840., 440.).0, 150.);
    }
}
