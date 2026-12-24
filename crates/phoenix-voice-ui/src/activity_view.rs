use phoenix_ui_kit::a11y::A11yExt as _;
use std::cell::RefCell;
use std::collections::HashMap;

use gpui::{AnyElement, Context, FontWeight, IntoElement, ParentElement, SharedString, Styled, div, prelude::*};
use phoenix_backend::backend::Backend as _;
use phoenix_backend::types::presence::ActivityKind;
use phoenix_host::AppHost;
use phoenix_i18n::t as tr;
use phoenix_model::Id;
use phoenix_theme::{generated::idx, z};

use crate::activity::*;
use crate::call_controls::t;
use crate::stage_view::voice_user_name;

pub trait ActivityHost: AppHost {
    fn call_guild(&self, channel: Id) -> Option<Id>;
}

thread_local! {
    static INFO: RefCell<HashMap<u64, AppInfo>> = RefCell::new(HashMap::new());
}

pub fn channel_activities<H: AppHost>(app: &H, ch: Id) -> Vec<(u64, Vec<u64>)> {
    let Some(guild) = app.channel(ch).and_then(|c| c.guild) else { return Vec::new() };
    let me = app.me().id.0;
    let mut out: Vec<(u64, Vec<u64>)> = phoenix_model::guild_live::get(guild.0)
        .activities
        .into_iter()
        .filter(|(_, a)| a.channel == Some(ch.0) && !a.users.contains(&me))
        .map(|((_, app_id), a)| (app_id, a.users))
        .collect();
    out.sort_by_key(|(id, _)| *id);
    out
}

pub fn info(app_id: u64) -> AppInfo {
    INFO.with(|m| m.borrow().get(&app_id).cloned()).unwrap_or_default()
}

pub fn ensure<H: AppHost>(app: &H, app_id: u64, cx: &mut gpui::App) {
    let fresh = INFO.with(|m| {
        let mut m = m.borrow_mut();
        if m.contains_key(&app_id) {
            return false;
        }
        m.insert(app_id, AppInfo::default());
        true
    });
    if !fresh {
        return;
    }
    let public = app.backend().directory_get(format!("/applications/{app_id}/public"));
    let assets = app.backend().directory_get(format!("/oauth2/applications/{app_id}/assets"));
    cx.spawn(async move |cx| {
        let public = public.await.ok();
        let (name, icon) = public.as_ref().map(|v| parse_public(app_id, v)).unwrap_or_default();
        let art = public.as_ref().and_then(|v| parse_art(app_id, v));
        let steam = public.as_ref().and_then(parse_steam);
        let splash = assets.await.ok().and_then(|v| parse_splash(app_id, &v));
        cx.update(|cx| {
            INFO.with(|m| m.borrow_mut().insert(app_id, AppInfo { name, icon, splash, art, steam }));
            cx.refresh_windows();
        });
    })
    .detach();
}

fn summary<H: AppHost>(app: &H, users: &[u64], size: f32) -> gpui::Div {
    let zoom = phoenix_theme::zoom();
    let (shown, more) = summary_len(users.len());
    let overlap = match size as u32 {
        56 => 14.,
        32 => 8.,
        _ => 6.,
    };
    let last = shown.saturating_sub(1);
    let mut row = div().flex().items_center();
    for (i, u) in users.iter().take(shown).enumerate() {
        let masked = i < last || more.is_some();
        row = row.child(div().flex_none().size(z(size)).when(masked, |d| d.mr(z(-overlap))).child(phoenix_ui_kit::avatar::avatar(app.user(Id(*u)), size * zoom)));
    }
    if let Some(n) = more {
        let (font, radius) = if size >= 56. { (24., 28.) } else { (12., size / 2.) };
        row = row.child(
            div()
                .flex_none()
                .h(z(size))
                .min_w(z(size))
                .px(z(8.))
                .rounded(z(radius))
                .bg(t(idx::BACKGROUND_BASE_LOWEST))
                .flex()
                .items_center()
                .justify_center()
                .text_size(z(font))
                .line_height(z(font))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(t(idx::TEXT_DEFAULT))
                .child(format!("+{n}")),
        );
    }
    row
}

