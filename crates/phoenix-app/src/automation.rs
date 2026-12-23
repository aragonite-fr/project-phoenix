use phoenix_chat_ui::uploads::ChatStateHost;
use gpui::{App, Bounds, Context, Entity, Focusable, Pixels, Window};
use serde_json::{Value, json};

use crate::app::{MemberRow, PhoenixApp, SidebarRow};
use phoenix_api::rest::agent_scope::{is_sandbox, is_test_voice};
pub use phoenix_automation::*;

impl AutomationHost for PhoenixApp {
    fn lists(&self) -> [ListView<'_>; 4] {
        let l = &self.lists;
        [
            ListView { name: "guilds", role: "guild", state: &l.guild_list },
            ListView { name: "sidebar", role: "channel", state: &l.sidebar_list },
            ListView { name: "chat", role: "message", state: &l.message_list },
            ListView { name: "members", role: "member", state: &l.member_list },
        ]
    }

    fn row(&self, list: &str, ix: usize) -> Option<(&'static str, Option<String>)> {
        let channel_name = |id| self.channels.get(&id).map(|c| c.name.to_string());
        match list {
            "sidebar" => Some(match below_header(&self.lists.sidebar_rows, ix) {
                Some(SidebarRow::Category(id)) => ("category", channel_name(*id)),
                Some(SidebarRow::Channel(id)) => ("channel", channel_name(*id)),
                Some(SidebarRow::Thread(id)) => ("thread", channel_name(*id)),
                Some(SidebarRow::VoiceUser { user }) => ("voice_user", self.users.get(user).map(|u| u.display_name.to_string())),
                Some(SidebarRow::StageAudience(_)) | None => ("channel", None),
            }),
            "members" => match below_header(&self.lists.member_rows, ix) {
                Some(r @ (MemberRow::Header(_) | MemberRow::Presence { .. })) => Some(("header", r.header_text().map(|t| t.to_string()))),
                _ => None,
            },
            _ => None,
        }
    }

    fn message_count(&self) -> usize {
        self.sel.channel.and_then(|c| self.messages.get(&c)).map_or(0, |e| e.msgs.len())
    }

    fn message_line(&self, ix: usize) -> Option<String> {
        let m = self.sel.channel.and_then(|c| self.messages.get(&c))?.msgs.get(ix)?;
        let who = self.users.get(&m.author).map(|u| u.display_name.to_string()).unwrap_or_default();
        Some(format!("{who}: {}", clip(&m.content, 200)))
    }

    fn message_index(&self, id: u64) -> Option<usize> {
        self.sel.channel.and_then(|c| self.messages.get(&c))?.msgs.iter().position(|m| m.id.0 == id)
    }

    fn side_thread(&self) -> Option<u64> {
        self.chat.thread.as_ref().map(|t| t.thread.id.0)
    }

    fn thread_message_line(&self, id: u64) -> Option<(usize, String)> {
        let msgs = &self.messages.get(&self.chat.thread.as_ref()?.thread.id)?.msgs;
        let ix = msgs.iter().position(|m| m.id.0 == id)?;
        let m = &msgs[ix];
        let who = self.users.get(&m.author).map(|u| u.display_name.to_string()).unwrap_or_default();
        Some((ix, format!("{who}: {}", clip(&m.content, 200))))
    }

    fn channel_name(&self, id: u64) -> Option<String> {
        self.channels.get(&crate::model::Id(id)).map(|c| c.name.to_string())
    }

    fn settings_bounds(&self) -> Option<Bounds<Pixels>> {
        self.settings.as_ref().map(|s| s.scroll.bounds())
    }

    fn main_covered(&self) -> bool {
        self.settings.is_some()
            || self.switcher.is_some()
            || crate::ui::boost_layer::is_open()
            || crate::actions::with_modal(|m| m.is_some())
            || crate::ui::modals::add_account::is_open()
            || self.people.modal.is_some()
            || self.chat.confirm_delete.is_some()
            || self.chat.confirm_pin.is_some()
            || self.chat.confirm_suppress.is_some()
    }

    fn channel_allows_writes(&self) -> bool {
        self.sel.channel.is_some_and(|c| is_sandbox(c.0) || is_test_voice(c.0))
    }

    fn enter_is_read_only(_this: &Entity<Self>, window: &Window, cx: &App) -> bool {
        crate::ui::search::is_focused(window, cx)
    }

    fn attach_paths(&mut self, paths: Vec<std::path::PathBuf>, cx: &mut Context<Self>) {
        self.add_paths(paths, cx);
    }

    fn go_home(&mut self, cx: &mut Context<Self>) {
        self.settings = None;
        self.select_guild(None, cx);
    }

    fn open_settings(&mut self, cx: &mut Context<Self>) {
        crate::ui::settings::open(self, cx);
    }

    fn open_settings_page(&mut self, page: &str, cx: &mut Context<Self>) -> Result<String, String> {
        let p = crate::ui::settings::Page::from_label(page).ok_or_else(|| format!("no settings page labelled {page:?}"))?;
        crate::ui::settings::open(self, cx);
        if let Some(s) = self.settings.as_mut() {
            s.page = p;
        }
        cx.notify();
        Ok(p.label().to_string())
    }

    fn open_community(&mut self, guild: u64, browse: bool, cx: &mut Context<Self>) {
        self.settings = None;
        self.select_guild(Some(crate::model::Id(guild)), cx);
        crate::ui::community::open_tab(self, crate::model::Id(guild), browse, cx);
    }

