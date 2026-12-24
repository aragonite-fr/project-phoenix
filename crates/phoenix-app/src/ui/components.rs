use gpui::{AnyElement, App, Entity, Window};

use phoenix_api::models as api;
pub use phoenix_chat_ui::message_components::*;
pub use phoenix_ui_kit::message_controls::*;
use phoenix_backend::types::poll::apply_own_vote;
pub use phoenix_chat_ui::poll_view::render_poll;
pub use phoenix_chat_ui::rich_text_view::{markdown, markdown_body_sm, markdown_highlighted, markdown_in, markdown_md};
pub use phoenix_chat_ui::components_view::{CompCtx, ComponentsHost, render, render_static};
pub use phoenix_chat_ui::interaction_modal::{Field, ModalView, build_modal, collect_fields, modal_el};

use crate::{
    app::PhoenixApp,
    commands::{
        ParityRequest,
        store::{self, PollView},
    },
    markdown::MentionResolver,
    model::Id,
};

struct Names<'a>(&'a PhoenixApp);

impl MentionResolver for Names<'_> {
    fn user(&self, id: u64) -> Option<String> {
        self.0.users.get(&Id(id)).map(|u| u.display_name.to_string())
    }
    fn channel(&self, id: u64) -> Option<String> {
        self.0.channels.get(&Id(id)).map(|c| c.name.to_string())
    }
    fn mention_channel(&self, id: u64) -> Option<crate::markdown::MentionChannel> {
        self.0.resolver().mention_channel(id)
    }
    fn role(&self, id: u64) -> Option<String> {
        self.0.roles.values().flatten().find(|r| r.id == Id(id)).map(|r| r.name.to_string())
    }
}

impl phoenix_chat_ui::rich_text_view::RichTextHost for PhoenixApp {
    fn mention_resolver(&self) -> impl MentionResolver + '_ {
        self.resolver()
    }
    fn names(&self) -> impl MentionResolver + '_ {
        Names(self)
    }    fn status_revealed(&self, channel: Id, spoiler: usize) -> bool {
        self.view.revealed.contains(&(channel, spoiler))
    }
    fn message_revealed(&self, msg: Id, spoiler: usize) -> bool {
        self.view.revealed.contains(&(msg, spoiler))
    }
    fn reveal_status(&mut self, channel: Id, spoiler: usize, cx: &mut gpui::Context<Self>) {
        self.view.revealed.insert((channel, spoiler));
        cx.notify();
    }
}

impl ComponentsHost for PhoenixApp {
    fn with_components(msg: Id, f: &mut phoenix_chat_ui::components_view::ComponentsFn<'_>) -> Option<AnyElement> {
        let parts = store::get(msg)?;
        f(parts.app, parts.flags, &parts.components)
    }


    fn component_markdown(&self, text: &str, reduced: bool, entity: &Entity<Self>, msg: Id) -> AnyElement {
        phoenix_chat_ui::rich_text_view::markdown_sized(self, text, reduced, Some((entity, msg)), None)
    }

    fn comp(&self) -> &phoenix_chat_ui::components_state::ComponentsUi {
        &self.parity.comp
    }

    fn comp_mut(&mut self) -> &mut phoenix_chat_ui::components_state::ComponentsUi {
        &mut self.parity.comp
    }

    fn refresh_component(&mut self, channel: Id, msg: Id) {
        self.refresh_message(channel, msg);
    }

    fn select_auto_options(&self, kind: api::SelectKind, guild: Option<Id>) -> Vec<api::SelectOption> {
        let members: Vec<Id> = match guild {
            Some(g) => self.members.get(&g).map(|m| m.iter().map(|m| m.user).collect()).unwrap_or_default(),
            None => self.users.keys().copied().collect(),
        };
        let users = members.into_iter().filter_map(|u| self.users.get(&u)).map(|u| (u.id, &*u.display_name));
        let roles = guild.and_then(|g| self.roles.get(&g)).into_iter().flatten().map(|r| (r.id, &*r.name));
        let channels = guild
            .and_then(|g| self.guild_channels.get(&g))
            .into_iter()
            .flatten()
            .filter_map(|c| self.channels.get(c))
            .filter(|c| c.kind != phoenix_model::ChannelKind::Category)
            .map(|c| (c.id, &*c.name));
        phoenix_chat_ui::components_state::auto_options(kind, users, roles, channels)
    }

