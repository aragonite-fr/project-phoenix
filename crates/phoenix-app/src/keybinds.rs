use gpui::Context;

use crate::{
    app::PhoenixApp,
    model::Id,
    ui::settings::Page,
    voice::{VoiceControl, prefs::InputMode},
};

pub use phoenix_desktop::keybinds::*;

pub fn edit(app: &mut PhoenixApp, id: u64, f: impl FnOnce(&mut Keybind), cx: &mut Context<PhoenixApp>) {
    crate::ui::settings::update_local(app, |p| {
        if let Some(k) = p.keybinds.iter_mut().find(|k| k.id == id) {
            f(k);
        }
    }, cx);
}

fn available(app: &PhoenixApp, action: Action) -> bool {
    match action {
        Action::SaveClip => app.clips.active(),
        Action::ToggleOverlay => phoenix_desktop::overlay::available()
            && app.screen == crate::app::Screen::Main
            && app.prefs.local.flag(crate::ui::game_overlay::ENABLED, false),
        _ => true,
    }
}

pub fn suspended(app: &PhoenixApp) -> bool {
    app.settings.as_ref().is_some_and(|s| matches!(s.page, Page::System | Page::Keybinds))
}

fn hold(app: &PhoenixApp, a: Action, down: bool) {
    let mode = crate::voice::prefs::prefs().lock().input_mode;
    match a {
        Action::PushToTalk | Action::PushToTalkPriority if mode == InputMode::PushToTalk => {
            if a == Action::PushToTalkPriority {
                crate::voice::call::manager().apply_control(None, VoiceControl::SetPriority(down));
            }
            crate::voice::call::manager().apply_control(None, VoiceControl::SetPttPressed(down));
            crate::sounds::watch::on_ptt(app, down);
        }
        Action::VadPriority if mode == InputMode::VoiceActivity => {
            crate::voice::call::manager().apply_control(None, VoiceControl::SetPriority(down));
        }
        Action::PushToMute if mode == InputMode::VoiceActivity && app.vc.voice_channel.is_some() => {
            drop(app.backend.voice_control(VoiceControl::SetMute(down || app.vc.mic_muted || app.vc.deafened)));
        }
        _ => {}
    }
}

fn trigger(app: &mut PhoenixApp, b: &Keybind, cx: &mut Context<PhoenixApp>) {
    match b.action {
        Action::ToggleMute => {
            app.vc.mic_muted = !app.vc.mic_muted;
            crate::voice::sync_self_state(app);
        }
        Action::ToggleDeafen => {
            app.vc.deafened = !app.vc.deafened;
            crate::voice::sync_self_state(app);
        }
        Action::ToggleVoiceMode => crate::voice::prefs::update(
            |p| p.input_mode = if p.input_mode == InputMode::PushToTalk { InputMode::VoiceActivity } else { InputMode::PushToTalk },
            true,
        ),
        Action::ToggleStreamerMode => {
            let on = crate::streamer::enabled(&app.prefs.local);
            crate::ui::settings::update_local(app, |p| {
                p.ui.insert("streamer".into(), u64::from(!on));
            }, cx);
        }
        Action::ToggleVoiceChannelChat if app.vc.voice_channel.is_some() => {
            crate::ui::call_view::toggle_chat(app.vc.voice_channel.unwrap_or_default());
        }
        Action::ToggleCamera if app.vc.voice_channel.is_some() => {
            let on = !crate::ui::voice_panel::flags(app.me.id).video;
            crate::ui::camera_preview::set_camera(app, on, cx);
        }
        Action::NavigateBack => app.history_step(true, cx),
        Action::NavigateForward => app.history_step(false, cx),
        Action::SwitchToVoiceChannel => {
            if let Some(ch) = b.channel.map(Id).filter(|c| app.channels.contains_key(c) && app.vc.voice_channel != Some(*c)) {
                app.select_channel(ch, cx);
            }
        }
        Action::DisconnectFromVoiceChannel if app.vc.voice_channel.is_some() => app.join_voice(None, cx),
        Action::SaveClip if app.clips.active() => crate::clips::save(app, cx),
        Action::ToggleOverlay if app.screen == crate::app::Screen::Main => crate::ui::game_overlay::toggle(app, cx),
        _ => return,
    }
    cx.notify();
}

impl KeybindHost for PhoenixApp {
    fn keybinds(&self) -> &[Keybind] {
        &self.prefs.local.keybinds
    }

    fn keybinds_suspended(&self) -> bool {
        suspended(self)
    }

    fn keybind_available(&self, action: Action) -> bool {
        available(self, action)
    }

    fn keybind_hold(&self, action: Action, down: bool) {
        hold(self, action, down);
    }

    fn keybind_trigger(&mut self, bind: &Keybind, cx: &mut Context<Self>) {
        trigger(self, bind, cx);
    }

    fn keybind_recorded(&mut self, id: u64, shortcut: String, cx: &mut Context<Self>) {
        edit(self, id, |b| b.shortcut = shortcut, cx);
    }

    fn apply_global_keybinds(list: Vec<(String, String, String)>) {
        crate::voice::call::manager().apply_control(None, VoiceControl::SetGlobalKeybinds(list));
    }
}
