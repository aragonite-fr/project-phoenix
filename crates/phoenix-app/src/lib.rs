pub mod actions;
pub mod activity;
pub mod app;
pub mod app_menu;
pub mod assets;
pub mod auth;
pub use phoenix_desktop::autostart;
pub mod automation;
pub mod backend;
pub mod commands;
pub mod deeplink;
mod desktop_host;
pub mod diagnostics;
pub use phoenix_base::discord_cache;
pub use phoenix_discord as discord_backend;
pub use phoenix_model::grouping;
pub use phoenix_model::guild_live;
pub mod host;
pub mod history_ui;
pub mod hwaccel;
pub mod keybinds;
pub mod clips;
pub use phoenix_i18n as i18n;
pub use phoenix_i18n::t;
pub mod fonts;
pub use phoenix_theme::icons;
pub use phoenix_base::idle;
pub mod local_update;
pub mod logging {
    pub use phoenix_base::logging::*;

    pub fn init() -> Option<std::path::PathBuf> {
        phoenix_base::logging::init(crate::diagnostics::VERSION, crate::diagnostics::COMMIT)
    }
}
pub use phoenix_text::markdown;
pub use phoenix_model::member_index;
pub use phoenix_media as media;
pub use phoenix_base::memory;
pub mod demo_account;
pub use phoenix_mock::demo_media;
pub use phoenix_mock as mock;
pub use phoenix_mock::showcase as mock_showcase;
pub use phoenix_mock::stage as mock_stage;
pub mod model;
pub mod notifications;
pub mod paths {
    pub use phoenix_base::paths::*;

    #[cfg(all(test, target_os = "linux"))]
    #[used]
    #[unsafe(link_section = ".init_array")]
    static ARM_BEFORE_MAIN: extern "C" fn() = {
        extern "C" fn arm_before_main() {
            phoenix_api::paths::sandbox();
            phoenix_i18n::use_test_defaults();
        }
        arm_before_main
    };
}
pub use phoenix_base::perf;
pub use phoenix_base::prefs;
pub mod presence;
pub use phoenix_text::richtext;
pub use phoenix_model::saved_accounts;
pub use phoenix_text::search_highlight;
pub mod shortcuts;
mod slices;
pub mod sounds;
pub use phoenix_spell as spell;
pub mod streamer;
mod games;
pub mod theme;
pub use phoenix_model::thread_recent;
pub mod tts;
#[cfg(target_os = "linux")]
pub mod tray;
#[cfg(not(target_os = "linux"))]
pub mod tray {
    pub fn running() -> bool {
        false
    }
    pub fn spawn(_: &mut gpui::App) {}
    pub fn set_target(_: &mut gpui::App, _: gpui::WeakEntity<crate::app::PhoenixApp>) {}
}
pub mod ui;
pub mod updater;
pub mod voice;

use phoenix_chat_ui::history::HistoryHost as _;
use std::sync::Arc;

use gpui::{App, AppContext};
pub use phoenix_desktop::main_window::window_options;
use gpui_component::{Root, theme::{Theme, ThemeMode}};

pub use phoenix_base::APP_ID;

pub fn init(cx: &mut App) {
    init_base(cx);
    fonts::register(cx);
    perf::mark("init_done");
}

pub fn init_deferred(cx: &mut App) {
    init_base(cx);
    fonts::register_deferred(cx);
    perf::mark("init_done");
}

fn init_base(cx: &mut App) {
    voice::call::install_hooks();
    memory::init();
    gpui_component::init(cx);
    perf::mark("component_init");
    gpui::set_smooth_wheel_scroll(std::env::var_os("PHX_INSTANT_WHEEL").is_none());
    Theme::change(ThemeMode::Dark, None, cx);
    app::bind_keys(cx);
    app_menu::install(cx);
    perf::mark("keys_bound");
    media::lru::init(cx);
    ui::chat::voice_message::set_call_hooks(ui::chat::voice_message::CallHooks {
        toggle_mute: ui::call_view::toggle_participant_mute,
        set_slider: ui::call_view::set_participant_slider,
        slider: ui::call_view::participant_slider,
        muted: ui::call_view::participant_muted,
    });
    ui::chat::video_player::set_volume_hooks(ui::chat::video_player::VolumeHooks {
        volume: ui::chat::voice_message::media_volume,
        key_volume: ui::chat::voice_message::media_key_volume,
        set_volume: ui::chat::voice_message::set_media_volume,
        track_bubble: ui::chat::voice_message::track_bubble,
        volume_control: ui::chat::voice_message::media_volume_control,
    });
    theme::hot::watch(cx);
}

pub fn open_main_window(backend: Arc<dyn backend::Backend>, cx: &mut App) -> Option<gpui::AnyWindowHandle> {
    tray::spawn(cx);
    notifications::spawn(cx);
    let opts = window_options(cx);
    perf::mark("main_window_start");
    cx.open_window(opts, move |window, cx| {
        window.set_window_title("Discord Phoenix");
        let t0 = std::time::Instant::now();
        let view = cx.new(|cx| app::PhoenixApp::new(backend, window, cx));
        perf::span("app_view_built", t0);
        tray::set_target(cx, view.downgrade());
        deeplink::set_target(view.downgrade(), cx);
        streamer::watch(view.downgrade(), cx);
        games::watch(view.downgrade(), cx);
        ui::device_suggest::watch(view.downgrade(), cx);
        tts::enable_output();
        let weak = view.downgrade();
        window.on_window_should_close(cx, move |w, cx| {
            if let Some(view) = weak.upgrade() {
                view.update(cx, |app, _| app.persist_chat_position());
            }
            let hide = tray::running() && w.window_controls().minimize && weak.upgrade().is_some_and(|v| v.read(cx).prefs.local.minimize_to_tray);
            if hide {
                w.minimize_window();
            }
            !hide
        });
        view.read(cx).focus.clone().focus(window, cx);
        cx.new(|cx| Root::new(view, window, cx))
    })
    .ok()
    .map(Into::into)
}
