use std::time::Duration;

use gpui::{Context, Div, Entity, ParentElement, Styled, Window, div, prelude::*};
use gpui_component::input::{InputEvent, TextareaState};

use crate::{
    app::PhoenixApp,
    model::Id,
    theme::{c, generated::idx, tok, z},
    ui::home::data::RelationshipKind,
};
pub use phoenix_profile_ui::toolbar::*;

impl ToolbarHost for PhoenixApp {
    fn others_toolbar_shown(&self, uid: Id, guild: Option<Id>) -> bool {
        others_toolbar_shown(self, uid, guild)
    }


    fn open_custom_status(&mut self, cx: &mut Context<Self>) {
        PhoenixApp::open_custom_status(self, cx);
    }

    fn clear_custom_status_from_profile(&mut self, cx: &mut Context<Self>) {
        self.people.custom_status = None;
        self.prefs.synced.proto.remove(crate::ui::modals::custom_status::EXPIRES_KEY);
        cx.background_spawn(self.backend.save_custom_status(self.presence, None)).detach();
        cx.notify();
    }

    fn start_profile_interaction(&mut self, user: Id, layout: Layout, kind: Interaction, window: &mut Window, cx: &mut Context<Self>) {
        match kind {
            Interaction::React => {
                begin(user, layout, kind, None, None);
                crate::ui::pickers::open_emoji_picker(self, crate::ui::pickers::EmojiTarget::ProfileReact, window, cx);
            }
            Interaction::Reply => {
                let name = self.users.get(&user).map(|u| u.display_name.to_string()).unwrap_or_default();
                let max_rows = ((f32::from(window.viewport_size().height) * 0.5 / 22.).floor() as usize).max(REPLY_ROWS);
                let input = cx.new(|cx| {
                    TextareaState::new(window, cx)
                        .auto_grow(REPLY_ROWS, max_rows)
                        .submit_on_enter(true)
                        .placeholder(crate::t!("ptb.reply_placeholder", username = name))
                });
                let sub = cx.subscribe_in(&input, window, move |this, input, ev: &InputEvent, _, cx| match ev {
                    InputEvent::PressEnter { shift: false, .. } => {
                        let text = crate::ui::chat::rich_input::peek_plain(input.read(cx).value().trim());
                        if text.trim().is_empty() {
                            return;
                        }
                        let username = this.users.get(&user).map(|u| u.display_name.to_string()).unwrap_or_default();
                        let details = status_details(this, user);
                        reset();
                        this.send_profile_interaction(user, Interaction::Reply, reply_content(&username, details.as_deref(), &text), cx);
                        cx.notify();
                    }
                    InputEvent::Change => crate::ui::chat::rich_input::sync_area(this, input, cx),
                    _ => {}
                });
                input.update(cx, |s, cx| s.focus(window, cx));
                begin(user, layout, kind, Some(input), Some(sub));
            }
        }
        cx.notify();
    }
}

pub fn can_dm(app: &PhoenixApp, uid: Id, guild: Option<Id>) -> bool {
    let friend = app.nav.relationship(uid).is_some_and(|r| r.kind == RelationshipKind::Friend);
    let lurking = guild.is_some_and(crate::ui::join_flow::is_lurking);
    let mutual = app.people.profiles.get(&uid).map(|p| p.mutual_guild_ids.clone()).unwrap_or_default();
    let cached = app.members.iter().filter(|(_, ms)| ms.iter().any(|m| m.user == uid)).map(|(g, _)| *g);
    let restricted = crate::ui::settings::account::dm_restricted();
    dm_allowed(uid == app.me.id, lurking, friend, mutual.into_iter().chain(cached), &restricted)
}

pub fn others_toolbar_shown(app: &PhoenixApp, uid: Id, guild: Option<Id>) -> bool {
    let bot = app.users.get(&uid).is_some_and(|u| u.bot);
    !bot && uid != app.me.id && can_dm(app, uid, guild)
}

impl PhoenixApp {
    pub fn send_profile_interaction(&mut self, user: Id, kind: Interaction, content: String, cx: &mut Context<Self>) {
        set_toast(user, None);
        let open = self.backend.open_dm(user);
        let backend = self.backend.clone();
        cx.spawn(async move |this, cx| {
            if let Ok(ch) = open.await {
                let nonce = crate::ui::chat::slash::next_nonce();
                let _ = backend.send_message_ex(ch, content, None, Vec::new(), nonce, None).await;
            }
            let since = set_toast(user, Some(kind));
            let _ = this.update(cx, |_, cx| cx.notify());
            cx.background_executor().timer(Duration::from_millis(TOAST_MS)).await;
            clear_toast_if(since);
            let _ = this.update(cx, |_, cx| cx.notify());
        })
        .detach();
    }

    pub fn profile_react(&mut self, emoji: String, cx: &mut Context<Self>) {
        let Some(user) = react_target() else { return };
        let username = self.users.get(&user).map(|u| u.display_name.to_string()).unwrap_or_default();
        let details = status_details(self, user);
        reset();
        self.send_profile_interaction(user, Interaction::React, react_content(&username, details.as_deref(), &emoji), cx);
        cx.notify();
    }

