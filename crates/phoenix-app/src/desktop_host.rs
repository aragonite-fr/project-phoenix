use crate::ui::chat::state::ChatActionsHost;
use gpui::{App, Context};
use phoenix_desktop::host::{DesktopHost, VoiceView};
use phoenix_desktop::notify::Target;
use phoenix_desktop::sounds::watch::Snap;

use crate::app::PhoenixApp;
use crate::model::{ChannelKind, Id, Presence};
use crate::voice::VoiceStatus;

fn voice_activities(channel: Option<Id>, guild: Option<Id>) -> Vec<(u64, Vec<u64>)> {
    let (Some(channel), Some(guild)) = (channel, guild) else { return Vec::new() };
    let mut out: Vec<(u64, Vec<u64>)> = phoenix_model::guild_live::get(guild.0)
        .activities
        .into_iter()
        .filter(|(_, a)| a.channel == Some(channel.0) && !a.users.is_empty())
        .map(|((_, app_id), mut a)| {
            a.users.sort_unstable();
            (app_id, a.users)
        })
        .collect();
    out.sort_unstable();
    out
}

impl DesktopHost for PhoenixApp {
    fn voice_view(&self) -> VoiceView {
        let app = self;
        let channel = app.vc.voice_channel;
        let ch = channel.and_then(|c| app.channels.get(&c));
        let guild_voice = ch.is_some_and(|c| c.guild.is_some());
        let in_call: &[Id] = channel.and_then(|c| app.parity.call_users.get(&c)).map(Vec::as_slice).unwrap_or_default();
        let others: Vec<Id> = if guild_voice {
            ch.map(|c| c.voice_users.iter().copied().filter(|u| *u != app.me.id).collect()).unwrap_or_default()
        } else {
            in_call.iter().copied().filter(|u| *u != app.me.id).collect()
        };
        let mut all = others.clone();
        all.push(app.me.id);
        let streamers = if channel.is_some() { all.into_iter().filter(|u| crate::ui::voice_panel::flags(*u).stream).collect() } else { Vec::new() };
        VoiceView {
            snap: Snap {
                deaf: app.vc.deafened,
                mute: app.vc.mic_muted,
                channel,
                stage: ch.is_some_and(|c| c.kind == ChannelKind::Stage),
                invited: ch.is_some_and(|c| c.kind == ChannelKind::Stage)
                    && phoenix_backend::stage::rts(crate::ui::voice_panel::flags(app.me.id)) == phoenix_backend::stage::Rts::Awaiting,
                afk: ch.and_then(|c| c.guild).and_then(|g| app.guilds.iter().find(|x| x.id == g)).is_some_and(|g| g.afk_channel == channel),
                connected: channel.is_some() && app.voice.status == VoiceStatus::Connected,
                reconnecting: channel.is_some() && app.voice.status == VoiceStatus::Reconnecting,
                video: channel.is_some() && crate::ui::voice_panel::flags(app.me.id).video,
                others,
                streamers,
                me: app.me.id,
                incoming: app.parity.incoming_call.is_some(),
                outgoing: false,
                activities: voice_activities(channel, ch.and_then(|c| c.guild)),
            },
            dm_alone: ch.is_some_and(|x| x.guild.is_none()) && in_call.len() < 2,
            selected: app.sel.channel.map(|i| i.0),
            sidebar: app.chat.thread.as_ref().map(|t| t.thread.id.0),
            dnd: app.presence == Presence::Dnd,
            quiet: app.prefs.synced.flag("quiet-mode"),
        }
    }

    fn ptt_cue_allowed(&self) -> bool {
        !(self.vc.voice_channel.is_none() || self.vc.mic_muted || self.vc.deafened)
    }

    fn open_notification(&mut self, target: Target, cx: &mut Context<Self>) {
        match target {
            Target::Channel(ch) => {
                if self.channels.contains_key(&Id(ch)) {
                    self.open_channel_chat(Id(ch), cx);
                }
            }
            Target::Message(ch, msg) => {
                if self.channels.contains_key(&Id(ch)) {
                    self.open_channel_chat(Id(ch), cx);
                    self.jump_to_message(Id(ch), Id(msg), cx);
                }
            }
            Target::Voice(ch) => {
                if self.channels.contains_key(&Id(ch)) {
                    self.join_voice(Some(Id(ch)), cx);
                }
            }
            Target::Event(g, event) => {
                self.select_guild(Some(Id(g)), cx);
                crate::ui::events::open(self, Id(g), cx);
                crate::ui::events::open_detail(Id(event), cx);
            }
            Target::Pending(user) => {
                self.parity.inbox.open = false;
                self.select_guild(None, cx);
                self.nav.friends_tab = crate::ui::home::data::FriendsTab::Pending;
                self.open_profile_modal(Id(user), cx);
            }
            Target::Dm(user) => self.open_dm_with(Id(user), cx),
        }
        cx.notify();
    }

    #[cfg(target_os = "linux")]
    fn tray_state(&self) -> phoenix_desktop::tray::TrayState {
        use phoenix_desktop::tray::{TrayState, unread_icon};
        let connected = self.vc.voice_channel.is_some();
        let pending = self.nav.pending_requests();
        let prefs = self.backend.notify_prefs();
        let guild_muted = |g: Id| prefs.as_ref().is_some_and(|p| p.is_guild_muted(Some(g.0)));
        let guilds = self.guilds.iter().map(|g| (g.unread, g.mentions, guild_muted(g.id)));
        let dms = self.channels.values().filter(|c| c.guild.is_none()).map(|c| (c.unread, c.mentions, c.muted));
        let (any_unread, mentions) = phoenix_desktop::tray::unread_totals(guilds.chain(dms));
        let f = if connected { crate::ui::voice_panel::flags(self.me.id) } else { Default::default() };
        TrayState {
            connected,
            muted: self.vc.mic_muted || self.vc.deafened,
            deafened: self.vc.deafened,
            speaking: connected && crate::voice::call::manager().control().transmitting(),
            server_mute: f.server_mute,
            suppress: f.suppress,
            server_deaf: f.server_deaf,
            unread: unread_icon(self.prefs.local.flag("badge", true), any_unread, mentions, pending),
            count: mentions + pending,
        }
    }

    #[cfg(target_os = "linux")]
    fn tray_command(&mut self, cmd: phoenix_desktop::tray::Cmd, cx: &mut Context<Self>) {
        use phoenix_desktop::tray::Cmd;
        match cmd {
            Cmd::CheckUpdates => {
                let include_beta = self.prefs.local.beta_channel;
                crate::updater::spawn_check(include_beta, cx);
            }
            Cmd::ToggleMute | Cmd::ToggleDeafen => {
                if cmd == Cmd::ToggleMute {
                    self.vc.mic_muted = !self.vc.mic_muted;
                } else {
                    self.vc.deafened = !self.vc.deafened;
                }
                crate::voice::sync_self_state(self);
                cx.notify();
            }
            Cmd::VoiceSettings => {
                crate::ui::settings::open(self, cx);
                if let Some(s) = self.settings.as_mut() {
                    s.page = crate::ui::settings::Page::VoiceVideo;
                }
                cx.notify();
            }
            Cmd::Quit | Cmd::Open | Cmd::Acknowledgements => {}
        }
    }

    fn quit(cx: &mut App) {
        crate::shortcuts::escape::quit_app(cx);
    }
}
