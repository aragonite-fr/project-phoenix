use crate::ui::chat::state::ChatActionsHost;
use std::cell::RefCell;

use gpui::{App, Context, InteractiveElement, IntoElement, Stateful};

pub mod escape;
pub mod message;

pub use phoenix_desktop::keymap::{self, *};
pub use phoenix_desktop::shortcuts::*;
use phoenix_desktop::shortcut_nav as nav;

use crate::{
    app::{CONTEXT, PhoenixApp},
    model::Id,
    ui,
};

pub fn bind_keys(cx: &mut App) {
    phoenix_desktop::keymap::bind_quit::<PhoenixApp>(cx);
    phoenix_desktop::keymap::bind_keys(cx, CONTEXT);
}

thread_local! {
    static STATE: RefCell<State> = RefCell::default();
}

#[derive(Default)]
struct State {
    keys: Option<gpui::Subscription>,
    app: Option<gpui::WeakEntity<PhoenixApp>>,
}

fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
    STATE.with(|s| f(&mut s.borrow_mut()))
}

pub fn main_app() -> Option<gpui::Entity<PhoenixApp>> {
    with(|s| s.app.clone())?.upgrade()
}

impl PhoenixApp {
    pub fn open_support(&mut self, window: &mut gpui::Window, cx: &mut Context<Self>) {
        if support_is_joined(self.guilds.iter().map(|g| g.id)) {
            self.go_to_invite(SUPPORT_GUILD, Some(SUPPORT_CHANNEL), cx);
            return;
        }
        self.open_add_server(window, cx);
        ui::add_server::set_step(ui::add_server::Step::Join);
        if let Some(input) = self.nav.invite_input.clone() {
            input.update(cx, |s, cx| {
                s.set_value(SUPPORT_INVITE, window, cx);
                s.focus(window, cx);
            });
            self.preview_invite(cx);
        } else {
            cx.open_url(SUPPORT_INVITE);
        }
        cx.notify();
    }
}

impl phoenix_desktop::shortcut_nav::ShortcutNavHost for PhoenixApp {
    fn nav_channel(&self, id: Id) -> Option<&crate::model::Channel> {
        self.channels.get(&id)
    }

    fn nav_dms(&self) -> &[Id] {
        &self.dms
    }

    fn nav_guild_ids(&self) -> Vec<Id> {
        self.guilds.iter().map(|g| g.id).collect()
    }

    fn nav_folders(&self) -> Vec<Vec<Id>> {
        self.nav.folders.iter().map(|f| f.guilds.clone()).collect()
    }

    fn nav_guild_channels(&self, guild: Id) -> &[Id] {
        self.guild_channels.get(&guild).map_or(&[], Vec::as_slice)
    }

    fn nav_side(&self) -> &phoenix_backend::state::side::SideState {
        &self.side
    }

    fn nav_side_mut(&mut self) -> &mut phoenix_backend::state::side::SideState {
        &mut self.side
    }

    fn nav_rebuild_sidebar(&mut self) {
        self.rebuild_sidebar();
    }

    fn nav_save_prefs(&mut self) {
        self.save_nav_prefs();
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    Back,
    Rail,
    Channels,
    Account,
    Messages,
    Members,
}

fn rail_key(id: u64) -> u64 {
    phoenix_ui_kit::hover::key(("rail-row", id))
}

fn channel_key(id: Id) -> u64 {
    phoenix_ui_kit::hover::key(("chrow", id.0))
}

fn member_key(id: Id) -> u64 {
    phoenix_ui_kit::hover::key(("member", id.0))
}

impl PhoenixApp {
    pub fn sections(&self) -> Vec<Section> {
        let mut v = vec![Section::Back, Section::Rail];
        if self.sel.guild.is_some() && self.sel.channel.is_some() {
            v.push(Section::Channels);
        }
        v.push(Section::Account);
        if self.sel.channel.and_then(|c| self.messages.get(&c)).is_some_and(|m| !m.msgs.is_empty()) {
            v.push(Section::Messages);
        }
        if self.member_ids().next().is_some() {
            v.push(Section::Members);
        }
        v.retain(|s| *s == Section::Messages || self.section_key(*s).is_some_and(phoenix_ui_kit::focus_ring::known));
        v
    }

