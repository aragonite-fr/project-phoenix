use std::cell::RefCell;

use gpui::{App, KeyBinding, actions};
use phoenix_model::Id;

use crate::host::DesktopHost;
use crate::shortcuts::{History, QUIT_KEY, platform_keys};

actions!(
    phoenix_shortcuts,
    [
        ToggleHelp,
        PrevChannel,
        NextChannel,
        PrevUnread,
        NextUnread,
        PrevMention,
        NextMention,
        PrevGuild,
        NextGuild,
        ToggleLastGuild,
        HistoryBack,
        HistoryForward,
        ToggleInbox,
        TogglePins,
        UploadFile,
        FocusSearch,
        ToggleMute,
        ToggleDeafen,
        ToggleEmoji,
        ToggleGif,
        ToggleSticker,
        PageUp,
        PageDown,
        ChatTop,
        ChatBottom,
        JumpOldestUnread,
        MarkServerRead,
        CreateGuild,
        CreateGroupDm,
        CopyChannelLink,
        GetHelp,
        MarkInboxRead,
        CallDm,
        JumpToCall,
        CreateThread,
        RecordVoiceMessage,
        ToggleSoundboard,
        ZoomIn,
        ZoomOut,
        ZoomReset,
        ToggleFullscreen,
        QuickSwitcherAlt,
        JumpToPresent,
        ToggleAllCategories,
        JumpToVoiceGuild,
        NextSection,
        PrevSection,
        FocusNext,
        FocusPrev,
        Quit,
    ]
);

const COMPOSER: Option<&str> = Some("Composer > Input");

pub fn bind_keys(cx: &mut App, context: &'static str) {
    let ctx = Some(context);
    cx.bind_keys([
        KeyBinding::new(QUIT_KEY, Quit, None),
        KeyBinding::new(platform_keys("ctrl-/"), ToggleHelp, ctx),
        KeyBinding::new(platform_keys("ctrl-shift-/"), ToggleHelp, ctx),
        KeyBinding::new("alt-up", PrevChannel, ctx),
        KeyBinding::new("alt-down", NextChannel, ctx),
        KeyBinding::new("alt-shift-up", PrevUnread, ctx),
        KeyBinding::new("alt-shift-down", NextUnread, ctx),
        KeyBinding::new(platform_keys("ctrl-shift-alt-up"), PrevMention, ctx),
        KeyBinding::new(platform_keys("ctrl-shift-alt-down"), NextMention, ctx),
        KeyBinding::new(platform_keys("ctrl-alt-up"), PrevGuild, ctx),
        KeyBinding::new(platform_keys("ctrl-shift-["), PrevGuild, ctx),
        KeyBinding::new(platform_keys("ctrl-shift-tab"), PrevGuild, ctx),
        KeyBinding::new(platform_keys("ctrl-alt-down"), NextGuild, ctx),
        KeyBinding::new(platform_keys("ctrl-shift-]"), NextGuild, ctx),
        KeyBinding::new(platform_keys("ctrl-tab"), NextGuild, ctx),
        KeyBinding::new(platform_keys("ctrl-alt-right"), ToggleLastGuild, ctx),
        KeyBinding::new("alt-left", HistoryBack, ctx),
        KeyBinding::new("alt-right", HistoryForward, ctx),
        KeyBinding::new(platform_keys("ctrl-i"), ToggleInbox, ctx),
        KeyBinding::new(platform_keys("ctrl-p"), TogglePins, ctx),
        KeyBinding::new(platform_keys("ctrl-shift-u"), UploadFile, ctx),
        KeyBinding::new(platform_keys("ctrl-f"), FocusSearch, ctx),
        KeyBinding::new(platform_keys("ctrl-shift-f"), FocusSearch, ctx),
        KeyBinding::new(platform_keys("ctrl-shift-m"), ToggleMute, ctx),
        KeyBinding::new(platform_keys("ctrl-shift-d"), ToggleDeafen, ctx),
        KeyBinding::new(platform_keys("ctrl-e"), ToggleEmoji, ctx),
        KeyBinding::new(platform_keys("ctrl-g"), ToggleGif, ctx),
        KeyBinding::new(platform_keys("ctrl-s"), ToggleSticker, ctx),
        KeyBinding::new("pageup", PageUp, COMPOSER),
        KeyBinding::new("pagedown", PageDown, COMPOSER),
        KeyBinding::new("shift-pageup", JumpOldestUnread, COMPOSER),
        KeyBinding::new("shift-pagedown", JumpToPresent, COMPOSER),
        KeyBinding::new("pageup", PageUp, ctx),
        KeyBinding::new("tab", FocusNext, ctx),
        KeyBinding::new("shift-tab", FocusPrev, ctx),
        KeyBinding::new("f6", NextSection, ctx),
        KeyBinding::new("shift-f6", PrevSection, ctx),
        KeyBinding::new("pagedown", PageDown, ctx),
        KeyBinding::new(platform_keys("ctrl-home"), ChatTop, ctx),
        KeyBinding::new(platform_keys("ctrl-end"), ChatBottom, ctx),
        KeyBinding::new("shift-pageup", JumpOldestUnread, ctx),
        KeyBinding::new("shift-escape", MarkServerRead, ctx),
        KeyBinding::new(platform_keys("ctrl-shift-n"), CreateGuild, ctx),
        KeyBinding::new(platform_keys("ctrl-shift-t"), CreateGroupDm, ctx),
        KeyBinding::new(platform_keys("ctrl-shift-l"), CopyChannelLink, ctx),
        KeyBinding::new(platform_keys("ctrl-shift-h"), GetHelp, ctx),
        KeyBinding::new("f1", GetHelp, ctx),
        KeyBinding::new(platform_keys("ctrl-shift-e"), MarkInboxRead, ctx),
        KeyBinding::new(platform_keys("ctrl-'"), CallDm, ctx),
        KeyBinding::new(platform_keys("ctrl-shift-'"), CallDm, ctx),
        KeyBinding::new(platform_keys("ctrl-shift-alt-v"), JumpToCall, ctx),
        KeyBinding::new(platform_keys("ctrl-shift-alt-n"), CreateThread, ctx),
        KeyBinding::new("alt-r", RecordVoiceMessage, ctx),
        KeyBinding::new(platform_keys("ctrl-shift-b"), ToggleSoundboard, ctx),
        KeyBinding::new(platform_keys("ctrl-="), ZoomIn, ctx),
        KeyBinding::new(platform_keys("ctrl-+"), ZoomIn, ctx),
        KeyBinding::new(platform_keys("ctrl-shift-="), ZoomIn, ctx),
        KeyBinding::new(platform_keys("ctrl-shift-+"), ZoomIn, ctx),
        KeyBinding::new(platform_keys("ctrl--"), ZoomOut, ctx),
        KeyBinding::new(platform_keys("ctrl-shift--"), ZoomOut, ctx),
        KeyBinding::new(platform_keys("ctrl-0"), ZoomReset, ctx),
        KeyBinding::new(platform_keys("ctrl-shift-0"), ZoomReset, ctx),
        KeyBinding::new(platform_keys("ctrl-à"), ZoomReset, ctx),
        KeyBinding::new("f11", ToggleFullscreen, ctx),
        KeyBinding::new(platform_keys("ctrl-t"), QuickSwitcherAlt, ctx),
        KeyBinding::new("shift-pagedown", JumpToPresent, ctx),
        KeyBinding::new(platform_keys("ctrl-shift-a"), ToggleAllCategories, ctx),
        KeyBinding::new(platform_keys("ctrl-alt-left"), JumpToVoiceGuild, ctx),
    ]);
}

