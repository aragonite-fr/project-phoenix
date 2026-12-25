use std::sync::atomic::{AtomicBool, Ordering};

use phoenix_backend::backend::BoxFuture;
use gpui::{Context, Window};
use phoenix_model::Id;

use crate::shortcut_nav::ShortcutNavHost;

static QUITTING: AtomicBool = AtomicBool::new(false);

pub fn quitting() -> bool {
    QUITTING.load(Ordering::SeqCst)
}

pub fn reset_quitting() {
    QUITTING.store(false, Ordering::SeqCst);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Captcha,
    JoinScreen,
    Fullscreen,
    Viewer,
    VoiceMessage,
    ConfirmPrompt,
    ServerDelete,
    ServerModal,
    UnsavedGuard,
    ActionModal,
    ServerPages,
    ParityModal,
    Events,
    ForumGuidelines,
    Overlay,
    ShortcutHelp,
    Boost,
    EmojiPopout,
    TagPopout,
    PeopleOverlays,
    ChatMenus,
    UserMenu,
    GuildMenu,
    HeaderPopouts,
    Launcher,
    Switcher,
    ModView,
    ThreadForm,
    Search,
    Edit,
    Editing,
    Reply,
}

const MEDIA: &[Step] = &[Step::Fullscreen, Step::Viewer];
const MODALS: &[Step] = &[
    Step::VoiceMessage,
    Step::ConfirmPrompt,
    Step::ServerDelete,
    Step::ServerModal,
    Step::UnsavedGuard,
    Step::ActionModal,
    Step::ServerPages,
    Step::ParityModal,
    Step::Events,
    Step::ForumGuidelines,
    Step::Overlay,
    Step::ShortcutHelp,
    Step::Boost,
];
const POPOUTS: &[Step] = &[
    Step::EmojiPopout,
    Step::TagPopout,
    Step::PeopleOverlays,
    Step::ChatMenus,
    Step::UserMenu,
    Step::GuildMenu,
    Step::HeaderPopouts,
    Step::Launcher,
];
const CHAT: &[Step] = &[Step::Switcher, Step::ModView, Step::ThreadForm, Step::Search, Step::Edit, Step::Editing, Step::Reply];

pub trait EscapeHost: ShortcutNavHost {
    fn escape(&mut self, step: Step, window: &mut Window, cx: &mut Context<Self>) -> bool;
    fn settings_open(&self) -> bool;
    fn settings_escape(&mut self, cx: &mut Context<Self>);
    fn side_thread(&self) -> Option<Id>;
    fn clear_new_messages(&mut self);
    fn clear_unread(&mut self, channel: Id);
    fn mark_channel_read(&mut self, cx: &mut Context<Self>);
    fn mark_thread_read(&mut self, thread: Id, cx: &mut Context<Self>);
    fn mark_guild_read(&mut self, guild: Id, cx: &mut Context<Self>);
    fn is_detached(&self) -> bool;
    fn close_side_thread(&mut self, window: &mut Window, cx: &mut Context<Self>);
    fn return_to_present(&mut self, cx: &mut Context<Self>);
}

fn run<H: EscapeHost>(app: &mut H, steps: &[Step], window: &mut Window, cx: &mut Context<H>) -> bool {
    steps.iter().any(|s| app.escape(*s, window, cx))
}

pub fn escape_stack<H: EscapeHost>(app: &mut H, window: &mut Window, cx: &mut Context<H>) {
    if app.escape(Step::Captcha, window, cx) || run(app, MEDIA, window, cx) || app.escape(Step::ShortcutHelp, window, cx) {
        return;
    }
    if app.settings_open() {
        if !run(app, MODALS, window, cx) {
            app.settings_escape(cx);
        }
        return;
    }
    if app.escape(Step::JoinScreen, window, cx) || run(app, POPOUTS, window, cx) || run(app, MODALS, window, cx) || run(app, CHAT, window, cx) {
        return;
    }
    let side = app.side_thread();
    let main = escape_ack(app, cx);
    let thread = side.is_some_and(|t| ack_side(app, t, cx));
    if !main && !thread && side.is_some() {
        app.close_side_thread(window, cx);
        return;
    }
    app.return_to_present(cx);
}

fn channel_unread<H: EscapeHost>(app: &H, id: Id) -> bool {
    app.nav_channel(id).is_some_and(|c| c.unread || c.mentions > 0)
}

fn escape_ack<H: EscapeHost>(app: &mut H, cx: &mut Context<H>) -> bool {
    let Some(ch) = app.sel().channel else { return false };
    let detached = app.is_detached();
    app.clear_new_messages();
    if !channel_unread(app, ch) {
        return detached;
    }
    app.clear_unread(ch);
    app.mark_channel_read(cx);
    true
}

fn ack_side<H: EscapeHost>(app: &mut H, thread: Id, cx: &mut Context<H>) -> bool {
    if !channel_unread(app, thread) {
        return false;
    }
    app.mark_thread_read(thread, cx);
    true
}

pub fn guild_has_unread<H: ShortcutNavHost>(app: &H, g: Id) -> bool {
    app.nav_guild_channels(g).iter().filter_map(|id| app.nav_channel(*id)).any(|c| (c.unread && !c.muted) || c.mentions > 0)
}

pub fn mark_server_read<H: EscapeHost>(app: &mut H, cx: &mut Context<H>) {
    let Some(g) = app.sel().guild else { return };
    if !guild_has_unread(app, g) {
        return;
    }
    app.mark_guild_read(g, cx);
    app.return_to_present(cx);
    cx.notify();
}

pub trait QuitHost: phoenix_backend::state::Slices + Sized + 'static {
    fn persist_chat_position(&mut self);
    fn leave_voice(&mut self) -> Option<BoxFuture<()>>;
    fn shutdown_backend(&self);
}

pub fn restart_for_update<H: QuitHost>(app: &mut H, exe: std::path::PathBuf, window: &mut Window, cx: &mut Context<H>) {
    let guild = app.sel().guild.map(|g| g.0);
    let channel = app.sel().channel.map(|c| c.0);
    let url = crate::local_update::route_url(guild, channel);
    let args: Vec<String> = std::env::args().collect();
    let bounds = crate::local_update::encode_bounds(&window.window_bounds());
    crate::local_update::schedule(crate::local_update::Restart {
        exe,
        args: crate::local_update::restart_args(&args, url.as_deref()),
        bounds: Some(bounds),
    });
    quit(app, cx);
}

pub fn quit<H: QuitHost>(app: &mut H, cx: &mut Context<H>) {
    if QUITTING.swap(true, Ordering::SeqCst) {
        return;
    }
    app.persist_chat_position();
    let leave = app.leave_voice();
    let (tx, rx) = futures::channel::oneshot::channel::<()>();
    match leave {
        Some(fut) => {
            std::thread::spawn(move || {
                let _ = futures::executor::block_on(fut);
                let _ = tx.send(());
            });
        }
        None => {
            let _ = tx.send(());
        }
    }
    let restarting = crate::local_update::pending();
    if restarting {
        app.shutdown_backend();
    }
    cx.spawn(async move |_, cx| {
        let timer = cx.background_executor().timer(std::time::Duration::from_millis(1500));
        futures::future::select(rx, Box::pin(timer)).await;
        if restarting {
            cx.background_executor().timer(std::time::Duration::from_millis(150)).await;
            crate::local_update::exec_pending();
        }
        cx.update(|cx| cx.quit());
    })
    .detach();
    cx.notify();
}
