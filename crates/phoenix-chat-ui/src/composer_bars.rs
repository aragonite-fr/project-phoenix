use gpui::{AnyElement, Context, FontWeight, IntoElement, ParentElement, SharedString, Styled, div, img, prelude::*};
use phoenix_theme::{Palette, c, generated::idx, z};
use phoenix_ui_kit::tooltip::Tipped as _;

use crate::{
    composer::upload_tags,
    icons::{ChatIcon, icon},
    state::{PendingFile, PreviewState, Tray},
    tk,
    upload_preview::{ICON_BOX_H, ICON_SIZE, Kind, MEDIA_BOX, fit},
};

pub type Event<H> = fn(&mut H, &mut Context<H>);
pub type TrayEvent<H> = fn(&mut H, Tray, usize, &mut Context<H>);

pub fn reply_bar<H: 'static>(name: SharedString, own: bool, mention: bool, cancel: gpui::Stateful<gpui::Div>, on_mention: Event<H>, on_cancel: Event<H>, cx: &mut Context<H>) -> gpui::Div {
    let tone = c(if mention { Palette::TEXT_LINK } else { Palette::TEXT_MUTED });
    div()
        .h(z(34.))
        .pl(z(16.))
        .pr(z(4.))
        .rounded_t(z(8.))
        .flex()
        .items_center()
        .text_size(z(14.))
        .line_height(z(18.))
        .text_color(tk(idx::TEXT_DEFAULT))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .flex()
                .child(phoenix_i18n::t!("chat.replying_to"))
                .child(div().font_weight(FontWeight::SEMIBOLD).overflow_hidden().text_ellipsis().child(name)),
        )
        .when(!own, |d| {
            d.child(
                phoenix_ui_kit::a11y::switch(div().id("reply-mention"), phoenix_i18n::t!("a11y.reply_mention"), mention)
                    .px(z(12.))
                    .h(z(32.))
                    .flex()
                    .items_center()
                    .cursor_pointer()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(tone)
                    .child(gpui::svg().path(phoenix_theme::icons::path("search/at")).size(z(16.)).mr(z(4.)).flex_none().text_color(tone))
                    .child(if mention { phoenix_i18n::t!("chat.on") } else { phoenix_i18n::t!("chat.off") })
                    .on_click(cx.listener(move |a, _, _, cx| on_mention(a, cx))),
            )
            .child(div().w(z(1.)).h(z(20.)).bg(tk(idx::BORDER_SUBTLE)))
        })
        .child(cancel.px(z(12.)).on_click(cx.listener(move |a, _, _, cx| on_cancel(a, cx))))
}

pub struct TrayEvents<H> {
    pub spoiler: TrayEvent<H>,
    pub edit: TrayEvent<H>,
    pub remove: TrayEvent<H>,
}