    fn member_ids(&self) -> impl Iterator<Item = Id> + '_ {
        let g = self.sel.guild.filter(|_| self.view.show_members);
        let listed = g.and_then(|g| self.people.lists.get(&g)).filter(|l| !l.is_empty());
        let from_list = listed.into_iter().flatten().filter_map(|e| match e {
            phoenix_backend::types::presence::ListEntry::Member(m, _) => Some(m.user),
            _ => None,
        });
        let ms = g.filter(|_| listed.is_none()).and_then(|g| self.members.get(&g));
        let from_rows = ms.into_iter().flat_map(move |ms| {
            self.lists.member_rows.iter().filter_map(move |r| match r {
                phoenix_backend::state::lists::MemberRow::Member(i) => ms.get(*i).map(|m| m.user),
                _ => None,
            })
        });
        from_list.chain(from_rows)
    }

    fn section_key(&self, s: Section) -> Option<u64> {
        match s {
            Section::Back => Some(phoenix_ui_kit::focus_ring::BACK_KEY),
            Section::Rail => {
                let selected = rail_key(self.sel.guild.map_or(phoenix_nav_ui::rail::HOME_KEY, |g| g.0));
                Some(if phoenix_ui_kit::focus_ring::known(selected) { selected } else { rail_key(phoenix_nav_ui::rail::HOME_KEY) })
            }
            Section::Channels => self.sel.channel.map(channel_key),
            Section::Account => Some(phoenix_ui_kit::focus_ring::ACCOUNT_KEY),
            Section::Messages => None,
            Section::Members => self.member_ids().next().map(member_key),
        }
    }

    pub fn current_section(&self, window: &gpui::Window) -> Option<Section> {
        if message::focused().is_some() && self.focus.is_focused(window) {
            return Some(Section::Messages);
        }
        let k = phoenix_ui_kit::focus_ring::focused_key(window)?;
        if k == phoenix_ui_kit::focus_ring::BACK_KEY {
            return Some(Section::Back);
        }
        if k == phoenix_ui_kit::focus_ring::ACCOUNT_KEY {
            return Some(Section::Account);
        }
        let mut rail = [phoenix_nav_ui::rail::HOME_KEY, phoenix_nav_ui::rail::FAVORITES_KEY]
            .into_iter()
            .chain(self.guilds.iter().map(|g| g.id.0))
            .chain(self.dms.iter().map(|d| d.0))
            .chain(self.nav.folders.iter().filter_map(|f| f.id).map(|id| id | (1 << 63)));
        if rail.any(|r| rail_key(r) == k) {
            return Some(Section::Rail);
        }
        let chan = self.lists.sidebar_rows.iter().any(|r| match r {
            phoenix_backend::state::lists::SidebarRow::Channel(id) | phoenix_backend::state::lists::SidebarRow::Thread(id) => channel_key(*id) == k,
            _ => false,
        });
        if chan {
            return Some(Section::Channels);
        }
        self.member_ids().any(|u| member_key(u) == k).then_some(Section::Members)
    }

    pub fn jump_section(&mut self, back: bool, window: &mut gpui::Window, cx: &mut Context<Self>) {
        if phoenix_ui_kit::focus_ring::layer_shown() {
            return;
        }
        let secs = self.sections();
        let n = secs.len();
        let at = self.current_section(window).and_then(|c| secs.iter().position(|s| *s == c));
        let next = match at {
            None => 0,
            Some(i) if back => (i + n - 1) % n,
            Some(i) => (i + 1) % n,
        };
        self.focus_section(secs[next], window, cx);
    }

