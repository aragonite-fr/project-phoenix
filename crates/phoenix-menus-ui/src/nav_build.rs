use std::rc::Rc;

use gpui::{AnyElement, App, Context, Entity, Pixels, Point, SharedString};
use phoenix_backend::backend::Backend;
use phoenix_backend::perms::has_perm;
use phoenix_backend::types::home::RelationshipKind;
use phoenix_home_ui::state::Overlay;
use phoenix_i18n::t;
use phoenix_model::{ChannelKind, Id};
use phoenix_backend::types::home::GuildFolder;
use phoenix_modals_ui::gdm::{Dest, RailRef, placement};
use phoenix_nav_ui::favorites_ops::FavoritesHost;
use phoenix_home_ui::slices::UiSlices;
use phoenix_theme::icons;
use phoenix_ui_kit::context_menu::{self, Handler, MenuItem};

use crate::host::MenusHost;
use crate::items::{act, copy};
use crate::nav::{MANAGE_CHANNELS, MANAGE_EVENTS, SERVER_SETTINGS_PERMS, server_asset_link};
use crate::nav_view::{NavMenusHost, Target, forum_posts_item, guild_muted, guild_notify_items, level_label, mute_item, notify_radios};

pub trait NavBuildHost: NavMenusHost + MenusHost + UiSlices + FavoritesHost {
    fn guild_channel_list(&self, guild: Id) -> Vec<Id>;
    fn under_lockdown(&self, guild: Id) -> bool;
    fn incident_perms(&self) -> u64;
    fn has_entrance_sound(&self, channel: Id) -> bool;
    fn spoiler_revealed(&self, channel: Id) -> bool;
    fn rehide_spoiler(&mut self, channel: Id, cx: &mut Context<Self>);
    fn voice_status_set(&self, channel: Id) -> bool;
    fn clear_voice_status(&mut self, channel: Id, cx: &mut Context<Self>);
    fn guild_tag_chip(&self, guild: Id) -> Option<AnyElement>;
    fn server_settings_visible(&self, guild: Id, key: &str) -> bool;
    fn server_settings_section(&self, key: &str) -> usize;
    fn has_active_threads(&self, guild: Id) -> bool;
    fn report_raid_visible(&self, guild: Id) -> bool;
    fn note_label(&self, user: Id) -> &'static str;
    fn friend_title(&self, has_nick: bool) -> SharedString;
    fn voice_names_hidden(&self, channel: Id) -> bool;
    fn set_voice_names_hidden(&mut self, channel: Id, hidden: bool, cx: &mut Context<Self>);
    fn show_voice_states(&self) -> bool;
    fn set_show_voice_states(&mut self, on: bool, cx: &mut Context<Self>);
    fn call_popped_out(&self) -> bool;
    fn pop_out_call(&mut self, cx: &mut Context<Self>);
    fn favorite_item(&self, e: &Entity<Self>, channel: Id) -> MenuItem;
    fn pin_item(&self, e: &Entity<Self>, channel: Id, dm: bool) -> MenuItem;
    fn show_all_item(&self, e: &Entity<Self>, guild: Id) -> Option<MenuItem>;
    fn server_settings_item(&self, e: &Entity<Self>, guild: Id) -> MenuItem;
    fn category_move_item(&self, e: &Entity<Self>, guild: Id, category: Id) -> Option<MenuItem>;
    fn move_to_item(&self, e: &Entity<Self>, guild: Id, channel: Id) -> MenuItem;
    fn rail_folder_tree(&self) -> Vec<GuildFolder>;
    fn move_in_rail(&mut self, item: RailRef, dest: Dest, cx: &mut Context<Self>);
    fn rail_move_item(&self, e: &Entity<Self>, item: RailRef) -> Option<MenuItem> {
        let tree = self.rail_folder_tree();
        let (in_folder, first, last) = placement(&tree, item)?;
        let go = |dest: Dest| move |a: &mut Self, _: &mut gpui::Window, cx: &mut Context<Self>| a.move_in_rail(item, dest, cx);
        let place = |label: &'static str, disabled: bool, dest: Dest| {
            if disabled { MenuItem::disabled(t!(label), None) } else { act(e, t!(label), go(dest)) }
        };
        let mut items = Vec::new();
        let folders: Vec<&GuildFolder> = tree.iter().filter(|f| f.id.is_some()).collect();
        if let RailRef::Guild(g) = item
            && !folders.is_empty()
        {
            let current = tree.iter().find(|f| f.guilds.contains(&g)).and_then(|f| f.id);
            let mut dests = vec![place("menu.no_folder", current.is_none(), Dest::NoFolder), MenuItem::Separator];
            for f in folders {
                let id = f.id.unwrap_or_default();
                let name = f.name.clone().unwrap_or_else(|| t!("folder.unnamed"));
                dests.push(if current == Some(id) { MenuItem::disabled(name, None) } else { act(e, name, go(Dest::Folder(id))) });
            }
            items.push(MenuItem::submenu(t!("menu.move_folder"), dests));
            items.push(MenuItem::Separator);
        }
        let (fl, ll) = if in_folder { ("menu.move_first_folder", "menu.move_last_folder") } else { ("menu.move_first", "menu.move_last") };
        items.push(place(fl, first, Dest::First));
        items.push(place(ll, last, Dest::Last));
        Some(MenuItem::submenu(t!("menu.move_to"), items))
    }
    fn thread_items(&self, e: &Entity<Self>, thread: Id) -> Vec<MenuItem>;
    fn thread_mute_item(&self, e: &Entity<Self>, thread: Id) -> MenuItem;
    fn thread_notify_item(&self, e: &Entity<Self>, thread: Id) -> MenuItem;
    fn favorites_items(&self, e: &Entity<Self>) -> Vec<MenuItem> {
        let hide = e.clone();
        vec![
            act(e, t!("fav.thread_settings"), |a, _, cx| phoenix_nav_ui::favorites_ops::open_thread_settings(a, cx)),
            MenuItem::Separator,
            MenuItem::danger(t!("fav.hide"), None, move |_, _, cx: &mut App| hide.update(cx, phoenix_nav_ui::favorites_ops::hide)),
        ]
    }
    fn favorites_add_items(&self, e: &Entity<Self>) -> Vec<MenuItem> {
        vec![
            act(e, t!("fav.add_title"), |_, _, cx| {
                Self::open_favorites_add_modal();
                cx.notify();
            }),
            MenuItem::Separator,
            act(e, t!("fav.create_category"), |_, _, cx| phoenix_nav_ui::favorites_ops::open_create_category(cx)),
        ]
    }
    fn open_boost(&mut self, guild: Id, cx: &mut Context<Self>);
    fn open_guild_tag_adopt(&mut self, guild: Id, cx: &mut Context<Self>);
    fn open_create_channel(&mut self, guild: Id, parent: Option<Id>, kind: ChannelKind, cx: &mut Context<Self>);
    fn open_active_threads(&mut self, guild: Id, cx: &mut Context<Self>);
    fn open_app_directory(&mut self, cx: &mut Context<Self>);
    fn open_guild_notify(&mut self, guild: Id, cx: &mut Context<Self>);
    fn open_privacy_settings(&mut self, guild: Id, cx: &mut Context<Self>);
    fn toggle_hide_muted(&mut self, guild: Id, cx: &mut Context<Self>);
    fn open_security_actions(&mut self, guild: Id, cx: &mut Context<Self>);
    fn open_report_raid(&mut self, guild: Id, cx: &mut Context<Self>);
    fn open_report_guild(&mut self, guild: Id, cx: &mut Context<Self>);
    fn mark_nav_read(&mut self, target: Target, cx: &mut Context<Self>);
    fn mark_guilds_read(&mut self, guilds: Vec<Id>, cx: &mut Context<Self>);
    fn toggle_category_saved(&mut self, category: Id, cx: &mut Context<Self>);
    fn join_voice_without_sound(&mut self, channel: Id, cx: &mut Context<Self>);
    fn open_channel_settings(&mut self, channel: Id, cx: &mut Context<Self>);
    fn confirm_delete_channel(&mut self, channel: Id, cx: &mut Context<Self>);
    fn open_clone_channel(&mut self, guild: Id, channel: Id, cx: &mut Context<Self>);
    fn open_group_invites(&mut self, channel: Id, cx: &mut Context<Self>);
    fn open_edit_group(&mut self, channel: Id, cx: &mut Context<Self>);
    fn close_dm(&mut self, channel: Id, cx: &mut Context<Self>);
    fn open_friend_nickname(&mut self, user: Id, cx: &mut Context<Self>);
    fn open_folder_settings(&mut self, folder: u64, cx: &mut Context<Self>);
    fn close_all_folders(&mut self, cx: &mut Context<Self>);
}

