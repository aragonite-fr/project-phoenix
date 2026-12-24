use phoenix_ui_kit::a11y::A11yExt as _;
use gpui::{AnyElement, Context, FontWeight, IntoElement, ParentElement, SharedString, Styled, div, prelude::*};
use phoenix_host::AppHost;
use phoenix_i18n::t;
use phoenix_model::{Id, User};
use phoenix_theme::{generated::idx, tok, z};
use phoenix_ui_kit::avatar::avatar;
use phoenix_ui_kit::tooltip::{Side, Tipped as _};
use phoenix_voice_session::call::{StreamQuality, stream_meta, stream_quality, stream_view_low_fps};

use crate::call::{lobby_bg_rgb, solo_veil_alpha, visible_viewers};
use crate::call_controls::named;
use crate::stage_view::voice_user_name;

fn c(i: usize) -> gpui::Hsla {
    crate::call_controls::t(i)
}

const HEADER_DOT: u32 = 0x97979f3d;
const STREAM_VIEW_LOW_FPS_CODE: u32 = 2002;
const SOLO_ART: &str = "https://discord.com/assets/664390de11a80444.svg";

pub fn header_icon(locked: bool, stage: bool) -> &'static str {
    match (stage, locked) {
        (true, true) => "stage-lock",
        (true, false) => "stage",
        (false, true) => "voice-lock",
        (false, false) => "speaker",
    }
}

