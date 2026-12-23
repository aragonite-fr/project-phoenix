use gpui::{AnyElement, Div, Entity, SharedString, div, prelude::*};

use phoenix_backend::types::presence::{Activity, ActivityKind};
use phoenix_host::AppHost;
use phoenix_model::{Channel, Id};
use phoenix_theme::{c, generated::idx, profile_theme, tok, z};

pub const ACTIVITY_TAB: u8 = 0;
pub const PROVISIONAL_ARTICLE: &str = "29667419799063";
const PEEK: f32 = 8.;
const LIFT: f32 = 2.;

pub trait DmPanelHost: AppHost {
    fn group_dm(&self, channel: Id) -> bool;
    fn friend_nick(&self, user: Id) -> Option<SharedString>;
}

pub fn is_group_dm<H: DmPanelHost>(app: &H, channel: Id) -> bool {
    app.group_dm(channel)
}

pub fn friend_nickname<H: DmPanelHost>(app: &H, ch: &Channel) -> Option<SharedString> {
    if ch.guild.is_some() || app.group_dm(ch.id) {
        return None;
    }
    let peer = ch.voice_users.first()?;
    app.friend_nick(*peer).filter(|n| !n.is_empty())
}

pub fn channel_name<H: DmPanelHost>(app: &H, ch: &Channel) -> SharedString {
    friend_nickname(app, ch).unwrap_or_else(|| ch.name.clone())
}

pub fn peer<H: DmPanelHost>(app: &H) -> Option<Id> {
    let ch = app.selected_channel().and_then(|c| app.channel(c))?;
    if ch.guild.is_some() || ch.voice_users.len() != 1 || app.group_dm(ch.id) {
        return None;
    }
    ch.voice_users.first().copied()
}

pub fn provisional_article_url() -> String {
    format!("https://support.discord.com/hc/{}/articles/{PROVISIONAL_ARTICLE}", phoenix_i18n::locale().to_lowercase())
}

pub fn wrapped_lines(bio: &str, room: f32, width: impl Fn(&str) -> f32) -> usize {
    let space = width(" ");
    bio.lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| {
            let (mut rows, mut used) = (1, 0.);
            for w in l.split_whitespace() {
                let ww = width(w);
                let add = if used > 0. { space + ww } else { ww };
                if used > 0. && used + add > room {
                    rows += 1;
                    used = ww;
                } else {
                    used += add;
                }
            }
            rows
        })
        .sum()
}

pub fn hides_profile(blocked: bool, ignored: bool, revealed: bool) -> bool {
    (blocked || ignored) && !revealed
}

pub fn timer_text(secs: i64) -> String {
    let secs = secs.max(0);
    let (h, m, s) = (secs / 3600, secs / 60 % 60, secs % 60);
    if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m}:{s:02}") }
}

pub fn party_text(a: &Activity) -> Option<SharedString> {
    if a.kind != ActivityKind::Playing {
        return None;
    }
    let (n, max) = a.party_size?;
    Some(if max == 0 { phoenix_i18n::t!("activity.party_n", n = n) } else { phoenix_i18n::t!("activity.party_of", n = n, max = max) })
}

pub fn progress(a: &Activity, now_ms: i64) -> Option<(i64, i64, f32)> {
    let (start, end) = (a.start?, a.end?);
    let duration = (end - start).max(0);
    let elapsed = (now_ms - start).clamp(0, duration);
    let frac = if duration > 0 { elapsed as f32 / duration as f32 } else { 0. };
    Some((elapsed / 1000, duration / 1000, frac))
}

pub fn spotify_track_url(a: &Activity) -> Option<String> {
    let id = a.sync_id.as_ref().filter(|_| a.is_spotify())?;
    Some(format!("https://open.spotify.com/track/{id}"))
}

pub fn spotify_can_play(a: &Activity) -> bool {
    a.is_spotify() && a.flags & (16 | 32) != 0
}

pub fn watch_url(a: &Activity) -> Option<SharedString> {
    a.url.clone().filter(|_| a.kind == ActivityKind::Streaming)
}

pub fn button_metadata_path(user: Id, a: &Activity) -> Option<String> {
    let session = a.session_id.as_ref()?;
    let app = a.application_id.as_deref().unwrap_or("0");
    Some(format!("/users/{}/sessions/{session}/activities/{app}/metadata", user.0))
}

pub fn button_url(metadata: &serde_json::Value, index: usize) -> Option<String> {
    let u = metadata.get("button_urls")?.as_array()?.get(index)?.as_str()?;
    let (scheme, rest) = u.split_once("://")?;
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    let valid = !scheme.is_empty() && scheme.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'+' || b == b'-' || b == b'.') && !host.is_empty();
    valid.then(|| u.to_owned())
}

pub fn timer_icon(a: &Activity) -> &'static str {
    if a.is_embedded() {
        return "apps";
    }
    match a.kind {
        ActivityKind::Listening => "music",
        ActivityKind::Watching => "tv",
        _ => "game-controller",
    }
}

