use gpui::{Context, Window};
pub use phoenix_home_ui::add_server::*;

use crate::{app::PhoenixApp, model::Id};

impl AddServerHost for PhoenixApp {
    fn record_guild_creation(&mut self, guild: Id, cx: &mut Context<Self>) {
        crate::ui::chat::welcome::record_creation(self, guild);
        CREATED.set(Some(guild));
        if self.guilds.iter().any(|g| g.id == guild) {
            open_created(self, guild, cx);
        }
    }
}

thread_local! {
    static CREATED: std::cell::Cell<Option<Id>> = const { std::cell::Cell::new(None) };
}

pub(crate) fn open_created(app: &mut PhoenixApp, guild: Id, cx: &mut Context<PhoenixApp>) {
    if CREATED.get() == Some(guild) {
        CREATED.set(None);
        app.select_guild(Some(guild), cx);
    }
}

impl PhoenixApp {
    pub fn open_add_server(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        open(self, window, cx);
    }
}