pub fn tile<H: ActivityHost>(app: &H, app_id: u64, w: f32, h: f32, cx: &mut Context<H>) -> AnyElement {
    ensure(app, app_id, cx);
    let users = app
        .voice_channel()
        .and_then(|ch| channel_activities(app, ch).into_iter().find(|(a, _)| *a == app_id).map(|(_, u)| u))
        .unwrap_or_default();
    let names: Vec<SharedString> = users
        .iter()
        .filter(|u| app.user(Id(**u)).is_some())
        .map(|u| voice_user_name(app, Id(*u)))
        .collect();
    let shown: Vec<u64> = users.iter().copied().filter(|u| app.user(Id(*u)).is_some()).collect();
    let info = info(app_id);
    let p = size_class(w);
    let avatar = match p {
        2 => 56.,
        1 => 32.,
        _ => 24.,
    };
    let (sub_size, head_size) = match p {
        2 => ((14., 18.), (32., 40.)),
        1 => ((12., 16.), (20., 24.)),
        _ => ((0., 0.), (14., 18.)),
    };
    let label = tr!("call.join_activity");
    let button = div()
        .id(SharedString::from(format!("call-activity-join-{app_id}")))
        .flex_none()
        .rounded(z(8.))
        .border_1()
        .border_color(t(idx::CONTROL_OVERLAY_PRIMARY_BORDER_DEFAULT))
        .bg(t(idx::CONTROL_OVERLAY_PRIMARY_BACKGROUND_DEFAULT))
        .hover(|s| s.bg(t(idx::CONTROL_OVERLAY_PRIMARY_BACKGROUND_HOVER)))
        .text_color(t(idx::CONTROL_OVERLAY_PRIMARY_TEXT_DEFAULT))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .font_weight(FontWeight::MEDIUM)
        .map(|d| {
            if p == 2 {
                d.min_w(z(100.)).min_h(z(38.)).px(z(15.)).py(z(7.)).text_size(z(16.)).line_height(z(20.))
            } else {
                d.min_w(z(60.)).min_h(z(30.)).px(z(11.)).py(z(3.)).text_size(z(14.)).line_height(z(18.))
            }
        })
        .child(label.clone())
        .a11y_button(|| label)
        .on_click(cx.listener(move |a, _, _, cx| {
            cx.stop_propagation();
            if let Some(url) = a.voice_channel().map(|ch| join_url(a.call_guild(ch), ch)) {
                cx.open_url(&url);
            }
        }));
    let splash = div()
        .absolute()
        .inset_0()
        .bg(t(idx::OPACITY_BLACK_60))
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .child(summary(app, &shown, avatar))
        .when(p > 0, |d| {
            d.children(subheader(&names).map(|s| {
                div()
                    .mt(z(4.))
                    .text_size(z(sub_size.0))
                    .line_height(z(sub_size.1))
                    .text_color(t(idx::TEXT_DEFAULT))
                    .child(s)
            }))
        })
        .children(info.name.clone().map(|n| {
            div()
                .my(z(4.))
                .text_size(z(head_size.0))
                .line_height(z(head_size.1))
                .font_weight(FontWeight::BOLD)
                .text_color(t(idx::WHITE))
                .child(n)
        }))
        .child(div().mt(z(4.)).flex().child(button));
    div()
        .id(SharedString::from(format!("call-activity-{app_id}")))
        .relative()
        .w(z(w))
        .h(z(h))
        .flex_none()
        .rounded(z(8.))
        .overflow_hidden()
        .bg(t(idx::BACKGROUND_BASE_LOWEST))
        .children(info.splash.clone().map(|u| gpui::img(u).absolute().inset_0().size_full().object_fit(gpui::ObjectFit::Cover)))
        .child(splash)
        .into_any_element()
}

pub fn playing_app<H: AppHost>(app: &H, user: Id) -> Option<u64> {
    app.activities(user)?
        .iter()
        .find(|a| a.kind == ActivityKind::Playing)?
        .application_id
        .as_ref()?
        .parse()
        .ok()
}

pub fn badge<H: AppHost>(app: &H, user: Id, width: f32, cx: &mut gpui::App) -> Option<AnyElement> {
    let (shown, with_name) = badge_shown(width);
    if !shown {
        return None;
    }
    let app_id = playing_app(app, user)?;
    ensure(app, app_id, cx);
    let info = info(app_id);
    let icon = info.icon.clone()?;
    let name = info.name.clone();
    Some(
        div()
            .flex()
            .flex_initial()
            .items_center()
            .gap(z(4.))
            .min_w(z(20.))
            .min_h(z(20.))
            .when(with_name, |d| d.px(z(8.)).py(z(6.)))
            .when(!with_name, |d| d.p(z(6.)))
            .rounded(z(8.))
            .bg(t(idx::CONTROL_OVERLAY_SECONDARY_BACKGROUND_DEFAULT))
            .text_color(t(idx::CONTROL_OVERLAY_SECONDARY_TEXT_DEFAULT))
            .text_size(z(14.))
            .line_height(z(18.))
            .child(
                div()
                    .relative()
                    .flex_none()
                    .size(z(20.))
                    .rounded(z(4.))
                    .overflow_hidden()
                    .child(gpui::img(icon).size_full())
                    .child(div().absolute().inset_0().rounded(z(4.)).border_1().border_color(t(idx::BORDER_SUBTLE))),
            )
            .when(with_name, |d| d.children(name.map(|n| div().min_w_0().overflow_hidden().text_ellipsis().whitespace_nowrap().child(n))))
            .into_any_element(),
    )
}