    pub fn focus_section(&mut self, s: Section, window: &mut gpui::Window, cx: &mut Context<Self>) {
        if s == Section::Messages {
            self.focus_last_message(window, cx);
            return;
        }
        message::set_focused(None);
        if let Some(k) = self.section_key(s) {
            phoenix_ui_kit::focus_ring::focus_key(k, window, cx);
        }
        cx.notify();
    }

    pub(crate) fn history_step(&mut self, back: bool, cx: &mut Context<Self>) {
        nav::history_step(self, back, cx);
    }

    fn page(&mut self, up: bool, window: &mut gpui::Window, cx: &mut Context<Self>) {
        let reduced = ui::settings::effects::reduced_motion();
        ui::chat::page_scroll::page(&self.lists.message_list, up, cx.entity_id(), window, reduced);
    }
}

pub fn handlers(app: &PhoenixApp, root: Stateful<gpui::Div>, window: &gpui::Window, cx: &mut Context<PhoenixApp>) -> Stateful<gpui::Div> {
    let handle = window.window_handle();
    let me = cx.entity().downgrade();
    keymap::set_main_window(handle);
    with(|s| s.app = Some(me));
    crate::keybinds::listen(cx);
    crate::keybinds::sync_global(app);
    if let Some(ch) = app.sel.channel {
        keymap::visit(ch);
    }
    if let Some(g) = app.sel.guild {
        keymap::set_last_guild(g);
    }
    if with(|s| s.keys.is_none()) {
        let weak = cx.entity().downgrade();
        let sub = cx.intercept_keystrokes(move |ev, window, cx| {
            if ui::pickers::take_routed() {
                return;
            }
            if is_main_window(window) && ui::context_menu::on_key(&ev.keystroke, window, cx) {
                cx.stop_propagation();
                return;
            }
            let ks = &ev.keystroke;
            if is_main_window(window)
                && ks.key == "c"
                && (ks.modifiers.control || ks.modifiers.platform)
                && !ks.modifiers.shift
                && !ks.modifiers.alt
                && ui::chat::selection::copy(cx)
            {
                cx.stop_propagation();
                return;
            }
            let Some(app) = weak.upgrade() else { return };
            app.update(cx, |app, cx| {
                if app.shortcut_keystroke(&ev.keystroke, window, cx) {
                    cx.stop_propagation();
                }
            });
        });
        with(|s| s.keys = Some(sub));
    }
    use ui::pickers::{EmojiTarget, Tab};
    root.on_action(cx.listener(|a, _: &ToggleHelp, _, cx| {
        a.close_popouts();
        keymap::toggle_help();
        cx.notify();
    }))
    .on_action(cx.listener(|a, _: &PrevChannel, _, cx| nav::step_channel(a, -1, cx)))
    .on_action(cx.listener(|a, _: &NextChannel, _, cx| nav::step_channel(a, 1, cx)))
    .on_action(cx.listener(|a, _: &PrevUnread, _, cx| nav::step_unread(a, -1, false, cx)))
    .on_action(cx.listener(|a, _: &NextUnread, _, cx| nav::step_unread(a, 1, false, cx)))
    .on_action(cx.listener(|a, _: &PrevMention, _, cx| nav::step_unread(a, -1, true, cx)))
    .on_action(cx.listener(|a, _: &NextMention, _, cx| nav::step_unread(a, 1, true, cx)))
    .on_action(cx.listener(|a, _: &PrevGuild, _, cx| nav::step_guild(a, -1, cx)))
    .on_action(cx.listener(|a, _: &NextGuild, _, cx| nav::step_guild(a, 1, cx)))
    .on_action(cx.listener(|a, _: &ToggleLastGuild, _, cx| nav::toggle_last_guild(a, cx)))
    .on_action(cx.listener(|a, _: &HistoryBack, _, cx| a.history_step(true, cx)))
    .on_action(cx.listener(|a, _: &HistoryForward, _, cx| a.history_step(false, cx)))
    .on_action(cx.listener(|a, _: &ToggleInbox, _, cx| a.toggle_inbox(cx)))
    .on_action(cx.listener(|a, _: &TogglePins, _, cx| a.toggle_pins(cx)))
    .on_action(cx.listener(|a, _: &UploadFile, _, cx| {
        if a.sel.channel.is_some() {
            a.prompt_attach(cx)
        }
    }))
    .on_action(cx.listener(|a, _: &FocusSearch, w, cx| ui::search::open(a, w, cx)))
    .on_action(cx.listener(|a, _: &ToggleMute, _, cx| {
        a.vc.mic_muted = !a.vc.mic_muted;
        crate::voice::sync_self_state(a);
        cx.notify();
    }))
    .on_action(cx.listener(|a, _: &ToggleDeafen, _, cx| {
        a.vc.deafened = !a.vc.deafened;
        crate::voice::sync_self_state(a);
        cx.notify();
    }))
    .on_action(cx.listener(|a, _: &ToggleEmoji, w, cx| ui::pickers::toggle(a, Tab::Emoji, EmojiTarget::Composer, w, cx)))
    .on_action(cx.listener(|a, _: &ToggleGif, w, cx| ui::pickers::toggle(a, Tab::Gif, EmojiTarget::Composer, w, cx)))
    .on_action(cx.listener(|a, _: &ToggleSticker, w, cx| ui::pickers::toggle(a, Tab::Sticker, EmojiTarget::Composer, w, cx)))
    .on_action(cx.listener(|a, _: &PageUp, w, cx| a.page(true, w, cx)))
    .on_action(cx.listener(|a, _: &NextSection, w, cx| a.jump_section(false, w, cx)))
    .on_action(cx.listener(|a, _: &PrevSection, w, cx| a.jump_section(true, w, cx)))
    .on_action(cx.listener(|a, _: &PageDown, w, cx| a.page(false, w, cx)))
    .on_action(cx.listener(|a, _: &ChatTop, w, cx| {
        let reduced = ui::settings::effects::reduced_motion();
        ui::chat::page_scroll::to_top(&a.lists.message_list, cx.entity_id(), w, reduced);
    }))
    .on_action(cx.listener(|a, _: &ChatBottom, _, cx| {
        ui::chat::page_scroll::stop();
        a.jump_to_present(cx);
    }))
    .on_action(cx.listener(|a, _: &JumpOldestUnread, _, cx| {
        if let Some((ch, msg)) = a.chat.unread_marker {
            a.jump_to_message(ch, msg, cx);
        }
    }))
    .on_action(cx.listener(|a, _: &MarkServerRead, _, cx| a.mark_server_read_shortcut(cx)))
    .on_action(cx.listener(|a, _: &CreateGuild, w, cx| a.open_join_server(w, cx)))
    .on_action(cx.listener(|a, _: &CreateGroupDm, _, cx| {
        if a.screen == crate::app::Screen::Login {
            crate::ui::login::toggle_token(a, cx);
        } else {
            a.open_group_dm_picker(cx);
        }
    }))
    .on_action(cx.listener(|a, _: &CopyChannelLink, _, cx| nav::copy_channel_link(a, cx)))
    .on_action(cx.listener(|a, _: &MarkInboxRead, _, cx| a.mark_inbox_read(cx)))
    .on_action(cx.listener(|a, _: &CallDm, _, cx| a.call_current_dm(cx)))
    .on_action(cx.listener(|a, _: &JumpToCall, _, cx| a.jump_to_call(cx)))
    .on_action(cx.listener(|a, _: &CreateThread, w, cx| a.create_thread_shortcut(w, cx)))
    .on_action(cx.listener(|a, _: &ZoomIn, _, cx| ui::settings::update_local(a, |p| p.zoom = zoom_step(p.zoom, 1), cx)))
    .on_action(cx.listener(|a, _: &ZoomOut, _, cx| ui::settings::update_local(a, |p| p.zoom = zoom_step(p.zoom, -1), cx)))
    .on_action(cx.listener(|a, _: &ZoomReset, _, cx| ui::settings::update_local(a, |p| p.zoom = ZOOM_DEFAULT, cx)))
    .on_action(cx.listener(|_, _: &ToggleFullscreen, w, _| w.toggle_fullscreen()))
    .on_action(cx.listener(|a, _: &RecordVoiceMessage, _, cx| crate::ui::chat::voice_message::start(a, cx)))
    .on_action(cx.listener(|a, _: &ToggleSoundboard, w, cx| {
        if a.vc.voice_channel.is_some() {
            crate::ui::pickers::soundboard::toggle(a, w, cx);
        }
    }))
    .on_action(cx.listener(|a, _: &GetHelp, w, cx| a.open_support(w, cx)))
    .on_action(cx.listener(|a, _: &QuickSwitcherAlt, w, cx| a.toggle_switcher(w, cx)))
    .on_action(cx.listener(|a, _: &JumpToPresent, w, cx| {
        a.escape_stack(w, cx);
        cx.notify();
    }))
    .on_action(cx.listener(|a, _: &ToggleAllCategories, _, cx| nav::toggle_all_categories(a, cx)))
    .on_action(cx.listener(|a, _: &JumpToVoiceGuild, _, cx| nav::jump_to_voice_guild(a, cx)))
}

