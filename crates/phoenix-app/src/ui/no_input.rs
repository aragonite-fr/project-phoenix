use phoenix_ui_kit::a11y::A11yExt as _;
use std::sync::atomic::{AtomicBool, Ordering};

use gpui::{AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled, div, svg};

use crate::{
    app::PhoenixApp,
    model::ChannelKind,
    theme::{c, generated::idx, m, tok, z},
    ui::modals::{Form, Modal},
    voice::{VoiceStatus, prefs::InputMode},
};

pub const ERROR_CODE: u32 = 3002;
pub const HELP_ARTICLE: &str = "214925018";
pub const ERROR_CODES_ARTICLE: &str = "30952914470807";
pub const PREF: &str = "vo-silent";

static DISMISSED: AtomicBool = AtomicBool::new(false);

pub fn article(id: &str) -> String {
    format!("https://support.discord.com/hc/{}/articles/{id}", crate::i18n::locale().to_lowercase())
}

pub fn active(app: &PhoenixApp) -> bool {
    let Some(ch) = app.vc.voice_channel else { return false };
    let Some(chan) = app.channels.get(&ch) else { return false };
    let suppressed = chan.kind == ChannelKind::Stage && crate::ui::voice_panel::flags(app.me.id).suppress;
    app.voice.status == VoiceStatus::Connected
        && !app.voice.input_detected_once
        && crate::voice::prefs::prefs().lock().input_mode == InputMode::VoiceActivity
        && app.prefs.local.flag(PREF, true)
        && app.voice.input_detected == Some(false)
        && !suppressed
        && !app.vc.mic_muted
}

pub fn shown(app: &PhoenixApp) -> bool {
    !DISMISSED.load(Ordering::Relaxed) && active(app)
}

fn close(_app: &mut PhoenixApp, cx: &mut Context<PhoenixApp>) {
    DISMISSED.store(true, Ordering::Relaxed);
    crate::actions::open_modal(
        Modal::Form(Form {
            title: crate::t!("voice.no_input.modal_title"),
            subtitle: Some(crate::t!("voice.no_input.modal_body")),
            fields: Vec::new(),
            choices: Vec::new(),
            choice: None,
            check: Some((crate::t!("voice.no_input.never_show"), false)),
            submit: crate::t!("common.okay"),
            danger: false,
            preview: None,
            width: 440.,
            on_submit: std::rc::Rc::new(|a: &mut PhoenixApp, v: Vec<String>, _, cx: &mut Context<PhoenixApp>| {
                if v.last().is_some_and(|s| s == "1") {
                    crate::ui::settings::update_local(a, |p| {
                        p.ui.insert(PREF.to_owned(), 0);
                    }, cx);
                }
                cx.notify();
            }),
        }),
        None,
    );
    cx.notify();
}

fn visit_settings(app: &mut PhoenixApp, cx: &mut Context<PhoenixApp>) {
    crate::ui::settings::open(app, cx);
    if let Some(s) = app.settings.as_mut() {
        s.page = crate::ui::settings::Page::VoiceVideo;
    }
    cx.notify();
}

