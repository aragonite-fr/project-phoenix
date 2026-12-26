use gpui::{AnyElement, Context, Div, IntoElement, ParentElement, SharedString, Styled, div, prelude::*};
use phoenix_backend::types::keybind::Action;
use phoenix_backend::types::local_prefs::LocalPrefs;
use phoenix_desktop::keybinds;
use phoenix_i18n::t;
use phoenix_settings_ui::blocks::{B, Bind, update_local};
use phoenix_settings_ui::dropdown::dropdown;
use phoenix_settings_ui::state::Page;
use phoenix_settings_ui::view::{SettingsViewHost, select_page};
use phoenix_theme::{c, generated::idx, tok, z};
use phoenix_ui_kit::controls::{self, BtnKind};

use crate::clips::{self, ClipsHost};
use crate::game_overlay::{self as overlay, OverlayHost};

pub trait GameMediaHost: SettingsViewHost + ClipsHost + OverlayHost {}

impl<H: SettingsViewHost + ClipsHost + OverlayHost> GameMediaHost for H {}

pub struct GameMedia<H>(std::marker::PhantomData<H>);

impl<H: GameMediaHost> GameMedia<H> {
    pub const CLIPS: &'static [B<H>] = &[
        B::Title("game.clips.capture"),
        B::Custom("game.clips.enable", capture::<H>),
        B::Divider,
        B::Title("game.clips.settings"),
        B::Custom("game.clips.duration", clip_settings::<H>),
        B::Divider,
        B::Title("game.clips.storage"),
        B::Custom("game.clips.location", storage::<H>),
    ];

    pub const OVERLAY: &'static [B<H>] = &[
        B::Title("game.overlay.overview"),
        B::Custom("game.overlay.enable", overlay_settings::<H>),
        B::Divider,
        B::Title("game.overlay.widgets"),
        B::Switch(
            overlay::RIGHT,
            "game.overlay.right",
            "game.overlay.right_d",
            Bind::Local(|p| p.flag(overlay::RIGHT, false), |p, v| set(p, overlay::RIGHT, v)),
        ),
        B::Divider,
        B::Title("game.overlay.voice"),
        B::Switch(
            overlay::VOICE,
            "game.overlay.show_voice",
            "game.overlay.show_voice_d",
            Bind::Local(|p| p.flag(overlay::VOICE, true), |p, v| set(p, overlay::VOICE, v)),
        ),
        B::Switch(
            overlay::SPEAKERS,
            "game.overlay.speakers",
            "game.overlay.speakers_d",
            Bind::Local(|p| p.flag(overlay::SPEAKERS, false), |p, v| set(p, overlay::SPEAKERS, v)),
        ),
        B::Divider,
        B::Title("game.overlay.notifications"),
        B::Switch(
            overlay::NOTIFICATIONS,
            "game.overlay.clip_notifications",
            "game.overlay.clip_notifications_d",
            Bind::Local(|p| p.flag(overlay::NOTIFICATIONS, true), |p, v| set(p, overlay::NOTIFICATIONS, v)),
        ),
    ];
}

fn set(prefs: &mut LocalPrefs, id: &str, enabled: bool) {
    prefs.ui.insert(id.to_owned(), u64::from(enabled));
}

fn text(value: impl Into<SharedString>) -> Div {
    div()
        .text_size(z(14.))
        .line_height(z(19.))
        .text_color(c(tok(idx::TEXT_SUBTLE)))
        .child(value.into())
}

