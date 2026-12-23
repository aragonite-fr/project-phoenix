use std::{cell::RefCell, collections::HashMap};

use gpui::{AnyElement, Context, Entity, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled, div};
use phoenix_backend::backend::{BackendError, Upload, UploadProgress};
use phoenix_i18n::t;
use phoenix_model::{FLAG_EPHEMERAL, Id, ImageRef, Message, SendState, User};
use phoenix_text::richtext::RenderedMessage;
use phoenix_theme::{generated::idx, z};

pub use phoenix_backend::rest::messages::make_nonce;

use crate::rows::{self, RowsHost};
use crate::{icons, tk};

pub const SYSTEM_BOT: Id = Id(1);

pub trait PendingHost: RowsHost + phoenix_backend::state::Slices {
    fn render_message(&self, m: &Message, prev: Option<&Message>) -> RenderedMessage;
    fn push_message(&mut self, m: Message, cx: &mut Context<Self>);
    fn upload_progress_for(&mut self, key: u64, cx: &mut Context<Self>) -> Option<UploadProgress>;
    fn upload_finished(&mut self, key: u64);
    fn after_sent(&mut self, channel: Id, nonce: u64, message: Id, cx: &mut Context<Self>);
    fn record_sent(&mut self, m: &Message);
    fn ensure_user(&mut self, user: User);
    fn delete_local(&mut self, channel: Id, id: Id, cx: &mut Context<Self>);
}

#[derive(Clone)]
struct Payload {
    content: String,
    reply: Option<(Id, bool)>,
    files: Vec<Upload>,
    upload: Option<u64>,
}

thread_local! {
    static PAYLOADS: RefCell<HashMap<u64, Payload>> = RefCell::new(HashMap::new());
    static DISCARDED: RefCell<std::collections::HashSet<u64>> = RefCell::new(std::collections::HashSet::new());
}

pub fn is_local(m: &Message) -> bool {
    m.send_state != SendState::Sent || m.flags & FLAG_EPHEMERAL != 0
}

pub fn local_copy(me: Id, channel: Id, nonce: u64, content: &str, reply: Option<(Id, bool)>) -> Message {
    Message {
        id: Id(nonce),
        channel,
        author: me,
        timestamp: (phoenix_api::models::Snowflake(nonce).timestamp_ms() / 1000) as i64,
        content: content.to_owned().into(),
        reply_to: reply.map(|r| r.0),
        reply_mentions_author: reply.is_some_and(|r| r.1),
        nonce: Some(nonce),
        send_state: SendState::Sending,
        ..Default::default()
    }
}

const CLYDE_AVATAR: &str = "https://discord.com/assets/9380e4b5bd8d267c.png";

pub fn ephemeral_footer<H: PendingHost>(entity: &Entity<H>, msg: &Message) -> AnyElement {
    let (e, ch, id) = (entity.clone(), msg.channel, msg.id);
    div()
        .mt(z(4.))
        .h(z(16.))
        .flex()
        .items_center()
        .gap(z(4.))
        .text_size(z(12.))
        .line_height(z(16.))
        .text_color(tk(idx::TEXT_MUTED))
        .child(icons::icon(icons::ChatIcon::Eye, 16., tk(idx::TEXT_MUTED)))
        .child(t!("chat.ephemeral_only_you"))
        .child(
            phoenix_ui_kit::a11y::named(div().id(("eph-dismiss", id.0)), gpui::Role::Button, || phoenix_i18n::t!("chat.ephemeral_dismiss"))
                .text_color(tk(idx::TEXT_LINK))
                .cursor_pointer()
                .hover(|s| s.underline())
                .on_click(move |_, _, cx| e.update(cx, |a, cx| discard_local(a, ch, id, cx)))
                .child(t!("chat.ephemeral_dismiss")),
        )
        .into_any_element()
}

fn detach<T: Send + 'static>(fut: phoenix_backend::backend::BoxFuture<T>) {
    std::thread::spawn(move || {
        let _ = futures::executor::block_on(fut);
    });
}