fn is_owner<H: NavBuildHost>(app: &H, g: Id) -> bool {
    app.guilds().iter().find(|x| x.id == g).and_then(|x| x.owner) == Some(app.me().id)
}

fn perms<H: NavBuildHost>(app: &H, g: Id, bit: u64) -> bool {
    has_perm(app.backend().guild_permissions(g), bit)
}

fn can_server_settings<H: NavBuildHost>(app: &H, g: Id) -> bool {
    is_owner(app, g) || perms(app, g, SERVER_SETTINGS_PERMS)
}

fn guild_icon_hash<H: NavBuildHost>(app: &H, g: Id) -> Option<String> {
    let phoenix_model::ImageRef::Url(url) = &app.guilds().iter().find(|x| x.id == g)?.icon else { return None };
    crate::nav::guild_icon_hash(url, g)
}

fn copy_server_info<H: NavBuildHost>(app: &H, g: Id, icons: bool) -> Option<MenuItem> {
    if !app.synced().developer_mode {
        return None;
    }
    let icon = |item: MenuItem, name: &str| if icons { item.with_icon(name) } else { item };
    let mut sub = vec![icon(copy(t!("menu.copy_server_id"), g.0.to_string()), "id")];
    if let Some(h) = guild_icon_hash(app, g) {
        sub.push(icon(copy(t!("menu.copy_server_icon_link"), server_asset_link("icons", g, &h, 1024)), "link"));
    }
    if let Some(h) = app.nav().banners.get(&g) {
        sub.push(icon(copy(t!("menu.copy_server_banner_link"), server_asset_link("banners", g, h, 480)), "link"));
    }
    Some(if icons {
        MenuItem::submenu_with_icon(t!("menu.copy_server_info"), "info", sub)
    } else {
        MenuItem::submenu(t!("menu.copy_server_info"), sub)
    })
}

