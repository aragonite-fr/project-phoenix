use crate::ui::chat::state::ChatActionsHost;
use crate::ui::tooltip::Tipped as _;
use crate::theme::z;
use gpui::{AnyElement, App, Context, Entity, FontWeight, IntoElement, ParentElement, SharedString, Window, div, prelude::*};
use gpui_component::input::InputState;

use crate::{
    app::PhoenixApp,
    commands::{
        FolderSync, ModAction, ParityReply, ParityRequest,
        state::{GroupDmPicker, InboxTab, ModDialog, ModKind},
    },
    model::{Id, Message},
    theme::generated::idx,
    ui::{context_menu::MenuItem, home::data::RelationshipKind},
};

pub use phoenix_inbox_ui::parts::{inbox_scroll_frames, loading_spinner, sm_text_button, stick_at};
use phoenix_inbox_ui::parts::*;
pub use phoenix_inbox_ui::cards::set_inbox_scroll;
use phoenix_inbox_ui::cards::*;
pub use phoenix_inbox_ui::helpers::{GROUP_DM_MAX, facepile_more, picker_room, picker_texts, thread_name_matches};
pub use phoenix_inbox_ui::icons::svg_asset;
pub use phoenix_inbox_ui::moderation::{BAN_DEFAULT_DELETE, BAN_HISTORY, BAN_REASONS, REASON_MAX, TIMEOUTS, countdown_label, mod_reason, reason_area_key};
pub use phoenix_inbox_ui::pins::{note_pin_button, pins_popout};
use phoenix_inbox_ui::pins::PinsHost;
use phoenix_ui_kit::tag::Tag as _;
use phoenix_ui_kit::tokens::tk;
pub use phoenix_backend::perms::{ADMINISTRATOR, BAN_MEMBERS, KICK_MEMBERS, MODERATE_MEMBERS, has_perm};

const UNREADS_RETRIES: u32 = 10;

impl PhoenixApp {
    pub fn toggle_inbox(&mut self, cx: &mut Context<Self>) {
        let i = &mut self.parity.inbox;
        i.open = !i.open;
        self.parity.threads_open = false;
        if crate::ui::nav_menus::any_inbox_bell_open() {
            crate::ui::nav_menus::close_bell();
        }
        if self.parity.inbox.open {
            self.load_inbox_tab(true, cx);
        }
        cx.notify();
    }

    pub fn toggle_threads_popout(&mut self, cx: &mut Context<Self>) {
        self.parity.threads_open = !self.parity.threads_open;
        self.parity.inbox.open = false;
        if self.parity.threads_open
            && let Some(ch) = self.sel.channel
        {
            self.parity_request(ParityRequest::ArchivedThreads { channel: ch }, cx, move |a, r, _| {
                if let Ok(ParityReply::ForumPosts { posts, .. }) = r {
                    a.parity.archived_threads.insert(ch, posts);
                }
            });
            let missing: Vec<Id> = self.nav.threads.get(&ch).into_iter().flatten().map(|t| t.id).filter(|t| crate::thread_recent::get(*t).is_none()).collect();
            for t in missing {
                let fut = self.backend.load_messages(t, None, 1);
                cx.spawn(async move |this, cx| {
                    let Ok(msgs) = fut.await else { return };
                    let _ = this.update(cx, |a, cx| {
                        if let Some(m) = msgs.iter().max_by_key(|m| m.id.0) {
                            let user = a.users.get(&m.author);
                            let name = m
                                .author_nick
                                .clone()
                                .or_else(|| user.map(|u| if u.display_name.is_empty() { u.name.clone() } else { u.display_name.clone() }))
                                .unwrap_or_default();
                            let avatar = user.map(|u| u.avatar.clone()).unwrap_or(crate::model::ImageRef::Default(0));
                            crate::thread_recent::set(t, crate::thread_recent::Recent { author: m.author, name, avatar, content: m.content.clone(), ts: m.timestamp });
                            cx.notify();
                        }
                    });
                })
                .detach();
            }
        }
        cx.notify();
    }

    pub fn close_header_popouts(&mut self, cx: &mut Context<Self>) -> bool {
        let open = self.header_popout_open();
        self.parity.inbox.open = false;
        self.parity.inbox.filter_menu = false;
        self.parity.threads_open = false;
        self.chat.pins = None;
        let bell = crate::ui::nav_menus::close_bell();
        if open || bell {
            cx.notify();
        }
        open || bell
    }

    pub fn header_popout_open(&self) -> bool {
        self.parity.inbox.open || self.parity.threads_open || self.chat.pins.is_some() || crate::ui::nav_menus::is_bell_open()
    }

    pub fn escape_header_popouts(&mut self, cx: &mut Context<Self>) -> bool {
        if self.parity.inbox.open && self.parity.inbox.filter_menu {
            self.parity.inbox.filter_menu = false;
            cx.notify();
            return true;
        }
        self.close_header_popouts(cx)
    }

    fn load_unreads(&mut self, cx: &mut Context<Self>) {
        self.build_unreads(0, cx);
    }