pub fn live_activities(acts: &[Activity]) -> Vec<&Activity> {
    let mut out: Vec<&Activity> = Vec::new();
    for a in acts.iter().filter(|a| a.kind != ActivityKind::Custom) {
        let dup = out.iter().any(|b| {
            (a.application_id.is_some() && a.application_id == b.application_id) || (!a.name.is_empty() && a.name == b.name)
        });
        if !dup {
            out.push(a);
        }
    }
    out
}

pub fn overlay_card(id: impl Into<gpui::ElementId>) -> gpui::Stateful<Div> {
    div()
        .id(id)
        .relative()
        .flex()
        .flex_col()
        .flex_none()
        .rounded(z(8.))
        .overflow_hidden()
        .bg(c(tok(idx::USER_PROFILE_OVERLAY_BACKGROUND)))
        .when(profile_theme::is_light(), |d| d.border_1().border_color(c(tok(idx::BORDER_MUTED))))
}

pub fn stack<H: AppHost>(cards: Vec<AnyElement>, uid: Id, e: Entity<H>) -> Option<Div> {
    use phoenix_ui_kit::hover;
    let many = cards.len() > 1;
    let first = cards.into_iter().next()?;
    if !many {
        return Some(div().relative().child(first));
    }
    let hkey = hover::key(("dm-panel-activity-stack", uid.0));
    let ms = phoenix_base::prefs::motion(200).as_millis() as u64;
    let back = phoenix_ui_kit::a11y::named(div().id(("dm-panel-activity-more", uid.0)), gpui::Role::Button, || phoenix_i18n::t!("profile.view_all_activity"))
        .group("dm-panel-activity-more")
        .absolute()
        .left_0()
        .right_0()
        .px(z(8.))
        .overflow_hidden()
        .cursor_pointer()
        .on_click(move |_, _, cx| e.update(cx, |a, cx| a.open_profile_modal_at(uid, ACTIVITY_TAB, cx)))
        .child(
            div()
                .absolute()
                .left(z(8.))
                .right(z(8.))
                .bottom_0()
                .h(z(2. * (PEEK + 2. * LIFT)))
                .rounded(z(8.))
                .bg(c(tok(idx::USER_PROFILE_OVERLAY_BACKGROUND)))
                .when(profile_theme::is_light(), |d| d.border_1().border_color(c(tok(idx::BORDER_MUTED))))
                .group_hover("dm-panel-activity-more", |s| s.bg(c(tok(idx::USER_PROFILE_OVERLAY_BACKGROUND_HOVER)))),
        );
    let back = hover::eased_fade(hkey, ms, hover::EASE_IN_OUT, back, |d, t| d.h(z(PEEK + 2. * LIFT * t)).bottom(z(-PEEK - LIFT * t)));
    let front = div().relative().rounded(z(8.)).shadow(crate::toolbar::shadow_low()).child(first);
    let front = hover::eased_fade(hkey, ms, hover::EASE_IN_OUT, front, |d, t| d.top(z(-LIFT * t)));
    Some(div().relative().pb(z(PEEK)).child(hover::track(div().id(("dm-panel-activity-stack", uid.0)).relative(), hkey).child(back).child(div().id("dm-panel-activity-front").child(front))))
}

pub fn game_request_text(name: &str, game: &str) -> (SharedString, Vec<std::ops::Range<usize>>) {
    let friend = phoenix_i18n::t!("dm_panel.game_friend");
    let body = phoenix_i18n::t!("dm_panel.game_request", name = name.to_string(), friend = friend.to_string(), app = game.to_string());
    let mut bold: Vec<_> = [name, friend.as_ref(), game].iter().filter_map(|n| phoenix_modals_ui::channel_perms::bold_range(&body, n)).collect();
    bold.sort_by_key(|r| r.start);
    bold.dedup_by(|b, a| b.start < a.end);
    (body, bold)
}

