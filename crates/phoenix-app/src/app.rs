use phoenix_chat_ui::{actions::DetachChat as _, history::HistoryHost as _};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
    time::{Duration, Instant},
};

use chrono::Local;
use futures::StreamExt;
use gpui::{
    App, AppContext, Context, Entity, FocusHandle, Focusable, IntoElement, KeyBinding,
    ListAlignment, ListState, ParentElement, Render, SharedString, Styled, Subscription, Window,
    actions, div, prelude::*, px,
};
use gpui_component::input::{InputEvent, InputState};

use crate::{
    backend::{AppEvent, Backend, Credentials, EventSink, ReadyData},
    grouping,
    model::*,
    richtext::{self, RenderedMessage},
    theme::{Palette, c},
    ui,
};

mod compose;
mod events;
mod history;
mod init;
mod members;
mod resolver;
mod frame;
mod render;
mod session;
mod tick;
mod shell;
mod shell_host;

actions!(phoenix, [QuickSwitcher, Escape, EditLast, ToggleMembers]);

pub const CONTEXT: &str = "PhoenixApp";

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new(crate::shortcuts::platform_keys("ctrl-k"), QuickSwitcher, Some(CONTEXT)),
        KeyBinding::new(crate::shortcuts::platform_keys("ctrl-,"), ui::settings::OpenSettings, Some(CONTEXT)),
        KeyBinding::new("escape", Escape, Some(CONTEXT)),
        KeyBinding::new(crate::shortcuts::platform_keys("ctrl-u"), ToggleMembers, Some(CONTEXT)),
    ]);
    crate::shortcuts::bind_keys(cx);
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    Login,
    Main,
}

pub use phoenix_backend::state::lists::{MemberRow, SidebarRow};

pub use phoenix_chat_ui::history::ChannelMessages;

pub use crate::ui::switcher::Switcher;

pub struct PhoenixApp {
    pub backend: Arc<dyn Backend>,
    pub screen: Screen,
    pub focus: FocusHandle,
    pub window_focused: bool,
    pub(crate) profile_fx_clock: ui::profile_fx::PlaybackClock,

    pub login: crate::auth::LoginForm,
    pub boot: crate::ui::boot::Boot,

    pub me: User,
    pub users: HashMap<Id, User>,
    pub guilds: Vec<Guild>,
    pub channels: HashMap<Id, Channel>,
    pub guild_channels: HashMap<Id, Vec<Id>>,
    pub dms: Vec<Id>,
    pub roles: HashMap<Id, Vec<Role>>,
    pub members: HashMap<Id, Vec<Member>>,
    pub presences: HashMap<Id, Presence>,
    pub messages: HashMap<Id, ChannelMessages>,

    pub sel: phoenix_backend::state::selection::Selection,
    pub side: phoenix_backend::state::side::SideState,
    pub nav: crate::ui::home::data::NavState,

    pub lists: phoenix_backend::state::lists::ListsSlice,


    pub composer: Entity<gpui_component::input::TextareaState>,
    pub composing: phoenix_backend::state::compose::ComposeState,

    pub presence: Presence,
    pub vc: phoenix_backend::state::voice::VoiceSlice,
    pub activity: crate::activity::Activities,
    pub clips: crate::clips::Clips,
    pub voice: crate::voice::VoiceUi,
    pub people: crate::presence::People,

    pub switcher: Option<Switcher>,
    pub settings: Option<ui::settings::SettingsState>,
    pub prefs: ui::settings::Prefs,
    pub login_ui: crate::auth::LoginUi,
    pub chat: crate::ui::chat::ChatState,
    pub parity: crate::commands::ParityUi,
    pub view: phoenix_backend::state::view::ViewSlice,
    pub(crate) regions: Option<ui::region::Regions>,
    _subs: Vec<Subscription>,
}

pub(crate) use resolver::Resolver;
pub use phoenix_i18n::stamps::format_time_full;
pub(crate) use phoenix_i18n::stamps::{format_day, format_time_short};

