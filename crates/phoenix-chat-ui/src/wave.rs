use gpui::{App, Context, Entity, FontWeight, InteractiveElement as _, IntoElement as _, ParentElement as _, StatefulInteractiveElement as _, Styled as _, div, prelude::FluentBuilder as _};
use phoenix_backend::backend::Backend as _;
use phoenix_backend::types::home::RelationshipKind;
use phoenix_home_ui::host::FriendsHost;
use phoenix_i18n::t;
use phoenix_model::{Id, Message, MessageKind, SendState, User};
use phoenix_theme::{generated::idx, z};
use phoenix_ui_kit::tag::Tag as _;
use phoenix_ui_kit::tooltip::Tipped as _;

use crate::history::ChannelMessages;
use crate::tk;

pub trait WaveHost: FriendsHost {
    fn channel_messages(&self, channel: Id) -> Option<&ChannelMessages>;
    fn open_wave_channel(&mut self, channel: Id, cx: &mut Context<Self>);
}

pub const WAVE_STICKER: u64 = 749_054_660_769_218_631;
pub const FRIEND_REQUEST_ACCEPTED: u8 = 67;
const ROW_MAX_AGE_MS: i64 = 1_814_400_000;
const CHAT_MAX_LOADED: usize = 25;
const DISCORD_EPOCH_MS: i64 = 1_420_070_400_000;

pub struct Peer {
    pub one_to_one: bool,
    pub bot: bool,
    pub system: bool,
    pub provisional: bool,
    pub relationship: RelationshipKind,
    pub ignored: bool,
    pub message_request: bool,
    pub only_system: bool,
    pub plated: bool,
}

thread_local! {
    static RATE_LIMITED: std::cell::RefCell<std::collections::HashSet<Id>> = std::cell::RefCell::new(std::collections::HashSet::new());
}

pub fn rate_limited(ch: Id) -> bool {
    RATE_LIMITED.with_borrow(|r| r.contains(&ch))
}

impl Peer {
    fn eligible(&self) -> bool {
        self.one_to_one && !self.bot && !self.system
    }
}

pub fn wave_blocked(msgs: &[Message], me: Id) -> bool {
    msgs.iter().any(|m| m.author == me && m.type_id != FRIEND_REQUEST_ACCEPTED)
}

pub fn peer_has_spoken(msgs: &[Message], me: Id) -> bool {
    msgs.iter().any(|m| m.author != me && m.type_id != FRIEND_REQUEST_ACCEPTED && matches!(m.send_state, SendState::Sent) && matches!(m.kind, MessageKind::Default | MessageKind::Reply))
}

pub fn chat_shows(peer: &Peer, msgs: &[Message], loaded: bool, complete: bool, me: Id) -> bool {
    peer.eligible()
        && !peer.message_request
        && peer.relationship != RelationshipKind::Blocked
        && !peer.provisional
        && loaded
        && (peer.only_system || (complete && msgs.len() < CHAT_MAX_LOADED))
        && !wave_blocked(msgs, me)
}

pub fn row_shows(peer: &Peer, last_message: Option<Id>, loaded: Option<&[Message]>, me: Id, channel: Id, now_ms: i64) -> bool {
    let only_accept = loaded.is_some_and(|m| m.len() == 1 && m[0].type_id == FRIEND_REQUEST_ACCEPTED);
    let empty = loaded.map_or(last_message.is_none(), <[Message]>::is_empty);
    let created = (channel.0 >> 22) as i64 + DISCORD_EPOCH_MS;
    peer.eligible()
        && peer.relationship == RelationshipKind::Friend
        && !peer.ignored
        && (peer.only_system || empty || only_accept)
        && !loaded.is_some_and(|m| wave_blocked(m, me))
        && now_ms - created < ROW_MAX_AGE_MS
}

fn peer_of<H: WaveHost>(app: &H, ch: Id) -> Option<(Peer, gpui::SharedString)> {
    let chan = app.channel(ch).filter(|c| c.guild.is_none())?;
    let group = app.nav().extras.get(&ch).is_some_and(|e| e.is_group_dm());
    let uid = *chan.voice_users.first()?;
    let user = app.user(uid);
    let rel = app.nav().relationships.iter().find(|r| r.user == uid);
    let only_system = app.nav().extras.get(&ch).is_some_and(|e| e.only_system);
    let name = user.map(|u| u.display_name.clone()).filter(|n| !n.is_empty()).unwrap_or_else(|| chan.name.clone());
    Some((
        Peer {
            one_to_one: !group,
            bot: user.is_some_and(|u| u.bot),
            system: user.is_some_and(User::is_system),
            provisional: user.is_some_and(User::is_provisional),
            relationship: rel.map_or(RelationshipKind::None, |r| r.kind),
            ignored: rel.is_some_and(|r| r.ignored),
            message_request: app.nav().message_requests.contains(&ch) || app.nav().spam_requests.contains(&ch),
            only_system,
            plated: user.is_some_and(|u| u.nameplate.is_some()),
        },
        name,
    ))
}

fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

pub fn row_visible<H: WaveHost>(app: &H, ch: Id) -> Option<(gpui::SharedString, bool)> {
    let (peer, name) = peer_of(app, ch)?;
    let loaded = app.channel_messages(ch).filter(|e| e.loaded_once).map(|e| e.msgs.as_slice());
    row_shows(&peer, app.backend().channel_last_message(ch), loaded, app.me().id, ch, now_ms()).then_some((name, peer.plated))
}

fn chat_state<H: WaveHost>(app: &H, ch: Id, entry: &ChannelMessages) -> Option<(bool, gpui::SharedString)> {
    let (peer, name) = peer_of(app, ch)?;
    chat_shows(&peer, &entry.msgs, entry.loaded_once, entry.reached_start && !entry.detached, app.me().id)
        .then(|| (peer_has_spoken(&entry.msgs, app.me().id), name))
}

pub fn send_wave<H: WaveHost>(app: &mut H, ch: Id, from_row: bool, cx: &mut Context<H>) {
    if (!from_row && rate_limited(ch)) || !app.nav_mut().waves_pending.insert(ch) {
        return;
    }
    if from_row {
        app.open_wave_channel(ch, cx);
    }
    let fut = if from_row { app.backend().send_sticker(ch, Id(WAVE_STICKER)) } else { app.backend().greet_wave(ch, Id(WAVE_STICKER)) };
    cx.spawn(async move |this, cx| {
        let r = fut.await;
        this.update(cx, |a, cx| {
            a.nav_mut().waves_pending.remove(&ch);
            if let Err(e) = r {
                if !from_row && e.is_rate_limited() {
                    RATE_LIMITED.with_borrow_mut(|r| r.insert(ch));
                }
                tracing::warn!("wave failed: {}", e.0);
            }
            cx.notify();
        })
        .ok();
    })
    .detach();
    cx.notify();
}

fn sticker(size: f32) -> gpui::AnyElement {
    let key: gpui::SharedString = format!("wave-{size}").into();
    let still = !phoenix_media::sticker_plays(&key);
    phoenix_media::sticker_hover(
        key,
        phoenix_media::lottie::image(phoenix_media::lottie::url(WAVE_STICKER), (size * 2. * phoenix_theme::zoom()) as u32, still)
            .size(z(size))
            .flex_none(),
    )
    .into_any_element()
}

pub fn chat_block<H: WaveHost>(app: &H, entity: &Entity<H>, ch: Id, entry: &ChannelMessages) -> Option<gpui::AnyElement> {
    use phoenix_ui_kit::controls::{BtnKind, button};
    let (compact, name) = chat_state(app, ch, entry)?;
    let label = t!("chat.wave_to", username = name);
    let pending = app.nav().waves_pending.contains(&ch);
    let limited = rate_limited(ch);
    let e = entity.clone();
    let click = move |_: &gpui::ClickEvent, _: &mut gpui::Window, cx: &mut App| {
        e.update(cx, |a, cx| send_wave(a, ch, false, cx));
    };
    let error = limited.then(|| {
        div().mt(z(8.)).text_size(z(14.)).line_height(z(18.)).text_color(tk(idx::TEXT_FEEDBACK_CRITICAL)).child(t!("chat.wave_rate_limited"))
    });
    Some(if compact {
        div()
            .mt(z(20.))
            .mx(z(16.))
            .flex()
            .flex_col()
            .items_center()
            .child(
                div()
                    .id(("wave-compact", ch.0))
                    .tag(|| "wave-chat".to_owned())
                    .flex()
                    .items_center()
                    .p(z(12.))
                    .rounded(z(32.))
                    .bg(tk(idx::BACKGROUND_BASE_LOWEST))
                    .text_color(tk(idx::TEXT_STRONG))
                    .when(limited, |d| d.opacity(0.6).cursor_not_allowed())
                    .when(!limited, |d| d.hover(|s| s.bg(tk(idx::BACKGROUND_MOD_NORMAL)).cursor_pointer()).on_click(click))
                    .child(sticker(24.))
                    .child(div().mx(z(8.)).text_size(z(16.)).line_height(z(20.)).font_weight(FontWeight::MEDIUM).child(label)),
            )
            .children(error)
            .into_any_element()
    } else {
        div()
            .m(z(20.))
            .w(z(232.))
            .flex()
            .flex_col()
            .items_center()
            .child(div().mb(z(24.)).child(sticker(160.)))
            .child(
                button(("wave-expanded", ch.0), label, BtnKind::Primary)
                    .tag(|| "wave-chat".to_owned())
                    .w_full()
                    .when(pending || limited, |d| d.opacity(0.5))
                    .when(limited, |d| d.cursor_not_allowed())
                    .when(!limited, |d| d.on_click(click)),
            )
            .children(error)
            .into_any_element()
    })
}

