use std::rc::Rc;

use gpui::{AnyElement, Context, Entity, IntoElement, ParentElement, SharedString, Styled, Window, div, prelude::*};
use phoenix_backend::{
    perms::{MANAGE_GUILD, MANAGE_MESSAGES},
    reminders::{REMINDERS, due_for, next_monday_9am},
};
use phoenix_i18n::t;
use phoenix_model::{Id, Message, Reaction, SendState};
use phoenix_theme::{generated::idx, z};
use phoenix_ui_kit::{
    context_menu::{self, MenuItem},
    icon::Icon,
};

use crate::{
    icons::ChatIcon,
    panels::{type_rules, wire_type},
    selection,
    state::{MenuState, QuickReaction},
    system_view::SysHost,
    tk,
};

const PIN_MESSAGES: u64 = 1 << 51;

pub trait MenuHost: SysHost + crate::actions::ChatActionsHost + crate::message_ext::MessageExtHost {
    fn menu_message(&self, channel: Id, msg: Id) -> Option<&Message>;
    fn menu_is_local(msg: &Message) -> bool {
        crate::pending::is_local(msg)
    }
    fn menu_can_edit(&self, msg: &Message) -> bool {
        crate::message_ext::MessageExtHost::can_edit(self, msg)
    }
    fn menu_quick_reactions(&self, guild: Option<Id>) -> Vec<QuickReaction>;
    fn menu_app_items(&self, channel: Id, msg: Id, cx: &mut Context<Self>) -> Vec<MenuItem>;
    fn menu_interaction_item(&self, msg: Id, entity: &Entity<Self>) -> Option<MenuItem>;
    fn menu_tail_items(&self, msg: Id, voice_file: Option<SharedString>, cx: &mut Context<Self>) -> Vec<MenuItem>;
    fn menu_close(&mut self) {
        crate::composer_view::ChatSlices::chat_mut(self).menu = None;
    }
    fn menu_retry_send(&mut self, channel: Id, msg: Id, cx: &mut Context<Self>) {
        crate::message_ext::MessageExtHost::retry_send(self, channel, msg, cx)
    }
    fn menu_discard_local(&mut self, channel: Id, msg: Id, cx: &mut Context<Self>) {
        crate::message_ext::MessageExtHost::discard_local(self, channel, msg, cx)
    }
    fn menu_react(&mut self, channel: Id, msg: Id, emoji: SharedString, emoji_id: Option<Id>, cx: &mut Context<Self>) {
        crate::message_ext::MessageExtHost::react_with(self, channel, msg, emoji, emoji_id, cx)
    }
    fn menu_reaction_picker(&mut self, channel: Id, msg: Id, cx: &mut Context<Self>) {
        crate::message_ext::MessageExtHost::open_emoji_picker(self, crate::state::EmojiTarget::Reaction { channel, msg }, cx)
    }
    fn menu_view_reactions(&mut self, channel: Id, msg: Id, cx: &mut Context<Self>);
    fn menu_reply(&mut self, msg: Id, window: &mut Window, cx: &mut Context<Self>) {
        crate::message_ext::MessageExtHost::start_reply(self, msg, window, cx)
    }
    fn menu_create_thread(&mut self, channel: Id, msg: Id, window: &mut Window, cx: &mut Context<Self>) {
        crate::message_ext::MessageExtHost::open_create_thread_from(self, channel, msg, window, cx)
    }
    fn menu_pin(&mut self, channel: Id, msg: Id, skip_confirm: bool, cx: &mut Context<Self>) {
        crate::message_ext::MessageExtHost::request_pin(self, channel, msg, skip_confirm, cx)
    }
    fn menu_bookmark(&mut self, channel: Id, msg: Id, cx: &mut Context<Self>);
    fn menu_custom_reminder(&mut self, channel: Id, msg: Id, cx: &mut Context<Self>);
    fn menu_mark_unread(&mut self, channel: Id, msg: Id, cx: &mut Context<Self>) {
        crate::message_ext::MessageExtHost::mark_unread_from(self, channel, msg, cx)
    }
    fn menu_configure(&mut self, guild: Id, cx: &mut Context<Self>);
    fn menu_speaking(channel: Id, msg: Id) -> bool;
    fn menu_toggle_speak(&mut self, channel: Id, msg: Id, cx: &mut Context<Self>);
    fn menu_remove_reactions(&mut self, channel: Id, msg: Id, emoji: Option<Reaction>, cx: &mut Context<Self>);
    fn menu_poll_open(msg: Id) -> bool;
    fn menu_has_reminder(msg: Id) -> bool;
    fn menu_complete_reminder(&mut self, channel: Id, msg: Id, cx: &mut Context<Self>);
    fn menu_end_poll(&mut self, channel: Id, msg: Id, cx: &mut Context<Self>);
    fn menu_delete(&mut self, channel: Id, msg: Id, skip_confirm: bool, cx: &mut Context<Self>) {
        crate::message_ext::MessageExtHost::request_delete(self, channel, msg, skip_confirm, cx)
    }
}

