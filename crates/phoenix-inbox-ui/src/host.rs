use std::rc::Rc;

use gpui::{AnyElement, App, Context, SharedString, Window};
use phoenix_host::AppHost;
use phoenix_model::Id;

use crate::state::{GroupDmPicker, ModDialog};

pub type OnPick = Rc<dyn Fn(usize, &mut Window, &mut App)>;

pub trait InboxHost: AppHost {
    fn moderation(&self) -> Option<ModDialog>;
    fn moderation_mut(&mut self) -> Option<&mut ModDialog>;
    fn confirm_moderation(&mut self, cx: &mut Context<Self>);
    fn close_moderation(&mut self, cx: &mut Context<Self>);
    fn reason_area_value(guild: Id, key: &str, cx: &App) -> Option<String> {
        phoenix_server_pages_ui::area_value(guild, key, cx)
    }
    fn reason_area_field(guild: Id, key: &str, rows: usize, h: f32, cx: &mut Context<Self>) -> gpui::Div;
    #[allow(clippy::too_many_arguments)]
    fn dropdown(id: &'static str, title: SharedString, options: Vec<SharedString>, selected: usize, open: bool, toggle: Rc<dyn Fn(&mut App)>, pick: OnPick, cx: &mut Context<Self>) -> AnyElement {
        phoenix_modals_ui::settings_form::dropdown(id, title, options, selected, open, toggle, pick, cx)
    }
    fn group_dm(&self) -> Option<&GroupDmPicker>;
    fn group_dm_slot(&mut self) -> &mut Option<GroupDmPicker>;
    fn create_group_dm(&mut self, cx: &mut Context<Self>);
    fn friend_ids(&self) -> Vec<Id>;
}
