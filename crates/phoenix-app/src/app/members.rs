use phoenix_backend::reducers::members;

use super::*;

impl PhoenixApp {
    pub fn join_voice(&mut self, ch: Option<Id>, cx: &mut Context<Self>) {
        self.join_voice_with_sound(ch, true, cx);
    }

    pub fn join_voice_without_sound(&mut self, ch: Id, cx: &mut Context<Self>) {
        self.join_voice_with_sound(Some(ch), false, cx);
    }

    pub(crate) fn join_voice_with_sound(&mut self, ch: Option<Id>, play_sound: bool, cx: &mut Context<Self>) {
        self.vc.pending_entrance_sound = ch.filter(|ch| play_sound && Some(*ch) != self.vc.voice_channel);
        crate::voice::soundboard::stop_all();
        if ch.is_some() {
            crate::ui::voice_effects::prewarm();
        }
        self.backend.join_voice(ch).detach_ok_chat();
        crate::voice::on_join_clicked(self, ch);
        cx.notify();
    }

    pub(crate) fn entrance_sound_for(&self, channel: Id) -> Option<phoenix_api::rest::settings::JoinSound> {
        if !self.backend.premium_tier2() {
            return None;
        }
        let channel_data = self.channels.get(&channel)?;
        let guild = channel_data.guild?;
        if channel_data.kind != crate::model::ChannelKind::Voice {
            return None;
        }
        let sounds = &self.prefs.synced.join_sounds;
        let sound = sounds.get(&guild.0).or_else(|| sounds.get(&0)).copied()?;
        let external = sound.source_guild != 0 && sound.source_guild != guild.0;
        self.backend.channel_permissions(channel)
            .is_none_or(|permissions| permissions & (1 << 42) != 0 && (!external || permissions & (1 << 45) != 0))
            .then_some(sound)
    }

    pub(crate) fn maybe_play_entrance_sound(&mut self, cx: &mut Context<Self>) {
        let Some(channel) = self.vc.pending_entrance_sound else { return };
        if self.voice.status != crate::voice::VoiceStatus::Connected || self.vc.voice_channel != Some(channel) {
            return;
        }
        self.vc.pending_entrance_sound = None;
        let Some(sound) = self.entrance_sound_for(channel) else { return };
        if crate::ui::pickers::soundboard::disabled(self) {
            return;
        }
        let catalog = &cx.global::<crate::ui::pickers::Pickers>().soundboard;
        let list = if sound.source_guild == 0 { catalog.defaults.as_ref() } else { catalog.guild_sounds.get(&Id(sound.source_guild)) };
        let volume = list.and_then(|sounds| sounds.iter().find(|s| s.id.0 == sound.sound)).map_or(1., |s| s.volume);
        let play = self.backend.play_entrance_sound(channel);
        cx.spawn(async move |this, cx| {
            if let Err(error) = play.await {
                tracing::debug!(%error, "could not play the voice entrance sound");
                return;
            }
            let _ = this.update(cx, |app, cx| {
                if app.vc.voice_channel == Some(channel) {
                    crate::voice::soundboard::play(app, Id(sound.sound), volume, app.me.id, cx);
                }
            });
        }).detach();
    }

    pub fn toggle_category(&mut self, id: Id, cx: &mut Context<Self>) {
        if !self.side.collapsed.remove(&id) {
            self.side.collapsed.insert(id);
        }
        self.rebuild_sidebar();
        self.schedule_collapse_sync(cx);
        cx.notify();
    }

