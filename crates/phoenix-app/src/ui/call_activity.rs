use crate::app::PhoenixApp;
use crate::model::Id;
use gpui::Context;
pub use phoenix_voice_ui::activity::*;
pub use phoenix_voice_ui::activity_view::*;

impl ActivityHost for PhoenixApp {
    fn join_activity(&mut self, application: Id, cx: &mut Context<Self>) {
        self.activity_join(application, cx);
    }
}