impl PhoenixApp {
    pub fn new(backend: Arc<dyn Backend>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut login = crate::auth::LoginForm::new(window, cx);
        let max_rows = ((f32::from(window.viewport_size().height) * 0.5 / 22.).floor() as usize).max(2);
        let composer = cx.new(|cx| gpui_component::input::TextareaState::new(window, cx).auto_grow(1, max_rows).submit_on_enter(true));

        let init::Wiring { subs, message_list, logging_in } =
            init::wire(&backend, &composer, [&login.email, &login.password, &login.token, &login.mfa, &login.phone], window, cx);
        login.busy = logging_in;

        let utc_offset = Local::now().offset().local_minus_utc() as i64;
        let (self_mute, self_deaf) = {
            let p = crate::voice::prefs::prefs().lock();
            (p.self_mute, p.self_deaf)
        };
        let window_focused = window.is_window_active();
        backend.set_activity(window_focused, false);
        Self {
            backend,
            window_focused,
            profile_fx_clock: ui::profile_fx::PlaybackClock::new(window_focused),
            screen: Screen::Login,
            focus: cx.focus_handle(),
            login,
            boot: crate::ui::boot::new(),
            me: User {
                id: Id(0),
                name: "".into(),
                display_name: "".into(),
                avatar: ImageRef::Default(0),
                bot: false,
                verified_bot: false,
                flags: 0,
                tag: None,
                tag_guild: None,
                nameplate: None,
                name_style: None,
                decoration: None,
            },
            users: HashMap::new(),
            guilds: Vec::new(),
            channels: HashMap::new(),
            guild_channels: HashMap::new(),
            dms: Vec::new(),
            roles: HashMap::new(),
            members: HashMap::new(),
            presences: HashMap::new(),
            messages: HashMap::new(),
            sel: Default::default(),
            side: Default::default(),
            nav: Default::default(),
            lists: phoenix_backend::state::lists::ListsSlice::new(message_list),
            composer,
            composing: Default::default(),
            presence: Presence::Online,
            vc: phoenix_backend::state::voice::VoiceSlice { mic_muted: self_mute, deafened: self_deaf, ..Default::default() },
            clips: Default::default(),
            voice: Default::default(),
            people: Default::default(),
            activity: Default::default(),
            switcher: None,
            chat: Default::default(),
            parity: Default::default(),
            view: phoenix_backend::state::view::ViewSlice::new(utc_offset),
            settings: None,
            prefs: ui::settings::load_prefs(),
            login_ui: Default::default(),
            regions: None,
            _subs: subs,
        }
    }