    pub(crate) fn schedule_collapse_sync(&mut self, cx: &mut Context<Self>) {
        self.side.collapse_gen += 1;
        let generation = self.side.collapse_gen;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(15)).await;
            let _ = this.update(cx, |app, cx| {
                if app.side.collapse_gen == generation {
                    app.flush_collapse_sync(cx);
                }
            });
        })
        .detach();
    }

    pub(crate) fn flush_collapse_sync(&mut self, cx: &mut Context<Self>) {
        let local: HashSet<u64> = self.side.collapsed.iter().map(|i| i.0).collect();
        let changed: Vec<(u64, u64, bool)> = local
            .symmetric_difference(&self.side.collapse_synced)
            .filter_map(|c| Some((self.channels.get(&Id(*c))?.guild?.0, *c, local.contains(c))))
            .collect();
        self.side.collapse_synced = local;
        if let Some(body) = crate::notifications::collapse_sync_body(changed) {
            self.nav_request(crate::ui::home::data::NavRequest::GuildSettingsBulk(body), cx, |_, _, _| {});
        }
    }

    pub(crate) fn pull_server_collapse(&mut self) {
        let Some(server) = self.backend.notify_prefs().map(|p| p.collapsed_categories()) else { return };
        let mut local: HashSet<u64> = self.side.collapsed.iter().map(|i| i.0).collect();
        if crate::notifications::apply_server_collapse(&mut local, &mut self.side.collapse_synced, &server) {
            self.side.collapsed = local.into_iter().map(Id).collect();
            self.rebuild_sidebar();
        }
    }

    pub fn rebuild_sidebar(&mut self) {
        ui::sidebar::build_rows(self);
    }

    pub fn rebuild_members(&mut self) {
        if ui::members::sync_server_list(self) {
            return;
        }
        self.lists.member_rows.clear();
        let Some(g) = self.sel.guild else {
            self.lists.member_list.reset(0);
            return;
        };
        let roles = self.roles.get(&g).cloned().unwrap_or_default();
        let Some(members) = self.members.get(&g) else {
            self.lists.member_list.reset(0);
            return;
        };
        self.lists.member_rows = phoenix_members_ui::local::local_rows(&roles, members, &self.users);
        self.lists.member_list.reset(self.lists.member_rows.len() + 1);
    }

    pub fn member_role_style(&self, guild: Id, m: &Member) -> (Option<u32>, Option<crate::ui::role_gradient::RoleGradient>) {
        if self.prefs.local.pick("roles", 0) != 0 {
            return (None, None);
        }
        let Some(roles) = self.roles.get(&guild) else {
            return (None, None);
        };
        members::cached_role_style(guild, roles, &m.roles)
    }

    pub fn channel_guild(&self, channel: Id) -> Option<Id> {
        self.channels.get(&channel).or_else(|| self.nav.find_thread(channel)).and_then(|c| c.guild)
    }

    pub fn member_nick_in(&self, guild: Option<Id>, user: Id) -> Option<SharedString> {
        members::member_in(&self.members, guild, user)?.nick.clone()
    }

    pub fn member_nick(&self, user: Id) -> Option<SharedString> {
        self.member_nick_in(self.sel.guild, user)
    }

    pub fn member_user(&self, g: Option<Id>, user: Id) -> Option<std::borrow::Cow<'_, crate::model::User>> {
        members::member_user(&self.users, &self.members, g, user)
    }

    pub fn author_role_dot_in(&self, guild: Option<Id>, user: Id) -> Option<(u32, Option<crate::ui::role_gradient::RoleGradient>)> {
        if self.prefs.local.pick("roles", 0) != 1 {
            return None;
        }
        let g = guild?;
        let m = members::member_in(&self.members, guild, user)?;
        let (color, gradient) = members::cached_role_style(g, self.roles.get(&g)?, &m.roles);
        Some((color?, gradient))
    }

    pub fn author_role_dot(&self, user: Id) -> Option<(u32, Option<crate::ui::role_gradient::RoleGradient>)> {
        self.author_role_dot_in(self.sel.guild, user)
    }

    pub fn author_role_style_in(&self, guild: Option<Id>, user: Id) -> (Option<u32>, Option<crate::ui::role_gradient::RoleGradient>) {
        guild
            .and_then(|g| Some((g, members::member_in(&self.members, Some(g), user)?)))
            .map_or((None, None), |(g, m)| self.member_role_style(g, m))
    }

    pub fn author_role_style(&self, user: Id) -> (Option<u32>, Option<crate::ui::role_gradient::RoleGradient>) {
        self.author_role_style_in(self.sel.guild, user)
    }

    pub fn author_role_icon_in(&self, guild: Option<Id>, user: Id) -> Option<(SharedString, SharedString)> {
        members::role_icon(self.roles.get(&guild?)?, members::member_in(&self.members, guild, user)?)
    }

    pub fn author_role_icon(&self, user: Id) -> Option<(SharedString, SharedString)> {
        self.author_role_icon_in(self.sel.guild, user)
    }

    pub fn is_new_member(&self, user: Id) -> bool {
        let Some(g) = self.sel.guild else { return false };
        let Some(m) = members::member_in(&self.members, Some(g), user) else { return false };
        let bot = self.users.get(&user).is_some_and(|u| u.bot);
        phoenix_members_ui::local::is_new_member(g, m, bot, chrono::Utc::now().timestamp_millis())
    }

    pub fn presence_of(&self, user: Id) -> Presence {
        if user == self.me.id {
            return self.presence;
        }
        let known = self.presences.get(&user).copied();
        self.sel.guild
            .and_then(|g| self.members.get(&g))
            .and_then(|ms| ms.iter().find(|m| m.user == user))
            .map(|m| m.presence)
            .or(known)
            .unwrap_or(Presence::Offline)
    }
}

pub(crate) use phoenix_backend::reducers::members::roles_changed;
