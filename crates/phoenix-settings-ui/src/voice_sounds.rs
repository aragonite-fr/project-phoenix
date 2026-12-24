use std::collections::HashMap;
use std::rc::Rc;

use gpui::{AnyElement, Context, Div, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString, Styled, div, prelude::*, relative};
use phoenix_api::rest::settings::JoinSound;
use phoenix_backend::backend::Backend as _;
use phoenix_backend::types::{synced::{SettingsPatch, SyncedSettings}, voice::VoiceControl};
use phoenix_i18n::t;
use phoenix_model::{Id, SoundboardSound};
use phoenix_theme::{c, generated::idx, tok, z};
use phoenix_ui_kit::controls;
use phoenix_ui_kit::icon::{Icon, icon};
use phoenix_voice_session::prefs::{prefs, update};

use crate::dropdown::{dropdown, dropdown_with};
use crate::slider::{OnSlide, slider};
use crate::voice_page::VoicePageHost;
use crate::voice_video::cameras;

pub struct SoundCatalog<'a> {
    pub defaults: &'a [SoundboardSound],
    pub guild_sounds: &'a HashMap<Id, Vec<SoundboardSound>>,
    pub loading: bool,
}

pub fn soundboard_volume(synced: &SyncedSettings) -> f32 {
    synced.proto.get("sb-volume").map(|v| f32::from_bits(*v as u32)).filter(|v| v.is_finite()).map_or(100., |v| v.clamp(0., 100.))
}

pub fn picked_camera(cams: &[String], pick: Option<&str>) -> Option<usize> {
    pick.and_then(|p| cams.iter().position(|c| c == p)).or_else(|| (!cams.is_empty()).then_some(0))
}