    pub fn apply_ready(&mut self, r: ReadyData, cx: &mut Context<Self>) {
        if self.login_ui.adding {
            crate::actions::close_modal();
            crate::ui::modals::add_account::end(self);
        }
        self.persist_chat_position();
        let mine = self.people.activities.remove(&r.me.id);
        let known_presences = std::mem::take(&mut self.presences);
        let known_activities = std::mem::take(&mut self.people.activities);
        let old_voice: HashMap<Id, Vec<Id>> = self
            .channels
            .values()
            .filter(|c| c.guild.is_some() && !c.voice_users.is_empty())
            .map(|c| (c.id, c.voice_users.clone()))
            .collect();
        let in_call = self.vc.voice_channel;
        self.clear_session();
        if let Some(a) = mine {
            self.people.custom_status = a.iter().find(|x| x.kind == crate::presence::ActivityKind::Custom).and_then(|x| x.state.clone());
            self.people.activities.insert(r.me.id, a);
        }
        let mine_status = known_presences.get(&r.me.id).copied();
        self.presences = known_presences;
        self.presences.extend(r.presences);
        for (u, a) in known_activities {
            self.people.activities.entry(u).or_insert(a);
        }
        if self.me.id != r.me.id {
            self.presence = Presence::Online;
        }
        self.me = r.me;
        if let Some(p) = mine_status {
            self.presence = p;
        }
        self.users = r.users.into_iter().map(|u| (u.id, u)).collect();
        self.guilds = r.guilds;
        for (g, roles) in r.roles {
            self.roles.insert(g, roles);
        }
        crate::app::members::roles_changed();
        for mut ch in r.channels {
            if let Some(g) = ch.guild {
                self.guild_channels.entry(g).or_default().push(ch.id);
            }
            if ch.voice_users.is_empty()
                && ch.guild.is_some()
                && let Some(old) = old_voice.get(&ch.id)
            {
                ch.voice_users = old.clone();
            }
            if ch.guild.is_some() {
                for (u, _) in self.vc.pending_voice.iter().filter(|(_, c)| **c == ch.id) {
                    if !ch.voice_users.contains(u) {
                        ch.voice_users.push(*u);
                    }
                }
            }
            self.channels.insert(ch.id, ch);
        }
        for list in self.guild_channels.values_mut() {
            list.sort_by_key(|id| self.channels[id].position);
        }
        self.vc.voice_channel = self.vc.pending_own_voice.take().or(in_call);
        crate::voice::roster::reapply(self);
        if self.vc.voice_channel.is_some() {
            crate::ui::voice_effects::prewarm();
        }
        for ch in r.dm_channels {
            if ch.guild.is_none() && !self.channels.contains_key(&ch.id) {
                self.dms.push(ch.id);
                self.channels.insert(ch.id, ch);
            }
        }
        self.lists.guild_list.reset(self.guilds.len() + 5);
        self.screen = Screen::Main;
        self.nav_after_ready();
        self.refresh_relationships(cx);
        let first = self.guilds.first().map(|g| g.id);
        self.select_guild(first, cx);
        ui::settings::on_ready(self, cx);
        let experiments = self.backend.user_experiments();
        cx.spawn(async move |_, _| {
            if let Ok(list) = experiments.await {
                let menu = phoenix_ui_kit::context_menu::MANA_EXPERIMENT;
                phoenix_ui_kit::context_menu::set_mana(phoenix_api::rest::experiments::bucket(&list, menu) == 1);
            }
        })
        .detach();
    }

    pub fn select_guild(&mut self, guild: Option<Id>, cx: &mut Context<Self>) {
        crate::ui::discovery::close();
        crate::memory::release_soon();
        self.sel.guild = guild;
        self.side.favorites_view = false;
        self.rebuild_sidebar();
        self.rebuild_members();
        self.backend.select_guild(guild).detach_ok_chat();
        let target = self.guild_target(guild);
        self.nav.home_target(guild, target.is_some());
        if let Some(t) = target {
            self.open_channel_chat(t, cx);
        } else {
            self.remember_chat_position();
            self.chat.create_thread = None;
            self.sel.channel = None;
            crate::ui::search::on_context_change(self, cx);
            self.lists.message_list.reset(0);
            self.save_nav_prefs();
        }
        ui::join_flow::offer_onboarding(self, cx);
        cx.notify();
    }

    pub(crate) fn guild_target(&self, guild: Option<Id>) -> Option<Id> {
        let lurking = guild.is_some_and(ui::join_flow::is_lurking);
        phoenix_backend::state::channel_target::guild_target(&self.channels, &self.guild_channels, &self.sel.last_channel, guild, lurking)
    }

    pub fn is_trap_channel(&self, id: Id) -> bool {
        phoenix_backend::state::channel_target::is_trap(&self.channels, id)
    }

    pub(crate) fn refuse_trap_in_agent_session(&self, id: Id) {
        if phoenix_api::rest::guard::agent_session() && self.is_trap_channel(id) {
            let msg = format!("agent session tried to open the trap channel {}; stopping before anything is sent", id.0);
            tracing::error!("{msg}");
            eprintln!("{msg}");
            std::process::exit(70);
        }
    }

    pub(crate) fn refresh_guild_mentions(&mut self, guild: Option<Id>) {
        let Some(g) = guild else { return };
        let n = self.guild_channels.get(&g).map_or(0, |l| l.iter().filter_map(|c| self.channels.get(c)).map(|c| c.mentions).sum());
        if let Some(gg) = self.guilds.iter_mut().find(|x| x.id == g) {
            gg.mentions = n;
        }
    }

