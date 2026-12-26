use std::time::{Duration, Instant};

use gpui::{AnyElement, Context, Div, SharedString};

use crate::{app::PhoenixApp, model::Id, presence::ProfileRequestState};

pub use phoenix_profile_ui::dm_panel::*;
use phoenix_profile_ui::dm_view::DmProfileHost;

const PROFILE_RETRY_DELAY: Duration = Duration::from_secs(30);
pub(crate) fn ensure_profile(app: &PhoenixApp, uid: Id, cx: &mut Context<PhoenixApp>) {
    if app.people.profiles.contains_key(&uid) {
        return;
    }
    {
        let mut requests = app.people.profile_requests.borrow_mut();
        match requests.get(&uid) {
            Some(ProfileRequestState::Loading) => return,
            Some(ProfileRequestState::Failed(at)) if at.elapsed() < PROFILE_RETRY_DELAY => return,
            _ => {}
        }
        requests.insert(uid, ProfileRequestState::Loading);
    }
    let owner = app.me.id;
    let fut = app.backend.user_profile(uid, None);
    cx.spawn(async move |this, cx| {
        let result = fut.await;
        let failed = result.is_err();
        let _ = this.update(cx, |app, cx| {
            if app.me.id != owner || !matches!(app.people.profile_requests.borrow().get(&uid), Some(ProfileRequestState::Loading)) {
                return;
            }
            match result {
                Ok(profile) => {
                    app.people.profile_requests.borrow_mut().remove(&uid);
                    app.people.profiles.entry(uid).or_insert(profile);
                }
                Err(_) => {
                    app.people.profile_requests.borrow_mut().insert(uid, ProfileRequestState::Failed(Instant::now()));
                }
            }
            cx.notify();
        });
        if failed {
            cx.background_executor().timer(PROFILE_RETRY_DELAY).await;
            let _ = this.update(cx, |app, cx| {
                if app.me.id == owner {
                    cx.notify();
                }
            });
        }
    }).detach();
}

pub(crate) fn retry_profile(app: &mut PhoenixApp, uid: Id, cx: &mut Context<PhoenixApp>) {
    if matches!(app.people.profile_requests.borrow().get(&uid), Some(ProfileRequestState::Loading)) {
        return;
    }
    app.people.profile_requests.borrow_mut().remove(&uid);
    ensure_profile(app, uid, cx);
    cx.notify();
}

pub fn render(app: &PhoenixApp, cx: &mut Context<PhoenixApp>) -> Option<AnyElement> {
    phoenix_profile_ui::dm_view::render(app, cx)
}

pub(crate) fn activity_card(app: &PhoenixApp, a: &crate::presence::Activity, n: usize, bot: bool, uid: Id, sidebar: bool, cx: &mut Context<PhoenixApp>) -> Option<AnyElement> {
    phoenix_profile_ui::dm_view::activity_card(app, a, n, bot, uid, sidebar, cx)
}

impl DmProfileHost for PhoenixApp {
    fn ensure_profile(&self, user: Id, cx: &mut Context<Self>) {
        ensure_profile(self, user, cx)
    }

    fn profile_load_failed(&self, user: Id) -> bool {
        matches!(self.people.profile_requests.borrow().get(&user), Some(ProfileRequestState::Failed(_)))
    }

    fn relationship_kind(&self, user: Id) -> Option<crate::ui::home::data::RelationshipKind> {
        self.nav.relationship(user).map(|r| r.kind)
    }

    fn is_blocked(&self, user: Id) -> bool {
        self.nav.is_blocked(user)
    }

    fn user_ignored(&self, user: Id) -> bool {
        self.nav.is_ignored(user) || crate::actions::user::is_ignored(user)
    }

    fn game_requests_from(&self, user: Id) -> Vec<Id> {
        self.nav.game_requests.iter().filter(|(u, _)| *u == user).map(|(_, a)| *a).collect()
    }

    fn answer_game_request(&mut self, user: Id, app: Id, accept: bool, cx: &mut Context<Self>) {
        let w = if accept {
            crate::actions::guard::GuardedWrite::accept_game_friend(user.0, app.0)
        } else {
            crate::actions::guard::GuardedWrite::remove_game_relationship(user.0, app.0)
        };
        self.blocked_write(w, cx);
    }

    fn panel_fx_clock(&self) -> &phoenix_profile_ui::fx::PlaybackClock {
        &self.profile_fx_clock
    }

    fn dm_banner_buttons(&self, user: Id, cx: &mut Context<Self>) -> Div {
        crate::ui::profile::banner_buttons(self, user, None, 8., cx)
    }

    fn open_activity_link(&mut self, label: SharedString, url: String, window: &mut gpui::Window, cx: &mut Context<Self>) {
        crate::ui::modals::leave_link::click(self, &label, &url, window, cx)
    }

    fn popular_commands(&self, user: Id, cx: &mut Context<Self>) -> Vec<(SharedString, SharedString, SharedString)> {
        let ids = self.people.profiles.get(&user).map(|p| p.popular_commands.clone()).unwrap_or_default();
        if ids.is_empty() {
            return Vec::new();
        }
        phoenix_chat_ui::slash_state::ensure_loaded(self, cx);
        phoenix_chat_ui::slash_state::cached_commands(self, cx)
            .into_iter()
            .filter(|c| c.kind == 1 && !c.nsfw && c.id.parse::<u64>().is_ok_and(|id| ids.contains(&Id(id))) && !top_level_subcommands(&c.raw))
            .map(|c| (c.id.into(), c.name.into(), c.description.into()))
            .collect()
    }

    fn pick_popular_command(&mut self, id: SharedString, window: &mut gpui::Window, cx: &mut Context<Self>) {
        let Some(cmd) = phoenix_chat_ui::slash_state::cached_commands(self, cx).into_iter().find(|c| c.id == id.as_ref()) else { return };
        phoenix_chat_ui::slash_state::fill(self, &cmd, window, cx);
        self.composer.update(cx, |s, cx| s.focus(window, cx));
    }

    fn open_wishlist_item(&mut self, owner: Id, sku: SharedString, cx: &mut Context<Self>) {
        let Ok(id) = sku.parse::<u64>() else {
            self.open_profile_modal_at(owner, phoenix_profile_ui::card::TAB_WISHLIST, cx);
            return;
        };
        let fut = self.backend.storefront_skus(vec![id]);
        cx.spawn(async move |this, cx| {
            let found = fut.await.ok().and_then(|v| v.into_iter().find(|l| l.sku == id));
            let _ = this.update(cx, |a, cx| match found {
                Some(l) => a.open_shop_product(l, cx),
                None => a.open_profile_modal_at(owner, phoenix_profile_ui::card::TAB_WISHLIST, cx),
            });
        })
        .detach();
    }
}

fn top_level_subcommands(raw: &serde_json::Value) -> bool {
    raw.get("options").and_then(serde_json::Value::as_array).is_some_and(|o| o.iter().any(|o| matches!(o.get("type").and_then(serde_json::Value::as_u64), Some(1 | 2))))
}

impl DmPanelHost for PhoenixApp {
    fn group_dm(&self, channel: Id) -> bool {
        self.channels.get(&channel).is_none_or(|c| c.guild.is_none()) && self.nav.extras.get(&channel).is_some_and(|e| e.is_group_dm())
    }

    fn friend_nick(&self, user: Id) -> Option<SharedString> {
        self.nav.relationship(user).and_then(|r| r.nickname.clone())
    }
}