fn hide_muted_item<H: NavBuildHost>(app: &H, e: &Entity<H>, g: Id) -> MenuItem {
    let e = e.clone();
    MenuItem::check(t!("menu.hide_muted"), app.nav().hide_muted.contains(&g), move |_, _, cx: &mut App| {
        e.update(cx, |a, cx| a.toggle_hide_muted(g, cx))
    })
}

fn danger<H: NavBuildHost>(e: &Entity<H>, label: SharedString, icon: Option<&str>, f: impl Fn(&mut H, &mut Context<H>) + 'static) -> MenuItem {
    let e = e.clone();
    MenuItem::danger(label, icon.map(icons::path), move |_, _, cx: &mut App| e.update(cx, |a, cx| f(a, cx)))
}

pub fn guild_dropdown<H: NavBuildHost>(app: &H, g: Id, cx: &mut Context<H>) -> Vec<MenuItem> {
    let e = cx.entity();
    let mut items = Vec::new();
    let owner = is_owner(app, g);
    let (manage_channels, events) = (perms(app, g, MANAGE_CHANNELS), perms(app, g, MANAGE_EVENTS));
    let community = app.guilds().iter().any(|x| x.id == g && x.community);
    items.push(act(&e, t!("settings.page.server_boost"), move |a, _, cx| a.open_boost(g, cx)).with_icon("chat/boost"));
    if let Some(chip) = app.guild_tag_chip(g) {
        let ee = e.clone();
        let open: Handler = Rc::new(move |_, _, cx: &mut App| ee.update(cx, |a, cx| a.open_guild_tag_adopt(g, cx)));
        items.push(MenuItem::leading(t!("guild_tag.menu"), chip, None, Some(open)));
    }
    items.push(MenuItem::Separator);
    items.push(act(&e, t!("menu.invite_to_server"), move |a, _, cx| phoenix_host::SharedHost::open_invite_people(a, g, cx)).with_icon("add-to-dm"));
    if can_server_settings(app, g) {
        items.push(act(&e, t!("menu.server_settings"), move |a, window, cx| {
            a.open_server_settings(g, 0, cx);
            window.refresh();
        }).with_icon("gear"));
    }
    if app.server_settings_visible(g, "menu.gs.analytics") {
        let section = app.server_settings_section("menu.gs.analytics");
        items.push(act(&e, t!("menu.gs.analytics"), move |a, _, cx| a.open_server_settings(g, section, cx)).with_icon("picker/trending"));
    }
    if manage_channels {
        items.push(act(&e, t!("menu.create_channel"), move |a, _, cx| NavBuildHost::open_create_channel(a, g, None, ChannelKind::Text, cx)).with_icon("plus-circle"));
        items.push(
            act(&e, t!("menu.create_category"), move |a, _, cx| NavBuildHost::open_create_channel(a, g, None, ChannelKind::Category, cx))
                .with_icon("menu/folder-plus"),
        );
    }
    if events {
        items.push(act(&e, t!("menu.create_event"), move |a, _, cx| a.open_create_event(g, cx)).with_icon("inbox/schedule"));
    }
    if app.has_active_threads(g) {
        items.push(act(&e, t!("menu.active_threads"), move |a, _, cx| a.open_active_threads(g, cx)).with_icon("chat"));
    }
    items.push(act(&e, t!("menu.gs.app_directory"), |a, _, cx| a.open_app_directory(cx)).with_icon("apps"));
    items.push(MenuItem::Separator);
    items.extend(app.show_all_item(&e, g).map(|i| i.with_icon("chat/eye")));
    items.push(act(&e, t!("menu.notify_settings"), move |a, _, cx| a.open_guild_notify(g, cx)).with_icon("bell"));
    items.push(act(&e, t!("menu.privacy_settings"), move |a, _, cx| NavBuildHost::open_privacy_settings(a, g, cx)).with_icon("shield"));
    items.push(MenuItem::Separator);
    items.push(act(&e, t!("menu.edit_server_profile"), move |a, _, cx| a.open_server_profile(g, cx)).with_icon("pen"));
    items.push(hide_muted_item(app, &e, g).with_icon("chat/eye-slash"));
    let mut dangers = Vec::new();
    if community && perms(app, g, app.incident_perms()) {
        let locked = app.under_lockdown(g);
        let (label, icon) = if locked { (t!("menu.security_actions_edit"), "lock-unlocked") } else { (t!("menu.security_actions"), "lock") };
        dangers.push(danger(&e, label, Some(icon), move |a, cx| a.open_security_actions(g, cx)));
    }
    if app.report_raid_visible(g) {
        dangers.push(danger(&e, t!("menu.report_raid"), Some("shield"), move |a, cx| a.open_report_raid(g, cx)));
    }
    if !owner {
        dangers.push(danger(&e, t!("menu.leave_server"), Some("door-exit"), move |a, cx| a.show_overlay(Overlay::LeaveGuild(g), cx)));
    }
    if !dangers.is_empty() {
        items.push(MenuItem::Separator);
        items.extend(dangers);
    }
    if let Some(info) = copy_server_info(app, g, true) {
        items.push(MenuItem::Separator);
        items.push(info);
    }
    items
}