pub fn sentence_words(body: &str, bold: &[std::ops::Range<usize>]) -> Vec<(usize, String, bool, bool)> {
    let mut out = Vec::new();
    let mut start = None;
    for (ix, ch) in body.char_indices().chain(std::iter::once((body.len(), ' '))) {
        let cut = ch == ' ' || bold.iter().any(|r| r.end == ix || (r.start == ix && ix > 0));
        if cut && let Some(st) = start.take() {
            let strong = bold.iter().any(|r| r.start <= st && st < r.end);
            out.push((st, body[st..ix].to_string(), strong, ch == ' '));
        }
        if ch != ' ' && start.is_none() {
            start = Some(ix);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn game_request_bolds_the_name_the_label_and_the_game() {
        let (body, bold) = game_request_text("Wumpus", "Ferris Quest");
        assert_eq!(body.as_ref(), "Wumpus sent you a Game Friend request from Ferris Quest.");
        let parts: Vec<&str> = bold.iter().map(|r| &body[r.clone()]).collect();
        assert_eq!(parts, ["Wumpus", "Game Friend", "Ferris Quest"]);
    }

    #[test]
    fn game_request_words_keep_bold_runs_and_glue_the_full_stop() {
        let (body, bold) = game_request_text("Wumpus", "Ferris Quest");
        let words = sentence_words(&body, &bold);
        let strong: Vec<&str> = words.iter().filter(|w| w.2).map(|w| w.1.as_str()).collect();
        assert_eq!(strong, ["Wumpus", "Game", "Friend", "Ferris", "Quest"]);
        let tail: Vec<(&str, bool)> = words.iter().rev().take(2).map(|w| (w.1.as_str(), w.3)).collect();
        assert_eq!(tail, [(".", true), ("Quest", false)]);
    }

    fn act(kind: ActivityKind, name: &str, app: Option<&str>) -> Activity {
        Activity {
            kind,
            name: name.to_string().into(),
            details: None,
            state: None,
            emoji: None,
            url: None,
            display_type: None,
            image: None,
            start: None,
            application_id: app.map(|a| a.to_string().into()),
            party: None,
            platform: None,
            flags: 0,
            ..Default::default()
        }
    }

    #[test]
    fn full_bio_link_needs_more_than_three_wrapped_lines() {
        let w = |s: &str| s.chars().count() as f32 * 10.;
        assert_eq!(wrapped_lines("Il y'a des hauts et des bas.", 268., w), 2);
        assert_eq!(wrapped_lines("a\nb\n\nc", 268., w), 3);
        assert_eq!(wrapped_lines("a\nb\nc\nd", 268., w), 4);
        assert_eq!(wrapped_lines(&"mot ".repeat(30), 100., w), 15);
    }

    #[test]
    fn the_timer_reads_like_the_client() {
        assert_eq!(timer_text(5), "0:05");
        assert_eq!(timer_text(754), "12:34");
        assert_eq!(timer_text(3600 + 2 * 60 + 3), "1:02:03");
        assert_eq!(timer_text(-4), "0:00");
    }

    #[test]
    fn blocked_and_ignored_profiles_stay_hidden_until_revealed() {
        assert!(hides_profile(true, false, false));
        assert!(hides_profile(false, true, false));
        assert!(!hides_profile(true, false, true));
        assert!(!hides_profile(false, false, false));
    }

    #[test]
    fn live_cards_skip_custom_status_and_duplicates() {
        let acts = vec![
            act(ActivityKind::Custom, "Custom Status", None),
            act(ActivityKind::Playing, "Game", Some("1")),
            act(ActivityKind::Playing, "Game again", Some("1")),
            act(ActivityKind::Listening, "Spotify", None),
            act(ActivityKind::Listening, "Spotify", None),
        ];
        let live = live_activities(&acts);
        assert_eq!(live.iter().map(|a| a.name.as_ref()).collect::<Vec<_>>(), ["Game", "Spotify"]);
    }

    #[test]
    fn party_size_follows_the_client_format() {
        let mut a = act(ActivityKind::Playing, "Game", None);
        assert_eq!(party_text(&a), None);
        a.party_size = Some((2, 4));
        assert_eq!(party_text(&a).as_deref(), Some("(2 of 4)"));
        a.party_size = Some((3, 0));
        assert_eq!(party_text(&a).as_deref(), Some("(3)"));
        a.kind = ActivityKind::Listening;
        assert_eq!(party_text(&a), None);
    }

    #[test]
    fn progress_needs_both_timestamps_and_clamps() {
        let mut a = act(ActivityKind::Listening, "Spotify", None);
        a.start = Some(10_000);
        assert_eq!(progress(&a, 20_000), None);
        a.end = Some(110_000);
        assert_eq!(progress(&a, 60_000), Some((50, 100, 0.5)));
        assert_eq!(progress(&a, 500_000), Some((100, 100, 1.)));
        assert_eq!(progress(&a, 0), Some((0, 100, 0.)));
    }

    #[test]
    fn spotify_and_custom_button_links() {
        let mut a = act(ActivityKind::Listening, "Spotify", None);
        a.sync_id = Some("abc".into());
        assert_eq!(spotify_track_url(&a).as_deref(), Some("https://open.spotify.com/track/abc"));
        assert!(!spotify_can_play(&a));
        a.flags = 32;
        assert!(spotify_can_play(&a));
        assert_eq!(button_metadata_path(Id(7), &a), None);
        a.session_id = Some("s1".into());
        assert_eq!(button_metadata_path(Id(7), &a).as_deref(), Some("/users/7/sessions/s1/activities/0/metadata"));
        let meta = serde_json::json!({"button_urls": ["https://example.com/a", "nope"]});
        assert_eq!(button_url(&meta, 0).as_deref(), Some("https://example.com/a"));
        assert_eq!(button_url(&meta, 1), None);
        assert_eq!(button_url(&meta, 2), None);
    }
}