pub fn upload_tray<'a, H: 'static>(which: Tray, files: impl Iterator<Item = (usize, &'a PendingFile)>, ev: TrayEvents<H>, cx: &mut Context<H>) -> gpui::Stateful<gpui::Div> {
    let mut tray = div()
        .id(if which == Tray::Chat { "upload-tray" } else { "thread-upload-tray" })
        .pt(z(20.))
        .px(z(10.))
        .pb(z(10.))
        .flex()
        .gap(z(24.))
        .overflow_x_scroll();
    for (ix, f) in files {
        tray = tray.child(upload_card(which, ix, f, &ev, cx));
    }
    tray
}

fn tray_button(id: (&'static str, usize), glyph: ChatIcon, color: gpui::Hsla, label: SharedString) -> gpui::Stateful<gpui::Div> {
    phoenix_ui_kit::a11y::named(div().id(id), gpui::Role::Button, || label)
        .size(z(28.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(z(6.))
        .cursor_pointer()
        .hover(|s| s.bg(tk(idx::INTERACTIVE_BACKGROUND_HOVER)))
        .child(icon(glyph, 20., color))
}

fn upload_card<H: 'static>(which: Tray, ix: usize, f: &PendingFile, ev: &TrayEvents<H>, cx: &mut Context<H>) -> gpui::Div {
    let (spoiler, edit, remove) = (ev.spoiler, ev.edit, ev.remove);
    let bar = div()
        .absolute()
        .top(z(-16.))
        .right(z(-16.))
        .p(z(2.))
        .flex()
        .rounded(z(8.))
        .bg(tk(idx::BACKGROUND_SURFACE_HIGH))
        .border_1()
        .border_color(tk(idx::BORDER_MUTED))
        .shadow(phoenix_ui_kit::shadow::low_shadow())
        .child(
            tray_button(("up-spoiler", ix), ChatIcon::Eye, tk(if f.spoiler { idx::TEXT_BRAND } else { idx::INTERACTIVE_TEXT_DEFAULT }), phoenix_i18n::t!("upload.mark_spoiler"))
                .on_click(cx.listener(move |a, _, _, cx| spoiler(a, which, ix, cx))),
        )
        .child(tray_button(("up-edit", ix), ChatIcon::Edit, tk(idx::INTERACTIVE_TEXT_DEFAULT), phoenix_i18n::t!("upload.modify")).on_click(cx.listener(move |a, _, _, cx| edit(a, which, ix, cx))))
        .child(tray_button(("up-remove", ix), ChatIcon::Trash, tk(idx::TEXT_FEEDBACK_CRITICAL), phoenix_i18n::t!("cs.remove")).on_click(cx.listener(move |a, _, _, cx| remove(a, which, ix, cx))));
    div()
        .relative()
        .flex_none()
        .w(z(200.))
        .h(z(200.))
        .p(z(8.))
        .rounded(z(12.))
        .bg(tk(idx::BACKGROUND_SURFACE_HIGH))
        .border_1()
        .border_color(tk(idx::BORDER_NORMAL))
        .shadow(phoenix_ui_kit::shadow::low_shadow())
        .flex()
        .flex_col()
        .child(upload_preview_media(f, ix))
        .child(
            div()
                .mt_auto()
                .pt(z(8.))
                .text_size(z(16.))
                .line_height(z(20.))
                .text_color(tk(idx::TEXT_DEFAULT))
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .child(f.name.clone()),
        )
        .child(bar)
}

pub fn upload_preview_media(f: &PendingFile, ix: usize) -> AnyElement {
    let shown = if f.spoiler { f.blurred.as_ref() } else { f.thumb.as_ref() };
    let alt = !f.description.trim().is_empty();
    if f.kind.is_media()
        && f.thumb.is_some()
        && let Some((sw, sh)) = f.source
    {
        let (w, h) = fit(sw, sh, (MEDIA_BOX.0 as u32, MEDIA_BOX.1 as u32));
        let (w, h) = (w as f32, h as f32);
        let media = match shown {
            Some(i) => img(i.clone()).w(z(w)).h(z(h)).rounded(z(12.)).object_fit(gpui::ObjectFit::Cover).into_any_element(),
            None => div().w(z(w)).h(z(h)).rounded(z(12.)).bg(tk(idx::BACKGROUND_MOD_STRONG)).into_any_element(),
        };
        return div()
            .id(("up-media", ix))
            .mt_auto()
            .min_h_0()
            .relative()
            .flex()
            .justify_center()
            .group("up-spoiler")
            .child(media)
            .when(f.spoiler, |d| d.child(div().absolute().inset_0().flex().items_center().justify_center().child(crate::row::spoiler_pill("up-spoiler".into()))))
            .child(upload_tags(alt, false, f.under.map_or(tk(idx::BACKGROUND_SURFACE_HIGH), |[r, g, b]| gpui::Rgba { r: r as f32 / 255., g: g as f32 / 255., b: b as f32 / 255., a: 1. }.into())))
            .into_any_element();
    }
    if f.kind.is_media() && f.decode.get() != PreviewState::Done {
        return div().h(z(ICON_BOX_H)).into_any_element();
    }
    let class = match f.kind {
        Kind::Icon(c) => c,
        _ => crate::files::file_class(&f.name),
    };
    div()
        .relative()
        .flex_none()
        .h(z(ICON_BOX_H))
        .flex()
        .items_center()
        .justify_center()
        .child(img(SharedString::new_static(crate::files::file_icon_url(class))).w(z(ICON_SIZE.0)).h(z(ICON_SIZE.1)))
        .child(upload_tags(false, f.spoiler, tk(idx::BACKGROUND_SURFACE_HIGH)))
        .into_any_element()
}

pub fn dm_notice(image: Option<&'static str>, text: SharedString, button: impl IntoElement) -> AnyElement {
    div()
        .flex_none()
        .px(z(phoenix_theme::space::xs()))
        .mb(z(phoenix_theme::space::xs()))
        .child(
            div()
                .h(z(56.))
                .mb(z(8.))
                .py(z(12.))
                .flex()
                .items_center()
                .justify_between()
                .rounded(z(8.))
                .border_1()
                .border_color(tk(idx::BORDER_SUBTLE))
                .bg(tk(idx::BACKGROUND_BASE_LOW))
                .child(
                    div()
                        .h(z(20.))
                        .ml(z(16.))
                        .min_w_0()
                        .flex()
                        .items_center()
                        .when_some(image, |d, src| d.child(img(src).flex_none().size(z(40.)).rounded(z(8.)).ml(z(-8.)).mr(z(16.))))
                        .child(
                            div()
                                .overflow_hidden()
                                .when(image.is_some(), |d| d.min_w_0().max_h(z(40.)).line_clamp(2))
                                .when(image.is_none(), |d| d.text_ellipsis())
                                .text_size(z(16.))
                                .line_height(z(20.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(tk(idx::TEXT_STRONG))
                                .child(text),
                        ),
                )
                .child(div().flex().flex_none().mr(z(12.)).child(div().flex().items_center().ml(z(12.)).child(button))),
        )
        .into_any_element()
}

pub fn cooldown_chip(text: SharedString, emphasized: bool, tip: String) -> AnyElement {
    let color = tk(if emphasized { idx::TEXT_FEEDBACK_CRITICAL } else { idx::TEXT_MUTED });
    div()
        .id("slowmode-cooldown")
        .ml_auto()
        .pt(z(3.))
        .pb(z(3.))
        .pl(z(8.))
        .pr(z(16.))
        .flex()
        .items_center()
        .child(
            div()
                .flex()
                .items_center()
                .gap(z(4.))
                .whitespace_nowrap()
                .text_size(z(12.))
                .line_height(z(16.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(color)
                .child(div().ml(z(4.)).child(gpui::svg().path(phoenix_theme::icons::path("chat/timer")).size(z(12.)).text_color(color)))
                .child(text),
        )
        .tip(tip)
        .into_any_element()
}

pub fn char_counter(remaining: i64) -> gpui::Div {
    div()
        .absolute()
        .right(z(14.))
        .bottom(z(10.))
        .text_size(z(14.))
        .line_height(z(18.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(tk(if remaining < 0 { idx::TEXT_FEEDBACK_CRITICAL } else { idx::TEXT_DEFAULT }))
        .child(SharedString::from(remaining.to_string()))
}

pub fn send_button<H: 'static>(can_send: bool, on_send: fn(&mut H, &mut gpui::Window, &mut Context<H>), cx: &mut Context<H>) -> gpui::Stateful<gpui::Div> {
    phoenix_ui_kit::a11y::named(div().id("send"), gpui::Role::Button, || phoenix_i18n::t!("pe.send_message"))
        .size(z(32.))
        .rounded(z(8.))
        .flex()
        .items_center()
        .justify_center()
        .child(gpui::svg().path(phoenix_ui_kit::icon::Icon::Send.path()).size(z(20.)).flex_none().text_color(tk(if can_send { idx::TEXT_BRAND } else { idx::ICON_MUTED })))
        .when(can_send, |b| {
            b.cursor_pointer()
                .hover(|s| s.bg(c(phoenix_theme::tok(idx::INTERACTIVE_BACKGROUND_SELECTED))))
                .tooltip(phoenix_ui_kit::tooltip::tip(phoenix_i18n::t!("menu.send_message")))
                .on_click(cx.listener(move |a, _, w, cx| on_send(a, w, cx)))
        })
        .when(!can_send, |b| b.cursor(gpui::CursorStyle::OperationNotAllowed))
}