pub fn render<H: NavBuildHost>(app: &H, cx: &mut Context<H>) -> Option<AnyElement> {
    let (target, pos) = crate::nav_view::opened().filter(|(t, _)| !matches!(t, Target::InboxBell(_)))?;
    render_target(app, target, pos, cx)
}

pub fn render_inbox_bell<H: NavBuildHost>(app: &H, cx: &mut Context<H>) -> Option<AnyElement> {
    let (target, pos) = crate::nav_view::opened().filter(|(t, _)| matches!(t, Target::InboxBell(_)))?;
    render_target(app, target, pos, cx)
}

fn channel_link(g: Id, id: Id) -> String {
    format!("https://discord.com/channels/{}/{}", g.0, id.0)
}

fn channel_items<H: NavBuildHost>(app: &H, e: &Entity<H>, id: Id, dev: bool, items: &mut Vec<MenuItem>) -> Option<()> {
    let ch = app.channel(id)?;
    let (guild, muted) = (ch.guild, ch.muted);
    if ch.unread || ch.mentions > 0 {
        items.push(act(e, t!("menu.mark_read"), move |a, _, cx| a.mark_nav_read(Target::Channel(id), cx)));
    } else {
        items.push(MenuItem::disabled(t!("menu.mark_read"), None));
    }
    items.push(MenuItem::Separator);
    let Some(g) = guild else {
        dm_items(app, e, id, dev, items);
        return Some(());
    };
    let cat = ch.kind == ChannelKind::Category;
    let voice = matches!(ch.kind, ChannelKind::Voice | ChannelKind::Stage);
    let stage = ch.kind == ChannelKind::Stage;
    let forum = ch.kind == ChannelKind::Forum;
    let manage = perms(app, g, MANAGE_CHANNELS);
    if cat {
        let collapsed = app.side().collapsed.contains(&id);
        let ec = e.clone();
        items.push(MenuItem::check(t!("menu.collapse_category"), collapsed, move |_, _, cx: &mut App| {
            ec.update(cx, |a, cx| a.toggle_category_saved(id, cx))
        }));
        let any_expanded = app
            .guild_channel_list(g)
            .iter()
            .filter(|c| app.channel(**c).is_some_and(|c| c.kind == ChannelKind::Category))
            .any(|c| !app.side().collapsed.contains(c));
        if any_expanded {
            items.push(act(e, t!("menu.collapse_all"), move |a, _, cx| {
                let cats: Vec<Id> = a
                    .guild_channel_list(g)
                    .into_iter()
                    .filter(|c| a.channel(*c).is_some_and(|c| c.kind == ChannelKind::Category))
                    .collect();
                for c in cats {
                    if !a.side().collapsed.contains(&c) {
                        a.toggle_category_saved(c, cx);
                    }
                }
            }));
        }
    } else {
        items.push(app.favorite_item(e, id));
        items.push(MenuItem::Separator);
        let invite = if voice && !stage { "menu.invite_voice_channel" } else { "menu.invite_channel" };
        items.push(act(e, t!(invite), move |a, _, cx| phoenix_host::SharedHost::open_invite_people(a, g, cx)));
        items.push(app.pin_item(e, id, false));
        items.push(copy(t!("menu.copy_link"), channel_link(g, id)));
        if app.spoiler_revealed(id) {
            items.push(act(e, t!("spoiler_gate.rehide"), move |a, _, cx| a.rehide_spoiler(id, cx)));
        }
        if voice {
            items.push(MenuItem::Separator);
            items.push(act(e, t!("menu.open_voice_chat"), move |a, _, cx| a.open_channel_chat(id, cx)));
            if app.voice_channel() != Some(id) && app.has_entrance_sound(id) {
                items.push(act(e, t!("menu.join_without_sound"), move |a, _, cx| a.join_voice_without_sound(id, cx)));
            }
            if app.voice_channel() == Some(id) {
                items.push(act(e, t!("menu.set_voice_status"), move |a, _, cx| a.open_voice_status(id, cx)));
            } else if manage && app.voice_status_set(id) {
                items.push(act(e, t!("menu.clear_voice_status"), move |a, _, cx| a.clear_voice_status(id, cx)));
            }
            let hidden = app.voice_names_hidden(id);
            let e2 = e.clone();
            items.push(MenuItem::check(t!("menu.hide_voice_names"), hidden, move |_, _, cx: &mut App| {
                e2.update(cx, |a, cx| a.set_voice_names_hidden(id, !hidden, cx));
            }));
        }
    }
    items.push(MenuItem::Separator);
    let (mute, unmute) = if cat {
        (t!("menu.mute_category"), t!("menu.unmute_category"))
    } else {
        (t!("menu.mute_channel"), t!("menu.unmute_channel"))
    };
    items.push(mute_item(app, e, mute, unmute, muted, guild, Some(id)));
    if !voice || stage {
        let mut radios = notify_radios(app, e, guild, Some(id));
        if forum {
            radios.splice(0..0, [forum_posts_item(app, e, g, id), MenuItem::Separator]);
        }
        items.push(MenuItem::submenu(t!("menu.notify_settings"), radios).with_subtext(level_label(app, guild, Some(id))));
    }
    if manage {
        items.push(MenuItem::Separator);
        if cat {
            items.extend(app.category_move_item(e, g, id));
        } else {
            items.push(app.move_to_item(e, g, id));
        }
        items.push(MenuItem::Separator);
        if cat {
            items.push(act(e, t!("menu.edit_category"), move |a, _, cx| NavBuildHost::open_channel_settings(a, id, cx)));
            items.push(danger(e, t!("menu.delete_category"), None, move |a, cx| a.confirm_delete_channel(id, cx)));
        } else {
            items.push(act(e, t!("menu.edit_channel"), move |a, _, cx| NavBuildHost::open_channel_settings(a, id, cx)));
            items.push(act(e, t!("menu.clone_channel"), move |a, _, cx| a.open_clone_channel(g, id, cx)));
            let parent = ch.parent;
            let create = match ch.kind {
                ChannelKind::Text => Some(("menu.create_text_channel", ChannelKind::Text)),
                ChannelKind::Voice => Some(("menu.create_voice_channel", ChannelKind::Voice)),
                _ => None,
            };
            if let Some((create, kind)) = create {
                items.push(act(e, t!(create), move |a, _, cx| NavBuildHost::open_create_channel(a, g, parent, kind, cx)));
            }
            items.push(danger(e, t!("menu.delete_channel"), None, move |a, cx| a.confirm_delete_channel(id, cx)));
        }
    }
    if dev {
        items.push(MenuItem::Separator);
        let key = if cat { "menu.copy_category_id" } else { "menu.copy_channel_id" };
        items.push(copy(t!(key), id.0.to_string()).with_icon("id"));
    }
    Some(())
}