    pub fn select_channel(&mut self, id: Id, cx: &mut Context<Self>) {
        self.refuse_trap_in_agent_session(id);
        crate::memory::release_soon();
        let Some(ch) = self.channels.get(&id) else { return };
        if matches!(ch.kind, ChannelKind::Voice | ChannelKind::Stage) {
            if ch.guild.is_some_and(ui::join_flow::is_lurking) {
                self.open_channel_chat(id, cx);
                return;
            }
            if self.voice_switch_needs_confirm(id) {
                self.confirm_voice_switch(id, cx);
                return;
            }
            self.enter_voice_channel(id, cx);
            return;
        }
        self.open_channel_chat(id, cx);
    }

    pub(crate) fn enter_voice_channel(&mut self, id: Id, cx: &mut Context<Self>) {
        self.join_voice(Some(id), cx);
        self.open_channel_chat(id, cx);
        crate::ui::call_view::show(id);
    }

    pub fn voice_switch_needs_confirm(&self, target: Id) -> bool {
        let Some(cur) = self.vc.voice_channel else { return false };
        if cur == target || !self.prefs.local.flag("vo-switch-warn", true) {
            return false;
        }
        let guild = self.channels.get(&target).and_then(|c| c.guild);
        let afk = guild.and_then(|g| self.guilds.iter().find(|x| x.id == g)).and_then(|g| g.afk_channel);
        afk != Some(cur)
    }

    fn confirm_voice_switch(&mut self, id: Id, cx: &mut Context<Self>) {
        crate::actions::open_modal(ui::modals::Modal::VoiceSwitch(ui::modals::voice_pick::VoiceSwitch { channel: id, dont_ask: false }), None);
        cx.notify();
    }

    fn unload_left_channels(&mut self, current: Id) {
        let shown = [Some(current), self.chat.thread.as_ref().map(|t| t.thread.id)];
        let shown: Vec<Id> = shown.into_iter().flatten().collect();
        let (backend, positions) = (&self.backend, &self.nav.scroll_positions);
        phoenix_chat_ui::history_cache::unload_left(&mut self.messages, &shown, |k, e| {
            let near_end = |p: &phoenix_home_ui::state::ScrollPosition| {
                e.index_of(p.message).is_some_and(|i| i + phoenix_chat_ui::history_cache::PAGE_LEN >= e.msgs.len())
            };
            positions.get(&k).is_none_or(near_end) && backend.page_is_fresh(k)
        });
    }

    pub fn open_channel_chat(&mut self, id: Id, cx: &mut Context<Self>) {
        self.refuse_trap_in_agent_session(id);
        self.remember_chat_position();
        crate::ui::discovery::close();
        crate::ui::favorites::on_channel_opened(self, id);
        crate::commands::state::remember_read_mark(self, id);
        let Some(ch) = self.channels.get_mut(&id) else { return };
        if self.window_focused {
            ch.unread = false;
            ch.mentions = 0;
        }
        let guild = ch.guild;
        if self.window_focused {
            self.refresh_guild_mentions(guild);
        }
        if guild != self.sel.guild {
            self.sel.guild = guild;
            self.rebuild_sidebar();
            self.rebuild_members();
            ui::join_flow::offer_onboarding(self, cx);
        }
        if self.sel.channel != Some(id) {
            self.chat.create_thread = None;
        }
        self.sel.channel = Some(id);
        crate::ui::search::on_context_change(self, cx);
        crate::notifications::clear(id.0);
        crate::ui::chat::voice_message::on_channel_change(self, cx);
        crate::ui::switcher::visit(self, id);
        if !guild.is_some_and(ui::join_flow::is_lurking) {
            self.sel.last_channel.insert(guild, id);
            self.nav_channel_selected(guild);
        }
        self.composing.replying_to = None;
        self.composing.editing = None;
        self.chat_on_select(id, cx);
        self.update_typing_label();
        self.backend.select_channel(id).detach_ok_chat();
        let tick = self.messages.values().map(|e| e.last_used).max().unwrap_or(0) + 1;
        let entry = self.messages.entry(id).or_default();
        entry.last_used = tick;
        self.lists.message_list.reset(entry.msgs.len() + 1);
        self.unload_left_channels(id);
        phoenix_chat_ui::history_cache::trim(&mut self.messages, id);
        crate::perf::channel_opened(id.0);
        if !self.messages.get(&id).is_some_and(|e| e.loaded_once) {
            phoenix_chat_ui::history::fill_from_page(self, id, cx);
        }
        let entry = self.messages.entry(id).or_default();
        let cached = entry.loaded_once;
        let now = chrono::Utc::now().timestamp();
        let exp = |u: &SharedString| crate::media::signed_url_expired(u, now);
        let stale = cached
            && entry.msgs.iter().rev().take(50).any(|m| {
                m.attachments.iter().any(|a| exp(&a.url) || exp(&a.original))
                    || m.embeds.iter().any(|e| e.thumbnail.iter().chain(&e.image).chain(&e.images).chain(&e.video).any(|x| exp(&x.url)))
            });
        if cached {
            crate::perf::channel_messages_ready(id.0, "memory");
        }
        if !entry.loaded_once && !entry.loading {
            entry.loading = true;
            crate::history_ui::load_first_page(self, id, cx);
        }
        if cached {
            crate::commands::state::apply_read_mark(self, id);
            self.restore_chat_position(id, cx);
            if stale {
                self.backend.prefetch_messages(id);
            }
        }
        cx.notify();
    }