pub fn notice(app: &PhoenixApp, cx: &mut Context<PhoenixApp>) -> Option<AnyElement> {
    if !shown(app) {
        return None;
    }
    let text = c(tok(idx::NOTICE_TEXT_CRITICAL));
    let close_btn = div()
        .id("no-input-close")
        .absolute()
        .top_0()
        .right_0()
        .size(z(36.))
        .flex()
        .items_center()
        .cursor_pointer()
        .a11y_button(|| crate::t!("common.close"))
        .on_click(cx.listener(|a, _, _, cx| close(a, cx)))
        .child(svg().path(crate::icons::path("close-small")).size(z(18.)).text_color(text));
    let code = div()
        .id("no-input-code")
        .ml(z(8.))
        .font_weight(FontWeight::SEMIBOLD)
        .cursor_pointer()
        .a11y_button(|| crate::t!("voice.no_input.error", errorCode = ERROR_CODE.to_string()))
        .on_click(|_, _, cx| cx.open_url(&article(ERROR_CODES_ARTICLE)))
        .child(crate::t!("voice.no_input.error", errorCode = ERROR_CODE.to_string()));
    let button = div()
        .id("no-input-settings")
        .ml(z(10.))
        .h(z(24.))
        .px(z(10.))
        .flex()
        .items_center()
        .rounded(z(3.))
        .border_1()
        .border_color(text)
        .line_height(z(22.))
        .cursor_pointer()
        .hover(|s| s.bg(c(tok(idx::BACKGROUND_MOD_SUBTLE))))
        .a11y_button(|| crate::t!("voice.no_input.visit_settings"))
        .on_click(cx.listener(|a, _, _, cx| visit_settings(a, cx)))
        .child(crate::t!("voice.no_input.visit_settings"));
    Some(
        div()
            .id("no-input-notice")
            .absolute()
            .top_0()
            .right_0()
            .left(z(m::server_bar_w()))
            .h(z(crate::streamer::NOTICE_H))
            .pl(z(4.))
            .pr(z(28.))
            .bg(c(tok(idx::NOTICE_BACKGROUND_CRITICAL)))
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
            .child(close_btn)
            .child(crate::t!("voice.no_input.text"))
            .child(code)
            .child(button)
            .into_any_element(),
    )
}

#[cfg(test)]
pub fn reset_dismissed() {
    DISMISSED.store(false, Ordering::Relaxed);
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use crate::{app::PhoenixApp, backend::Backend, mock::MockBackend, model::ChannelKind, voice::{VoiceStatus, VoiceUiEvent}};

    #[gpui::test]
    fn silent_mic_shows_the_warning_only_while_its_conditions_hold(cx: &mut gpui::TestAppContext) {
        let backend = Arc::new(MockBackend::synchronous());
        let ready = futures::executor::block_on(backend.login(crate::backend::Credentials::Token("x".into()))).unwrap();
        cx.update(gpui_component::init);
        let window = cx.add_window(|w, cx| PhoenixApp::new(backend.clone(), w, cx));
        window
            .update(cx, |app, _, cx| {
                app.apply_ready(ready, cx);
                super::reset_dismissed();
                let voice = app.guilds.iter().find_map(|g| app.guild_channels.get(&g.id)?.iter().copied().find(|c| app.channels[c].kind == ChannelKind::Voice)).unwrap();
                app.vc.voice_channel = Some(voice);
                app.vc.mic_muted = false;
                app.voice.apply(VoiceUiEvent::Status(VoiceStatus::Connected));
                assert!(!super::active(app));
                app.voice.apply(VoiceUiEvent::InputDetected(false));
                assert!(super::active(app));
                assert!(super::notice(app, cx).is_some());
                app.vc.mic_muted = true;
                assert!(!super::active(app));
                app.vc.mic_muted = false;
                app.prefs.local.ui.insert(super::PREF.to_owned(), 0);
                assert!(!super::active(app));
                app.prefs.local.ui.remove(super::PREF);
                app.voice.apply(VoiceUiEvent::InputDetected(true));
                assert!(!super::active(app));
                app.voice.apply(VoiceUiEvent::InputDetected(false));
                assert!(!super::active(app), "the client only warns until input was heard once on this connection");
                app.voice.apply(VoiceUiEvent::Status(VoiceStatus::Idle));
                app.voice.apply(VoiceUiEvent::Status(VoiceStatus::Connected));
                app.voice.apply(VoiceUiEvent::InputDetected(false));
                assert!(super::active(app));
                super::DISMISSED.store(true, std::sync::atomic::Ordering::Relaxed);
                assert!(!super::shown(app));
                assert!(super::notice(app, cx).is_none());
                super::reset_dismissed();
            })
            .unwrap();
    }
}