pub fn bind_quit<H: DesktopHost>(cx: &mut App) {
    cx.on_action(|_: &Quit, cx| H::quit(cx));
}

#[derive(Default)]
struct State {
    help_open: bool,
    window: Option<gpui::AnyWindowHandle>,
    history: History,
    last_guild: Option<Id>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::default();
}

fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
    STATE.with(|s| f(&mut s.borrow_mut()))
}

pub fn set_main_window(handle: gpui::AnyWindowHandle) {
    with(|s| s.window = Some(handle));
}

pub fn is_main_window(window: &gpui::Window) -> bool {
    with(|s| s.window) == Some(window.window_handle())
}

pub fn open_help() {
    with(|s| s.help_open = true);
}

pub fn close_help() {
    with(|s| s.help_open = false);
}

pub fn toggle_help() {
    with(|s| s.help_open = !s.help_open);
}

pub fn help_open() -> bool {
    with(|s| s.help_open)
}

pub fn on_escape() -> bool {
    with(|s| std::mem::take(&mut s.help_open))
}

pub fn visit(channel: Id) {
    with(|s| s.history.visit(channel));
}

pub fn history_step(back: bool) -> Option<Id> {
    with(|s| if back { s.history.back() } else { s.history.forward() })
}

pub fn history_can(back: bool) -> bool {
    with(|s| if back { !s.history.past.is_empty() } else { !s.history.future.is_empty() })
}

pub fn last_guild() -> Option<Id> {
    with(|s| s.last_guild)
}

pub fn set_last_guild(guild: Id) {
    with(|s| s.last_guild = Some(guild));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bound(cx: &App, k: &'static str) -> String {
        let ks = gpui::Keystroke::parse(k).unwrap();
        let keymap = cx.key_bindings();
        let keymap = keymap.borrow();
        let hit = keymap.bindings().find(|b| b.keystrokes().len() == 1 && b.keystrokes()[0].inner().modifiers == ks.modifiers && b.keystrokes()[0].inner().key == ks.key);
        hit.unwrap_or_else(|| panic!("{k} not bound")).action().name().to_string()
    }

    #[test]
    fn zoom_shortcuts_match_the_client() {
        let cx = gpui::TestAppContext::single();
        cx.update(|cx| {
            bind_keys(cx, "PhoenixApp");
            for (k, name) in [("ctrl-=", "ZoomIn"), ("ctrl-+", "ZoomIn"), ("ctrl--", "ZoomOut"), ("ctrl-0", "ZoomReset")] {
                let hit = bound(cx, k);
                assert!(hit.ends_with(name), "{k} -> {hit}");
            }
        });
    }

    #[test]
    fn client_only_binds_are_wired() {
        let cx = gpui::TestAppContext::single();
        cx.update(|cx| {
            bind_keys(cx, "PhoenixApp");
            for (k, name) in [
                ("ctrl-t", "QuickSwitcherAlt"),
                ("shift-pagedown", "JumpToPresent"),
                ("ctrl-shift-a", "ToggleAllCategories"),
                ("ctrl-alt-left", "JumpToVoiceGuild"),
                ("ctrl-shift-tab", "PrevGuild"),
                ("ctrl-tab", "NextGuild"),
                ("f1", "GetHelp"),
            ] {
                let hit = bound(cx, k);
                assert!(hit.ends_with(name), "{k} -> {hit}");
            }
        });
    }
}