    fn build_unreads(&mut self, attempt: u32, cx: &mut Context<Self>) {
        use crate::ui::inbox_unreads::Kind;
        let order = crate::ui::server_bar::flat_guild_order(self);
        let entries = self.backend.inbox_unreads(&order);
        let collapsed_set = &self.prefs.local.collapsed_in_inbox;
        let i = &mut self.parity.inbox;
        i.unreads_gen += 1;
        i.unreads_loading = false;
        i.unreads = entries
            .into_iter()
            .map(|entry| {
                let collapsed = collapsed_set.contains(&entry.channel.0);
                crate::commands::state::UnreadCard { loaded: entry.kind != Kind::Messages, entry, msgs: Vec::new(), more: false, error: None, collapsed }
            })
            .collect();
        if i.unreads.is_empty() && attempt < UNREADS_RETRIES {
            let generation = i.unreads_gen;
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(std::time::Duration::from_secs(3)).await;
                let _ = this.update(cx, |a, cx| {
                    let i = &a.parity.inbox;
                    if i.open && i.tab == InboxTab::Unreads && i.unreads_gen == generation && i.unreads.is_empty() {
                        a.build_unreads(attempt + 1, cx);
                    }
                });
            })
            .detach();
        }
        self.load_next_unread(cx);
        cx.notify();
    }

    pub(crate) fn inbox_hides(&self, channel: Id) -> bool {
        crate::ui::inbox_unreads::muted_in_inbox(
            channel,
            |c| self.channels.get(&c).map(|c| (c.guild, c.parent, c.muted)),
            |g| crate::ui::nav_menus::guild_muted(self, g),
        )
    }

    pub(crate) fn inbox_mutes_changed(&mut self, cx: &mut Context<Self>) {
        let i = &self.parity.inbox;
        if !i.open || i.tab != InboxTab::Unreads {
            return;
        }
        let order = crate::ui::server_bar::flat_guild_order(self);
        let fresh: Vec<_> = self.backend.inbox_unreads(&order).into_iter().filter(|e| !self.inbox_hides(e.channel)).collect();
        let collapsed_set = &self.prefs.local.collapsed_in_inbox;
        let i = &mut self.parity.inbox;
        let current = std::mem::take(&mut i.unreads);
        i.unreads = crate::ui::inbox_unreads::merged(current, |c| c.entry.channel, fresh, |entry| {
            let collapsed = collapsed_set.contains(&entry.channel.0);
            crate::commands::state::UnreadCard { loaded: entry.kind != crate::ui::inbox_unreads::Kind::Messages, entry, msgs: Vec::new(), more: false, error: None, collapsed }
        });
        self.load_next_unread(cx);
        cx.notify();
    }

    pub(crate) fn load_next_unread(&mut self, cx: &mut Context<Self>) {
        use crate::ui::inbox_unreads::{FETCH_LIMIT, Kind, shown_messages};
        if self.parity.inbox.unreads_loading {
            return;
        }
        let Some(card) = self.parity.inbox.unreads.iter().find(|c| !c.loaded && !self.inbox_hides(c.entry.channel)) else { return };
        let entry = card.entry.clone();
        let i = &mut self.parity.inbox;
        i.unreads_loading = true;
        let generation = i.unreads_gen;
        let fut = self.backend.load_messages_at(entry.channel, crate::backend::HistoryAt::Around(entry.oldest_read), FETCH_LIMIT);
        cx.spawn(async move |this, cx| {
            let res = fut.await;
            let _ = this.update(cx, |a, cx| {
                let i = &mut a.parity.inbox;
                if i.unreads_gen != generation {
                    return;
                }
                i.unreads_loading = false;
                if let Some(card) = i.unreads.iter_mut().find(|c| c.entry.channel == entry.channel) {
                    card.loaded = true;
                    match res {
                        Ok(msgs) => {
                            (card.msgs, card.more) = shown_messages(&entry, msgs);
                        }
                        Err(e) => card.error = Some(e.0.into()),
                    }
                }
                i.unreads.retain(|c| !c.loaded || c.entry.kind != Kind::Messages || !c.msgs.is_empty() || c.error.is_some());
                cx.notify();
            });
        })
        .detach();
    }

    pub fn mark_unread_card_read(&mut self, channel: Id, cx: &mut Context<Self>) {
        self.parity.inbox.unreads.retain(|c| c.entry.channel != channel);
        self.mark_nav_read(crate::ui::nav_menus::Target::Channel(channel), cx);
    }

    pub fn mark_unread_guild_read(&mut self, guild: Id, cx: &mut Context<Self>) {
        self.parity.inbox.unreads.retain(|c| c.entry.guild != Some(guild));
        self.mark_nav_read(crate::ui::nav_menus::Target::Guild(guild), cx);
    }

    pub fn mark_all_unread_cards_read(&mut self, cx: &mut Context<Self>) {
        let ids: Vec<Id> = self.parity.inbox.unreads.iter().map(|c| c.entry.channel).collect();
        for id in ids {
            self.mark_unread_card_read(id, cx);
        }
    }

    pub fn confirm_mark_all_unreads(&mut self, cx: &mut Context<Self>) {
        crate::actions::open_modal(
            crate::ui::modals::Modal::Form(crate::ui::modals::Form {
                title: crate::t!("inbox.read_all_title"),
                subtitle: Some(crate::t!("inbox.read_all_body")),
                fields: Vec::new(),
                choices: Vec::new(),
                choice: None,
                check: None,
                submit: crate::t!("menu.mark_read"),
                danger: false,
                on_submit: std::rc::Rc::new(|a, _, _, cx| a.mark_all_unread_cards_read(cx)),
                preview: None,
                width: 440.,
            }),
            None,
        );
        cx.notify();
    }

    pub(crate) fn reload_scheduled(&mut self, cx: &mut Context<Self>) {
        if self.parity.inbox.tab == InboxTab::Scheduled {
            self.load_inbox_tab(true, cx);
        }
    }

    fn set_inbox_tab(&mut self, tab: InboxTab, cx: &mut Context<Self>) {
        self.parity.inbox.tab = tab;
        self.parity.inbox.filter_menu = false;
        self.load_inbox_tab(true, cx);
        cx.notify();
    }

    fn load_inbox_tab(&mut self, fresh: bool, cx: &mut Context<Self>) {
        let i = &mut self.parity.inbox;
        if i.loading {
            return;
        }
        let req = match i.tab {
            InboxTab::Mentions => {
                if fresh {
                    i.mentions.clear();
                    i.reached_end = false;
                }
                if i.reached_end {
                    return;
                }
                ParityRequest::Mentions {
                    before: i.mentions.last().map(|m| m.id),
                    guild: if i.this_server { self.sel.guild } else { None },
                    everyone: i.everyone,
                    roles: i.roles,
                }
            }
            InboxTab::Saved => ParityRequest::SavedMessages,
            InboxTab::Reminders => return phoenix_actions::message::load_reminders_tab(self, cx),
            InboxTab::Scheduled => ParityRequest::ScheduledMessages,
            InboxTab::Unreads => return self.load_unreads(cx),
        };
        i.loading = true;
        let tab = i.tab;
        let me = self.me.id;
        self.parity_request(req, cx, move |a, res, cx| {
            let i = &mut a.parity.inbox;
            i.loading = false;
            match res {
                Ok(ParityReply::Messages(msgs)) => match tab {
                    InboxTab::Mentions => {
                        i.reached_end = msgs.len() < 25;
                        i.mentions.extend(msgs);
                    }
                    InboxTab::Scheduled => {
                        i.scheduled = msgs.into_iter().map(|m| Message { author: me, ..m }).collect();
                        i.scheduled.sort_by_key(|m| std::cmp::Reverse(m.timestamp));
                    }
                    _ => i.saved = msgs,
                },
                Ok(_) => {}
                Err(e) => a.parity_toast(crate::t!("inbox.load_failed", e = e.0).to_string(), cx),
            }
        });
    }

    fn dismiss_mention(&mut self, id: Id, cx: &mut Context<Self>) {
        self.parity.inbox.mentions.retain(|m| m.id != id);
        self.parity_request(ParityRequest::DismissMention(id), cx, |_, _, _| {});
        cx.notify();
    }

    pub(crate) fn unsave(&mut self, channel: Id, id: Id, cx: &mut Context<Self>) {
        self.parity.inbox.saved.retain(|m| m.id != id);
        self.parity_request(ParityRequest::SetSaved { channel, message: id, saved: false }, cx, |_, _, _| {});
        cx.notify();
    }

    pub fn save_message(&mut self, channel: Id, id: Id, cx: &mut Context<Self>) {
        self.parity_request(ParityRequest::SetSaved { channel, message: id, saved: true }, cx, |a, r, cx| {
            if r.is_ok() {
                a.parity_toast(crate::t!("inbox.saved_toast"), cx);
            }
        });
    }

    pub(crate) fn jump_from_inbox(&mut self, channel: Id, id: Id, cx: &mut Context<Self>) {
        self.parity.inbox.open = false;
        if self.sel.channel != Some(channel) {
            self.select_channel(channel, cx);
        }
        self.jump_to_message(channel, id, cx);
    }

    pub fn open_moderation(&mut self, guild: Id, user: Id, kind: ModKind, cx: &mut Context<Self>) {
        crate::ui::server_pages::forget_prefix(guild, "mod-reason");
        self.parity.moderation = Some(ModDialog { guild, user, kind, ban_reason: None, open_select: None });
        cx.notify();
    }

    pub fn quick_timeout(&mut self, guild: Id, user: Id, cx: &mut Context<Self>) {
        let name = self.users.get(&user).map(|u| u.display_name.to_string()).unwrap_or_default();
        self.parity_request(ParityRequest::Moderate { guild, user, action: ModAction::Timeout(TIMEOUTS[0].1), reason: None }, cx, move |a, r, cx| match r {
            Ok(_) => a.parity_toast(crate::t!("mod2.timed_out", name = name).to_string(), cx),
            Err(_) => a.parity_toast(crate::t!("mod2.error").to_string(), cx),
        });
    }

    fn close_moderation(&mut self, cx: &mut Context<Self>) {
        if let Some(d) = self.parity.moderation.take() {
            crate::ui::server_pages::forget_prefix(d.guild, "mod-reason");
        }
        cx.notify();
    }

    fn confirm_moderation(&mut self, cx: &mut Context<Self>) {
        let Some(d) = self.parity.moderation.take() else { return };
        let action = match d.kind {
            ModKind::Timeout(s) => ModAction::Timeout(s),
            ModKind::Kick => ModAction::Kick,
            ModKind::Ban(s) => ModAction::Ban(s),
        };
        let typed = crate::ui::server_pages::area_value(d.guild, reason_area_key(d.kind), cx);
        let reason = mod_reason(d.kind, d.ban_reason, typed.as_deref());
        crate::ui::server_pages::forget_prefix(d.guild, "mod-reason");
        let name = self.users.get(&d.user).map(|u| u.display_name.to_string()).unwrap_or_default();
        self.parity_request(ParityRequest::Moderate { guild: d.guild, user: d.user, action, reason }, cx, move |a, r, cx| match r {
            Ok(_) => a.parity_toast(
                match d.kind {
                    ModKind::Timeout(0) => crate::t!("mod2.removed").to_string(),
                    ModKind::Timeout(_) => crate::t!("mod2.timed_out", name = name).to_string(),
                    ModKind::Kick => crate::t!("mod.kicked", name = name).to_string(),
                    ModKind::Ban(_) => crate::t!("mod.banned", name = name).to_string(),
                },
                cx,
            ),
            Err(e) => match d.kind {
                ModKind::Timeout(_) => a.parity_toast(crate::t!("mod2.error").to_string(), cx),
                _ => a.parity_toast(crate::t!("common.failed", e = e.0).to_string(), cx),
            },
        });
        cx.notify();
    }

    pub fn open_group_dm_picker(&mut self, cx: &mut Context<Self>) {
        self.parity.group_dm = Some(GroupDmPicker { search: None, picked: Vec::new(), sending: false, channel: None, with: Vec::new(), group: false });
        cx.notify();
    }

    pub fn open_add_to_dm(&mut self, channel: Id, cx: &mut Context<Self>) {
        let with = dm_recipients(self, channel);
        let group = crate::ui::dm_profile_panel::is_group_dm(self, channel);
        self.parity.group_dm = Some(GroupDmPicker { search: None, picked: Vec::new(), sending: false, channel: Some(channel), with, group });
        cx.notify();
    }

    fn create_group_dm(&mut self, cx: &mut Context<Self>) {
        let Some(p) = self.parity.group_dm.as_mut() else { return };
        if p.picked.is_empty() || p.sending {
            return;
        }
        if let Some(channel) = p.channel {
            let first = p.picked[0];
            self.parity.group_dm = None;
            self.blocked_write(crate::actions::guard::GuardedWrite::add_recipient(channel.0, first.0), cx);
            cx.notify();
            return;
        }
        if p.picked.len() == 1 {
            let u = p.picked[0];
            self.parity.group_dm = None;
            self.message_user(u, cx);
            return;
        }
        p.sending = true;
        let users = p.picked.clone();
        self.parity_request(ParityRequest::CreateGroupDm(users), cx, |a, r, cx| {
            a.parity.group_dm = None;
            match r {
                Ok(ParityReply::Channel(ch)) if a.channels.contains_key(&ch) => a.select_channel(ch, cx),
                Ok(ParityReply::Channel(ch)) => {
                    cx.spawn(async move |this, cx| {
                        cx.background_executor().timer(std::time::Duration::from_millis(800)).await;
                        let _ = this.update(cx, |a, cx| a.select_channel(ch, cx));
                    })
                    .detach();
                }
                Ok(_) => {}
                Err(e) => a.parity_toast(crate::t!("inbox.group_failed", e = e.0).to_string(), cx),
            }
        });
        cx.notify();
    }

    pub fn sync_guild_folders(&mut self, cx: &mut Context<Self>) {
        let folders = folder_tree(self);
        self.action(crate::actions::ActionRequest::SaveFolders(folders), cx, |a, r, cx| {
            if let Err(e) = r {
                a.parity_toast(crate::t!("inbox.order_failed", e = e.0).to_string(), cx);
            }
        });
    }
}