fn capture<H: GameMediaHost>(app: &H, cx: &mut Context<H>) -> AnyElement {
    if !cfg!(any(windows, target_os = "linux")) {
        return text(t!("game.windows_only")).into_any_element();
    }
    let enabled = app.local_prefs().flag(clips::ENABLED, false);
    let mut column = div()
        .flex()
        .flex_col()
        .items_start()
        .gap(z(12.))
        .child(text(t!(if cfg!(windows) { "game.clips.capture_d" } else { "game.clips.capture_linux_d" })))
        .child(
            controls::button_sm(
                "game-clips-enable",
                t!(if enabled { "game.clips.disable" } else { "game.clips.enable" }),
                BtnKind::Secondary,
            )
            .on_click(cx.listener(move |a, _, _, cx| {
                if enabled {
                    a.clips_mut().stop();
                }
                toggle_feature(a, clips::ENABLED, !enabled, Action::SaveClip, "alt-c", cx);
            })),
        );
    if !enabled {
        return column.into_any_element();
    }
    if let Some(title) = &app.clips().title {
        column = column.child(text(format!("{} {title}", t!("game.clips.active")))).child(
            div()
                .flex()
                .flex_wrap()
                .gap(z(8.))
                .when(!app.clips().saving, |d| {
                    d.child(
                        controls::button_sm("game-clips-save", t!("game.clips.save"), BtnKind::Primary)
                            .on_click(cx.listener(|a, _, _, cx| clips::save(a, cx))),
                    )
                })
                .child(
                    controls::button_sm("game-clips-stop", t!("game.clips.stop"), BtnKind::Secondary).on_click(cx.listener(|a, _, _, cx| {
                        clips::stop(a, cx);
                    })),
                ),
        );
    } else if cfg!(target_os = "linux") {
        column = column.child(linux_source(app, cx));
    } else if let Some(settings) = app.settings() {
        if settings.clips_scanning {
            column = column.child(text(t!("common.loading")));
        } else {
            column = column.child(
                controls::button_sm("game-clips-load-sources", t!("game.clips.source"), BtnKind::Primary)
                    .on_click(cx.listener(|a, _, _, cx| scan_sources(a, cx))),
            );
            if let Some(sources) = &settings.clips_sources {
                match sources {
                    Ok(sources) if sources.is_empty() => column = column.child(text(t!("game.clips.no_windows"))),
                    Ok(sources) => {
                        let mut options = vec![t!("game.clips.source_placeholder")];
                        options.extend(sources.iter().map(|source| SharedString::from(source.title.clone())));
                        let sources = sources.clone();
                        column = column.child(dropdown(
                            app,
                            "clip-source",
                            t!("game.clips.source_placeholder"),
                            options,
                            0,
                            420.,
                            move |a, index, cx| {
                                if let Some(s) = a.settings_mut() {
                                    s.open_select = None;
                                }
                                if let Some(source) = index.checked_sub(1).and_then(|index| sources.get(index)) {
                                    clips::start(a, source.clone(), cx);
                                }
                                cx.notify();
                            },
                            cx,
                        ));
                    }
                    Err(error) => column = column.child(text(error.clone())),
                }
            }
        }
    }
    if let Some(message) = &app.clips().message {
        column = column.child(text(message.clone()));
    }
    column.into_any_element()
}

#[cfg(target_os = "linux")]
fn linux_source<H: GameMediaHost>(app: &H, cx: &mut Context<H>) -> AnyElement {
    if app.clips().choosing {
        return div()
            .flex()
            .flex_col()
            .items_start()
            .gap(z(8.))
            .child(text(t!("game.clips.choosing")))
            .child(
                controls::button_sm("game-clips-cancel", t!("common.cancel"), BtnKind::Secondary)
                    .on_click(cx.listener(|a, _, _, cx| clips::stop(a, cx))),
            )
            .into_any_element();
    }
    controls::button_sm("game-clips-load-sources", t!("game.clips.source_linux"), BtnKind::Primary)
        .on_click(cx.listener(|a, _, _, cx| clips::choose(a, cx)))
        .into_any_element()
}

#[cfg(not(target_os = "linux"))]
fn linux_source<H: GameMediaHost>(_: &H, _: &mut Context<H>) -> AnyElement {
    div().into_any_element()
}

fn scan_sources<H: GameMediaHost>(app: &mut H, cx: &mut Context<H>) {
    let Some(settings) = app.settings_mut() else { return };
    settings.clips_scanning = true;
    settings.open_select = None;
    let task = cx.background_executor().spawn(async { clips::sources() });
    cx.spawn(async move |app, cx| {
        let result = task.await;
        let _ = app.update(cx, |a, cx| {
            if let Some(s) = a.settings_mut().filter(|s| s.clips_scanning) {
                s.clips_sources = Some(result);
                s.clips_scanning = false;
                cx.notify();
            }
        });
    })
    .detach();
    cx.notify();
}

fn toggle_feature<H: GameMediaHost>(app: &mut H, feature: &str, enabled: bool, action: Action, shortcut: &str, cx: &mut Context<H>) {
    update_local(
        app,
        |prefs| {
            set(prefs, feature, enabled);
            if enabled && !prefs.keybinds.iter().any(|bind| bind.action == action) {
                let used = prefs.keybinds.iter().any(|bind| bind.enabled && bind.shortcut == shortcut);
                keybinds::add(&mut prefs.keybinds);
                let bind = prefs.keybinds.last_mut().expect("binding was appended");
                bind.action = action;
                if !used {
                    bind.shortcut = shortcut.to_owned();
                }
            }
        },
        cx,
    );
}

