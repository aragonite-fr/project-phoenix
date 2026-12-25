pub use phoenix_chat_ui::slash::{app_icon, name_query, next_nonce, nsfw_commands_allowed, popup, type_hint};
pub use phoenix_chat_ui::slash_state::{SlashHost, SlashUi, autocomplete_failed, autocomplete_result, cached_commands, command_active, ensure_loaded, message_commands, on_key, render, submit, user_commands};

use gpui::{Context, SharedString, Window};
use serde_json::Value;

use crate::{
    app::PhoenixApp,
    commands::{ParityReply, ParityRequest, SlashCommand, builtin, slash},
    model::Id,
    ui::chat::command_msg,
};

pub fn allow_nsfw(app: &PhoenixApp, ch: Id) -> bool {
    let adult = crate::ui::settings::account::info().adult;
    let target = app.nav.thread_parent(ch).unwrap_or(ch);
    let guild = app.channel_guild(ch).map(|g| {
        app.nav.extras.get(&target).is_some_and(|e| e.nsfw) || app.guilds.iter().find(|x| x.id == g).is_some_and(|x| x.age_restricted)
    });
    nsfw_commands_allowed(adult, guild, app.prefs.synced.flag("age-cmds"))
}

pub fn run_message_command(app: &mut PhoenixApp, cmd: SlashCommand, ch: Id, target: Id, cx: &mut Context<PhoenixApp>) {
    let guild = app.channels.get(&ch).and_then(|c| c.guild);
    let nonce = next_nonce();
    let bot = cmd.bot_id.or(cmd.app_id).unwrap_or(Id(0));
    command_msg::track(nonce, command_msg::Pending { channel: ch, app_name: cmd.app_name.clone(), phase: command_msg::Phase::Sending, interaction: None });
    let ph = command_msg::placeholder(app, ch, nonce, bot, &cmd.name, cmd.kind, (cmd.kind == 2).then_some(target));
    app.append_message(ph, cx);
    let fut = app.backend.parity(ParityRequest::ContextCommand { guild, channel: ch, command: cmd.raw.clone(), target, nonce });
    cx.spawn(async move |this, cx| {
        if let Err(e) = fut.await {
            let _ = this.update(cx, |a, cx| {
                command_msg::set_phase(nonce, command_msg::Phase::Failed(Some(crate::t!("slash.failed", e = e.user_message()).to_string())));
                a.refresh_message(ch, Id(nonce));
                cx.notify();
            });
        }
    })
    .detach();
    cx.notify();
}

pub fn builtins(app: &PhoenixApp) -> Vec<SlashCommand> {
    let Some(ch) = app.sel.channel else { return vec![] };
    builtin::list(&builtin::context(app, ch))
}

impl SlashHost for PhoenixApp {    fn slash_legacy(&self) -> bool {
        super::rich_input::legacy(self)
    }
    fn slash_allow_nsfw(&self, ch: Id) -> bool {
        allow_nsfw(self, ch)
    }
    fn slash_builtins(&self) -> Vec<SlashCommand> {
        builtins(self)
    }
    fn slash_set_error(&mut self, error: Option<SharedString>) {
        self.chat.error = error;
    }
    fn slash_fetch(&self, ch: Id, cx: &mut Context<Self>) {
        let guild = self.channels.get(&ch).and_then(|c| c.guild);
        let fut = self.backend.parity(ParityRequest::Commands { guild, channel: ch });
        cx.spawn(async move |this, cx| {
            let list = match fut.await {
                Ok(ParityReply::Commands(v)) => v,
                _ => Vec::new(),
            };
            let _ = this.update(cx, |_, cx| {
                phoenix_chat_ui::slash_state::loaded(ch, list, cx);
                cx.notify();
            });
        })
        .detach();
    }
    fn slash_autocomplete(&self, ch: Id, cmd: &SlashCommand, options: Value, nonce: u64, cx: &mut Context<Self>) {
        let guild = self.channels.get(&ch).and_then(|c| c.guild);
        let fut = self.backend.parity(ParityRequest::Autocomplete { guild, channel: ch, command: cmd.raw.clone(), options, nonce });
        cx.spawn(async move |_, _| {
            let _ = fut.await;
        })
        .detach();
    }
    fn slash_run(&mut self, cmd: SlashCommand, vals: Vec<Value>, ch: Id, window: &mut Window, cx: &mut Context<Self>) {
        if cmd.builtin() {
            if cmd.id == "-4" {
                let message = builtin::text(&vals, "message");
                if message.is_empty() {
                    return;
                }
                self.composer.update(cx, |s, cx| s.set_value("", window, cx));
                self.chat.error = None;
                let fut = self.backend.send_tts_message(ch, message);
                cx.spawn(async move |this, cx| match fut.await {
                    Ok(m) => {
                        let _ = this.update(cx, |a, cx| a.append_message(m, cx));
                    }
                    Err(e) => {
                        let _ = this.update(cx, |a, cx| {
                            a.chat.error = Some(crate::t!("slash.failed", e = e.user_message()));
                            cx.notify();
                        });
                    }
                })
                .detach();
                cx.notify();
                return;
            }
            if let Some(content) = builtin::content(&cmd.id, &vals) {
                self.composer.update(cx, |s, cx| s.set_value("", window, cx));
                self.chat.error = None;
                let fut = self.backend.send_message(ch, content, None);
                cx.spawn(async move |this, cx| match fut.await {
                    Ok(m) => {
                        let _ = this.update(cx, |a, cx| a.append_message(m, cx));
                    }
                    Err(e) => {
                        let _ = this.update(cx, |a, cx| {
                            a.chat.error = Some(crate::t!("slash.failed", e = e.user_message()));
                            cx.notify();
                        });
                    }
                })
                .detach();
                cx.notify();
                return;
            }
            self.composer.update(cx, |s, cx| s.set_value("", window, cx));
            self.chat.error = None;
            cx.notify();
            return;
        }
        let options = slash::wrap(&cmd.path, vals);
        let guild = self.channels.get(&ch).and_then(|c| c.guild);
        let nonce = next_nonce();
        let bot = cmd.bot_id.or(cmd.app_id).unwrap_or(Id(0));
        command_msg::track(
            nonce,
            command_msg::Pending { channel: ch, app_name: cmd.app_name.clone(), phase: command_msg::Phase::Sending, interaction: None },
        );
        let ph = command_msg::placeholder(self, ch, nonce, bot, &cmd.name, cmd.kind, None);
        self.append_message(ph, cx);
        let fut = self.backend.parity(ParityRequest::RunCommand { guild, channel: ch, command: cmd.raw.clone(), options, nonce });
        self.composer.update(cx, |s, cx| s.set_value("", window, cx));
        self.chat.error = None;
        cx.spawn(async move |this, cx| {
            if let Err(e) = fut.await {
                let _ = this.update(cx, |a, cx| {
                    command_msg::set_phase(nonce, command_msg::Phase::Failed(Some(crate::t!("slash.failed", e = e.user_message()).to_string())));
                    a.refresh_message(ch, Id(nonce));
                    cx.notify();
                });
            }
        })
        .detach();
        cx.notify();
    }
}