fn dm_items<H: NavBuildHost>(app: &H, e: &Entity<H>, id: Id, dev: bool, items: &mut Vec<MenuItem>) {
    let Some(ch) = app.channel(id) else { return };
    let muted = ch.muted;
    let peer = ch.voice_users.first().copied();
    let nav = app.nav();
    let is_group = nav.extras.get(&id).is_some_and(|x| x.is_group_dm());
    items.push(app.pin_item(e, id, true).with_icon("pin"));
    items.push(app.favorite_item(e, id));
    items.push(MenuItem::Separator);
    if is_group {
        if nav.extras.get(&id).and_then(|x| x.owner) == Some(app.me().id) {
            items.push(act(e, t!("menu.invites"), move |a, _, cx| a.open_group_invites(id, cx)));
        }
        items.push(act(e, t!("menu.edit_group"), move |a, _, cx| a.open_edit_group(id, cx)));
        items.push(MenuItem::Separator);
        items.push(mute_item(app, e, t!("menu.mute_conversation"), t!("menu.unmute_conversation"), muted, None, Some(id)));
        items.push(MenuItem::Separator);
        items.push(danger(e, t!("menu.leave_group"), None, move |a, cx| a.close_dm(id, cx)));
    } else {
        let friend = |u: Id| nav.relationship(u).filter(|r| r.kind == RelationshipKind::Friend);
        if let Some(u) = peer {
            items.push(act(e, t!("menu.profile"), move |a, _, cx| a.open_profile_modal(u, cx)));
            items.push(act(e, t!("menu.call"), move |a, _, cx| a.open_call_ui(u, cx)));
            items.push(act(e, t!(app.note_label(u)), move |a, _, cx| a.open_profile_modal(u, cx)).with_subtext(t!("menu.note_subtext")));
            if let Some(r) = friend(u) {
                items.push(act(e, app.friend_title(r.nickname.is_some()), move |a, _, cx| a.open_friend_nickname(u, cx)));
            }
        }
        items.push(act(e, t!("menu.close_dm"), move |a, _, cx| a.close_dm(id, cx)));
        if let Some(u) = peer {
            items.push(MenuItem::Separator);
            items.push(MenuItem::submenu(t!("menu.apps"), vec![MenuItem::disabled(t!("menu.apps_none"), None)]));
            let invites: Vec<MenuItem> = app
                .guilds()
                .iter()
                .map(|x| {
                    let gid = x.id;
                    act(e, x.name.clone(), move |a, _, cx| phoenix_host::SharedHost::open_invite_people(a, gid, cx))
                })
                .collect();
            if !invites.is_empty() {
                items.push(MenuItem::submenu(t!("menu.invite_to_server"), invites));
            }
            if friend(u).is_some() {
                items.push(act(e, t!("menu.remove_friend"), move |a, _, cx| a.confirm_remove_friend(u, cx)));
            }
            let ign = if app.user_ignored(u) { "menu.unignore" } else { "menu.ignore" };
            items.push(act(e, t!(ign), move |a, _, cx| a.request_ignore(u, cx)));
            items.push(danger(e, t!("menu.block"), None, move |a, cx| a.confirm_block(u, cx)));
        }
        items.push(MenuItem::Separator);
        let who = format!("@{}", ch.name);
        items.push(mute_item(app, e, t!("menu.mute_who", who = who), t!("menu.unmute_who", who = who), muted, None, Some(id)));
    }
    if dev {
        items.push(MenuItem::Separator);
        if let Some(u) = peer.filter(|_| !is_group) {
            items.push(copy(t!("common.copy_user_id"), u.0.to_string()).with_icon("id"));
        }
        items.push(copy(t!("menu.copy_channel_id"), id.0.to_string()).with_icon("id"));
    }
}