fn shortcut<H: GameMediaHost>(app: &H, action: Action, id: &'static str, cx: &mut Context<H>) -> Div {
    let label = app
        .local_prefs()
        .keybinds
        .iter()
        .find(|bind| bind.action == action && bind.enabled && !bind.shortcut.is_empty())
        .map(|bind| phoenix_voice_session::ptt::label(&bind.shortcut).into())
        .unwrap_or_else(|| t!("game.shortcut_unset"));
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(z(8.))
        .child(text(label))
        .child(controls::button_sm(id, t!("game.shortcut_edit"), BtnKind::Secondary).on_click(select_page(Page::System, cx)))
}

fn clip_settings<H: GameMediaHost>(app: &H, cx: &mut Context<H>) -> AnyElement {
    let duration = app.local_prefs().pick(clips::LENGTH, 0).min(clips::SECONDS.len() - 1);
    let durations = ["game.clips.30", "game.clips.60", "game.clips.120"]
        .into_iter()
        .map(|key| t!(key))
        .collect();
    div()
        .flex()
        .flex_col()
        .items_start()
        .gap(z(8.))
        .child(text(t!("game.clips.duration")))
        .child(dropdown(
            app,
            "clip-duration",
            t!("game.clips.duration"),
            durations,
            duration,
            230.,
            |a, index, cx| {
                if let Some(s) = a.settings_mut() {
                    s.open_select = None;
                }
                update_local(
                    a,
                    |p| {
                        p.ui.insert(clips::LENGTH.into(), index as u64);
                    },
                    cx,
                );
            },
            cx,
        ))
        .child(shortcut(app, Action::SaveClip, "clip-custom-binding", cx))
        .into_any_element()
}

fn storage<H: GameMediaHost>(app: &H, cx: &mut Context<H>) -> AnyElement {
    let folder = clips::folder(app);
    let path_label = folder.to_string_lossy().into_owned();
    let open_folder =
        controls::button_sm("game-clips-folder", t!("game.clips.open_folder"), BtnKind::Secondary).on_click(cx.listener(move |a, _, _, cx| {
            if std::fs::create_dir_all(&folder).is_ok() {
                cx.open_with_system(&folder);
            } else {
                a.toast(t!("game.clips.failed"), cx);
            }
        }));
    let select = controls::button_sm("game-clips-location", t!("game.clips.location"), BtnKind::Secondary).on_click(cx.listener(|_, _, _, cx| {
        let choice = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(t!("game.clips.location")),
        });
        cx.spawn(async move |app, cx| {
            if let Ok(Ok(Some(paths))) = choice.await
                && let Some(path) = paths.into_iter().next().filter(|path| path.is_absolute())
            {
                let _ = app.update(cx, |a, cx| update_local(a, |p| p.clips_directory = Some(path), cx));
            }
        })
        .detach();
    }));
    let mut actions = div().flex().flex_wrap().gap(z(8.)).child(select).child(open_folder);
    if let Some(path) = app.clips().last_saved.clone() {
        actions = actions.child(
            controls::button_sm("game-clips-last", t!("game.clips.open_last"), BtnKind::Secondary).on_click(move |_, _, cx| cx.open_with_system(&path)),
        );
    }
    div()
        .flex()
        .flex_col()
        .items_start()
        .gap(z(8.))
        .child(text(path_label))
        .child(actions)
        .into_any_element()
}

fn overlay_settings<H: GameMediaHost>(app: &H, cx: &mut Context<H>) -> AnyElement {
    if !phoenix_desktop::overlay::available() {
        return text(t!("game.windows_only")).into_any_element();
    }
    let enabled = app.local_prefs().flag(overlay::ENABLED, false);
    div()
        .flex()
        .flex_col()
        .items_start()
        .gap(z(12.))
        .child(text(t!(if cfg!(windows) { "game.overlay.overview_d" } else { "game.overlay.overview_linux_d" })))
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap(z(8.))
                .child(
                    controls::button_sm(
                        "game-overlay-enable",
                        t!(if enabled { "game.overlay.disable" } else { "game.overlay.enable" }),
                        BtnKind::Secondary,
                    )
                    .on_click(cx.listener(move |a, _, _, cx| {
                        toggle_feature(a, overlay::ENABLED, !enabled, Action::ToggleOverlay, "ctrl-shift-o", cx);
                    })),
                )
                .when(enabled, |d| {
                    d.child(
                        controls::button_sm(
                            "game-overlay-open",
                            t!(if overlay::is_open() { "game.overlay.hide" } else { "game.overlay.open" }),
                            BtnKind::Primary,
                        )
                        .on_click(cx.listener(|a, _, _, cx| overlay::toggle(a, cx))),
                    )
                }),
        )
        .child(shortcut(app, Action::ToggleOverlay, "overlay-custom-binding", cx))
        .into_any_element()
}
