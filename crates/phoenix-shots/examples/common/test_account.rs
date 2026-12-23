use phoenix_app::discord_backend::store::{Secret, TokenStore};
use phoenix_shots::{TOKEN_ENV, read_token, token_path};

pub struct LoadOnlyStore;

impl TokenStore for LoadOnlyStore {
    fn load(&self) -> Result<Option<Secret>, String> {
        let path = token_path().ok_or_else(|| format!("set {TOKEN_ENV}"))?;
        read_token(&path).map(|token| Some(Secret::new(token)))
    }

    fn save(&self, _: &Secret) -> Result<(), String> {
        Ok(())
    }

    fn clear(&self) -> Result<(), String> {
        Ok(())
    }
}
