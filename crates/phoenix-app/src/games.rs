use std::collections::BTreeSet;

use gpui::Context;
pub use phoenix_desktop::games::{GameHost, watch};

use crate::app::PhoenixApp;
use crate::ui::settings::Page;

impl GameHost for PhoenixApp {
    fn registered_games(&self) -> &BTreeSet<String> {
        &self.prefs.local.registered_games
    }

    fn games_scanned(&mut self, running: Option<Result<Vec<String>, ()>>, game: Option<String>, cx: &mut Context<Self>) {
        self.backend.set_game(game);
        let Some(running) = running else { return };
        let Some(s) = self.settings.as_mut().filter(|s| s.page == Page::RegisteredGames && !s.game_picker_open && !s.scanning_games) else { return };
        if s.running_game_apps.as_ref() != Some(&running) {
            s.running_game_apps = Some(running);
            cx.notify();
        }
    }
}
