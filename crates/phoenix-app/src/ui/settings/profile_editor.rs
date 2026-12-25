use gpui::{AnyElement, Context, Div, FontWeight, ParentElement, SharedString, Styled, Window, div};

use super::Page;
use crate::{
    app::PhoenixApp,
    model::Id,
    theme::z,
};

type Cx<'a> = Context<'a, PhoenixApp>;

pub use phoenix_settings_ui::editor::EditorState;
pub use phoenix_profile_ui::editor_view::EditorHost;

pub use phoenix_profile_ui::editor_flow::{EditorFlowHost, open_modal, open_scoped};
use phoenix_profile_ui::editor_flow as flow;

pub fn on_escape(s: &mut super::SettingsState) -> bool {
    flow::on_escape::<PhoenixApp>(s)
}

impl EditorFlowHost for PhoenixApp {
    fn set_my_display_name(&mut self, name: SharedString) {
        self.me.display_name = name;
    }
    fn set_settings(&mut self, settings: super::SettingsState) {
        self.settings = Some(settings);
    }
    fn put_profile_widgets(&mut self, write: crate::actions::guard::GuardedWrite, cx: &mut Cx) {
        self.blocked_write(write, cx);
    }
}

impl EditorHost for PhoenixApp {
    fn open_editor_menu(&mut self, banner: bool, pos: gpui::Point<gpui::Pixels>, window: &mut gpui::Window) {
        let target = if banner { crate::ui::extra_menus::Target::BannerEdit } else { crate::ui::extra_menus::Target::AvatarEdit };
        crate::ui::extra_menus::open(target, pos, window);
    }
    fn editor(&self) -> Option<&EditorState> {
        self.settings.as_ref()?.profile.as_ref()
    }
    fn editor_mut(&mut self) -> Option<&mut EditorState> {
        flow::ed(self)
    }
    fn editor_init(&mut self, cx: &mut Cx) {
        let orig = flow::original(self, None);
        if let Some(s) = self.settings.as_mut()
            && s.profile.is_none()
        {
            let mut e = EditorState::new(None);
            e.original = orig;
            s.profile = Some(e);
        }
        flow::fetch(self, cx);
        cx.notify();
    }
    fn editor_switch_scope(&mut self, scope: Option<Id>, cx: &mut Cx) {
        flow::switch_scope(self, scope, cx)
    }
    fn editor_reset(&mut self, cx: &mut Cx) {
        flow::reset(self, cx)
    }
    fn editor_save(&mut self, cx: &mut Cx) {
        flow::save(self, cx)
    }
    fn editor_name_text(&self, text: SharedString, size: f32) -> AnyElement {
        crate::fonts::name_text(text, Some(&self.me), size)
    }
    fn open_collectibles(&mut self, kind: super::collectibles::Kind, cx: &mut Cx) {
        phoenix_profile_ui::collectible_picker::open(self, kind, cx)
    }
    fn editor_collectible_picker(&self, cx: &mut Cx) -> Option<AnyElement> {
        let e = self.editor()?;
        phoenix_profile_ui::collectible_picker::render(self, e, cx)
    }
    fn editor_widget_add(&self, viewport_h: f32, cx: &mut Cx) -> Option<AnyElement> {
        let e = self.editor()?;
        super::widget_add::modal(taken_kinds(self, e, cx), viewport_h, super::widget_add::add_draft, cx)
    }
    fn editor_game_drafts(&self, strong: gpui::Hsla, muted: gpui::Hsla, card: gpui::Hsla, cx: &mut Cx) -> Vec<Div> {
        let Some(e) = self.editor() else { return Vec::new() };
        super::game_draft::render(self, &e.game_drafts, &super::game_draft::Colors { strong, muted, card }, cx)
    }
    fn editor_effect(&self, c: &super::collectibles::Collectible, w: f32, cx: &mut Cx) -> Option<AnyElement> {
        crate::ui::profile_fx::effect(self, c, w, cx)
    }
    fn editor_roles(&self, scope: Option<Id>, cx: &mut Cx) -> Option<Div> {
        crate::ui::profile::roles_section(self, scope, self.me.id, cx)
    }
    fn editor_status(&self, scope: Option<Id>, themed: bool, cx: &mut Cx) -> Option<AnyElement> {
        let me = self.me.id;
        crate::ui::profile_toolbar::status(self, me, scope, crate::ui::profile_toolbar::Layout::Modal, themed, crate::ui::profile::info(self, me, scope).custom, cx)
    }
    fn editor_current_activity(&self, scope: Option<Id>, col: crate::ui::profile_voice::Colors, cx: &mut Cx) -> Option<Div> {
        current_activity(self, scope, col, cx)
    }
    fn close_settings(&mut self) {
        self.settings = None;
    }
    fn close_profile_page(&mut self) {
        if let Some(s) = self.settings.as_mut() {
            s.profile = None;
            s.page = Page::MyAccount;
        }
    }
    fn unsaved_block() -> bool {
        crate::ui::unsaved::block()
    }
}