pub fn header_stream_title<H: AppHost>(app: &H, owner: Id) -> impl IntoElement {
    let name = voice_user_name(app, owner);
    div()
        .flex_none()
        .min_w_0()
        .flex()
        .flex_row()
        .items_center()
        .justify_center()
        .gap(z(10.))
        .mr(z(10.))
        .overflow_hidden()
        .child(
            div()
                .flex_none()
                .mx(z(4.))
                .size(z(4.))
                .bg(c(idx::PRIMARY_700))
                .child(div().size_full().rounded_full().bg(gpui::rgba(HEADER_DOT))),
        )
        .child(div().flex_none().child(avatar(app.user(owner), 24. * phoenix_theme::zoom())))
        .child(
            div()
                .min_w_0()
                .text_size(z(16.))
                .line_height(z(20.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(c(idx::TEXT_STRONG))
                .text_ellipsis()
                .whitespace_nowrap()
                .child(t!("call.stream_title", u = name)),
        )
}

pub fn header_viewers<H: AppHost>(app: &H, key: &str) -> Option<AnyElement> {
    let users: Vec<&User> = stream_meta(key)?.viewers.iter().filter_map(|v| app.user(Id(*v))).collect();
    if users.is_empty() {
        return None;
    }
    let (shown, overflow) = visible_viewers(users.len());
    let names: Vec<String> = users.iter().map(|u| voice_user_name(app, u.id).to_string()).collect();
    Some(
        div()
            .flex()
            .flex_none()
            .items_center()
            .relative()
            .tip_side(format!("{}\n{}", t!("call.stream_viewers", n = users.len()), names.join("\n")), Side::Bottom)
            .children(users.iter().take(shown).map(|u| div().flex_none().ml(z(-2.)).child(avatar(Some(*u), 24. * phoenix_theme::zoom()))))
            .children(overflow.map(|n| {
                div()
                    .flex_none()
                    .ml(z(-4.))
                    .size(z(25.))
                    .rounded(z(15.))
                    .bg(c(idx::PRIMARY_600))
                    .shadow(vec![gpui::BoxShadow {
                        color: c(idx::BLACK),
                        offset: gpui::point(z(-1.), z(0.)),
                        blur_radius: z(0.),
                        spread_radius: z(1.),
                        inset: false,
                    }])
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(z(12.))
                    .font_weight(FontWeight::BOLD)
                    .letter_spacing(z(0.5))
                    .text_color(c(idx::PRIMARY_300))
                    .child(format!("+{n}"))
            }))
            .into_any_element(),
    )
}

pub fn header_warning(owner: Id, me: Id) -> Option<AnyElement> {
    if owner == me || !stream_view_low_fps(owner.0) {
        return None;
    }
    let text = format!("{} {}", t!("call.warn_view_quality"), t!("call.warn_code", n = STREAM_VIEW_LOW_FPS_CODE));
    Some(div().relative().flex_none().size(z(20.)).tip_side(text, Side::Bottom).child(named("warning", 20., c(idx::INTERACTIVE_TEXT_DEFAULT))).into_any_element())
}

pub fn premium_quality(q: StreamQuality) -> bool {
    q.fps > 30 || q.height.is_none_or(|h| h > 720)
}

pub fn quality_label(q: StreamQuality) -> (SharedString, SharedString) {
    let res = match q.height {
        Some(h) => t!("call.quality_res", n = h),
        None => t!("call.quality_source"),
    };
    (res, t!("call.quality_fps", n = q.fps))
}

pub fn live_indicator(owner: Id, me: Id) -> AnyElement {
    let quality = stream_quality(owner.0, me.0);
    let reduced = owner != me && stream_view_low_fps(owner.0);
    let pill = |d: gpui::Div| d.h(z(16.)).px(z(6.)).flex().items_center().text_size(z(14.)).line_height(z(15.)).font_weight(FontWeight::SEMIBOLD).text_color(c(idx::WHITE));
    let live = pill(div()).bg(c(idx::STATUS_DANGER)).map(|d| if quality.is_some() { d.rounded_r(z(16.)) } else { d.rounded(z(16.)) }).child(t!("voice.live").to_uppercase());
    div()
        .flex()
        .flex_none()
        .items_center()
        .overflow_hidden()
        .children(quality.map(|q| {
            let premium = premium_quality(q);
            let (res, fps) = quality_label(q);
            let tip = if reduced {
                t!("call.quality_reduced")
            } else if premium {
                t!("call.quality_nitro")
            } else {
                t!("call.quality")
            };
            let fg = c(if reduced { idx::PRIMARY_300 } else { idx::WHITE });
            pill(div())
                .relative()
                .bg(c(idx::PRIMARY_500))
                .rounded_l(z(16.))
                .text_color(fg)
                .tip_side(tip, Side::Bottom)
                .when(premium, |d| d.child(div().flex_none().mr(z(4.)).child(named("nitro", 14., fg))))
                .child(div().mr(z(4.)).child(res))
                .child(fps)
        }))
        .child(live)
        .into_any_element()
}

thread_local! {
    static LOBBY_BG: std::cell::RefCell<Option<std::sync::Arc<gpui::RenderImage>>> = const { std::cell::RefCell::new(None) };
    static SOLO_VEILS: std::cell::RefCell<std::collections::HashMap<u32, std::sync::Arc<gpui::RenderImage>>> = Default::default();
}

pub fn lobby_bg() -> std::sync::Arc<gpui::RenderImage> {
    if let Some(img) = LOBBY_BG.with(|c| c.borrow().clone()) {
        return img;
    }
    let (w, h) = (320u32, 180u32);
    let mut out = image::RgbaImage::new(w, h);
    for (x, y, px) in out.enumerate_pixels_mut() {
        let [r, g, b] = lobby_bg_rgb((x as f32 + 0.5) / w as f32, (y as f32 + 0.5) / h as f32);
        *px = image::Rgba([b, g, r, 255]);
    }
    let arc = std::sync::Arc::new(gpui::RenderImage::new(vec![image::Frame::new(out)]));
    LOBBY_BG.with(|c| *c.borrow_mut() = Some(arc.clone()));
    arc
}

pub fn lobby_subtitle(names: &[String]) -> SharedString {
    match names {
        [] => t!("call.lobby_empty"),
        [a] => t!("call.lobby_one", a = a.as_str()),
        [a, b] => t!("call.lobby_two", a = a.as_str(), b = b.as_str()),
        [a, b, rest @ ..] if rest.len() == 1 => t!("call.lobby_many_one", a = a.as_str(), b = b.as_str(), n = 1),
        [a, b, rest @ ..] => t!("call.lobby_many", a = a.as_str(), b = b.as_str(), n = rest.len()),
    }
}

fn solo_button(id: &'static str, icon: &str, label: SharedString) -> gpui::Stateful<gpui::Div> {
    let spoken = label.clone();
    div()
        .id(id)
        .a11y_button(|| spoken)
        .flex_none()
        .rounded(z(8.))
        .border_1()
        .border_color(c(idx::CONTROL_SECONDARY_BORDER_DEFAULT))
        .bg(c(idx::CONTROL_SECONDARY_BACKGROUND_DEFAULT))
        .hover(|s| s.bg(c(idx::CONTROL_SECONDARY_BACKGROUND_HOVER)))
        .px(z(15.))
        .py(z(7.))
        .flex()
        .items_center()
        .gap(z(4.))
        .cursor_pointer()
        .text_color(c(idx::CONTROL_SECONDARY_TEXT_DEFAULT))
        .text_size(z(16.))
        .line_height(z(20.))
        .font_weight(FontWeight::MEDIUM)
        .child(named(icon, 20., c(idx::CONTROL_SECONDARY_TEXT_DEFAULT)))
        .child(label)
}

fn solo_veil(rgb: u32) -> std::sync::Arc<gpui::RenderImage> {
    if let Some(v) = SOLO_VEILS.with(|m| m.borrow().get(&rgb).cloned()) {
        return v;
    }
    let (w, h) = (320u32, 180u32);
    let [r, g, b] = [(rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8];
    let mut out = image::RgbaImage::new(w, h);
    for (x, y, px) in out.enumerate_pixels_mut() {
        let a = solo_veil_alpha((x as f32 + 0.5) / w as f32, (y as f32 + 0.5) / h as f32);
        *px = image::Rgba([b, g, r, (a * 255.).round() as u8]);
    }
    let arc = std::sync::Arc::new(gpui::RenderImage::new(vec![image::Frame::new(out)]));
    SOLO_VEILS.with(|m| m.borrow_mut().insert(rgb, arc.clone()));
    arc
}

pub fn solo_tile<H: AppHost>(w: f32, h: f32, on_activity: fn(&mut H, &mut Context<H>), cx: &mut Context<H>) -> AnyElement {
    let lower = c(idx::BACKGROUND_BASE_LOWER);
    div()
        .relative()
        .w(z(w))
        .h(z(h))
        .flex_none()
        .rounded(z(8.))
        .overflow_hidden()
        .bg(lower)
        .child(div().absolute().inset_0().rounded(z(8.)).bg(gpui::linear_gradient(
            270.,
            gpui::linear_color_stop(c(idx::BACKGROUND_TILE_GRADIENT_PINK_END), 0.),
            gpui::linear_color_stop(c(idx::BACKGROUND_TILE_GRADIENT_PINK_START), 0.8),
        )))
        .child(
            gpui::img(gpui::ImageSource::Render(solo_veil(phoenix_theme::resolve(tok(idx::BACKGROUND_BASE_LOWER)) >> 8)))
                .absolute()
                .inset_0()
                .size_full()
                .rounded(z(8.))
                .object_fit(gpui::ObjectFit::Fill),
        )
        .child(
            div()
                .absolute()
                .inset_0()
                .p(z(16.))
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .child(gpui::img(SOLO_ART).w(z(400f32.min((w - 32.).max(0.)))).h(z(210f32.min((h - 32. - 40. - 24.).max(0.)))).mb(z(24.)))
                .child(
                    div()
                        .flex()
                        .gap(z(8.))
                        .child(solo_button("call-solo-invite", "invite", t!("call.invite_voice")).on_click(cx.listener(|a, _, _, cx| a.invite_to_voice(cx))))
                        .child(solo_button("call-solo-activity", "apps", t!("call.choose_activity")).on_click(cx.listener(move |a, _, _, cx| on_activity(a, cx)))),
                ),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stream_header_quality_follows_the_client() {
        assert!(!premium_quality(StreamQuality { height: Some(720), fps: 30 }));
        assert!(premium_quality(StreamQuality { height: Some(1080), fps: 30 }));
        assert!(premium_quality(StreamQuality { height: Some(720), fps: 60 }));
        assert!(premium_quality(StreamQuality { height: None, fps: 15 }));
    }

    #[test]
    fn lobby_subtitle_formats_participant_counts() {
        assert!(!lobby_subtitle(&[]).is_empty());
        assert!(lobby_subtitle(&["Alice".into()]).contains("Alice"));
        let two = lobby_subtitle(&["Alice".into(), "Bob".into()]);
        assert!(two.contains("Alice") && two.contains("Bob"));
        let four = lobby_subtitle(&["Alice".into(), "Bob".into(), "Carl".into(), "Dan".into()]);
        assert!(four.contains("Alice") && four.contains("Bob") && four.contains('2'));
    }
}
