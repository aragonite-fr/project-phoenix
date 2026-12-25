use std::cell::RefCell;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use phoenix_backend::backend::EventSink;
use phoenix_model::saved_accounts::SavedAccount;
use phoenix_model::{Id, ImageRef, User};

pub use phoenix_api::offline::active;

pub const ID: u64 = crate::ME.0;

pub const DEV_ENV: &str = "PHX_DEV";

thread_local! {
    static RAW_SINK: RefCell<Option<(EventSink, Arc<AtomicU64>)>> = const { RefCell::new(None) };
}

pub fn enabled_with(built: bool, var: Option<&std::ffi::OsStr>) -> bool {
    built && var.is_some_and(|v| v == "1")
}

pub fn saved_user(acct: &SavedAccount) -> User {
    User {
        id: Id(acct.id),
        name: acct.username.clone().into(),
        display_name: acct.display_name().to_owned().into(),
        avatar: acct.avatar_ref(),
        bot: false,
        verified_bot: false,
        tag: None,
        tag_guild: None,
        nameplate: None,
        name_style: None,
        decoration: None,
        flags: 0,
    }
}

pub fn targets_for(offer: bool, me: u64, demo: bool, parked: Option<u64>, saved: Vec<SavedAccount>) -> Vec<User> {
    if demo {
        return saved.iter().filter(|a| Some(a.id) == parked).map(saved_user).collect();
    }
    let listed = saved.iter().any(|a| a.id == ID);
    let mut out: Vec<_> = saved.iter().filter(|a| a.id != me).map(saved_user).collect();
    if offer && me != ID && !listed {
        out.push(user());
    }
    out
}

fn gate(raw: EventSink, current: Arc<AtomicU64>, generation: u64) -> EventSink {
    Arc::new(move |ev| {
        if current.load(Ordering::SeqCst) == generation {
            raw(ev);
        }
    })
}

pub fn gated(raw: EventSink) -> EventSink {
    let current = Arc::new(AtomicU64::new(0));
    RAW_SINK.with(|s| *s.borrow_mut() = Some((raw.clone(), current.clone())));
    gate(raw, current, 0)
}

pub fn fresh_sink() -> Option<EventSink> {
    let (raw, current) = RAW_SINK.with(|s| s.borrow().clone())?;
    let generation = current.fetch_add(1, Ordering::SeqCst) + 1;
    Some(gate(raw, current, generation))
}

pub fn user() -> User {
    User {
        id: Id(ID),
        name: phoenix_i18n::t!("accounts.demo_name"),
        display_name: phoenix_i18n::t!("accounts.demo_name"),
        avatar: ImageRef::Default(0),
        bot: false,
        verified_bot: false,
        tag: None,
        tag_guild: None,
        nameplate: None,
        name_style: None,
        decoration: None,
        flags: 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    #[test]
    fn a_stale_backend_cannot_feed_events_after_a_switch() {
        let seen = Arc::new(Mutex::new(0usize));
        let s = seen.clone();
        let raw: EventSink = Arc::new(move |_| *s.lock().unwrap() += 1);
        let old = gated(raw);
        old(phoenix_backend::backend::AppEvent::PresenceReset(phoenix_model::Id(1)));
        assert_eq!(*seen.lock().unwrap(), 1);
        let new = fresh_sink().unwrap();
        old(phoenix_backend::backend::AppEvent::PresenceReset(phoenix_model::Id(1)));
        assert_eq!(*seen.lock().unwrap(), 1);
        new(phoenix_backend::backend::AppEvent::PresenceReset(phoenix_model::Id(1)));
        assert_eq!(*seen.lock().unwrap(), 2);
    }

    fn saved(id: u64) -> SavedAccount {
        SavedAccount { id, username: format!("u{id}"), global_name: None, avatar: None }
    }

    #[test]
    fn the_switcher_offers_the_demo_entry_and_only_the_parked_account_from_demo() {
        let real = 400_000_000_000_000_000;
        let other = 500_000_000_000_000_000;
        let list = || vec![saved(real), saved(other)];
        let ids = |v: Vec<User>| v.into_iter().map(|u| u.id.0).collect::<Vec<_>>();
        assert_eq!(ids(targets_for(true, real, false, None, list())), vec![other, ID]);
        assert_eq!(ids(targets_for(false, real, false, None, list())), vec![other]);
        assert_eq!(ids(targets_for(true, ID, true, Some(real), list())), vec![real]);
        assert!(targets_for(true, ID, true, None, list()).is_empty());
    }

    #[test]
    fn the_demo_account_needs_a_dev_build_and_phx_dev() {
        let one = std::ffi::OsStr::new("1");
        assert!(enabled_with(true, Some(one)));
        assert!(!enabled_with(false, Some(one)));
        assert!(!enabled_with(true, None));
        assert!(!enabled_with(true, Some(std::ffi::OsStr::new("0"))));
    }

    #[test]
    fn the_demo_account_never_collides_with_a_real_snowflake() {
        assert_eq!(user().id, crate::ME);
        assert!(phoenix_model::saved_accounts::load().iter().all(|a| a.id != ID));
    }
}