pub fn render_help(_app: &PhoenixApp, window: &mut gpui::Window, cx: &mut Context<PhoenixApp>) -> Option<gpui::AnyElement> {
    if !help_open() {
        return None;
    }
    crate::ui::easter::preload();
    if crate::ui::easter::demon_active() {
        return crate::ui::easter::render_demon(window, cx);
    }
    if crate::ui::easter::arrows_animating() {
        window.request_animation_frame();
    }
    let entity = cx.entity().downgrade();
    let close: ui::modal::Action = std::rc::Rc::new(move |_, cx| {
        keymap::close_help();
        let _ = entity.update(cx, |_, cx| cx.notify());
    });
    Some(ui::modal::frame("shortcuts-modal", close, help_card(window, crate::ui::easter::arrows().into_any_element())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[gpui::test]
    fn f6_cycles_the_sections_like_the_client(cx: &mut gpui::TestAppContext) {
        use crate::backend::Backend as _;
        let mock = crate::mock::MockBackend::synchronous();
        let ready = futures::executor::block_on(mock.login(crate::backend::Credentials::Token("x".into()))).unwrap();
        cx.update(|cx| {
            gpui_component::init(cx);
            bind_keys(cx);
            crate::app::bind_keys(cx);
        });
        let backend: std::sync::Arc<dyn crate::backend::Backend> = std::sync::Arc::new(mock);
        let window = cx.add_window(|w, cx| PhoenixApp::new(backend, w, cx));
        window
            .update(cx, |app, _, cx| {
                app.apply_ready(ready, cx);
                let g = app.guilds[0].id;
                app.select_guild(Some(g), cx);
                let first = app.guild_channels[&g].iter().copied().find(|c| app.channels[c].kind == crate::model::ChannelKind::Text).unwrap();
                app.select_channel(first, cx);
            })
            .unwrap();
        let mut vcx = gpui::VisualTestContext::from_window(window.into(), cx);
        vcx.run_until_parked();
        for _ in 0..2 {
            window
                .update(&mut vcx, |a, w, cx| {
                    let f = a.focus.clone();
                    w.focus(&f, cx);
                    cx.notify();
                })
                .unwrap();
            vcx.run_until_parked();
        }
        let secs = window.update(&mut vcx, |a, _, _| a.sections()).unwrap();
        assert_eq!(&secs[..4], &[Section::Back, Section::Rail, Section::Channels, Section::Account]);
        let section = |vcx: &mut gpui::VisualTestContext, k: &str| {
            vcx.simulate_keystrokes(k);
            vcx.run_until_parked();
            window.update(vcx, |a, w, _| a.current_section(w)).unwrap()
        };
        let seen: Vec<_> = (0..secs.len()).map(|_| section(&mut vcx, "f6")).collect();
        assert_eq!(seen, secs.iter().copied().map(Some).collect::<Vec<_>>());
        assert_eq!(section(&mut vcx, "f6"), Some(Section::Back), "F6 wraps to the first section");
        assert_eq!(section(&mut vcx, "shift-f6"), secs.last().copied(), "Shift+F6 wraps backwards");
        assert_eq!(section(&mut vcx, "shift-f6"), Some(secs[secs.len() - 2]));
    }

    fn rooted(cx: &mut gpui::TestAppContext) -> (gpui::Entity<PhoenixApp>, &mut gpui::VisualTestContext) {
        use crate::backend::Backend as _;
        use gpui::AppContext as _;
        let mock = crate::mock::MockBackend::synchronous();
        let ready = futures::executor::block_on(mock.login(crate::backend::Credentials::Token("x".into()))).unwrap();
        cx.update(|cx| {
            gpui_component::init(cx);
            bind_keys(cx);
            crate::app::bind_keys(cx);
        });
        let backend: std::sync::Arc<dyn crate::backend::Backend> = std::sync::Arc::new(mock);
        let slot = std::rc::Rc::new(std::cell::RefCell::new(None));
        let out = slot.clone();
        let (_, vcx) = cx.add_window_view(move |w, cx| {
            let view = cx.new(|cx| PhoenixApp::new(backend, w, cx));
            *out.borrow_mut() = Some(view.clone());
            view.read(cx).focus.clone().focus(w, cx);
            gpui_component::Root::new(view, w, cx)
        });
        let app = slot.borrow_mut().take().unwrap();
        app.update(vcx, |app, cx| {
            app.apply_ready(ready, cx);
            let g = app.guilds[0].id;
            app.select_guild(Some(g), cx);
            let first = app.guild_channels[&g].iter().copied().find(|c| app.channels[c].kind == crate::model::ChannelKind::Text).unwrap();
            app.select_channel(first, cx);
        });
        vcx.run_until_parked();
        (app, vcx)
    }

    fn confirm_deletion(app: &gpui::Entity<PhoenixApp>, vcx: &mut gpui::VisualTestContext) -> (crate::model::Id, crate::model::Id) {
        let target = app.update(vcx, |app, cx| {
            let ch = app.sel.channel.unwrap();
            let id = app.messages[&ch].msgs.last().unwrap().id;
            app.request_delete(ch, id, false, cx);
            (ch, id)
        });
        vcx.run_until_parked();
        target
    }

    fn press(vcx: &mut gpui::VisualTestContext, key: &str) -> Option<u64> {
        vcx.simulate_keystrokes(key);
        vcx.run_until_parked();
        vcx.update(|w, _| phoenix_ui_kit::focus_ring::focused_key(w))
    }

    fn modal_buttons(depth: usize) -> std::collections::HashSet<Option<u64>> {
        ["close", "cancel", "confirm"].iter().map(|k| Some(phoenix_ui_kit::hover::key((format!("modal-{k}").as_str(), depth)))).collect()
    }

    #[gpui::test]
    fn tab_stays_in_the_open_modal(cx: &mut gpui::TestAppContext) {
        let (app, vcx) = rooted(cx);
        confirm_deletion(&app, vcx);
        for key in ["tab", "shift-tab"] {
            let seen: std::collections::HashSet<_> = (0..8).map(|_| press(vcx, key)).collect();
            assert_eq!(seen, modal_buttons(0), "{key}");
        }
    }

    #[gpui::test]
    fn enter_on_cancel_keeps_the_message(cx: &mut gpui::TestAppContext) {
        let (app, vcx) = rooted(cx);
        let (ch, id) = confirm_deletion(&app, vcx);
        let cancel = Some(phoenix_ui_kit::hover::key(("modal-cancel", 0usize)));
        assert!((0..8).any(|_| press(vcx, "tab") == cancel));
        press(vcx, "enter");
        vcx.simulate_event(gpui::KeyUpEvent { keystroke: gpui::Keystroke::parse("enter").unwrap() });
        vcx.run_until_parked();
        app.update(vcx, |app, _| {
            assert!(app.chat.confirm_delete.is_none());
            assert!(app.messages[&ch].msgs.iter().any(|m| m.id == id));
        });
    }

    #[gpui::test]
    fn stacked_modals_keep_tab_in_the_top_one(cx: &mut gpui::TestAppContext) {
        let (app, vcx) = rooted(cx);
        let (ch, id) = confirm_deletion(&app, vcx);
        app.update(vcx, |app, cx| app.request_pin(ch, id, false, cx));
        vcx.run_until_parked();
        let seen: std::collections::HashSet<_> = (0..8).map(|_| press(vcx, "tab")).collect();
        assert_eq!(seen, modal_buttons(1));
    }

    #[gpui::test]
    fn f6_stays_behind_the_confirmation(cx: &mut gpui::TestAppContext) {
        let (app, vcx) = rooted(cx);
        let (ch, id) = confirm_deletion(&app, vcx);
        let inside = press(vcx, "tab");
        for key in ["f6", "f6", "shift-f6"] {
            assert_eq!(press(vcx, key), inside, "{key}");
        }
        app.update(vcx, |app, _| {
            assert!(app.chat.confirm_delete.is_some());
            assert!(app.messages[&ch].msgs.iter().any(|m| m.id == id));
        });
    }

    #[gpui::test]
    fn profiles_page_keeps_tab_in_the_editor(cx: &mut gpui::TestAppContext) {
        let (app, vcx) = rooted(cx);
        app.update_in(vcx, |app, w, cx| {
            app.composer.update(cx, |s, cx| s.focus(w, cx));
            crate::ui::settings::open(app, cx);
            app.settings.as_mut().unwrap().page = phoenix_settings_ui::state::Page::Profiles;
            cx.notify();
        });
        vcx.run_until_parked();
        for key in ["tab", "shift-tab"] {
            let mut seen = Vec::new();
            for _ in 0..8 {
                press(vcx, key);
                let (inside, now) = app.update_in(vcx, |app, w, cx| {
                    assert!(!gpui::Focusable::focus_handle(app.composer.read(cx), cx).is_focused(w), "{key}");
                    (phoenix_ui_kit::focus_ring::button_focused(w, cx), w.focused(cx))
                });
                assert!(inside, "{key}");
                if !seen.contains(&now) {
                    seen.push(now);
                }
            }
            assert!(seen.len() > 1, "{key}");
        }
    }

    #[test]
    fn support_invite_code_parses() {
        assert_eq!(crate::ui::home::data::invite_code(SUPPORT_INVITE).as_deref(), Some("uF3wtckHkN"));
    }

    #[test]
    fn every_listed_key_is_bound() {
        let cx = gpui::TestAppContext::single();
        cx.update(|cx| {
            bind_keys(cx);
            crate::app::bind_keys(cx);
            for s in SHORTCUTS {
                for k in s.keys {
                    let ks = gpui::Keystroke::parse(k).unwrap();
                    let keymap = cx.key_bindings();
                    let keymap = keymap.borrow();
                    assert!(
                        keymap.bindings().any(|b| b.keystrokes().len() == 1 && b.keystrokes()[0].inner().modifiers == ks.modifiers && b.keystrokes()[0].inner().key == ks.key),
                        "{k} not bound"
                    );
                }
            }
        });
    }
}