    pub fn load_older(&mut self, cx: &mut Context<Self>) {
        crate::history_ui::load_older(self, cx);
    }

    pub(crate) fn resolver(&self) -> Resolver<'_> {
        Resolver { users: &self.users, channels: &self.channels, roles: &self.roles, members: &self.members, soundboard_sounds: &[], me: self.me.id, guild: self.sel.guild, guilds: &self.guilds, nav: &self.nav }
    }

    pub(crate) fn resolver_with_sounds<'a>(&'a self, sounds: &'a [crate::model::SoundboardSound], channel: Id) -> Resolver<'a> {
        let guild = self.channels.get(&channel).or_else(|| self.nav.find_thread(channel)).and_then(|c| c.guild).or(self.sel.guild);
        Resolver { users: &self.users, channels: &self.channels, roles: &self.roles, members: &self.members, soundboard_sounds: sounds, me: self.me.id, guild, guilds: &self.guilds, nav: &self.nav }
    }


    pub fn apply_voice_state(&mut self, guild: Option<Id>, channel: Option<Id>, user: Id, own: bool) {
        let in_dm_call = self.parity.call_users.values().any(|users| users.contains(&user));
        let guild = guild
            .or_else(|| channel.and_then(|c| self.channels.get(&c)).and_then(|c| c.guild))
            .or_else(|| (channel.is_none() && !in_dm_call).then(|| self.channels.values().find(|c| c.voice_users.contains(&user)).and_then(|c| c.guild)).flatten());
        let call_guild = self.vc.voice_channel.and_then(|c| self.channels.get(&c)).map(|c| c.guild);
        if guild.is_none() {
            let dm = channel.filter(|c| self.channels.get(c).is_some_and(|x| x.guild.is_none()));
            crate::commands::state::call_voice_state(&mut self.parity.call_users, dm, user);
        }
        if guild.is_some() && call_guild == Some(guild) {
            crate::voice::roster::forget(user);
        }
        match (guild, channel) {
            (Some(g), _) => {
                for ch in self.channels.values_mut().filter(|c| c.guild == Some(g)) {
                    ch.voice_users.retain(|u| *u != user);
                }
                self.vc.pending_voice.remove(&user);
                if let Some(c) = channel.and_then(|c| self.channels.get_mut(&c)) {
                    c.voice_users.push(user);
                } else if let Some(c) = channel {
                    self.vc.pending_voice.insert(user, c);
                }
            }
            (None, Some(c)) if !self.channels.contains_key(&c) => {
                self.vc.pending_voice.insert(user, c);
            }
            _ => {}
        }
        if user == self.me.id && !own && channel.is_some() && call_guild == Some(guild) {
            crate::voice::roster::reset(self);
            self.vc.voice_taken_elsewhere = self.vc.voice_channel;
            self.vc.voice_channel = None;
            self.vc.pending_own_voice = None;
        }
        if user == self.me.id && own {
            let stale_leave = channel.is_none() && guild.is_some() && call_guild.is_some_and(|g| g != guild);
            if !stale_leave {
                let prev = self.vc.voice_channel;
                if channel != prev {
                    crate::voice::roster::reset(self);
                }
                if channel.is_some() {
                    crate::ui::voice_effects::prewarm();
                    self.vc.voice_taken_elsewhere = None;
                }
                self.vc.voice_channel = channel;
                self.vc.pending_own_voice = channel.filter(|c| !self.channels.contains_key(c));
            }
        }
    }

    fn refresh_selected_guild_channels(&mut self, guild: Id, cx: &mut Context<Self>) {
        if self.sel.guild != Some(guild) {
            return;
        }
        if ui::join_flow::is_lurking(guild) && self.sel.channel.is_none() && ui::discovery::current().is_none() {
            if let Some(channel) = self.guild_target(Some(guild)) {
                self.open_channel_chat(channel, cx);
            } else {
                self.lists.message_list.reset(0);
            }
        }
        ui::sidebar::refresh_rows(self);
    }

    fn set_guild_channels(&mut self, guild: Id, channels: Vec<crate::model::Channel>) {
        if let Some(old) = self.guild_channels.remove(&guild) {
            for id in old {
                self.channels.remove(&id);
            }
        }
        let mut ids = Vec::with_capacity(channels.len());
        for mut ch in channels {
            if self.sel.channel == Some(ch.id) {
                ch.unread = false;
                ch.mentions = 0;
            }
            ids.push(ch.id);
            self.channels.insert(ch.id, ch);
        }
        ids.sort_by_key(|id| self.channels[id].position);
        self.guild_channels.insert(guild, ids);
        crate::voice::roster::reapply(self);
        if let Some(sel) = self.sel.channel
            && !self.channels.contains_key(&sel)
        {
            self.chat.create_thread = None;
            self.sel.channel = None;
        }
    }


    pub fn close_popouts(&mut self) {
        self.people.close_overlays();
        self.chat.menu = None;
        self.chat.emoji_target = None;
        self.chat.attach_menu = false;
        self.nav.guild_menu = false;
        phoenix_menus_ui::nav_view::close();
        phoenix_menus_ui::user_menu::close();
        phoenix_chat_ui::emoji_popout::close();
        ui::voice_panel::close_popout();
    }

    pub fn open_switcher(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_popouts();
        ui::switcher::open(self, window, cx);
    }

    pub fn toggle_switcher(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.switcher.is_some() {
            self.close_switcher(window, cx);
        } else {
            self.open_switcher(window, cx);
        }
    }

    pub fn close_switcher(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.switcher = None;
        self.composer.update(cx, |s, cx| s.focus(window, cx));
        cx.notify();
    }

    pub fn on_escape(&mut self, _: &Escape, window: &mut Window, cx: &mut Context<Self>) {
        self.escape_stack(window, cx);
        cx.notify();
    }
}