    fn mosaic_grid(items: &[&crate::model::Attachment], max_w: f32, cx: &App) -> gpui::Div {
        crate::ui::chat::mosaic::grid(items, max_w, cx)
    }

    fn chat_attachment(a: &crate::model::Attachment, cx: &App) -> AnyElement {
        crate::ui::chat::attachment(a, cx)
    }

    fn send_component(&mut self, k: &CompCtx<Self>, custom_id: String, kind: u8, values: Option<Vec<String>>, cx: &mut gpui::Context<Self>) {
        self.parity.comp.pending.insert((k.message, custom_id.clone()));
        self.parity.comp.last_target = Some((k.guild, k.channel));
        let key = (k.message, custom_id.clone());
        let req = ParityRequest::Component {
            guild: k.guild,
            channel: k.channel,
            message: k.message,
            app: k.app,
            flags: k.flags,
            custom_id,
            kind,
            values,
        };
        let (ch, msg) = (k.channel, k.message);
        self.refresh_message(ch, msg);
        self.parity_request(req, cx, move |a, res, cx| {
            a.parity.comp.pending.remove(&key);
            a.refresh_message(ch, msg);
            if let Err(e) = res {
                a.parity_toast(crate::t!("interaction.failed", e = e.0).to_string(), cx);
            }
        });
    }

    fn poll_of(msg: Id) -> Option<PollView> {
        store::get(msg)?.poll.clone()
    }

    fn vote_poll(&mut self, channel: Id, msg: Id, answers: Vec<u32>, cx: &mut gpui::Context<Self>) {
        let before = store::get(msg).and_then(|p| p.poll.clone());
        store::update_poll(msg, |p| apply_own_vote(p, &answers));
        self.parity.comp.poll_choice.remove(&msg);
        self.refresh_message(channel, msg);
        self.parity_request(ParityRequest::VotePoll { channel, message: msg, answers }, cx, move |a, res, cx| {
            if let Err(e) = res {
                if let Some(old) = before {
                    store::update_poll(msg, |p| *p = old);
                }
                a.refresh_message(channel, msg);
                a.parity_toast(crate::t!("poll.vote_failed", e = e.0).to_string(), cx);
            }
        });
        cx.notify();
    }

    fn submit_interaction_modal(&mut self, cx: &mut gpui::Context<Self>) {
        self.submit_modal(cx);
    }
}

impl PhoenixApp {
    fn submit_modal(&mut self, cx: &mut gpui::Context<Self>) {
        let Some(m) = self.parity.comp.modal.as_mut() else { return };
        let Some(fields) = collect_fields(m, cx) else {
            cx.notify();
            return;
        };
        let target = m.spec.channel.map(|c| (m.spec.guild, c)).or(self.parity.comp.last_target);
        let Some((guild, channel)) = target else {
            m.error = Some(crate::t!("form.no_channel"));
            cx.notify();
            return;
        };
        let guild = guild.or_else(|| self.channels.get(&channel).and_then(|c| c.guild));
        m.sending = true;
        m.error = None;
        let req = ParityRequest::ModalSubmit {
            guild,
            channel,
            app: m.spec.app,
            modal: m.spec.id,
            custom_id: m.spec.custom_id.clone(),
            fields,
        };
        self.parity_request(req, cx, |a, res, _| match res {
            Ok(_) => a.parity.comp.modal = None,
            Err(e) => {
                if let Some(m) = a.parity.comp.modal.as_mut() {
                    m.sending = false;
                    m.error = Some(e.0.into());
                }
            }
        });
        cx.notify();
    }
}

pub fn overlays(app: &mut PhoenixApp, window: &mut Window, cx: &mut gpui::Context<PhoenixApp>) -> Vec<AnyElement> {
    if let Some(spec) = app.parity.pending_modal.take() {
        app.parity.comp.modal = Some(build_modal(spec, window, cx));
    }
    crate::ui::forum::prepare(app, window, cx);
    crate::ui::inbox::prepare(app, window, cx);
    let mut out = Vec::new();
    out.extend(crate::ui::inbox::popouts(app, cx));
    out.extend(crate::ui::inbox::dialogs(app, cx));
    out.extend(modal_el(app, cx));
    out.extend(app.parity.toast.clone().map(phoenix_ui_kit::toast::toast));
    out
}