pub fn folder_tree(app: &PhoenixApp) -> Vec<crate::ui::home::data::GuildFolder> {
    folder_sync(app)
        .into_iter()
        .map(|f| crate::ui::home::data::GuildFolder { id: f.id, name: f.name.map(Into::into), color: f.color, guilds: f.guilds })
        .collect()
}

pub fn folder_sync(app: &PhoenixApp) -> Vec<FolderSync> {
    let in_folders: std::collections::HashSet<Id> = app.nav.folders.iter().flat_map(|f| f.guilds.iter().copied()).collect();
    let lone = |g: Id| FolderSync { id: None, name: None, color: None, guilds: vec![g] };
    let mut out: Vec<FolderSync> = app.guilds.iter().filter(|g| !in_folders.contains(&g.id)).map(|g| lone(g.id)).collect();
    for f in &app.nav.folders {
        match f.id {
            Some(id) => out.push(FolderSync {
                id: Some(id),
                name: f.name.as_ref().map(|n| n.to_string()),
                color: f.color,
                guilds: f.guilds.clone(),
            }),
            None => out.extend(f.guilds.iter().copied().map(lone)),
        }
    }
    out
}

pub fn moderation_items(app: &PhoenixApp, user: Id, guild: Option<Id>, entity: &Entity<PhoenixApp>) -> Vec<MenuItem> {
    let Some(g) = guild else { return Vec::new() };
    let perms = app.backend.guild_permissions(g);
    let name = app.users.get(&user).map(|u| u.name.to_string()).unwrap_or_else(|| crate::t!("common.user").to_string());
    let mut items = Vec::new();
    let item = |label: String, kind: ModKind| {
        let e = entity.clone();
        MenuItem::danger(label, None, move |ev: &gpui::ClickEvent, _, cx: &mut App| {
            let quick = matches!(kind, ModKind::Timeout(s) if s > 0) && (ev.modifiers().control || ev.modifiers().platform);
            e.update(cx, |a, cx| if quick { a.quick_timeout(g, user, cx) } else { a.open_moderation(g, user, kind, cx) })
        })
    };
    if has_perm(perms, MODERATE_MEMBERS) {
        let e = entity.clone();
        items.push(MenuItem::action(crate::t!("menu.mod_view"), None, move |_, _, cx: &mut App| {
            e.update(cx, |a, cx| a.open_mod_view(g, user, cx))
        }));
    }
    if user != app.me.id && crate::actions::user::can_manage_user(app, g, user) {
        let bot = app.users.get(&user).is_some_and(|u| u.bot);
        if !bot && has_perm(perms, MODERATE_MEMBERS) && !crate::actions::user::is_admin(app, g, user) {
            if app.backend.member_timed_out(g, user) {
                items.push(item(crate::t!("mod.remove_timeout_user", name = name).to_string(), ModKind::Timeout(0)));
            } else {
                items.push(item(crate::t!("mod.timeout_user", name = name).to_string(), ModKind::Timeout(TIMEOUTS[0].1)));
            }
        }
        if has_perm(perms, KICK_MEMBERS) {
            items.push(item(crate::t!("mod.kick_user", name = name).to_string(), ModKind::Kick));
        }
        if !bot && has_perm(perms, BAN_MEMBERS) {
            items.push(item(crate::t!("mod.ban_user", name = name).to_string(), ModKind::Ban(BAN_DEFAULT_DELETE)));
        }
    }
    if !items.is_empty() {
        items.insert(0, MenuItem::Separator);
    }
    items
}