pub fn send_optimistic<H: PendingHost>(
    app: &mut H,
    channel: Id,
    content: String,
    reply: Option<(Id, bool)>,
    files: Vec<Upload>,
    upload: Option<u64>,
    cx: &mut Context<H>,
) -> u64 {
    let nonce = make_nonce();
    crate::announce::take_next(nonce);
    let (silent, content) = match phoenix_backend::silent::split(&content) {
        Some(rest) if !rest.is_empty() || !files.is_empty() => (true, rest.to_owned()),
        _ => (false, content),
    };
    let mut local = local_copy(app.my_id(), channel, nonce, &content, reply);
    if silent {
        local.flags |= phoenix_model::SUPPRESS_NOTIFICATIONS;
        phoenix_backend::silent::mark(nonce);
    }
    PAYLOADS.with(|p| p.borrow_mut().insert(nonce, Payload { content, reply, files, upload }));
    app.push_message(local, cx);
    post_pending(app, channel, nonce, cx);
    nonce
}

fn post_pending<H: PendingHost>(app: &mut H, channel: Id, nonce: u64, cx: &mut Context<H>) {
    let Some(p) = PAYLOADS.with(|p| p.borrow().get(&nonce).cloned()) else { return };
    let upload = p.upload;
    let progress = upload.and_then(|k| app.upload_progress_for(k, cx));
    let fut = app.history_backend().send_message_ex(channel, p.content, p.reply, p.files, nonce, progress);
    cx.spawn(async move |this, cx| {
        let res = fut.await;
        let _ = this.update(cx, |this, cx| {
            if let Some(k) = upload {
                this.upload_finished(k);
            }
            if DISCARDED.with(|d| d.borrow_mut().remove(&nonce)) {
                if let Ok(m) = res {
                    detach(this.history_backend().delete_message(channel, m.id));
                }
                return;
            }
            match res {
                Ok(mut m) => {
                    phoenix_backend::silent::forget(nonce);
                    m.nonce.get_or_insert(nonce);
                    this.after_sent(channel, nonce, m.id, cx);
                    if !take_echo(this, &m, cx) {
                        this.push_message(m, cx);
                    }
                }
                Err(e) => mark_send_failed(this, channel, nonce, &e, cx),
            }
        });
    })
    .detach();
}

fn take_entry<H: PendingHost>(app: &mut H, ch: Id) -> Option<crate::history::ChannelMessages> {
    app.history(ch)?;
    Some(std::mem::take(app.history_entry(ch)))
}

fn put_entry<H: PendingHost>(app: &mut H, ch: Id, entry: crate::history::ChannelMessages) {
    *app.history_entry(ch) = entry;
}

pub fn take_echo<H: PendingHost>(app: &mut H, m: &Message, cx: &mut Context<H>) -> bool {
    let Some(nonce) = m.nonce else { return false };
    if m.author != app.my_id() {
        return false;
    }
    if DISCARDED.with(|d| d.borrow().contains(&nonce)) {
        return true;
    }
    let ch = m.channel;
    let Some(ix) = app.history(ch).and_then(|e| e.msgs.iter().rposition(|x| x.nonce == Some(nonce) && x.send_state != SendState::Sent)) else {
        return false;
    };
    PAYLOADS.with(|p| p.borrow_mut().remove(&nonce));
    let Some(mut entry) = take_entry(app, ch) else { return false };
    entry.rendered[ix] = app.render_message(m, ix.checked_sub(1).map(|p| &entry.msgs[p]));
    entry.msgs[ix] = m.clone();
    put_entry(app, ch, entry);
    app.record_sent(m);
    if app.selected_channel() == Some(ch) {
        rows::refresh(app.message_list(), ix + 1);
    }
    cx.notify();
    true
}