fn guild_items<H: NavBuildHost>(app: &H, e: &Entity<H>, g: Id, items: &mut Vec<MenuItem>) {
    let muted = guild_muted(app, g);
    let owner = is_owner(app, g);
    let (manage_channels, events) = (perms(app, g, MANAGE_CHANNELS), perms(app, g, MANAGE_EVENTS));
    if app.guilds().iter().find(|x| x.id == g).is_some_and(|x| x.unread || x.mentions > 0) {
        items.push(act(e, t!("menu.mark_read"), move |a, _, cx| a.mark_nav_read(Target::Guild(g), cx)));
    } else {
        items.push(MenuItem::disabled(t!("menu.mark_read"), None));
    }
    items.push(MenuItem::Separator);
    items.push(act(e, t!("menu.invite_to_server"), move |a, _, cx| phoenix_host::SharedHost::open_invite_people(a, g, cx)));
    items.push(MenuItem::Separator);
    items.push(mute_item(app, e, t!("menu.mute_server"), t!("menu.unmute_server"), muted, Some(g), None));
    let en = e.clone();
    let mut notify = MenuItem::submenu(t!("menu.notify_settings"), guild_notify_items(app, e, g)).with_subtext(level_label(app, Some(g), None));
    if let MenuItem::Submenu { on_click, .. } = &mut notify {
        *on_click = Some(Rc::new(move |_, _, cx: &mut App| en.update(cx, |a, cx| a.open_guild_notify(g, cx))));
    }
    items.push(notify);
    items.push(hide_muted_item(app, e, g));
    items.extend(app.show_all_item(e, g));
    items.push(MenuItem::Separator);
    if can_server_settings(app, g) {
        items.push(app.server_settings_item(e, g));
    }
    items.push(act(e, t!("menu.privacy_settings"), move |a, _, cx| NavBuildHost::open_privacy_settings(a, g, cx)));
    items.push(act(e, t!("menu.edit_server_profile"), move |a, _, cx| a.open_server_profile(g, cx)));
    if manage_channels || events {
        items.push(MenuItem::Separator);
        if manage_channels {
            items.push(act(e, t!("menu.create_channel"), move |a, _, cx| NavBuildHost::open_create_channel(a, g, None, ChannelKind::Text, cx)));
            items.push(act(e, t!("menu.create_category"), move |a, _, cx| NavBuildHost::open_create_channel(a, g, None, ChannelKind::Category, cx)));
        }
        if events {
            items.push(act(e, t!("menu.create_event"), move |a, _, cx| a.open_create_event(g, cx)));
        }
    }
    items.push(MenuItem::Separator);
    if let Some(mv) = app.rail_move_item(e, RailRef::Guild(g)) {
        items.push(mv);
        items.push(MenuItem::Separator);
    }
    if !owner {
        items.push(act(e, t!("menu.report_server"), move |a, _, cx| a.open_report_guild(g, cx)));
    }
    if app.guilds().iter().any(|x| x.id == g && x.community) && perms(app, g, app.incident_perms()) {
        let label = if app.under_lockdown(g) { t!("menu.security_actions_edit") } else { t!("menu.security_actions") };
        items.push(danger(e, label, None, move |a, cx| a.open_security_actions(g, cx)));
    }
    if !owner {
        items.push(danger(e, t!("menu.leave_server"), None, move |a, cx| a.show_overlay(Overlay::LeaveGuild(g), cx)));
    }
    if let Some(info) = copy_server_info(app, g, false) {
        if !matches!(items.last(), Some(MenuItem::Separator)) {
            items.push(MenuItem::Separator);
        }
        items.push(info);
    }
    if matches!(items.last(), Some(MenuItem::Separator)) {
        items.pop();
    }
}