pub use phoenix_ui_kit::shadow::{low_shadow, popout_shadow, shadow_border, shadow_high, shadow_medium};

fn unread_card(app: &PhoenixApp, card: &crate::commands::state::UnreadCard, ix: usize, cx: &mut Context<PhoenixApp>) -> AnyElement {
    let ch = card.entry.channel;
    if card.entry.kind == crate::ui::inbox_unreads::Kind::GuildEvents {
        let gid = card.entry.guild.unwrap_or(ch);
        let gname = app.guilds.iter().find(|g| g.id == gid).map(|g| g.name.clone()).unwrap_or_default();
        let spoken: SharedString = format!("{}, {gname}", crate::t!("events.server_events")).into();
        return phoenix_ui_kit::a11y::named(div().id(("inbox-events", gid.0)), gpui::Role::Button, || spoken)
            .rounded(z(8.))
            .border_1()
            .border_color(tk(idx::BORDER_SUBTLE))
            .bg(tk(idx::BACKGROUND_BASE_LOW))
            .p(z(12.))
            .cursor_pointer()
            .hover(|s| s.bg(tk(idx::BACKGROUND_SURFACE_HIGH)))
            .on_click(cx.listener(move |a, _, _, cx| {
                a.parity.inbox.open = false;
                crate::ui::events::open(a, gid, cx);
            }))
            .flex()
            .items_center()
            .gap(z(10.))
            .child(gpui::svg().path(crate::icons::path("calendar")).size(z(20.)).flex_none().text_color(tk(idx::ICON_MUTED)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(div().text_size(z(14.)).line_height(z(18.)).font_weight(FontWeight::SEMIBOLD).text_color(tk(idx::TEXT_STRONG)).child(crate::t!("events.server_events")))
                    .when(!gname.is_empty(), |d| d.child(div().text_size(z(12.)).line_height(z(16.)).text_color(tk(idx::TEXT_MUTED)).child(gname))),
            )
            .into_any_element();
    }
    let first = card.msgs.first().map(|m| m.id);
    let collapsed = card.collapsed;
    let guild = card.entry.guild;
    let guild_mode = app.chat.shift_held && guild.is_some();
    let read_tip = crate::t!(if guild_mode { "inbox.mark_guild_read" } else { "menu.mark_read" });
    let bell = phoenix_ui_kit::a11y::named(sm_icon_button(("inbox-unread-bell", ch.0), "bell"), gpui::Role::Button, || crate::t!("menu.notify_settings"))
        .when(crate::ui::nav_menus::is_inbox_bell_open(ch), |d| d.bg(tk(idx::CONTROL_SECONDARY_BACKGROUND_ACTIVE)))
        .tip(crate::t!("menu.notify_settings"))
        .on_click(cx.listener(move |_, ev: &gpui::ClickEvent, w, cx| {
            cx.stop_propagation();
            crate::ui::nav_menus::toggle_inbox_bell(ch, ev.position(), w);
            cx.notify();
        }));
    let read = phoenix_ui_kit::a11y::named(sm_icon_button(("inbox-unread-read", ch.0), if guild_mode { "inbox/read-all" } else { "check" }), gpui::Role::Button, || read_tip.clone())
        .tip(read_tip)
        .on_click(cx.listener(move |a, ev: &gpui::ClickEvent, _, cx| {
            cx.stop_propagation();
            match guild.filter(|_| ev.modifiers().shift) {
                Some(g) => a.mark_unread_guild_read(g, cx),
                None => a.mark_unread_card_read(ch, cx),
            }
        }));
    let chevron = phoenix_ui_kit::a11y::named(div().id(("inbox-unread-collapse", ch.0)), gpui::Role::Button, || crate::t!(if collapsed { "inbox.expand" } else { "inbox.collapse" }))
        .when(phoenix_ui_kit::a11y::on(), |d| d.aria_expanded(!collapsed))
        .flex_none()
        .p(z(4.))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .tip(crate::t!(if collapsed { "inbox.expand" } else { "inbox.collapse" }))
        .child(
            gpui::svg()
                .path(crate::icons::path("chevron"))
                .size(z(16.))
                .text_color(tk(idx::INTERACTIVE_ICON_DEFAULT))
                .when(collapsed, |s| s.with_transformation(gpui::Transformation::rotate(gpui::radians(-std::f32::consts::FRAC_PI_2)))),
        )
        .on_click(cx.listener(move |a, _, _, cx| {
            cx.stop_propagation();
            if let Some(c) = a.parity.inbox.unreads.iter_mut().find(|c| c.entry.channel == ch) {
                c.collapsed = !c.collapsed;
                if c.collapsed {
                    a.prefs.local.collapsed_in_inbox.insert(ch.0);
                } else {
                    a.prefs.local.collapsed_in_inbox.remove(&ch.0);
                }
                a.prefs.local.save();
            }
            cx.notify();
        }));
    let s = stick(ix, head_height(app, ch, collapsed));
    let head = phoenix_ui_kit::a11y::named(div().id(("inbox-unread", ch.0)), gpui::Role::Button, || {
        let (name, guild) = phoenix_inbox_ui::cards::channel_label(app, ch);
        match guild {
            Some(guild) => format!("{name}, {guild}").into(),
            None => name,
        }
    })
        .cursor_pointer()
        .on_click(cx.listener(move |a, _, _, cx| match first {
            Some(id) => a.jump_from_inbox(ch, id, cx),
            None => {
                a.parity.inbox.open = false;
                a.select_channel(ch, cx);
            }
        }))
        .child(channel_head_with(app, ch, vec![bell, read, chevron], collapsed, card_mentions(app, card), s));
    let head = sticky_head(head, s);
    if collapsed {
        return inbox_box().node("listitem", move || format!("inbox-card-{}", ch.0)).child(head).into_any_element();
    }
    let local_day = |ts: i64| chrono::DateTime::from_timestamp(ts, 0).map(|d| d.with_timezone(&chrono::Local).date_naive());
    let today = chrono::Local::now().date_naive();
    let days = card.msgs.first().is_some_and(|m| local_day(m.timestamp) != Some(today));
    let mut body = div().pb(z(16.)).flex().flex_col();
    let mut prev: Option<&Message> = None;
    let entity = cx.entity();
    for (i, m) in card.msgs.iter().enumerate() {
        let day = local_day(m.timestamp);
        if days && prev.is_none_or(|p| local_day(p.timestamp) != day) {
            if let Some(d) = day {
                body = body.child(day_divider(crate::i18n::long_date(d).into()));
            }
            prev = None;
        }
        match crate::ui::chat::blocked::row_in(app, &entity, &card.msgs, i) {
            crate::ui::chat::blocked::Row::Normal | crate::ui::chat::blocked::Row::Expanded(None) => {}
            crate::ui::chat::blocked::Row::Hidden => {
                prev = None;
                continue;
            }
            crate::ui::chat::blocked::Row::Collapsed(bar) => {
                body = body.child(bar);
                prev = None;
                continue;
            }
            crate::ui::chat::blocked::Row::Expanded(Some(bar)) => {
                body = body.child(bar);
                prev = None;
            }
        }
        let start = prev.is_none_or(|p| p.author != m.author || m.timestamp - p.timestamp > 7 * 60);
        let id = m.id;
        let row = if let Some(sys) = crate::ui::chat::list_message::system(app, &cx.entity(), m) {
            div().mt(z(if start { 17. } else { 0. })).child(sys)
        } else if start {
            cozy_message(app, m, 2., cx).mt(z(17.))
        } else {
            div()
                .pl(z(80.))
                .pr(z(20.))
                .py(z(2.))
                .text_size(z(16.))
                .line_height(z(22.))
                .text_color(tk(idx::TEXT_DEFAULT))
                .children(message_body(app, m, cx))
        };
        let group: SharedString = format!("inbox-unread-msg-{}", id.0).into();
        body = body.child(
            div().relative().group(group.clone()).child(phoenix_ui_kit::a11y::scoped(("inbox-msg", id.0), row)).child(
                div()
                    .absolute()
                    .top(z(8.))
                    .right(z(24.))
                    .opacity(0.)
                    .group_hover(group, |s| s.opacity(1.))
                    .child(crate::ui::backdrop::blur(z(4.), z(8.)))
                    .child(unread_jump_button(id).on_click(cx.listener(move |a, _, _, cx| a.jump_from_inbox(ch, id, cx)))),
            ),
        );
        prev = Some(m);
    }
    if let Some(e) = &card.error {
        body = body.child(div().px(z(16.)).text_size(z(14.)).text_color(tk(idx::TEXT_FEEDBACK_CRITICAL)).child(crate::t!("inbox.load_failed", e = e)));
    }
    if card.more
        && let Some(last) = card.msgs.last().map(|m| m.id)
    {
        body = body.child(
            div().py(z(8.)).pl(z(16.)).flex().child(
                phoenix_ui_kit::a11y::named(div().id(("inbox-unread-all", ch.0)), gpui::Role::Button, || crate::t!("inbox.view_all"))
                    .flex_none()
                    .cursor_pointer()
                    .whitespace_nowrap()
                    .text_size(z(16.))
                    .line_height(z(20.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(tk(idx::TEXT_BRAND))
                    .hover(|s| s.underline())
                    .child(crate::t!("inbox.view_all"))
                    .on_click(cx.listener(move |a, _, _, cx| a.jump_from_inbox(ch, last, cx))),
            ),
        );
    }
    inbox_box().node("listitem", move || format!("inbox-card-{}", ch.0)).flex_col_reverse().child(body).child(head).into_any_element()
}

pub fn popouts(app: &PhoenixApp, cx: &mut Context<PhoenixApp>) -> Vec<AnyElement> {
    let mut out = Vec::new();
    out.extend(phoenix_inbox_ui::inbox_view::inbox_popout(app, cx));
    out.extend(phoenix_inbox_ui::threads_view::threads_popout(app, cx));
    if app.parity.inbox.open {
        out.extend(crate::ui::nav_menus::render_inbox_bell(app, cx));
    }
    out
}

pub fn prepare(app: &mut PhoenixApp, window: &mut Window, cx: &mut Context<PhoenixApp>) {
    let i = &app.parity.inbox;
    if i.open && i.tab == InboxTab::Unreads && !i.unreads_loading && i.unreads.iter().any(|c| !c.loaded) {
        let near = INBOX_SCROLL.with(|h| h.max_offset().y + h.offset().y < gpui::px(2000.));
        if near {
            app.load_next_unread(cx);
        }
    }
    phoenix_inbox_ui::threads_view::prepare_threads(app, window, cx);
    if let Some(p) = app.parity.group_dm.as_mut()
        && p.search.is_none()
    {
        let i = cx.new(|cx| InputState::new(window, cx).placeholder(crate::t!("groupdm.placeholder")));
        i.update(cx, |s, cx| s.focus(window, cx));
        p.search = Some(i);
    }
}

pub fn dm_recipients(app: &PhoenixApp, channel: Id) -> Vec<Id> {
    let me = app.me.id;
    let members = app.nav.extras.get(&channel).map(|e| e.members.clone()).unwrap_or_default();
    let list = if members.is_empty() { app.channels.get(&channel).map(|c| c.voice_users.clone()).unwrap_or_default() } else { members };
    list.into_iter().filter(|u| *u != me).collect()
}

pub fn dialogs(app: &PhoenixApp, cx: &mut Context<PhoenixApp>) -> Vec<AnyElement> {
    let mut out = Vec::new();
    out.extend(phoenix_inbox_ui::mod_dialog::moderation_dialog(app, cx));
    out.extend(crate::ui::sidebar::sync_prompt(app, cx));
    out.extend(crate::ui::events::modal(app, cx));
    out.extend(crate::ui::events::menu_layer(app, cx));
    out.extend(phoenix_inbox_ui::group_dm::group_dm(app, cx));
    out.extend(crate::ui::chat::voice_message::draft_modal(app, cx));
    out.extend(crate::ui::chat::video_player::fullscreen_layer(cx));
    out.extend(crate::ui::forum::guidelines_modal(app, cx));
    out
}

impl PinsHost for PhoenixApp {
    fn pins_view(&self) -> Option<(Id, bool, &[Message])> {
        self.chat.pins.as_ref().map(|p| (p.channel, p.loading, p.msgs.as_slice()))
    }

    fn request_pin_message(&mut self, channel: Id, m: Message, skip_confirm: bool, cx: &mut Context<Self>) {
        ChatActionsHost::request_pin_message(self, channel, m, skip_confirm, cx);
    }

    fn close_header_popouts_outside(&mut self, cx: &mut Context<Self>) -> bool {
        !self.people.any_overlay() && self.close_header_popouts(cx)
    }

    fn inbox_bell_open() -> bool {
        crate::ui::nav_menus::any_inbox_bell_open()
    }
}

impl phoenix_inbox_ui::host::InboxHost for PhoenixApp {
    fn moderation(&self) -> Option<ModDialog> {
        self.parity.moderation
    }

    fn moderation_mut(&mut self) -> Option<&mut ModDialog> {
        self.parity.moderation.as_mut()
    }

    fn confirm_moderation(&mut self, cx: &mut Context<Self>) {
        PhoenixApp::confirm_moderation(self, cx);
    }

    fn close_moderation(&mut self, cx: &mut Context<Self>) {
        PhoenixApp::close_moderation(self, cx);
    }

    fn reason_area_field(guild: Id, key: &str, rows: usize, h: f32, cx: &mut Context<Self>) -> gpui::Div {
        crate::ui::server_pages::area_field(guild, key, "", rows, h, cx)
    }

    fn group_dm(&self) -> Option<&GroupDmPicker> {
        self.parity.group_dm.as_ref()
    }

    fn group_dm_slot(&mut self) -> &mut Option<GroupDmPicker> {
        &mut self.parity.group_dm
    }

    fn create_group_dm(&mut self, cx: &mut Context<Self>) {
        PhoenixApp::create_group_dm(self, cx);
    }

    fn friend_ids(&self) -> Vec<Id> {
        self.nav.relationships.iter().filter(|r| r.kind == RelationshipKind::Friend).map(|r| r.user).collect()
    }
}

impl phoenix_inbox_ui::threads_view::ThreadsHost for PhoenixApp {
    fn threads_popout_open(&self) -> bool {
        self.parity.threads_open
    }

    fn set_threads_popout_open(&mut self, open: bool) {
        self.parity.threads_open = open;
    }

    fn archived_threads(&self, channel: Id) -> Option<&Vec<crate::commands::ForumPost>> {
        self.parity.archived_threads.get(&channel)
    }

    fn threads_create(&mut self, channel: Id, window: &mut Window, cx: &mut Context<Self>) {
        self.open_create_thread(channel, window, cx);
    }

    fn threads_open_full(&mut self, thread: Id, cx: &mut Context<Self>) {
        self.open_thread_full(thread, cx);
    }

    fn name_text_with(name: SharedString, user: Option<&crate::model::User>, size: f32, gradient: Option<[u32; 3]>) -> AnyElement {
        crate::fonts::name_text_with(name, user, size, gradient)
    }

    fn open_thread_menu(thread: Id, at: gpui::Point<gpui::Pixels>, window: &mut Window) {
        crate::ui::nav_menus::open(crate::ui::nav_menus::Target::Thread(thread), at, window)
    }
}

impl phoenix_inbox_ui::inbox_view::InboxViewHost for PhoenixApp {
    fn inbox_hides(&self, channel: Id) -> bool {
        PhoenixApp::inbox_hides(self, channel)
    }

    fn inbox_unread_card(&self, card: &crate::commands::state::UnreadCard, ix: usize, cx: &mut Context<Self>) -> AnyElement {
        unread_card(self, card, ix, cx)
    }

    fn set_inbox_tab_view(&mut self, tab: InboxTab, cx: &mut Context<Self>) {
        self.set_inbox_tab(tab, cx);
    }

    fn load_inbox_tab_view(&mut self, fresh: bool, cx: &mut Context<Self>) {
        self.load_inbox_tab(fresh, cx);
    }

    fn inbox_mark_all_read(&mut self, cx: &mut Context<Self>) {
        self.mark_all_unread_cards_read(cx);
    }

    fn inbox_confirm_mark_all(&mut self, cx: &mut Context<Self>) {
        self.confirm_mark_all_unreads(cx);
    }

    fn inbox_dismiss_mention(&mut self, id: Id, cx: &mut Context<Self>) {
        self.dismiss_mention(id, cx);
    }

    fn inbox_unsave(&mut self, channel: Id, id: Id, cx: &mut Context<Self>) {
        self.unsave(channel, id, cx);
    }

    fn inbox_clear_reminder(&mut self, channel: Id, id: Id, cx: &mut Context<Self>) {
        self.clear_reminder(channel, id, cx);
    }

    fn inbox_sched_send_now(&mut self, id: Id, cx: &mut Context<Self>) {
        self.scheduled_send_now(id, cx);
    }

    fn inbox_sched_edit_message(&mut self, id: Id, window: &mut Window, cx: &mut Context<Self>) {
        self.edit_scheduled_message(id, window, cx);
    }

    fn inbox_sched_edit_time(&mut self, id: Id, at: i64, cx: &mut Context<Self>) {
        self.edit_scheduled_time(id, at, cx);
    }

    fn inbox_sched_cancel(&mut self, id: Id, cx: &mut Context<Self>) {
        self.cancel_scheduled(id, cx);
    }

    fn inbox_sched_cancel_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.cancel_scheduled_edit(window, cx);
    }

    fn inbox_sched_save_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.save_scheduled_edit(window, cx);
    }
}