fn set_send_state<H: PendingHost>(app: &mut H, ch: Id, id: Id, state: SendState, cx: &mut Context<H>) -> Option<usize> {
    let mut entry = take_entry(app, ch)?;
    let ix = entry.index_of(id);
    if let Some(ix) = ix {
        entry.msgs[ix].send_state = state;
        entry.rendered[ix] = app.render_message(&entry.msgs[ix], ix.checked_sub(1).map(|p| &entry.msgs[p]));
        if app.selected_channel() == Some(ch) {
            rows::refresh(app.message_list(), ix + 1);
        }
    }
    put_entry(app, ch, entry);
    cx.notify();
    ix
}

fn mark_send_failed<H: PendingHost>(app: &mut H, ch: Id, nonce: u64, e: &BackendError, cx: &mut Context<H>) {
    let Some(ix) = set_send_state(app, ch, Id(nonce), SendState::Failed, cx) else { return };
    if e.is_rejected() {
        insert_system_notice(app, ch, ix + 1, nonce, cx);
    }
}

fn insert_system_notice<H: PendingHost>(app: &mut H, ch: Id, at: usize, nonce: u64, cx: &mut Context<H>) {
    app.ensure_user(User {
        id: SYSTEM_BOT,
        name: "clyde".into(),
        display_name: "Clyde".into(),
        avatar: ImageRef::Url(CLYDE_AVATAR.into()),
        bot: true,
        verified_bot: true,
        flags: 0,
        tag: None,
        tag_guild: None,
        nameplate: None,
        name_style: None,
        decoration: None,
    });
    let notice = Message {
        id: Id(nonce + 1),
        channel: ch,
        author: SYSTEM_BOT,
        timestamp: chrono_now(),
        content: format!("{}\n\n{}", t!("chat.send_failed"), t!("chat.send_failed_reasons")).into(),
        flags: FLAG_EPHEMERAL,
        ..Default::default()
    };
    let Some(mut entry) = take_entry(app, ch) else { return };
    let at = at.min(entry.msgs.len());
    let r = app.render_message(&notice, at.checked_sub(1).map(|p| &entry.msgs[p]));
    entry.msgs.insert(at, notice);
    entry.rendered.insert(at, r);
    put_entry(app, ch, entry);
    if app.selected_channel() == Some(ch) {
        rows::insert(app.message_list(), at + 1, 1);
    }
    cx.notify();
}

pub fn retry_send<H: PendingHost>(app: &mut H, ch: Id, id: Id, cx: &mut Context<H>) {
    let known = PAYLOADS.with(|p| p.borrow().contains_key(&id.0));
    if !known || set_send_state(app, ch, id, SendState::Sending, cx).is_none() {
        return;
    }
    post_pending(app, ch, id.0, cx);
}

pub fn discard_local<H: PendingHost>(app: &mut H, ch: Id, id: Id, cx: &mut Context<H>) {
    let found = app.history(ch).and_then(|e| e.index_of(id).map(|i| &e.msgs[i]));
    if !found.is_some_and(is_local) {
        return;
    }
    let sending = found.filter(|m| m.send_state == SendState::Sending).and_then(|m| m.nonce);
    if let Some(nonce) = sending
        && PAYLOADS.with(|p| p.borrow().contains_key(&nonce))
    {
        DISCARDED.with(|d| d.borrow_mut().insert(nonce));
    }
    PAYLOADS.with(|p| p.borrow_mut().remove(&id.0));
    app.delete_local(ch, id, cx);
}

fn chrono_now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_states() {
        let mut m = Message::default();
        assert!(!is_local(&m));
        m.send_state = SendState::Sending;
        assert!(is_local(&m));
        m.send_state = SendState::Failed;
        assert!(is_local(&m));
        m.send_state = SendState::Sent;
        m.flags = FLAG_EPHEMERAL;
        assert!(is_local(&m));
    }

    #[test]
    fn rejected_errors_are_marked() {
        assert!(BackendError::rejected("HTTP 400").is_rejected());
        assert!(!BackendError("transport".into()).is_rejected());
    }
}
