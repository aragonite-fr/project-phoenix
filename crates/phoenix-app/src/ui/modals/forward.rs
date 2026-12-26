use gpui::{Context, SharedString};

pub use phoenix_modals_ui::forward::*;

use super::Modal;
use crate::{
    actions::{ActionRequest, close_modal, with_modal},
    app::PhoenixApp,
    model::{ChannelKind, Id},
};

impl ForwardHost for PhoenixApp {
    fn with_forward(f: &mut dyn FnMut(&mut Forward)) {
        with_modal(|m| {
            if let Some(Modal::Forward(s)) = m {
                f(s);
            }
        });
    }

    fn forward_destinations(&self, query: &str, favorites: bool) -> Vec<(Id, SharedString, Option<SharedString>)> {
        destinations_of(self, query, favorites)
    }

    fn forward_channel(&self, id: Id) -> Option<&crate::model::Channel> {
        self.channels.get(&id).or_else(|| self.nav.find_thread(id))
    }

    fn is_group_dm(&self, channel: Id) -> bool {
        crate::ui::dm_profile_panel::is_group_dm(self, channel)
    }

    fn add_forward_favorites(&mut self, cx: &mut Context<Self>) {
        let picked = with_modal(|m| match m {
            Some(Modal::Forward(f)) if f.favorites && !f.picked.is_empty() => Some(f.picked.clone()),
            _ => None,
        });
        let Some(picked) = picked else { return };
        close_modal();
        crate::ui::favorites::add_many(self, &picked, cx);
        cx.notify();
    }

    fn send_forward(&mut self, cx: &mut Context<Self>) {
        let req = with_modal(|m| match m {
            Some(Modal::Forward(f)) if !f.picked.is_empty() && !f.sending => {
                f.sending = true;
                Some((f.channel, f.msg, f.picked.clone(), f.comment.clone()))
            }
            _ => None,
        });
        let Some((from, msg, to, comment)) = req else { return };
        let comment = comment.map(|i| i.read(cx).value().to_string()).unwrap_or_default();
        let guild = self.channels.get(&from).and_then(|c| c.guild);
        self.action(ActionRequest::Forward { from, msg, guild, to, comment }, cx, |a, r, cx| match r {
            Ok(_) => {
                close_modal();
                a.parity_toast(crate::t!("fwd.done"), cx);
            }
            Err(e) => {
                with_modal(|m| {
                    if let Some(Modal::Forward(f)) = m {
                        f.sending = false;
                    }
                });
                a.parity_toast(e.0, cx);
            }
        });
        cx.notify();
    }
}

fn thread_sub(parent: &SharedString, last: Option<Id>) -> SharedString {
    match last {
        Some(m) => format!("{parent} \u{2022} {}", phoenix_i18n::stamps::recent((((m.0 >> 22) + 1_420_070_400_000) / 1000) as i64)).into(),
        None => parent.clone(),
    }
}

pub fn destinations(app: &PhoenixApp, q: &str) -> Vec<(Id, SharedString, Option<SharedString>)> {
    destinations_of(app, q, false)
}

fn destinations_of(app: &PhoenixApp, q: &str, favorites: bool) -> Vec<(Id, SharedString, Option<SharedString>)> {
    let q = q.to_lowercase();
    let mut out = Vec::new();
    for d in &app.dms {
        if let Some(ch) = app.channels.get(d) {
            out.push((*d, ch.name.clone(), None));
        }
    }
    for g in &app.guilds {
        for id in app.guild_channels.get(&g.id).into_iter().flatten() {
            let kinds = |c: &&crate::model::Channel| match c.kind {
                ChannelKind::Text | ChannelKind::Announcement => true,
                ChannelKind::Voice | ChannelKind::Stage | ChannelKind::Forum => favorites,
                _ => false,
            };
            if let Some(ch) = app.channels.get(id).filter(kinds).filter(|c| !favorites || !crate::ui::favorites::is_favorite(app, c.id)) {
                out.push((*id, ch.name.clone(), Some(g.name.clone())));
            }
            let parent = app.channels.get(id).map(|c| c.name.clone()).unwrap_or_default();
            for t in app.nav.threads.get(id).into_iter().flatten().filter(|t| !favorites || !crate::ui::favorites::is_favorite(app, t.id)) {
                out.push((t.id, t.name.clone(), Some(thread_sub(&parent, app.thread_state(t.id).last_message))));
            }
        }
    }
    if !q.is_empty() {
        out.retain(|(_, l, s)| l.to_lowercase().contains(&q) || s.as_ref().is_some_and(|s| s.to_lowercase().contains(&q)));
    }
    out
}