fn render_target<H: NavBuildHost>(app: &H, target: Target, pos: Point<Pixels>, cx: &mut Context<H>) -> Option<AnyElement> {
    let e = cx.entity();
    let dev = app.synced().developer_mode;
    let mut items = Vec::new();
    match target {
        Target::Channel(id) => channel_items(app, &e, id, dev, &mut items)?,
        Target::SidebarBlank(g) => {
            items.push(hide_muted_item(app, &e, g));
            items.push(MenuItem::Separator);
            if perms(app, g, MANAGE_CHANNELS) {
                items.push(act(&e, t!("menu.create_channel"), move |a, _, cx| NavBuildHost::open_create_channel(a, g, None, ChannelKind::Text, cx)));
                items.push(act(&e, t!("menu.create_category"), move |a, _, cx| NavBuildHost::open_create_channel(a, g, None, ChannelKind::Category, cx)));
            }
            items.push(act(&e, t!("menu.invite_to_server"), move |a, _, cx| phoenix_host::SharedHost::open_invite_people(a, g, cx)));
        }
        Target::ChannelHeader(id) => {
            let ch = app.channel(id)?;
            let (guild, muted) = (ch.guild, ch.muted);
            let g = guild?;
            let manage = perms(app, g, MANAGE_CHANNELS);
            items.push(app.pin_item(&e, id, false));
            items.push(MenuItem::Separator);
            items.push(mute_item(app, &e, t!("menu.mute_channel"), t!("menu.unmute_channel"), muted, guild, Some(id)));
            items.push(MenuItem::Separator);
            items.push(app.favorite_item(&e, id));
            items.push(MenuItem::Separator);
            items.push(MenuItem::submenu(t!("menu.notify_settings"), notify_radios(app, &e, guild, Some(id))).with_subtext(level_label(app, guild, Some(id))));
            if manage {
                items.push(act(&e, t!("menu.edit_channel"), move |a, _, cx| NavBuildHost::open_channel_settings(a, id, cx)));
            }
            items.push(MenuItem::Separator);
            items.push(act(&e, t!("menu.invite_channel"), move |a, _, cx| phoenix_host::SharedHost::open_invite_people(a, g, cx)));
            items.push(copy(t!("menu.copy_link"), channel_link(g, id)));
            if manage {
                let parent = ch.parent;
                items.push(act(&e, t!("menu.clone_channel"), move |a, _, cx| a.open_clone_channel(g, id, cx)));
                items.push(act(&e, t!("menu.create_text_channel"), move |a, _, cx| NavBuildHost::open_create_channel(a, g, parent, ChannelKind::Text, cx)));
                items.push(act(&e, t!("menu.create_voice_channel"), move |a, _, cx| NavBuildHost::open_create_channel(a, g, parent, ChannelKind::Voice, cx)));
                items.push(danger(&e, t!("menu.delete_channel"), None, move |a, cx| a.confirm_delete_channel(id, cx)));
            }
            if dev {
                items.push(MenuItem::Separator);
                items.push(copy(t!("menu.copy_channel_id"), id.0.to_string()).with_icon("id"));
            }
        }
        Target::Guild(g) => guild_items(app, &e, g, &mut items),
        Target::ChannelBell(id) | Target::InboxBell(id) if app.backend().thread_info(id).is_some() => {
            items.push(app.thread_mute_item(&e, id));
            items.push(MenuItem::Separator);
            match app.thread_notify_item(&e, id) {
                MenuItem::Submenu { items: radios, .. } => items.extend(radios),
                other => items.push(other),
            }
        }
        Target::ChannelBell(id) | Target::InboxBell(id) => {
            let ch = app.channel(id)?;
            let guild = ch.guild;
            items.push(mute_item(app, &e, t!("menu.mute_channel"), t!("menu.unmute_channel"), ch.muted, guild, Some(id)));
            items.push(MenuItem::Separator);
            if let (Target::InboxBell(_), Some(g)) = (target, guild) {
                items.push(mute_item(app, &e, t!("menu.mute_server"), t!("menu.unmute_server"), guild_muted(app, g), Some(g), None));
                items.push(MenuItem::Separator);
            }
            items.extend(notify_radios(app, &e, guild, Some(id)));
        }
        Target::RtcChannel(id) => {
            let ch = app.channel(id)?;
            if let (Some(g), true) = (ch.guild, matches!(ch.kind, ChannelKind::Voice | ChannelKind::Stage)) {
                let invite = if ch.kind == ChannelKind::Voice { "menu.invite_voice_channel" } else { "menu.invite_channel" };
                items.push(act(&e, t!(invite), move |a, _, cx| phoenix_host::SharedHost::open_invite_people(a, g, cx)));
                items.push(copy(t!("menu.copy_link"), channel_link(g, id)));
                items.push(MenuItem::Separator);
            }
            if !app.call_popped_out() {
                items.push(act(&e, t!("call.popout"), |a, _, cx| a.pop_out_call(cx)));
            }
            let shown = app.show_voice_states();
            let ec = e.clone();
            items.push(MenuItem::check(t!("menu.show_voice_states"), shown, move |_, _, cx: &mut App| {
                ec.update(cx, |a, cx| a.set_show_voice_states(!shown, cx))
            }));
        }
        Target::Thread(id) => items.extend(app.thread_items(&e, id)),
        Target::Favorites => items = app.favorites_items(&e),
        Target::FavoritesAdd => items = app.favorites_add_items(&e),
        Target::Folder(f) => {
            let nav = app.nav();
            let members: Vec<Id> = nav.folders.iter().filter(|x| x.id == Some(f)).flat_map(|x| x.guilds.clone()).collect();
            let unread = app.guilds().iter().any(|g| members.contains(&g.id) && (g.unread || g.mentions > 0));
            if unread {
                items.push(act(&e, t!("menu.mark_folder_read"), move |a, _, cx| a.mark_guilds_read(members.clone(), cx)));
            } else {
                items.push(MenuItem::disabled(t!("menu.mark_folder_read"), None));
            }
            items.push(MenuItem::Separator);
            if let Some(mv) = app.rail_move_item(&e, RailRef::Folder(f)) {
                items.push(mv);
                items.push(MenuItem::Separator);
            }
            items.push(act(&e, t!("menu.folder_settings"), move |a, _, cx| a.open_folder_settings(f, cx)));
            if !nav.expanded_folders.is_empty() {
                items.push(act(&e, t!("menu.close_all_folders"), |a, _, cx| a.close_all_folders(cx)));
            }
        }
    }
    let dismiss: context_menu::Dismiss = Rc::new(|w, _| {
        crate::nav_view::close();
        w.refresh();
    });
    Some(match target {
        Target::InboxBell(_) => context_menu::render_anchored(pos, gpui::Anchor::TopRight, items, dismiss),
        _ => context_menu::render(pos, items, dismiss),
    })
}