fn act<H: MenuHost>(e: &Entity<H>, f: impl Fn(&mut H, &mut Context<H>) + 'static) -> context_menu::Handler {
    let e = e.clone();
    Rc::new(move |_, _, cx| e.update(cx, |a, cx| f(a, cx)))
}

fn closing<H: MenuHost>(e: &Entity<H>, f: impl Fn(&mut H, &mut Context<H>) + 'static) -> context_menu::Handler {
    act(e, move |a, cx| {
        a.menu_close();
        f(a, cx)
    })
}

fn item(label: SharedString, icon: Option<SharedString>, h: context_menu::Handler) -> MenuItem {
    MenuItem::action(label, icon, move |ev, w, cx| h(ev, w, cx))
}

fn danger(label: SharedString, icon: Option<SharedString>, h: context_menu::Handler) -> MenuItem {
    MenuItem::danger(label, icon, move |ev, w, cx| h(ev, w, cx))
}

fn dismiss<H: MenuHost>(e: &Entity<H>) -> context_menu::Dismiss {
    let e = e.clone();
    Rc::new(move |_, cx| {
        e.update(cx, |a, cx| {
            a.menu_close();
            cx.notify();
        })
    })
}

fn local_items<H: MenuHost>(e: &Entity<H>, ch: Id, id: Id, has_text: bool, state: SendState) -> Vec<MenuItem> {
    let ic = |i: ChatIcon| Some(i.path());
    let mut items = Vec::new();
    if has_text {
        items.push(item(t!("msg.copy_text"), ic(ChatIcon::Copy), act(e, move |a, cx| a.copy_message_text(ch, id, cx))));
    }
    if state == SendState::Failed {
        items.push(item(t!("msg.resend"), ic(ChatIcon::Retry), closing(e, move |a, cx| a.menu_retry_send(ch, id, cx))));
    }
    if state != SendState::Sending {
        items.push(MenuItem::Separator);
        items.push(danger(t!("msg.delete"), ic(ChatIcon::Trash), closing(e, move |a, cx| a.menu_discard_local(ch, id, cx))));
    }
    items
}

fn quick_strip<H: MenuHost>(e: &Entity<H>, ch: Id, id: Id, quick: Vec<QuickReaction>) -> AnyElement {
    let mut strip = div().flex().items_center().gap(z(4.)).p(z(8.));
    for (i, q) in quick.into_iter().enumerate() {
        let e = e.clone();
        let spoken = q.emoji.clone();
        strip = strip.child(div().flex_1().min_w_0().flex().justify_center().child(
            phoenix_ui_kit::a11y::named(div().id(("menu-quick", i)), gpui::Role::MenuItem, move || phoenix_ui_kit::a11y::emoji_name(&spoken).into())
                .flex_none()
                .size(z(44.))
                .rounded(z(8.))
                .bg(tk(idx::BACKGROUND_MOD_SUBTLE))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|s| s.bg(tk(idx::BACKGROUND_MOD_NORMAL)))
                .child(phoenix_media::emoji::emoji_element(&q.emoji, 20.))
                .on_click(move |_, _, cx| {
                    e.update(cx, |a, cx| {
                        a.menu_close();
                        a.menu_react(ch, id, q.emoji.clone(), q.id, cx);
                    })
                }),
        ));
    }
    strip.into_any_element()
}

fn reminder_items<H: MenuHost>(e: &Entity<H>, ch: Id, id: Id) -> Vec<MenuItem> {
    let mut out = Vec::new();
    if H::menu_has_reminder(id) {
        out.push(item(t!("msg.remind.complete"), Some(phoenix_theme::icons::path("check-small")), closing(e, move |a, cx| a.menu_complete_reminder(ch, id, cx))));
        out.push(MenuItem::Separator);
        out.push(MenuItem::Label(t!("msg.remind.edit")));
    } else {
        out.push(MenuItem::Label(t!("msg.remind.group")));
    }
    out.extend(REMINDERS.iter().map(|&(k, secs)| item(t!(k), None, act(e, move |a, cx| a.remind_message(ch, id, due_for(secs), cx)))));
    if let Some(due) = next_monday_9am(chrono::Local::now()) {
        out.push(item(t!("msg.remind.monday"), None, act(e, move |a, cx| a.remind_message(ch, id, due, cx))));
    }
    out.push(item(t!("msg.remind.custom"), None, act(e, move |a, cx| a.menu_custom_reminder(ch, id, cx))));
    out
}