pub fn h5(t: impl Into<SharedString>) -> Div {
    div()
        .pb(z(8.))
        .text_size(z(16.))
        .line_height(z(20.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(c(tok(idx::TEXT_STRONG)))
        .child(t.into())
}

pub fn note(t: impl Into<SharedString>) -> Div {
    div().text_size(z(14.)).line_height(z(18.)).text_color(c(tok(idx::TEXT_SUBTLE))).child(t.into())
}

pub fn soundboard_settings<H: VoicePageHost>(app: &H, cx: &mut Context<H>) -> AnyElement {
    let volume = app.settings().and_then(|s| s.soundboard_volume_preview)
        .unwrap_or_else(|| soundboard_volume(app.synced()));
    let save_volume: OnSlide<H> = Rc::new(|app, fraction, done, cx| {
        let volume = (fraction * 100.).round();
        if let Some(s) = app.settings_mut() {
            s.soundboard_volume_preview = (!done).then_some(volume);
        }
        if done {
            app.save_settings(SettingsPatch::Proto("sb-volume", u64::from(volume.to_bits())), cx);
        }
    });
    div().flex().flex_col()
        .child(h5(t!("soundboard.volume")).pb(z(4.)))
        .child(soundboard_help("sb-volume-help", t!("sp.vo.soundboard_volume_desc")))
        .child(slider("settings-soundboard", volume / 100., format!("{volume:.0}%").into(), None, save_volume, cx))
        .child(div().mt(z(22.)).text_size(z(20.)).line_height(z(24.)).font_weight(FontWeight::SEMIBOLD)
            .text_color(c(tok(idx::TEXT_STRONG))).child(t!("sp.vo.entrance_sounds")))
        .child(div().mt(z(4.)).child(soundboard_help("sb-entrance-help", t!("sp.vo.entrance_sounds_desc"))))
        .child(entrance_sound_fields(app, cx))
        .into_any_element()
}

fn soundboard_help(id: &'static str, text: SharedString) -> Div {
    let style = gpui::HighlightStyle { color: Some(c(tok(idx::TEXT_LINK))), ..Default::default() };
    let (text, highlights) = crate::widgets::bracket_runs(&text, style);
    let links = highlights.iter().map(|(range, _)| range.clone()).collect();
    note("").child(
        gpui::InteractiveText::new(id, gpui::StyledText::new(text).with_highlights(highlights))
            .on_click(links, |_, _, cx| cx.open_url("https://support.discord.com/hc/articles/12612888127767")),
    )
}

fn entrance_sound_fields<H: VoicePageHost>(app: &H, cx: &mut Context<H>) -> Div {
    let premium = app.backend().premium_tier2();
    let mut guilds: Vec<_> = app.guilds().iter().filter(|g| !H::is_lurking(g.id)).collect();
    guilds.sort_by_cached_key(|g| g.name.to_lowercase());
    let mut scopes = vec![0];
    let mut guild_names = vec![t!("sp.vo.entrance_all_servers")];
    for guild in &guilds {
        scopes.push(guild.id.0);
        guild_names.push(guild.name.clone());
    }
    let target = app.settings().map_or(0, |s| s.soundboard_target);
    let scope = scopes.iter().position(|id| *id == target).unwrap_or(0);
    let target = scopes[scope];
    let guild_field = dropdown_with(
        app, "entrance-guild", t!("sp.vo.entrance_server"), controls::select_field("entrance-guild-field", t!("sp.vo.entrance_server"), guild_names[scope].clone()),
        guild_names, scope, relative(1.).into(), true,
        move |a, i, cx| {
            if let Some(settings) = a.settings_mut() {
                settings.soundboard_target = scopes[i];
                settings.open_select = None;
            }
            cx.notify();
        },
        cx,
    );

    let current = app.synced().join_sounds.get(&target).copied();
    let selecting = app.settings().is_some_and(|s| s.open_select == Some("entrance-sound"));
    if current.is_some() || selecting {
        app.ensure_soundboard_loaded(cx);
    }
    let catalog = H::sound_catalog(cx);
    let mut names = vec![t!("sp.vo.entrance_none")];
    let mut choices = vec![None];
    for sound in catalog.defaults.iter().filter(|s| s.available) {
        if let Some(name) = &sound.name {
            names.push(name.clone());
            choices.push(Some(JoinSound { sound: sound.id.0, source_guild: 0 }));
        }
    }
    for guild in guilds {
        for sound in catalog.guild_sounds.get(&guild.id).into_iter().flatten().filter(|s| s.available) {
            if let Some(name) = &sound.name {
                names.push(format!("{name} · {}", guild.name).into());
                choices.push(Some(JoinSound { sound: sound.id.0, source_guild: guild.id.0 }));
            }
        }
    }
    let selected = choices.iter().position(|sound| *sound == current);
    let name = selected.map(|i| names[i].clone()).unwrap_or_else(|| {
        if catalog.loading { t!("sp.vo.entrance_loading") } else { t!("sp.vo.entrance_unavailable") }
    });
    let field = div().id("entrance-sound-field")
        .h(z(40.)).px(z(12.)).flex().items_center().gap(z(4.)).rounded(z(8.)).border_1()
        .border_color(c(tok(idx::INPUT_BORDER_DEFAULT))).bg(c(tok(idx::INPUT_BACKGROUND_DEFAULT)))
        .when(premium, |d| d.cursor_pointer().hover(|s| s.border_color(c(tok(idx::INPUT_BORDER_HOVER)))))
        .text_size(z(16.)).text_color(c(tok(idx::TEXT_STRONG)))
        .child(div().min_w_0().overflow_hidden().whitespace_nowrap().child(name))
        .child(icon(Icon::Speaker, 18., c(tok(idx::TEXT_SUBTLE))))
        .child(div().flex_1())
        .child(gpui::svg().path(phoenix_theme::icons::path("pen")).size(z(20.)).flex_none().text_color(c(tok(idx::TEXT_SUBTLE))));
    let sound_field = if premium {
        dropdown_with(
            app, "entrance-sound", t!("sp.vo.entrance_sound"), field, names, selected.unwrap_or(usize::MAX), z(321.).into(), true,
            move |a, i, cx| {
                if let Some(settings) = a.settings_mut() {
                    settings.open_select = None;
                }
                if a.synced().join_sounds.get(&target).copied() != choices[i] {
                    a.save_settings(SettingsPatch::JoinSound(target, choices[i]), cx);
                }
                cx.notify();
            },
            cx,
        )
    } else {
        field.w(z(321.)).max_w_full().opacity(0.6).into_any_element()
    };
    div()
        .child(div().mt(z(32.)).child(h5(t!("sp.vo.entrance_server"))).child(guild_field))
        .child(div().mt(z(46.))
            .child(div().flex().items_start().gap(z(4.))
                .child(h5(t!("sp.vo.entrance_sound")))
                .child(div().pt(z(2.)).child(icon(Icon::Nitro, 14., c(tok(idx::TEXT_STRONG))))))
            .child(sound_field)
            .when(!premium, |d| d.child(note(t!("sp.vo.entrance_nitro")).mt(z(6.)))))
}

pub fn camera_select<H: VoicePageHost>(app: &H, cx: &mut Context<H>) -> AnyElement {
    let cams = cameras();
    let picked = prefs().lock().camera_device.clone();
    let cur = picked_camera(&cams, picked.as_deref()).unwrap_or(0);
    let opts: Vec<SharedString> =
        if cams.is_empty() { vec![t!("voice.no_video")] } else { cams.iter().cloned().map(SharedString::from).collect() };
    let dd = dropdown(
        app,
        "vo-camera",
        t!("voice.camera"),
        opts,
        cur,
        696.,
        move |a, i, cx| {
            if let Some(name) = cams.get(i).cloned() {
                update(|p| p.camera_device = Some(name.clone()), true);
                drop(a.backend().voice_control(VoiceControl::SetCameraDevice(Some(name))));
                phoenix_voice_session::call::restart_video_test();
            }
            if let Some(s) = a.settings_mut() {
                s.open_select = None;
            }
            cx.notify();
        },
        cx,
    );
    div().py(z(10.)).flex().flex_col().gap(z(8.)).child(h5(t!("sp.vo.camera")).pb_0()).child(dd).into_any_element()
}
