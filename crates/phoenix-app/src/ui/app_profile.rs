pub use phoenix_profile_ui::app_directory::*;

use crate::app::PhoenixApp;

impl AppProfileHost for PhoenixApp {
    fn app_profile_stub(&mut self, what: &str, cx: &mut gpui::Context<Self>) {
        PhoenixApp::stub(self, what, cx)
    }

    fn app_profile_install(&mut self, app_id: u64, window: &mut gpui::Window, cx: &mut gpui::Context<Self>) {
        crate::ui::modals::app_install::start(self, app_id, window, cx);
    }
}
