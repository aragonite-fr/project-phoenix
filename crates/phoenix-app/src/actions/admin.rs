use std::rc::Rc;

use gpui::Context;
use phoenix_api::rest::guild_manage::AdminCall;
use serde_json::Value;

use super::open_modal;
use crate::{
    app::PhoenixApp,
    model::{Channel, ChannelKind, Id},
    ui::modals::{Form, Modal, channel_settings, create_channel, privacy},
};

pub use phoenix_modals_ui::host::sf;
pub use phoenix_mock::admin_mock::{mock_reply};
pub use phoenix_backend::reducers::guild_admin::{incident_active, lockdown, new_kind};

pub use phoenix_modals_ui::channel_settings::channel_name;
pub use phoenix_actions::admin::{set_guild_privacy, under_lockdown};

fn id_of(v: &Value) -> Option<Id> {
    v.get("id")?.as_str()?.parse().ok().map(Id)
}

impl PhoenixApp {
    fn put_channel_local(&mut self, ch: Channel) {
        let Some(g) = ch.guild else { return };
        let list = self.guild_channels.entry(g).or_default();
        if !list.contains(&ch.id) {
            list.push(ch.id);
        }
        self.channels.insert(ch.id, ch);
        self.rebuild_sidebar();
    }

    fn drop_channel_local(&mut self, channel: Id) {
        if let Some(ch) = self.channels.remove(&channel)
            && let Some(list) = ch.guild.and_then(|g| self.guild_channels.get_mut(&g))
        {
            list.retain(|c| *c != channel);
        }
        for c in self.channels.values_mut() {
            if c.parent == Some(channel) {
                c.parent = None;
            }
        }
        if self.sel.channel == Some(channel) {
            self.chat.create_thread = None;
            self.sel.channel = None;
        }
        self.rebuild_sidebar();
    }

    pub fn open_create_channel(&mut self, guild: Id, parent: Option<Id>, kind: ChannelKind, cx: &mut Context<Self>) {
        open_modal(Modal::CreateChannel(create_channel::State::new(guild, parent, kind)), None);
        cx.notify();
    }

    #[allow(clippy::too_many_arguments)]
    pub fn create_channel(&mut self, guild: Id, parent: Option<Id>, kind: ChannelKind, name: String, private: bool, members: Vec<(Id, u8)>, cx: &mut Context<Self>) {
        let name = channel_name(kind, &name);
        if name.is_empty() {
            return;
        }
        let me = self.me.id;
        let call = AdminCall::CreateChannel { guild: sf(guild), name: name.clone(), kind: new_kind(kind), parent: parent.map(sf), private, me: sf(me), members: members.into_iter().map(|(i, t)| (sf(i), t)).collect() };
        self.admin(call, cx, move |a, r, cx| match r {
            Ok(v) => {
                if let Some(id) = id_of(&v) {
                    let position = a.guild_channels.get(&guild).map_or(0, |l| l.len() as i32);
                    let parent = if kind == ChannelKind::Category { None } else { parent };
                    a.put_channel_local(Channel {
                        id,
                        guild: Some(guild),
                        parent,
                        name: name.into(),
                        topic: None,
                        kind,
                        position,
                        unread: false,
                        muted: false,
                        mentions: 0,
                        voice_users: Vec::new(),
                    });
                    if kind != ChannelKind::Category && kind != ChannelKind::Voice && kind != ChannelKind::Stage {
                        a.open_channel_chat(id, cx);
                    }
                }
                cx.notify();
            }
            Err(e) => a.parity_toast(e, cx),
        });
    }

    pub fn confirm_delete_channel(&mut self, channel: Id, cx: &mut Context<Self>) {
        let Some(ch) = self.channels.get(&channel) else { return };
        let cat = ch.kind == ChannelKind::Category;
        let name = ch.name.to_string();
        open_modal(
            Modal::Form(Form {
                title: crate::t!(if cat { "admin.delete_category_title" } else { "admin.delete_channel_title" }),
                subtitle: Some(crate::t!(if cat { "admin.delete_category_body" } else { "admin.delete_channel_body" }, name = name)),
                fields: Vec::new(),
                choices: Vec::new(),
                choice: None,
                check: None,
                submit: crate::t!(if cat { "menu.delete_category" } else { "menu.delete_channel" }),
                danger: true,
                preview: None,
                width: 400.,
                on_submit: Rc::new(move |a, _, _, cx| a.delete_channel(channel, cx)),
            }),
            None,
        );
        cx.notify();
    }

