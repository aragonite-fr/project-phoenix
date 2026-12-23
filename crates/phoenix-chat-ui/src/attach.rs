use gpui::{AnyElement, App, FontWeight, IntoElement, ParentElement, SharedString, Styled, div, img, prelude::*, svg};

use gpui::{Context, Entity};
use phoenix_media as media;
use phoenix_model::{Attachment, Message, SendState};
use phoenix_theme::{generated::idx, z};
use phoenix_ui_kit::tag::Tag as _;

pub use crate::files::{file_class, file_icon_url, human_size, loadable};
use crate::host::ChatHost;
use crate::state::Sending;
use crate::{tk, video_player, voice_message};

pub trait AttachHost: ChatHost {
    fn upload_in_flight(&self, nonce: u64) -> Option<&Sending>;
    fn cancel_sending(&mut self, key: u64, window: &mut gpui::Window, cx: &mut Context<Self>);
}

fn named_icon(name: &str, size: f32, color: gpui::Hsla) -> gpui::Svg {
    svg().path(phoenix_theme::icons::path(name)).flex_none().size(z(size)).text_color(color)
}

pub fn file_card<H: ChatHost>(a: &Attachment) -> AnyElement {
    file_card_tagged::<H>(a, None)
}

pub fn file_card_tagged<H: ChatHost>(a: &Attachment, node_id: Option<String>) -> AnyElement {
    let url = a.url.clone();
    let group: SharedString = format!("file-{}", a.url).into();
    let remote = loadable(&url);
    let link = url.clone();
    div()
        .group(group.clone())
        .relative()
        .w(z(432.))
        .max_w_full()
        .child(
            div()
                .w_full()
                .p(z(16.))
                .rounded(z(8.))
                .bg(tk(idx::BACKGROUND_SURFACE_HIGH))
                .border_1()
                .border_color(tk(idx::BORDER_SUBTLE))
                .shadow(phoenix_ui_kit::shadow::low_shadow())
                .node_opt("attachment", node_id)
                .flex()
                .items_center()
                .child(img(SharedString::new_static(file_icon_url(file_class(&a.filename)))).flex_none().w(z(30.)).h(z(40.)).mr(z(8.)))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .child(
                            phoenix_ui_kit::a11y::named(div().id(gpui::ElementId::Name(format!("fname-{url}").into())), gpui::Role::Link, || a.filename.clone())
                                .text_size(z(16.))
                                .line_height(z(20.))
                                .text_color(tk(idx::TEXT_LINK))
                                .truncate()
                                .cursor_pointer()
                                .hover(|s| s.underline())
                                .child(a.filename.clone())
                                .when(remote, |d| d.on_click(move |_, _, cx| cx.open_url(&link))),
                        )
                        .child(div().text_size(z(12.)).line_height(z(16.)).text_color(tk(idx::TEXT_MUTED)).child(human_size(a.size))),
                ),
        )
        .when(remote, |d| d.children(H::media_bar(a, group.clone(), 432., false, false)))
        .into_any_element()
}

fn control_icon(id: String, name: &str) -> gpui::Stateful<gpui::Div> {
    let group = SharedString::from(id);
    div()
        .id(gpui::ElementId::Name(group.clone()))
        .group(group.clone())
        .flex_none()
        .size(z(24.))
        .p(z(4.))
        .cursor_pointer()
        .active(|s| s.mt(z(1.)).mb(z(-1.)))
        .child(named_icon(name, 16., tk(idx::INTERACTIVE_TEXT_ACTIVE)).group_hover(group, |s| s.text_color(gpui::white())))
}

fn track(progress: f32) -> gpui::Div {
    div()
        .flex_1()
        .h(z(24.))
        .mx(z(7.))
        .flex()
        .items_center()
        .child(
            div()
                .relative()
                .w_full()
                .h(z(6.))
                .rounded(z(3.))
                .bg(tk(idx::PRIMARY_300).opacity(0.3))
                .child(div().absolute().top_0().left_0().h_full().w(gpui::relative(progress)).bg(tk(idx::BRAND_500))),
        )
}