pub fn row_button<H: WaveHost>(entity: &Entity<H>, ch: Id, name: gpui::SharedString, plated: bool) -> gpui::AnyElement {
    use phoenix_ui_kit::controls::{BtnKind, button_sm};
    let e = entity.clone();
    div()
        .flex_none()
        .mr(z(5.))
        .child(
            button_sm(("dm-wave", ch.0), t!("chat.wave_short"), if plated { BtnKind::OverlaySecondary } else { BtnKind::Secondary })
                .tag(|| "dm-wave".to_owned())
                .tip(t!("chat.wave_to", username = name))
                .on_click(move |_, _, cx| {
                    cx.stop_propagation();
                    e.update(cx, |a, cx| send_wave(a, ch, true, cx));
                }),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    const ME: Id = Id(1);

    fn friend() -> Peer {
        Peer {
            one_to_one: true,
            bot: false,
            system: false,
            provisional: false,
            relationship: RelationshipKind::Friend,
            ignored: false,
            message_request: false,
            only_system: false,
            plated: false,
        }
    }

    fn msg(author: Id, type_id: u8) -> Message {
        Message { author, type_id, ..Default::default() }
    }

    fn recent_channel(now: i64) -> Id {
        Id(((now - DISCORD_EPOCH_MS - 60_000) as u64) << 22)
    }

    #[test]
    fn chat_shows_until_i_send_anything() {
        let p = friend();
        assert!(chat_shows(&p, &[], true, true, ME));
        assert!(chat_shows(&p, &[msg(ME, FRIEND_REQUEST_ACCEPTED)], true, true, ME));
        assert!(chat_shows(&p, &[msg(Id(2), 0)], true, true, ME));
        assert!(!chat_shows(&p, &[msg(ME, 0)], true, true, ME));
        assert!(!chat_shows(&p, &[], false, true, ME));
        assert!(!chat_shows(&p, &[], true, false, ME));
        let many: Vec<_> = (0..25).map(|_| msg(Id(2), 0)).collect();
        assert!(!chat_shows(&p, &many, true, true, ME));
    }

    #[test]
    fn chat_does_not_require_friendship() {
        let p = Peer { relationship: RelationshipKind::None, ..friend() };
        assert!(chat_shows(&p, &[], true, true, ME));
        for p in [
            Peer { relationship: RelationshipKind::Blocked, ..friend() },
            Peer { bot: true, ..friend() },
            Peer { system: true, ..friend() },
            Peer { provisional: true, ..friend() },
            Peer { message_request: true, ..friend() },
            Peer { one_to_one: false, ..friend() },
        ] {
            assert!(!chat_shows(&p, &[], true, true, ME));
        }
    }

    #[test]
    fn compact_variant_once_peer_spoke() {
        assert!(!peer_has_spoken(&[msg(Id(2), FRIEND_REQUEST_ACCEPTED)], ME));
        assert!(peer_has_spoken(&[msg(Id(2), 0)], ME));
        assert!(!peer_has_spoken(&[msg(ME, 0)], ME));
    }

    #[test]
    fn row_needs_new_empty_friend_dm() {
        let now = 1_800_000_000_000;
        let ch = recent_channel(now);
        let p = friend();
        assert!(row_shows(&p, None, None, ME, ch, now));
        assert!(!row_shows(&p, Some(Id(5)), None, ME, ch, now));
        assert!(row_shows(&p, Some(Id(5)), Some(&[msg(Id(2), FRIEND_REQUEST_ACCEPTED)]), ME, ch, now));
        assert!(!row_shows(&p, Some(Id(5)), Some(&[msg(Id(2), 0)]), ME, ch, now));
        assert!(!row_shows(&p, None, Some(&[msg(ME, 0)]), ME, ch, now));
        assert!(!row_shows(&p, None, None, ME, ch, now + ROW_MAX_AGE_MS));
        assert!(!row_shows(&Peer { relationship: RelationshipKind::None, ..friend() }, None, None, ME, ch, now));
        assert!(!row_shows(&Peer { ignored: true, ..friend() }, None, None, ME, ch, now));
        assert!(!row_shows(&Peer { bot: true, ..friend() }, None, None, ME, ch, now));
    }

    #[test]
    fn only_system_messages_keep_the_wave_like_the_channel_flag() {
        let now = 1_800_000_000_000;
        let ch = recent_channel(now);
        let p = Peer { only_system: true, ..friend() };
        assert!(row_shows(&p, Some(Id(5)), Some(&[msg(Id(2), 0)]), ME, ch, now));
        assert!(!row_shows(&p, None, Some(&[msg(ME, 0)]), ME, ch, now));
        let many: Vec<_> = (0..30).map(|_| msg(Id(2), 0)).collect();
        assert!(chat_shows(&p, &many, true, false, ME));
        assert!(!chat_shows(&p, &many, false, false, ME));
        assert!(!chat_shows(&p, &[msg(ME, 0)], true, true, ME));
    }
}