    fn open_home_page(&mut self, page: &str, cx: &mut Context<Self>) -> Result<(), String> {
        let view = match page {
            "store" => crate::ui::home::data::HomeView::Nitro,
            "shop" => crate::ui::home::data::HomeView::Shop,
            "quest-home" => crate::ui::home::data::HomeView::Quests,
            "discovery" | "discovery/applications" => {
                self.settings = None;
                self.select_guild(None, cx);
                self.sel.channel = None;
                let tab = if page == "discovery" { crate::ui::discovery::Tab::Servers } else { crate::ui::discovery::Tab::Apps };
                crate::ui::discovery::open(tab);
                cx.notify();
                return Ok(());
            }
            _ => return Err(format!("unknown home page {page}")),
        };
        self.settings = None;
        self.open_home_view(view, cx);
        Ok(())
    }

    fn channel_link(route: &str) -> Result<String, String> {
        let url = if route.starts_with("/channels/") { format!("{}://-{route}", crate::deeplink::PROTOCOL) } else { route.to_owned() };
        match crate::deeplink::parse(&url) {
            Some(crate::deeplink::Target::Channel { .. }) => Ok(url),
            Some(_) => Err("refused: only channel, DM, home and settings routes can be opened".into()),
            None => Err(format!("unknown route {route}")),
        }
    }

    fn open_link(&mut self, url: &str, cx: &mut Context<Self>) {
        self.settings = None;
        crate::deeplink::open_deep_link(self, url, cx);
    }

    fn demo_available() -> Result<(), String> {
        if crate::demo_account::enabled() {
            Ok(())
        } else {
            Err(format!("refused: the Phoenix Demo account needs a dev build with {}=1", crate::demo_account::DEV_ENV))
        }
    }

    fn demo_active() -> bool {
        crate::demo_account::active()
    }

    fn enter_demo(&mut self, cx: &mut Context<Self>) {
        PhoenixApp::enter_demo(self, cx);
    }

    fn state(this: &Entity<Self>, window: &mut Window, cx: &mut App) -> Value {
        let a = this.read(cx);
        let composer = Focusable::focus_handle(a.composer.read(cx), cx).is_focused(window);
        let focused = a.focus.is_focused(window);
        let guild = a.sel.guild.and_then(|g| a.guilds.iter().find(|x| x.id == g));
        let channel = a.sel.channel.and_then(|c| a.channels.get(&c));
        let route = match (a.settings.is_some(), a.sel.guild, a.sel.channel) {
            (true, _, _) => "settings".to_string(),
            (_, Some(g), Some(c)) => format!("/channels/{}/{}", g.0, c.0),
            (_, None, Some(c)) => format!("/channels/@me/{}", c.0),
            (_, Some(g), None) => format!("/channels/{}", g.0),
            _ => "/channels/@me".to_string(),
        };
        json!({
            "route": route,
            "screen": if a.screen == crate::app::Screen::Main { "main" } else { "login" },
            "account": if crate::demo_account::active() { "demo" } else { "real" },
            "guild": guild.map(|g| json!({ "id": g.id.0.to_string(), "name": g.name.to_string() })),
            "channel": channel.map(|c| json!({ "id": c.id.0.to_string(), "name": c.name.to_string() })),
            "messages": a.message_count(),
            "modal": crate::actions::with_modal(|m| m.is_some()) || a.chat.confirm_delete.is_some() || a.chat.confirm_pin.is_some() || a.chat.confirm_suppress.is_some(),
            "covered": a.main_covered(),
            "settings_page": a.settings.as_ref().map(|s| s.page.label().to_string()),
            "menus": {
                "message": a.chat.menu.is_some(),
                "nav": crate::ui::nav_menus::is_open(),
                "user": crate::ui::user_menu::is_open(),
                "popout": a.people.popout.is_some(),
                "profile": a.people.modal.is_some(),
            },
            "focus": { "composer": composer, "app_root": focused },
            "composer_text": clip(&a.composer.read(cx).value(), 500),
            "version": crate::diagnostics::version_line(),
            "qa_capture_node": std::env::var_os(phoenix_voice::capture_guard::QA_NODE_ENV).is_some_and(|v| !v.is_empty()),
        })
    }

    fn log_lines(n: usize) -> Vec<String> {
        let Some(path) = crate::logging::log_file() else { return Vec::new() };
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        let all: Vec<&str> = text.lines().collect();
        all[all.len().saturating_sub(n)..].iter().map(|l| crate::logging::redact(l).into_owned()).collect()
    }
}

thread_local! {
    static MAIN_WINDOW: std::cell::Cell<Option<gpui::AnyWindowHandle>> = const { std::cell::Cell::new(None) };
}

pub fn start(win: Option<gpui::AnyWindowHandle>, cx: &mut App) {
    MAIN_WINDOW.with(|w| w.set(win.or(w.get())));
    if allowed()
        && !serving()
        && let Some(win) = MAIN_WINDOW.with(|w| w.get())
    {
        serve_window(win, cx);
    }
}

pub fn sync(on: bool, cx: &mut App) {
    set_allowed(on);
    start(None, cx);
}

#[cfg(unix)]
pub fn serve_window(win: gpui::AnyWindowHandle, cx: &mut App) {
    let Some(app) = crate::shortcuts::main_app() else {
        tracing::warn!("automation: no main window to drive");
        return;
    };
    serve(win, app, cx);
}

#[cfg(not(unix))]
pub fn serve_window(_: gpui::AnyWindowHandle, _: &mut App) {
    tracing::warn!("automation is only available on Unix for now");
}