#[cfg(test)]
mod trap_tests {
    use std::sync::Arc;

    use super::PhoenixApp;
    use crate::{backend::Backend, mock::MockBackend, model::ChannelKind};

    #[gpui::test]
    fn opening_a_server_never_lands_on_a_honeypot(cx: &mut gpui::TestAppContext) {
        let backend = Arc::new(MockBackend::synchronous());
        let ready = futures::executor::block_on(backend.login(crate::backend::Credentials::Token("x".into()))).unwrap();
        cx.update(gpui_component::init);
        let window = cx.add_window(|w, cx| PhoenixApp::new(backend.clone(), w, cx));
        window
            .update(cx, |app, _, cx| {
                app.apply_ready(ready, cx);
                let g = app.guilds[0].id;
                let text: Vec<_> = app.guild_channels[&g].iter().copied().filter(|c| app.channels[c].kind == ChannelKind::Text).collect();
                assert!(text.len() >= 2);
                for c in app.guild_channels[&g].clone() {
                    if let Some(ch) = app.channels.get_mut(&c) {
                        ch.name = "salon".into();
                    }
                }
                app.sel.last_channel.clear();
                app.channels.get_mut(&text[0]).unwrap().name = "〢🍯・honeypot".into();
                assert!(app.is_trap_channel(text[0]));
                assert!(!app.is_trap_channel(text[1]));
                assert_eq!(app.guild_target(Some(g)), Some(text[1]));
                app.channels.get_mut(&text[1]).unwrap().topic = Some("Honeypot, do not post here".into());
                assert!(app.is_trap_channel(text[1]));
                assert_ne!(app.guild_target(Some(g)), Some(text[1]));
                app.sel.last_channel.insert(Some(g), text[0]);
                assert_ne!(app.guild_target(Some(g)), Some(text[0]));
                app.select_guild(Some(g), cx);
                assert!(app.sel.channel.is_none_or(|c| !app.is_trap_channel(c)));
            })
            .unwrap();
    }