    pub fn delete_channel(&mut self, channel: Id, cx: &mut Context<Self>) {
        self.admin(AdminCall::DeleteChannel { channel: sf(channel) }, cx, move |a, r, cx| match r {
            Ok(_) => {
                if crate::actions::with_modal(|m| matches!(m, Some(Modal::ChannelSettings(s)) if s.channel == channel)) {
                    crate::actions::close_modal();
                }
                a.drop_channel_local(channel);
                cx.notify();
            }
            Err(e) => a.parity_toast(e, cx),
        });
    }

    pub fn open_channel_settings(&mut self, channel: Id, cx: &mut Context<Self>) {
        let Some(ch) = self.channels.get(&channel) else { return };
        open_modal(Modal::ChannelSettings(Box::new(channel_settings::State::new(ch))), None);
        self.admin(AdminCall::Channel { channel: sf(channel) }, cx, move |_, r, cx| {
            if let Ok(v) = r {
                crate::actions::with_modal(|m| {
                    if let Some(Modal::ChannelSettings(s)) = m
                        && s.channel == channel
                    {
                        s.load_channel(&v);
                    }
                });
            }
            cx.notify();
        });
        cx.notify();
    }

    pub fn apply_channel_overview(&mut self, channel: Id, name: &str, topic: &str) {
        if let Some(c) = self.channels.get_mut(&channel) {
            c.name = name.to_owned().into();
            c.topic = (!topic.is_empty()).then(|| topic.to_owned().into());
        }
        self.rebuild_sidebar();
    }

    pub fn open_privacy_settings(&mut self, guild: Id, cx: &mut Context<Self>) {
        open_modal(Modal::Privacy(privacy::Privacy::new(guild)), None);
        self.admin(AdminCall::UserSettings, cx, move |a, r, cx| {
            match r {
                Ok(v) => crate::actions::with_modal(|m| {
                    if let Some(Modal::Privacy(p)) = m {
                        p.load(&v);
                    }
                }),
                Err(e) => a.parity_toast(e, cx),
            }
            cx.notify();
        });
        cx.notify();
    }

    pub fn security_state(&self, guild: Id) -> privacy::Security {
        let feature = self.backend.guild_features(guild).iter().any(|f| f == "INVITES_DISABLED");
        let now = chrono::Utc::now();
        let inc = self.backend.guild_incidents(guild);
        let invites = feature || inc.as_ref().is_some_and(|i| incident_active(i.invites_disabled_until.as_deref(), now));
        let dms = inc.as_ref().is_some_and(|i| incident_active(i.dms_disabled_until.as_deref(), now));
        privacy::Security::with_state(guild, invites, dms, inc.and_then(|i| i.lockdown_duration_hours), false)
    }

    pub fn open_security_actions(&mut self, guild: Id, cx: &mut Context<Self>) {
        crate::ui::modals::simple(self.security_state(guild), |_, s, cx| crate::ui::modals::privacy::render_security(s, cx)).exposed().open(None);
        cx.notify();
    }
}

pub const INCIDENT_PERMS: u64 = super::ADMINISTRATOR | super::MANAGE_GUILD | (1 << 2) | (1 << 1) | super::MODERATE_MEMBERS;

#[cfg(test)]
mod tests {
    use super::*;
    use phoenix_api::{models::Snowflake, rest::guild_manage::NewChannelKind};

    #[test]
    fn names() {
        assert_eq!(channel_name(ChannelKind::Text, "  Hello  World -x "), "hello-world-x");
        assert_eq!(channel_name(ChannelKind::Voice, " Hello World "), "Hello World");
        assert_eq!(channel_name(ChannelKind::Forum, "A"), "a");
    }

    #[test]
    fn mock_lists() {
        assert!(mock_reply(&AdminCall::Bans { guild: Snowflake(1) }).as_array().is_some_and(|a| !a.is_empty()));
        let v = mock_reply(&AdminCall::CreateChannel { guild: Snowflake(1), name: "x".into(), kind: NewChannelKind::Text, parent: None, private: false, me: Snowflake(2), members: Vec::new() });
        assert!(id_of(&v).is_some());
    }
}