fn taken_kinds(app: &PhoenixApp, e: &EditorState, cx: &mut Cx) -> Vec<&'static str> {
    let board = crate::ui::profile_board::get(app, app.me.id, cx);
    e.game_drafts.iter().map(|d| d.kind).chain(board.games.iter().filter(|g| !g.games.is_empty()).map(|g| super::game_draft::kind_str(g.kind))).collect()
}

fn current_activity(app: &PhoenixApp, scope: Option<Id>, col: crate::ui::profile_voice::Colors, cx: &mut Cx) -> Option<Div> {
    let me = app.me.id;
    let i = crate::ui::profile::info(app, me, scope);
    let offline = matches!(i.presence, crate::model::Presence::Offline);
    if offline {
        return None;
    }
    let mut cards: Vec<AnyElement> = i.acts.iter().filter_map(|a| crate::ui::profile::activity_block(a, true, false)).collect();
    let entity = cx.entity();
    match crate::ui::voice_row::stream_activity_card(app, me, entity.clone(), cx) {
        Some(card) => cards.push(card),
        None => cards.extend(crate::ui::profile_voice::card(app, me, col, entity)),
    }
    (!cards.is_empty()).then(|| {
        div()
            .flex()
            .flex_col()
            .gap(z(8.))
            .child(div().text_size(z(12.)).line_height(z(16.)).font_weight(FontWeight::MEDIUM).text_color(col.subtle).child(crate::t!("profile.current_activity")))
            .children(cards)
    })
}

pub fn render(app: &PhoenixApp, window: &mut Window, cx: &mut Cx) -> AnyElement {
    phoenix_profile_ui::editor_view::render(app, window, cx)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{backend::{Backend, Credentials}, mock::MockBackend};

    fn banner(app: &PhoenixApp) -> Option<SharedString> {
        app.editor().and_then(|e| e.profile.as_ref()).and_then(|p| p.banner.clone())
    }

    #[gpui::test]
    fn the_editor_shows_the_saved_banner(cx: &mut gpui::TestAppContext) {
        let mock = MockBackend::synchronous();
        let ready = futures::executor::block_on(mock.login(Credentials::Token("test".into()))).unwrap();
        cx.update(gpui_component::init);
        let window = cx.add_window(|w, cx| PhoenixApp::new(std::sync::Arc::new(mock), w, cx));
        let path = std::env::temp_dir().join(format!("phx-banner-{}.png", std::process::id()));
        std::fs::write(&path, b"abc").unwrap();
        window.update(cx, |app, _, cx| {
            app.apply_ready(ready, cx);
            open_modal(app, None, 0, cx);
        }).unwrap();
        cx.run_until_parked();
        window.update(cx, |app, _, cx| {
            assert!(banner(app).is_some());
            app.editor_mut().unwrap().banner = Some(path.clone());
            app.editor_save(cx);
        }).unwrap();
        cx.run_until_parked();
        window.update(cx, |app, _, cx| {
            assert_eq!(banner(app).as_deref(), Some("data:image/png;base64,YWJj"));
            app.editor_mut().unwrap().banner_cleared = true;
            app.editor_save(cx);
        }).unwrap();
        cx.run_until_parked();
        window.update(cx, |app, _, _| assert_eq!(banner(app), None)).unwrap();
        let _ = std::fs::remove_file(path);
    }
}
