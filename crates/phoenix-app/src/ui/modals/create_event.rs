use std::rc::Rc;

use chrono::{Local, NaiveDate};
use gpui::{AnyElement, Context, ScrollHandle, SharedString};

pub use phoenix_modals_ui::create_event::*;

use crate::{
    actions::{Modal, open_modal, with_modal},
    app::PhoenixApp,
    commands::GuildEvent,
    model::{ChannelKind, Id},
};

impl PhoenixApp {
    pub fn open_create_event(&mut self, guild: Id, cx: &mut Context<Self>) {
        let state = State {
            guild,
            step: 0,
            kind: None,
            channel: None,
            start: default_start(Local::now()),
            end: None,
            recur: Recur::None,
            open: None,
            month: None,
            location: None,
            topic: None,
            description: None,
            saving: false,
            error: None,
            cover: None,
            cover_bytes: None,
            crop: None,
            stage_upsell_dismissed: false,
            done: false,
            link: None,
            edit: None,
        };
        open_modal(Modal::CreateEvent(Box::new(state)), None);
        cx.notify();
    }

    pub fn open_edit_event(&mut self, guild: Id, event: &GuildEvent, cx: &mut Context<Self>) {
        self.open_create_event(guild, cx);
        let kind = match event.channel.and_then(|c| self.channels.get(&c)).map(|c| c.kind) {
            Some(ChannelKind::Stage) => Kind::Stage,
            _ if event.channel.is_some() => Kind::Voice,
            _ => Kind::External,
        };
        let original = EventDraft::of(event, kind);
        set_state(|s| {
            s.kind = Some(kind);
            s.channel = original.channel;
            s.start = original.start;
            s.end = original.end;
            s.recur = original.recur;
            s.edit = Some(Box::new(Editing { event: event.clone(), original }));
        });
        cx.notify();
    }

    fn save_event(&mut self, cx: &mut Context<Self>) {
        let Some((guild, req)) = with_modal(|m| match m {
            Some(Modal::CreateEvent(s)) => Some((s.guild, edit_request(s, cx))),
            _ => None,
        }) else {
            return;
        };
        let Some(req) = req else {
            crate::actions::close_modal();
            crate::ui::events::open(self, guild, cx);
            return;
        };
        set_state(|s| {
            s.saving = true;
            s.error = None;
        });
        self.action(req, cx, move |a, r, cx| {
            match r {
                Ok(_) => {
                    crate::actions::close_modal();
                    a.parity_toast(crate::t!("event.updated"), cx);
                    crate::ui::events::open(a, guild, cx);
                }
                Err(e) => set_state(|s| {
                    s.saving = false;
                    s.error = Some(e.0.into());
                }),
            }
            cx.notify();
        });
        cx.notify();
    }
}

impl EventHost for PhoenixApp {
    fn event_card(&self, guild: Id, event: &GuildEvent) -> gpui::Div {
        crate::ui::events::card(self, guild, event)
    }

    fn set_event_kind(&mut self, kind: Kind, cx: &mut Context<Self>) {
        let guild = with_modal(|m| match m {
            Some(Modal::CreateEvent(s)) => Some(s.guild),
            _ => None,
        });
        let Some(guild) = guild else { return };
        if with_modal(|m| matches!(m, Some(Modal::CreateEvent(s)) if keeps_choice(s.edit.is_some(), s.kind, kind))) {
            return;
        }
        let first = kind_channel(kind).and_then(|k| voice_channels(self, guild, k).first().map(|(id, _)| *id));
        set_state(|s| {
            s.kind = Some(kind);
            s.channel = first;
            s.open = None;
            s.end = (kind == Kind::External).then_some(s.start + 7200);
        });
        cx.notify();
    }

    fn event_next(&mut self, cx: &mut Context<Self>) {
        let Some((ok, step, saving)) = with_modal(|m| match m {
            Some(Modal::CreateEvent(s)) => Some((validity(s, cx).iter().take(s.step + 1).all(|v| *v), s.step, s.saving)),
            _ => None,
        }) else {
            return;
        };
        if !ok || saving {
            return;
        }
        if step < 2 {
            set_state(|s| {
                s.step += 1;
                s.open = None;
            });
            cx.notify();
            return;
        }
        if with_modal(|m| matches!(m, Some(Modal::CreateEvent(s)) if s.edit.is_some())) {
            self.save_event(cx);
            return;
        }
        let Some(req) = with_modal(|m| match m {
            Some(Modal::CreateEvent(s)) => create_request(s, cx),
            _ => None,
        }) else {
            return;
        };
        set_state(|s| {
            s.saving = true;
            s.error = None;
        });
        let target = with_modal(|m| match m {
            Some(Modal::CreateEvent(s)) => Some((s.guild, if s.kind == Some(Kind::External) { None } else { s.channel })),
            _ => None,
        });
        self.action(req, cx, move |a, r, cx| {
            match r {
                Ok(reply) => {
                    let event = match &reply {
                        crate::actions::ActionReply::Json(v) => v.get("id").and_then(|v| v.as_str()).and_then(|v| v.parse().ok()).map(Id),
                        _ => None,
                    };
                    let (guild, channel) = target.unwrap_or((Id(0), None));
                    let invite_channel = channel.or_else(|| default_text_channel(a, guild));
                    let can = phoenix_backend::perms::has_perm(a.backend.guild_permissions(guild), CREATE_INVITE);
                    let public = invite_channel.is_some_and(|ch| !is_locked(a, ch));
                    if let Some(ch) = invite_channel {
                        a.nav_request(crate::ui::home::data::NavRequest::CreateInvite(ch), cx, move |_, res, cx| {
                            if let Ok(crate::ui::home::data::NavReply::Text(url)) = res {
                                let code = url.rsplit('/').next().unwrap_or_default().to_owned();
                                set_state(|s| s.link = Some(event_link(&code, event).into()));
                            }
                            cx.notify();
                        });
                    }
                    if can && public {
                        set_state(|s| {
                            s.saving = false;
                            s.done = true;
                        });
                    } else {
                        crate::actions::close_modal();
                        a.parity_toast(crate::t!("event.created"), cx);
                    }
                }
                Err(e) => set_state(|s| {
                    s.saving = false;
                    s.error = Some(e.0.into());
                }),
            }
            cx.notify();
        });
        cx.notify();
    }

    fn event_date_field(id: &'static str, value: SharedString) -> gpui::Stateful<gpui::Div> {
        crate::ui::chat::scheduled::date_field(id, value)
    }

    fn event_time_list(options: Vec<(SharedString, i64, bool)>, scroll: &ScrollHandle, pick: Rc<dyn Fn(i64)>, cx: &mut Context<Self>) -> AnyElement {
        crate::ui::chat::scheduled::time_list(options, scroll, pick, cx)
    }

    fn event_calendar(selected: NaiveDate, month: Option<NaiveDate>, first: NaiveDate, last: Option<NaiveDate>, now: i64, pick: Rc<dyn Fn(CalPick)>, cx: &mut Context<Self>) -> AnyElement {
        crate::ui::chat::scheduled::calendar_view(selected, month, first, last, now, pick, cx)
    }
}
