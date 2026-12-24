use phoenix_backend::backend::{BackendError, ReadyData};
use phoenix_model::{Id, saved_accounts, saved_accounts::SavedAccount};
use phoenix_model::Presence;

const FIRST_ADDED: u64 = 9_000_000;
const PRIMARY: &str = "mock-token";
const EXPIRED: &str = "expired@phoenix.demo";
const OFFLINE: &str = "offline@phoenix.demo";

#[derive(Default)]
pub(crate) struct MockAccounts {
    pub live: bool,
    added: u64,
    seeded: bool,
    switching: Option<u64>,
    entries: Vec<(String, SavedAccount)>,
}

impl MockAccounts {
    pub fn list(&self) -> Vec<SavedAccount> {
        self.entries.iter().map(|(_, a)| a.clone()).collect()
    }

    pub fn forget(&mut self, id: u64) {
        self.entries.retain(|(_, a)| a.id != id);
    }

    pub fn start_switch(&mut self, id: u64) -> Option<BackendError> {
        let Some((key, _)) = self.entries.iter().find(|(_, a)| a.id == id) else {
            return Some(BackendError(phoenix_i18n::t!("accounts.switch_failed").to_string()));
        };
        match key.as_str() {
            EXPIRED => {
                self.forget(id);
                Some(BackendError("Your session is no longer valid. Please log in again.".into()))
            }
            OFFLINE => Some(BackendError::offline(phoenix_i18n::t!("login.network_error"))),
            _ => {
                self.switching = Some(id);
                None
            }
        }
    }

    pub fn enter(&mut self, key: &str, ready: &mut ReadyData) {
        let switch = self.switching.take();
        let known = self.entries.iter().find(|(k, a)| switch.map_or(k == key, |id| a.id == id)).cloned();
        let (key, account) = match known {
            Some(entry) => entry,
            None if !self.live && (!self.seeded || key == PRIMARY) => (
                key.to_owned(),
                SavedAccount { id: ready.me.id.0, username: ready.me.name.to_string(), global_name: Some(ready.me.display_name.to_string()), avatar: None },
            ),
            None => {
                self.added += 1;
                let name = key.split('@').next().unwrap_or(key).to_owned();
                (key.to_owned(), SavedAccount { id: FIRST_ADDED + self.added, username: name.clone(), global_name: Some(name), avatar: None })
            }
        };
        if account.id != ready.me.id.0 {
            ready.me.id = Id(account.id);
            ready.me.name = account.username.clone().into();
            ready.me.display_name = account.display_name().to_owned().into();
            ready.me.avatar = account.avatar_ref();
            ready.users.push(ready.me.clone());
            ready.presences.push((ready.me.id, Presence::Online));
        }
        self.live = true;
        self.seeded = true;
        let mut list = self.list();
        saved_accounts::upsert(&mut list, account.clone());
        let mut entries = std::mem::take(&mut self.entries);
        entries.retain(|(_, a)| a.id != account.id);
        entries.push((key, account));
        self.entries = list.into_iter().filter_map(|a| entries.iter().find(|(_, e)| e.id == a.id).cloned()).collect();
    }
}

#[cfg(test)]
mod tests {
    use phoenix_backend::backend::{Backend, Credentials};

    use crate::MockBackend;

    fn password(login: &str) -> Credentials {
        Credentials::Password { login: login.into(), password: "pw".into(), undelete: false }
    }

    fn run<T>(f: phoenix_backend::backend::BoxFuture<T>) -> Result<T, phoenix_backend::backend::BackendError> {
        futures::executor::block_on(f)
    }

    #[test]
    fn accounts_are_added_switched_and_forgotten() {
        let b = MockBackend::synchronous();
        let first = run(b.login(Credentials::Token("mock-token".into()))).unwrap().me.id;
        let second = run(b.login(password("second@phoenix.demo"))).unwrap().me.id;
        assert_ne!(first, second);
        assert_eq!(b.saved_accounts().iter().map(|a| a.id).collect::<Vec<_>>(), vec![second.0, first.0]);
        assert_eq!(run(b.switch_account(first.0)).unwrap().me.id, first);
        assert_eq!(run(b.switch_account(second.0)).unwrap().me.name.as_ref(), "second");
        run(b.forget_account(first.0)).unwrap();
        assert_eq!(b.saved_accounts().len(), 1);
    }

    #[test]
    fn a_refused_switch_forgets_the_entry_and_an_offline_one_keeps_it() {
        let b = MockBackend::synchronous();
        run(b.login(Credentials::Token("mock-token".into()))).unwrap();
        let expired = run(b.login(password("expired@phoenix.demo"))).unwrap().me.id;
        let offline = run(b.login(password("offline@phoenix.demo"))).unwrap().me.id;
        assert!(run(b.switch_account(offline.0)).err().unwrap().is_offline());
        assert!(run(b.switch_account(expired.0)).is_err());
        let ids: Vec<u64> = b.saved_accounts().iter().map(|a| a.id).collect();
        assert!(ids.contains(&offline.0) && !ids.contains(&expired.0));
    }
}