    #[gpui::test]
    fn my_status_and_custom_status_survive_a_presence_reset_before_ready(cx: &mut gpui::TestAppContext) {
        use crate::{backend::AppEvent, presence::ActivityKind};
        use phoenix_model::Presence;
        let backend = Arc::new(MockBackend::synchronous());
        let ready = futures::executor::block_on(backend.login(crate::backend::Credentials::Token("x".into()))).unwrap();
        cx.update(gpui_component::init);
        let window = cx.add_window(|w, cx| PhoenixApp::new(backend.clone(), w, cx));
        window
            .update(cx, |app, _, cx| {
                let me = ready.me.id;
                assert_ne!(app.me.id, me);
                let custom = phoenix_backend::types::presence::Activity { kind: ActivityKind::Custom, state: Some("busy".into()), ..Default::default() };
                app.handle_event(AppEvent::Activities { user: me, activities: vec![custom] }, cx);
                app.handle_event(AppEvent::PresenceUpdate { user: me, presence: Presence::Offline }, cx);
                app.handle_event(AppEvent::PresenceReset(me), cx);
                app.apply_ready(ready, cx);
                assert_eq!(app.presence, Presence::Offline);
                assert_eq!(app.people.custom_status.as_deref(), Some("busy"));
            })
            .unwrap();
    }

    #[gpui::test]
    fn my_status_never_passes_to_another_account(cx: &mut gpui::TestAppContext) {
        use crate::backend::AppEvent;
        use phoenix_model::{Id, Presence};
        let backend = Arc::new(MockBackend::synchronous());
        let login = || futures::executor::block_on(backend.login(crate::backend::Credentials::Token("x".into()))).unwrap();
        let (first, again, mut other) = (login(), login(), login());
        other.me.id = Id(u64::MAX - 1);
        other.presences.clear();
        cx.update(gpui_component::init);
        let window = cx.add_window(|w, cx| PhoenixApp::new(backend.clone(), w, cx));
        window
            .update(cx, |app, _, cx| {
                let me = first.me.id;
                app.apply_ready(first, cx);
                app.handle_event(AppEvent::PresenceUpdate { user: me, presence: Presence::Offline }, cx);
                app.apply_ready(again, cx);
                assert_eq!(app.presence, Presence::Offline);
                app.apply_ready(other, cx);
                assert_eq!(app.presence, Presence::Online);
            })
            .unwrap();
    }

    #[gpui::test]
    fn an_empty_token_is_refused_before_any_request(cx: &mut gpui::TestAppContext) {
        let backend = Arc::new(MockBackend::synchronous());
        cx.update(gpui_component::init);
        let window = cx.add_window(|w, cx| PhoenixApp::new(backend.clone(), w, cx));
        window
            .update(cx, |app, w, cx| {
                app.login.with_token = true;
                app.login.token.update(cx, |s, cx| s.set_value("   ", w, cx));
                app.submit_login(w, cx);
                assert!(!app.login.busy);
                assert_eq!(app.login.error.clone(), Some(crate::t!("login.required")));
            })
            .unwrap();
    }
}