fn duration_label<H: ChatHost>() -> gpui::Div {
    div()
        .flex_none()
        .m(z(4.))
        .h(z(12.))
        .flex()
        .font_family(H::mono_font())
        .text_size(z(12.))
        .line_height(z(12.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(gpui::white())
        .child("0:00")
        .child(div().mx(z(2.)).child("/"))
        .child("0:00")
}

pub fn audio_card(a: &Attachment, cx: &App) -> AnyElement {
    let url = a.url.clone();
    let open = if a.original.is_empty() { a.url.clone() } else { a.original.clone() };
    let dl = url.clone();
    let probe = url.clone();
    div()
        .id(gpui::ElementId::Name(format!("audio-{url}").into()))
        .w(z(432.))
        .max_w_full()
        .p(z(16.))
        .rounded(z(8.))
        .bg(tk(idx::BACKGROUND_BASE_LOWER))
        .border_1()
        .border_color(tk(idx::BORDER_SUBTLE))
        .flex()
        .flex_col()
        .justify_between()
        .child(
            div()
                .flex()
                .child(div().flex_none().w(z(24.)).h(z(40.)).opacity(0.6).child(img(SharedString::new_static(file_icon_url("audio"))).w(z(24.)).h(z(32.))))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .px(z(8.))
                        .overflow_hidden()
                        .child(
                            phoenix_ui_kit::a11y::named(div().id(gpui::ElementId::Name(format!("aname-{url}").into())), gpui::Role::Link, || a.filename.clone())
                                .text_size(z(16.))
                                .line_height(z(20.))
                                .text_color(tk(idx::TEXT_LINK))
                                .truncate()
                                .cursor_pointer()
                                .hover(|s| s.underline())
                                .child(a.filename.clone())
                                .on_click(move |_, _, cx| cx.open_url(&open)),
                        )
                        .child(div().text_size(z(12.)).line_height(z(16.)).text_color(tk(idx::TEXT_MUTED)).opacity(0.7).child(human_size(a.size))),
                )
                .child(
                    phoenix_ui_kit::a11y::named(div().id(gpui::ElementId::Name(format!("adl-{url}").into())), gpui::Role::Button, || phoenix_i18n::t!("media_actions.download"))
                        .flex_none()
                        .h(z(24.))
                        .cursor_pointer()
                        .child(named_icon("download", 24., tk(idx::INTERACTIVE_TEXT_DEFAULT)))
                        .on_click(move |_, _, cx| cx.open_url(&dl)),
                ),
        )
        .child(voice_message::attachment_controls(&url, cx))
        .on_hover(move |over, _, cx| {
            if *over {
                voice_message::ensure_metadata(&probe, cx);
            }
        })
        .into_any_element()
}

pub fn video_group(url: &str) -> SharedString {
    format!("video-{url}").into()
}

pub fn video_card<H: ChatHost>(a: &Attachment, (w, h): (f32, f32), cx: &App) -> AnyElement {
    let poster = media::video_poster(&a.url, media::device_px(w), media::device_px(h));
    let original = if a.original.is_empty() { a.url.clone() } else { a.original.clone() };
    let group = video_group(&a.url);
    if video_player::supported() && loadable(&original) {
        let spec = video_player::Spec {
            key: a.url.clone(),
            src: original,
            poster,
            layout: video_player::Layout::Single,
            portrait: a.height > a.width,
            width: w,
            radius: 8.,
            viewer: Some(media::ViewerImage {
                url: { let (vw, vh) = media::viewer_size(a.width, a.height); media::resized(&a.url, vw, vh) },
                original: a.original.clone(),
                filename: a.filename.clone(),
                width: a.width,
                height: a.height,
                author: media::current_author(),
                video: None,
            }),
        };
        return div()
            .id(gpui::ElementId::Name(group.clone()))
            .group(group)
            .relative()
            .w(z(w))
            .max_w_full()
            .aspect_ratio(w / h.max(1.))
            .child(video_player::attachment(spec, cx))
            .into_any_element();
    }
    div()
        .id(gpui::ElementId::Name(group.clone()))
        .group(group.clone())
        .relative()
        .w(z(w))
        .max_w_full()
        .aspect_ratio(w / h.max(1.))
        .rounded(z(8.))
        .overflow_hidden()
        .bg(tk(idx::BACKGROUND_BASE_LOWER))
        .cursor_pointer()
        .child(img(poster).size_full().object_fit(gpui::ObjectFit::Cover))
        .child(
            div().absolute().inset_0().flex().items_center().justify_center().child(
                div()
                    .p(z(12.))
                    .rounded_full()
                    .bg(tk(idx::OPACITY_BLACK_60))
                    .child(named_icon("play", 24., gpui::white())),
            ),
        )
        .child(
            div()
                .absolute()
                .left_0()
                .right_0()
                .bottom_0()
                .h(z(32.))
                .flex()
                .items_center()
                .bg(tk(idx::OPACITY_BLACK_60))
                .opacity(0.)
                .group_hover(group, |s| s.opacity(1.))
                .child(control_icon(format!("vplay-{}", a.url), "play"))
                .child(duration_label::<H>())
                .child(track(0.))
                .child(control_icon(format!("vvol-{}", a.url), "speaker").mr(z(8.)))
                .child(control_icon(format!("vfs-{}", a.url), "call/fullscreen")),
        )
        .on_click(move |_, _, cx| cx.open_url(&original))
        .into_any_element()
}

pub fn video_embed_actions(url: SharedString, stream: Option<SharedString>) -> AnyElement {
    let open = url.clone();
    div()
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .child(
            div()
                .h(z(48.))
                .p(z(12.))
                .rounded(z(24.))
                .bg(tk(idx::OPACITY_BLACK_60))
                .flex()
                .items_center()
                .child(
                    phoenix_ui_kit::a11y::named(div().id(gpui::ElementId::Name(format!("vplay-embed-{url}").into())), gpui::Role::Button, || phoenix_i18n::t!("video.play"))
                        .mx(z(1.))
                        .opacity(0.6)
                        .hover(|s| s.opacity(1.))
                        .cursor_pointer()
                        .child(named_icon("play", 24., gpui::white()))
                        .on_click(move |_, _, cx| {
                            cx.stop_propagation();
                            match &stream {
                                Some(k) => video_player::play_stream(cx, k),
                                None => cx.open_url(&url),
                            }
                        }),
                )
                .child(
                    phoenix_ui_kit::a11y::named(div().id(gpui::ElementId::Name(format!("vext-embed-{open}").into())), gpui::Role::Link, || phoenix_i18n::t!("msg.open_link"))
                        .ml(z(2.))
                        .mr(z(4.))
                        .opacity(0.6)
                        .hover(|s| s.opacity(1.))
                        .cursor_pointer()
                        .child(named_icon("call/popout", 24., gpui::white()))
                        .on_click(move |_, _, cx| {
                            cx.stop_propagation();
                            cx.open_url(&open);
                        }),
                ),
        )
        .into_any_element()
}

pub fn stream_open_button(url: SharedString) -> AnyElement {
    let group = SharedString::from(format!("vext-stream-{url}"));
    div()
        .id(gpui::ElementId::Name(group.clone()))
        .absolute()
        .top(z(8.))
        .right(z(8.))
        .size(z(32.))
        .rounded(z(16.))
        .bg(tk(idx::OPACITY_BLACK_60))
        .flex()
        .items_center()
        .justify_center()
        .opacity(0.)
        .group_hover(EMBED_STREAM_GROUP, |s| s.opacity(0.6))
        .hover(|s| s.opacity(1.))
        .cursor_pointer()
        .tooltip(phoenix_ui_kit::tooltip::tip(phoenix_i18n::t!("msg.open_link")))
        .child(named_icon("call/popout", 20., gpui::white()))
        .on_click(move |_, _, cx| {
            cx.stop_propagation();
            cx.open_url(&url);
        })
        .into_any_element()
}

pub use crate::embed::EMBED_STREAM_GROUP;

pub fn upload_progress_card<H: AttachHost>(app: &H, entity: &Entity<H>, msg: &Message) -> Option<AnyElement> {
    if msg.send_state != SendState::Sending {
        return None;
    }
    let nonce = msg.nonce?;
    let s = app.upload_in_flight(nonce)?;
    let frac = s.fraction();
    let done = frac >= 1.;
    let key = s.key;
    let e = entity.clone();
    let row = if done {
        div().text_size(z(12.)).line_height(z(16.)).text_color(tk(idx::TEXT_MUTED)).child(phoenix_i18n::t!("chat.upload_processing")).into_any_element()
    } else {
        div()
            .w_full()
            .h(z(6.))
            .rounded(z(3.))
            .bg(tk(idx::BACKGROUND_MOD_NORMAL))
            .overflow_hidden()
            .child(div().h_full().rounded(z(3.)).bg(tk(idx::CONTROL_BRAND_FOREGROUND)).min_w(z(10.)).w(gpui::relative(frac)))
            .into_any_element()
    };
    Some(
        div()
            .mt(z(4.))
            .w(z(432.))
            .max_w_full()
            .p(z(16.))
            .rounded(z(8.))
            .bg(tk(idx::BACKGROUND_SURFACE_HIGH))
            .border_1()
            .border_color(tk(idx::BORDER_SUBTLE))
            .shadow(phoenix_ui_kit::shadow::low_shadow())
            .flex()
            .items_center()
            .child(img(SharedString::new_static(file_icon_url(s.icon_class))).flex_none().w(z(30.)).h(z(40.)).mr(z(8.)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .child(
                        div()
                            .flex()
                            .items_end()
                            .min_w_0()
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(z(16.))
                                    .line_height(z(20.))
                                    .text_color(tk(idx::INTERACTIVE_TEXT_ACTIVE))
                                    .child(s.label.clone()),
                            )
                            .when(!done, |d| {
                                d.child(
                                    div()
                                        .flex_none()
                                        .ml(z(4.))
                                        .text_size(z(16.))
                                        .line_height(z(20.))
                                        .text_color(tk(idx::TEXT_MUTED))
                                        .child(SharedString::from(format!("\u{2014} {}", human_size(s.size)))),
                                )
                            }),
                    )
                    .child(div().h(z(16.)).mr(z(8.)).flex().items_center().child(row)),
            )
            .when(!done, |d| {
                d.child(
                    phoenix_ui_kit::a11y::named(div().id(("upload-cancel", key as usize)), gpui::Role::Button, || phoenix_i18n::t!("common.cancel"))
                        .ml(z(4.))
                        .flex_none()
                        .cursor_pointer()
                        .text_color(tk(idx::INTERACTIVE_TEXT_DEFAULT))
                        .hover(|s| s.text_color(tk(idx::INTERACTIVE_TEXT_HOVER)))
                        .child(svg().path(phoenix_theme::icons::path("close")).flex_none().size(z(24.)))
                        .on_click(move |_, window, cx| e.update(cx, |a, cx| a.cancel_sending(key, window, cx))),
                )
            })
            .into_any_element(),
    )
}

#[cfg(test)]
mod embed_click_tests {
    use super::video_embed_actions;
    use gpui::{Modifiers, div, point, prelude::*, px};
    use std::cell::Cell;
    use std::rc::Rc;

    struct Scene(Rc<Cell<u32>>);

    impl gpui::Render for Scene {
        fn render(&mut self, _: &mut gpui::Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
            let hits = self.0.clone();
            div().size(px(600.)).child(
                div()
                    .id("thumb")
                    .debug_selector(|| "thumb".into())
                    .relative()
                    .size(px(400.))
                    .on_click(move |_, _, _| hits.set(hits.get() + 1))
                    .child(video_embed_actions("https://example.com/v".into(), None)),
            )
        }
    }

    #[gpui::test]
    fn embed_play_and_open_buttons_never_open_the_viewer(cx: &mut gpui::TestAppContext) {
        let hits = Rc::new(Cell::new(0));
        let h = hits.clone();
        let (_, cx) = cx.add_window_view(move |_, _| Scene(h));
        cx.run_until_parked();
        let center = cx.debug_bounds("thumb").unwrap().center();
        let zoom = phoenix_theme::zoom();
        cx.simulate_click(point(center.x - px(15. * zoom), center.y), Modifiers::none());
        assert_eq!(hits.get(), 0);
        cx.simulate_click(point(center.x + px(12. * zoom), center.y), Modifiers::none());
        assert_eq!(hits.get(), 0);
        cx.simulate_click(point(center.x, center.y + px(150.)), Modifiers::none());
        assert_eq!(hits.get(), 1);
    }
}