pub fn message_menu<H: crate::favorites::ReactionPickerHost>(app: &H, m: MenuState, cx: &mut Context<H>) -> AnyElement {
    let e = cx.entity();
    let (ch, id) = (m.channel, m.msg);
    let msg = app.menu_message(ch, id);
    let own = msg.is_some_and(|x| x.author == app.me().id);
    let pinned = msg.is_some_and(|x| x.pinned);
    let has_text = msg.is_some_and(|x| !x.content.is_empty());
    let ic = |i: ChatIcon| Some(i.path());
    if let Some(local) = msg.filter(|x| H::menu_is_local(x)) {
        return context_menu::render(m.pos, local_items(&e, ch, id, has_text, local.send_state), dismiss(&e));
    }

    let has_reactions = msg.is_some_and(|x| !x.reactions.is_empty());
    let guild = app.channel(ch).and_then(|c| c.guild);
    let in_guild = guild.is_some();
    let reactions_off = crate::message_ext::gate_for(app, ch).creates_off;
    let mut items = Vec::new();
    if let Some(sel) = selection::selected_text() {
        items.push(
            MenuItem::action(t!("ta.copy"), None, |_, _, cx| {
                selection::copy(cx);
            })
            .with_shortcut("Ctrl+C"),
        );
        items.push(MenuItem::Separator);
        let url = selection::google_url(&sel);
        items.push(MenuItem::action(t!("msg.search_google"), Some(phoenix_theme::icons::path("search")), move |_, _, cx| cx.open_url(&url)));
        items.push(MenuItem::Separator);
    } else if !reactions_off {
        let quick = app.menu_quick_reactions(guild);
        items.push(MenuItem::Custom(quick_strip(&e, ch, id, quick)));
    }
    if !reactions_off {
        let mut frequent = crate::favorites::reaction_items(app, ch, id, cx);
        if !frequent.is_empty() {
            frequent.push(MenuItem::Separator);
        }
        frequent.push(item(t!("msg.view_more"), ic(ChatIcon::AddReaction), act(&e, move |a, cx| a.menu_reaction_picker(ch, id, cx))));
        items.push(MenuItem::Submenu { label: t!("msg.add_reaction"), items: frequent, icon: ic(ChatIcon::AddReaction), subtext: None, danger: false, on_click: None });
    }
    if has_reactions {
        items.push(item(t!("msg.view_reactions"), Some(phoenix_theme::icons::path("menu/view-reactions")), closing(&e, move |a, cx| a.menu_view_reactions(ch, id, cx))));
    }
    let rules = type_rules(msg.map_or(0, wire_type));
    let voice_file = msg
        .filter(|m| m.flags & phoenix_voice::audio::voice_message::FLAG_IS_VOICE_MESSAGE != 0)
        .and_then(|m| m.attachments.first())
        .map(|a| a.url.clone());
    let editable = msg.is_some_and(|m| app.menu_can_edit(m));
    let threadable = rules.thread && in_guild && msg.is_some_and(|m| m.thread.is_none());
    let forwardable = rules.forward && voice_file.is_none();
    if editable || rules.reply || forwardable || threadable {
        items.push(MenuItem::Separator);
        if editable {
            let ee = e.clone();
            items.push(MenuItem::action(t!("msg.edit"), ic(ChatIcon::Edit), move |_, w, cx| ee.update(cx, |a, cx| phoenix_host::AppHost::start_edit(a, id, w, cx))));
        }
        if rules.reply {
            let ee = e.clone();
            items.push(MenuItem::action(t!("msg.reply"), Some(Icon::Reply.path()), move |_, w, cx| ee.update(cx, |a, cx| a.menu_reply(id, w, cx))));
        }
        if forwardable {
            items.push(item(t!("msg.forward"), Some(phoenix_theme::icons::path("chat/forwarded")), act(&e, move |a, cx| a.open_forward(ch, id, cx))));
        }
        if threadable {
            let ee = e.clone();
            items.push(MenuItem::action(t!("msg.create_thread"), Some(phoenix_theme::icons::path("chat/thread")), move |_, w, cx| {
                ee.update(cx, |a, cx| a.menu_create_thread(ch, id, w, cx))
            }));
        }
    }
    items.push(MenuItem::Separator);
    if has_text {
        items.push(item(t!("msg.copy_text"), ic(ChatIcon::Copy), act(&e, move |a, cx| a.copy_message_text(ch, id, cx))));
    }
    let manage = app.has_permission(guild, MANAGE_MESSAGES);
    if rules.pin && (guild.is_none() || app.has_permission(guild, MANAGE_MESSAGES | PIN_MESSAGES)) {
        let ee = e.clone();
        items.push(MenuItem::action(if pinned { t!("msg.unpin") } else { t!("msg.pin") }, Some(Icon::Pin.path()), move |ev, _, cx| {
            let skip = ev.modifiers().shift;
            ee.update(cx, |a, cx| a.menu_pin(ch, id, skip, cx))
        }));
    }
    if !H::menu_has_reminder(id) {
        items.push(item(t!("msg.bookmark"), Some(phoenix_theme::icons::path("menu/bookmark")), closing(&e, move |a, cx| a.menu_bookmark(ch, id, cx))));
    }
    items.push(MenuItem::submenu_with_icon(t!("msg.remind"), "inbox/clock", reminder_items(&e, ch, id)));
    let apps = app.menu_app_items(ch, id, cx);
    let apps = if apps.is_empty() { vec![MenuItem::disabled(t!("menu.apps_none"), None)] } else { apps };
    items.push(MenuItem::submenu_with_icon(t!("menu.apps"), "apps", apps));
    items.push(item(t!("msg.mark_unread"), ic(ChatIcon::Unread), act(&e, move |a, cx| a.menu_mark_unread(ch, id, cx))));
    if let Some(g) = guild.filter(|_| rules.configure && app.has_permission(guild, MANAGE_GUILD)) {
        items.push(item(t!("tb.configure"), Some(phoenix_theme::icons::path("help")), closing(&e, move |a, cx| a.menu_configure(g, cx))));
    }
    items.push(item(t!("msg.copy_link"), ic(ChatIcon::Link), act(&e, move |a, cx| a.copy_message_link(ch, id, cx))));
    if has_text {
        let label = if H::menu_speaking(ch, id) { t!("tts.stop") } else { t!("msg.speak") };
        items.push(item(label, Some(phoenix_theme::icons::path("menu/speak")), closing(&e, move |a, cx| a.menu_toggle_speak(ch, id, cx))));
    }
    if own && H::menu_poll_open(id) {
        items.push(item(t!("msg.end_poll"), Some(phoenix_theme::icons::path("menu/clock-x")), closing(&e, move |a, cx| a.menu_end_poll(ch, id, cx))));
    }
    if let Some(info) = app.menu_interaction_item(id, &e) {
        items.push(info);
    }
    items.push(MenuItem::Separator);
    if has_reactions && manage {
        let emojis: Vec<MenuItem> = msg
            .map(|m| m.reactions.clone())
            .unwrap_or_default()
            .into_iter()
            .map(|r| {
                let label: SharedString = format!("{} {}", r.emoji, r.count).into();
                item(label, None, act(&e, move |a, cx| a.menu_remove_reactions(ch, id, Some(r.clone()), cx)))
            })
            .collect();
        items.push(MenuItem::submenu_with_icon(t!("msg.remove_emoji_reactions"), "menu/remove-reactions", emojis).as_danger());
        items.push(danger(
            t!("msg.remove_all_reactions"),
            Some(phoenix_theme::icons::path("menu/remove-all-reactions")),
            act(&e, move |a, cx| a.menu_remove_reactions(ch, id, None, cx)),
        ));
    }
    if (own || manage) && rules.delete {
        let ee = e.clone();
        items.push(MenuItem::danger(t!("msg.delete"), ic(ChatIcon::Trash), move |ev, _, cx| {
            let skip = ev.modifiers().shift;
            ee.update(cx, |a, cx| a.menu_delete(ch, id, skip, cx))
        }));
    }
    if !own && rules.report {
        items.push(danger(t!("msg.report"), Some(phoenix_theme::icons::path("flag")), act(&e, move |a, cx| a.report_message(ch, id, cx))));
    }
    items.extend(app.menu_tail_items(id, voice_file, cx));
    context_menu::render(m.pos, items, dismiss(&e))
}
