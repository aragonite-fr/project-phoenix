use crate::ui::chat::state::ChatActionsHost;
use gpui::{AnyElement, Context, Div, Entity, FontWeight, IntoElement, ParentElement, SharedString, Styled, Window, div, prelude::*};

pub use phoenix_chat_ui::system::*;
pub use phoenix_chat_ui::system_view::{hidden, render};
use phoenix_chat_ui::system_view::{ClickHandler, LinkTarget, SysHost};
use crate::{
    app::PhoenixApp,
    model::{Id, Message, ThreadRef, User},
    richtext::RenderedMessage,
    theme::{Palette, c},
};

fn user_name(app: &PhoenixApp, uid: Id) -> String {
    app.member_nick(uid).or_else(|| app.users.get(&uid).map(|u| u.display_name.clone())).unwrap_or_else(|| crate::t!("sys.someone")).to_string()
}

fn ctx_of<'a>(app: &'a PhoenixApp, msg: &'a Message) -> SysCtx<'a> {
    let guild = app.channel_guild(msg.channel);
    let data = msg.sys.as_deref();
    let type_id = effective_type(msg);
    let stream = (type_id == 13)
        .then(|| data.and_then(|d| d.ref_guild.and(d.ref_channel)))
        .flatten()
        .and_then(|ch| app.channels.get(&ch))
        .map(|ch| StreamRef {
            channel: ch.name.to_string(),
            activity: app
                .people
                .activities
                .get(&msg.author)
                .and_then(|v| v.iter().find(|a| matches!(a.kind, crate::presence::ActivityKind::Playing)))
                .map(|a| a.name.to_string()),
            ended_ms: msg.call.as_ref().and_then(|c| c.duration_ms),
        });
    let other = match type_id {
        58..=62 => data.and_then(|d| d.mention).map(|u| user_name(app, u)),
        67 => app
            .channels
            .get(&msg.channel)
            .filter(|c| c.guild.is_none() && c.voice_users.len() == 1)
            .and_then(|c| c.voice_users.first().copied())
            .map(|u| user_name(app, u)),
        _ => None,
    };
    SysCtx {
        type_id,
        content: msg.content.as_ref(),
        group_dm: guild.is_none() && crate::ui::dm_profile_panel::is_group_dm(app, msg.channel),
        forum_post: guild.is_some() && app.thread_state(msg.channel).forum_post,
        guild_name: guild.and_then(|g| app.guilds.iter().find(|x| x.id == g)).map(|g| g.name.as_ref()),
        data,
        stream,
        mine: msg.author == app.me.id,
        other,
        time: if type_id == 36 { alert_time(&msg.content) } else { String::new() },
        names: if type_id == 65 {
            msg.call.as_ref().map(|c| c.participants.iter().filter(|u| **u != msg.author).map(|u| user_name(app, *u)).collect()).unwrap_or_default()
        } else {
            Vec::new()
        },
        call_ms: if type_id == 65 { msg.call.as_ref().and_then(|c| c.duration_ms) } else { None },
    }
}

impl SysHost for PhoenixApp {
    fn sys_author(&self, entity: &Entity<PhoenixApp>, msg: &Message) -> AnyElement {
        let (name_color, name_gradient) = self.author_role_style(msg.author);
        let name_color = name_color.map(c).unwrap_or_else(|| c(Palette::TEXT_HEADER));
        let author = self.users.get(&msg.author);
        crate::fonts::styled_name(
            div().font_weight(FontWeight::MEDIUM).text_color(name_color).cursor_pointer().hover(|s| s.underline()),
            author,
            false,
        )
        .id(("sys-author", msg.id.0))
        .map(|d| phoenix_ui_kit::a11y::named(d, gpui::Role::Button, || author.map(|u| u.display_name.clone()).unwrap_or_default()))
        .on_click(super::message_ext::open_user(entity, msg.author, msg.channel))
        .child(crate::fonts::role_name_text(phoenix_chat_ui::system_view::author_name(self, msg), author, 16., self.sel.guild.is_some(), name_gradient, false))
        .into_any_element()
    }