    pub fn open_main_profile_settings(&mut self, cx: &mut Context<Self>) {
        self.people.close_overlays();
        crate::ui::settings::open(self, cx);
        if let Some(s) = self.settings.as_mut() {
            s.page = crate::ui::settings::Page::Profiles;
        }
        cx.notify();
    }
}

pub fn relationship_button(app: &PhoenixApp, uid: Id, cx: &mut Context<PhoenixApp>) -> Option<gpui::Stateful<Div>> {
    let bot = app.users.get(&uid).is_some_and(|u| u.bot);
    if bot || uid == app.me.id {
        return None;
    }
    let rel = app.nav.relationship(uid).map(|r| r.kind).unwrap_or(RelationshipKind::None);
    let b = |id: &'static str, icon: &str, key: &'static str| phoenix_ui_kit::a11y::named(crate::ui::profile::banner_button((id, uid.0), icon), gpui::Role::Button, || crate::t!(key));
    Some(match rel {
        RelationshipKind::Blocked => return None,
        RelationshipKind::Friend => b("profile-friend", "user-check", "ptb.friend")
            .tooltip(crate::ui::tooltip::tip(crate::t!("ptb.friend")))
            .on_click(move |ev, w, _| crate::ui::extra_menus::open(crate::ui::extra_menus::Target::FriendActions(uid), ev.position(), w)),
        RelationshipKind::Incoming => b("profile-pending-in", "user-clock", "ptb.incoming")
            .tooltip(crate::ui::tooltip::tip(crate::t!("ptb.incoming")))
            .on_click(move |ev, w, _| crate::ui::extra_menus::open(crate::ui::extra_menus::Target::FriendActions(uid), ev.position(), w)),
        RelationshipKind::Outgoing => b("profile-pending-out", "user-clock", "ptb.outgoing")
            .tooltip(crate::ui::tooltip::tip(crate::t!("ptb.outgoing")))
            .opacity(0.5)
            .cursor_default(),
        RelationshipKind::None => b("profile-add-friend", "invite", "ptb.add_friend").tooltip(crate::ui::tooltip::tip(crate::t!("ptb.add_friend"))).on_click(cx.listener(
            move |a, _, _, cx| a.friend_menu_action(uid, cx),
        )),
    })
}

pub fn friend_action_items(app: &PhoenixApp, e: &Entity<PhoenixApp>, uid: Id) -> Vec<crate::ui::context_menu::MenuItem> {
    use crate::ui::context_menu::MenuItem;
    let rel = app.nav.relationship(uid).map(|r| r.kind);
    let e = e.clone();
    match rel {
        Some(RelationshipKind::Friend) => vec![MenuItem::action(crate::t!("menu.remove_friend"), None, move |_, _, cx: &mut gpui::App| {
            e.update(cx, |a, cx| phoenix_menus_ui::host::MenusHost::confirm_remove_friend(a, uid, cx))
        })],
        Some(RelationshipKind::Incoming) => vec![MenuItem::action(crate::t!("ptb.accept_request"), None, move |_, _, cx: &mut gpui::App| {
            e.update(cx, |a, cx| a.friend_menu_action(uid, cx))
        })],
        _ => Vec::new(),
    }
}

pub fn edit_profile_items(e: &Entity<PhoenixApp>, guild: Id) -> Vec<crate::ui::context_menu::MenuItem> {
    use crate::ui::context_menu::MenuItem;
    let (e1, e2) = (e.clone(), e.clone());
    vec![
        MenuItem::action(crate::t!("ptb.edit_server_profile"), None, move |_, _, cx: &mut gpui::App| {
            e1.update(cx, |a, cx| {
                a.people.close_overlays();
                a.open_server_profile(guild, cx)
            })
        })
        .with_subtext(crate::t!("ptb.edit_server_profile_sub")),
        MenuItem::action(crate::t!("ptb.edit_main_profile"), None, move |_, _, cx: &mut gpui::App| {
            e2.update(cx, |a, cx| a.open_main_profile_settings(cx))
        })
        .with_subtext(crate::t!("ptb.edit_main_profile_sub")),
    ]
}

pub fn edit_profile_button(uid: Id, guild: Option<Id>, cx: &mut Context<PhoenixApp>) -> gpui::Stateful<Div> {
    let fg = c(tok(idx::CONTROL_PRIMARY_TEXT_DEFAULT));
    crate::ui::profile::mana_button(("profile-edit", uid.0), "", true, false)
        .w_full()
        .child(
            div()
                .flex()
                .items_center()
                .gap(z(4.))
                .child(gpui::svg().path(crate::icons::path("pen")).size(z(16.)).flex_none().text_color(fg))
                .child(crate::t!("ptb.edit_profile")),
        )
        .on_click(cx.listener(move |a, ev: &gpui::ClickEvent, w, cx| match guild {
            Some(g) => crate::ui::extra_menus::open(crate::ui::extra_menus::Target::EditProfile(g), ev.position(), w),
            None => a.open_main_profile_settings(cx),
        }))
}

