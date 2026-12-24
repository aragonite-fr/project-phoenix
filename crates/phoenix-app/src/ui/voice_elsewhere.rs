use phoenix_ui_kit::a11y::A11yExt as _;
use gpui::{AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled, div, svg};

use crate::{
    app::PhoenixApp,
    model::Id,
    theme::{c, generated::idx, m, tok, z},
};

pub fn reconnect_target(app: &PhoenixApp) -> Option<Id> {
    app.vc.voice_taken_elsewhere.filter(|ch| app.channels.contains_key(ch))
}

pub fn dismiss(app: &mut PhoenixApp, cx: &mut Context<PhoenixApp>) {
    app.vc.voice_taken_elsewhere = None;
    cx.notify();
}

fn reconnect(app: &mut PhoenixApp, cx: &mut Context<PhoenixApp>) {
    if let Some(ch) = reconnect_target(app) {
        app.join_voice(Some(ch), cx);
    }
}

pub fn notice(app: &PhoenixApp, cx: &mut Context<PhoenixApp>) -> Option<AnyElement> {
    app.vc.voice_taken_elsewhere?;
    let text = c(tok(idx::NOTICE_TEXT_WARNING));
    let close = div()
        .id("voice-elsewhere-close")
        .absolute()
        .top_0()
        .right_0()
        .size(z(36.))
        .flex()
        .items_center()
        .cursor_pointer()
        .a11y_button(|| crate::t!("common.close"))
        .on_click(cx.listener(|a, _, _, cx| dismiss(a, cx)))
        .child(svg().path(crate::icons::path("close-small")).size(z(18.)).text_color(text));
    let button = div()
        .id("voice-elsewhere-reconnect")
        .ml(z(10.))
        .h(z(24.))
        .px(z(10.))
        .flex()
        .items_center()
        .rounded(z(3.))
        .border_1()
        .border_color(c(tok(idx::STATUS_WARNING_TEXT)))
        .line_height(z(22.))
        .cursor_pointer()
        .hover(|s| s.bg(c(tok(idx::BACKGROUND_MOD_SUBTLE))))
        .a11y_button(|| crate::t!("voice.reconnect"))
        .on_click(cx.listener(|a, _, _, cx| reconnect(a, cx)))
        .child(crate::t!("voice.reconnect"));
    Some(
        div()
            .id("voice-elsewhere-notice")
            .absolute()
            .top_0()
            .right_0()
            .left(z(m::server_bar_w()))
            .h(z(crate::streamer::NOTICE_H))
            .pl(z(4.))
            .pr(z(28.))
            .bg(c(tok(idx::NOTICE_BACKGROUND_WARNING)))
            .border_t_1()
            .border_l_1()
            .border_color(c(tok(idx::APP_FRAME_BORDER)))
            .rounded_tl(z(8.))
            .flex()
            .items_center()
            .justify_center()
            .text_size(z(14.))
            .line_height(z(36.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(text)
            .child(close)
            .child(crate::t!("voice.taken_elsewhere"))
            .child(button)
            .into_any_element(),
    )
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use crate::{app::PhoenixApp, backend::Backend, mock::MockBackend, model::ChannelKind};

    #[gpui::test]
    fn another_session_taking_the_call_shows_the_notice_until_rejoin_or_close(cx: &mut gpui::TestAppContext) {
        let backend = Arc::new(MockBackend::synchronous());
        let ready = futures::executor::block_on(backend.login(crate::backend::Credentials::Token("x".into()))).unwrap();
        cx.update(gpui_component::init);
        let window = cx.add_window(|w, cx| PhoenixApp::new(backend.clone(), w, cx));
        window
            .update(cx, |app, _, cx| {
                app.apply_ready(ready, cx);
                let (g, voice) = app
                    .guilds
                    .iter()
                    .find_map(|g| app.guild_channels.get(&g.id)?.iter().copied().find(|c| app.channels[c].kind == ChannelKind::Voice).map(|c| (g.id, c)))
                    .unwrap();
                let me = app.me.id;
                app.apply_voice_state(Some(g), Some(voice), me, true);
                assert_eq!(app.vc.voice_channel, Some(voice));
                assert!(app.vc.voice_taken_elsewhere.is_none());
                app.apply_voice_state(Some(g), Some(voice), me, false);
                assert_eq!(app.vc.voice_channel, None);
                assert_eq!(app.vc.voice_taken_elsewhere, Some(voice));
                assert_eq!(super::reconnect_target(app), Some(voice));
                assert!(super::notice(app, cx).is_some());
                app.apply_voice_state(Some(g), None, me, false);
                assert_eq!(app.vc.voice_taken_elsewhere, Some(voice));
                app.apply_voice_state(Some(g), Some(voice), me, true);
                assert!(app.vc.voice_taken_elsewhere.is_none());
                assert!(super::notice(app, cx).is_none());
                app.apply_voice_state(Some(g), Some(voice), me, false);
                super::dismiss(app, cx);
                assert!(app.vc.voice_taken_elsewhere.is_none());
                app.apply_voice_state(Some(g), Some(voice), me, false);
                assert!(app.vc.voice_taken_elsewhere.is_none());
                let dm = app.dms[0];
                app.apply_voice_state(None, Some(dm), me, true);
                assert_eq!(app.vc.voice_channel, Some(dm));
                app.apply_voice_state(Some(g), Some(voice), me, false);
                assert_eq!(app.vc.voice_channel, Some(dm));
                app.apply_voice_state(None, Some(dm), me, false);
                assert_eq!(app.vc.voice_channel, None);
                assert_eq!(app.vc.voice_taken_elsewhere, Some(dm));
            })
            .unwrap();
    }
}