    fn sys_link(&mut self, link: SysLink, target: LinkTarget, cx: &mut Context<Self>) {
        let guild = self.channel_guild(target.channel);
        match link {
            SysLink::EditGroup => self.open_edit_group(target.channel, cx),
            SysLink::Guild => {
                if let Some(gid) = guild {
                    self.select_guild(Some(gid), cx);
                }
            }
            SysLink::GuildSettings => {
                if let Some(gid) = guild {
                    let section = crate::ui::modals::server_settings::section_index("menu.gs.access");
                    self.open_server_settings(gid, section, cx);
                }
            }
            SysLink::JoinStream => {
                if let Some(ch) = target.ref_channel {
                    let key = crate::voice::stream::key(target.ref_guild.map(|g| g.0), ch.0, target.author.0);
                    crate::ui::voice_row::watch_from_sidebar(self, key, cx);
                }
            }
            SysLink::HelpCenter | SysLink::Followed | SysLink::Learn | SysLink::Inert => {}
        }
    }

    fn sys_bot_tag(verified: bool, label: SharedString) -> Div {
        super::bot_tag_label(verified, label)
    }

    fn sys_user_click(entity: &Entity<Self>, user: Id, channel: Id) -> ClickHandler {
        Box::new(super::message_ext::open_user(entity, user, channel))
    }

    fn sys_name_text(&self, name: SharedString, user: Option<&User>, gradient: Option<[u32; 3]>) -> AnyElement {
        crate::fonts::role_name_text(name, user, 16., self.sel.guild.is_some(), gradient, false)
    }

    fn sys_ctx<'a>(&'a self, msg: &'a Message) -> SysCtx<'a> {
        ctx_of(self, msg)
    }

    fn sys_call_active(&self, msg: &Message) -> bool {
        self.parity.call_messages.get(&msg.channel) == Some(&msg.id)
    }

    fn sys_thread(&self, msg: &Message) -> Option<ThreadRef> {
        let tid = msg.sys.as_ref().and_then(|s| s.ref_channel)?;
        let ch = self.channels.get(&tid).or_else(|| self.nav.find_thread(tid));
        let name = ch.map(|c| c.name.clone()).filter(|n| !n.is_empty()).unwrap_or_else(|| msg.content.clone());
        let message_count = self.messages.get(&tid).map_or(0, |e| e.msgs.len() as u32);
        Some(ThreadRef { id: tid, name, message_count })
    }

    fn sys_thread_chip(&self, entity: &Entity<Self>, thread: &ThreadRef) -> AnyElement {
        super::message_ext::thread_chip(self, entity, thread, true)
    }

    fn sys_thread_spine(top: f32) -> Div {
        super::message_ext::thread_spine(top)
    }

    fn sys_open_thread(&mut self, thread: ThreadRef, window: &mut Window, cx: &mut Context<Self>) {
        self.open_thread_link(thread, window, cx);
    }

    fn sys_threads_popout(&mut self, cx: &mut Context<Self>) {
        self.toggle_threads_popout(cx);
    }

    fn sys_jump(&mut self, channel: Id, msg: Id, cx: &mut Context<Self>) {
        self.jump_to_message(channel, msg, cx);
    }

    fn sys_toggle_pins(&mut self, cx: &mut Context<Self>) {
        PhoenixApp::toggle_pins(self, cx);
    }

    fn sys_join_call(&mut self, channel: Id, cx: &mut Context<Self>) {
        self.join_voice(Some(channel), cx);
        crate::ui::call_view::show(channel);
        cx.notify();
    }

    fn sys_automod_card(&self, entity: &Entity<Self>, msg: &Message, r: &RenderedMessage) -> AnyElement {
        super::automod::render(self, entity, msg, r)
    }

    fn sys_send_blocked(&self, channel: Id) -> bool {
        self.nav.extras.get(&channel).is_some_and(|x| x.send_blocked)
    }
}
