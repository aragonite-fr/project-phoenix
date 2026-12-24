use phoenix_ui_kit::a11y::A11yExt as _;
use std::marker::PhantomData;

use gpui::{AnyElement, Context, FontWeight, IntoElement, ParentElement, SharedString, Styled, Window, div, prelude::*};
use phoenix_backend::types::{local_prefs::{LocalPrefs, MCP_AUTOMATION, PROTECTED_WRITES}, synced::{SettingsPatch, SyncedSettings}};
use phoenix_theme::{AppTheme, c, generated::idx, tok, z};
use phoenix_ui_kit::controls::{self, BtnKind};
use phoenix_ui_kit::tag::Tag as _;

use crate::appearance::{LOCAL_CLIENT_THEME, LOCAL_THEME, client_source};
use crate::blocks::*;
use crate::state::Page;
use crate::system_view::slider_row;
use crate::view::SettingsViewHost;

pub trait PagesHost: SettingsViewHost + crate::keybinds_view::KeybindsHost {
    const CLIPS: &'static [B<Self>];
    const OVERLAY: &'static [B<Self>];
    fn connections(&self, cx: &mut Context<Self>) -> AnyElement;
    fn authorized_apps(&self, cx: &mut Context<Self>) -> AnyElement;
    fn open_update(window: &mut Window);
}

pub struct Pages<H>(PhantomData<H>);

impl<H: PagesHost> Pages<H> {
    pub const VOICE_SOUNDS: &'static [B<H>] = &[B::Collapse(
        "vo-sounds",
        4,
        &[
            B::Sound("snd-deafen", "sp.snd.deafen"),
            B::Sound("snd-undeafen", "sp.snd.undeafen"),
            B::Sound("snd-mute", "sp.snd.mute"),
            B::Sound("snd-unmute", "sp.snd.unmute"),
            B::Sound("snd-camera_on", "sp.snd.camera_on"),
            B::Sound("snd-camera_off", "sp.snd.camera_off"),
            B::Sound("snd-disconnect", "sp.snd.disconnect"),
            B::Sound("snd-ptt_start", "sp.snd.ptt_start"),
            B::Sound("snd-ptt_stop", "sp.snd.ptt_stop"),
            B::Sound("snd-user_join", "sp.snd.user_join"),
            B::Sound("snd-user_leave", "sp.snd.user_leave"),
            B::Sound("snd-user_moved", "sp.snd.user_moved"),
            B::Sound("snd-call_calling", "sp.snd.call_calling"),
            B::Sound("snd-stream_started", "sp.snd.stream_started"),
            B::Sound("snd-stream_ended", "sp.snd.stream_ended"),
            B::Sound("snd-stream_user_joined", "sp.snd.stream_user_joined"),
            B::Sound("snd-stream_user_left", "sp.snd.stream_user_left"),
            B::Sound("snd-activity_launch", "sp.snd.activity_launch"),
            B::Sound("snd-activity_end", "sp.snd.activity_end"),
            B::Sound("snd-activity_user_join", "sp.snd.activity_user_join"),
            B::Sound("snd-activity_user_left", "sp.snd.activity_user_left"),
            B::Sound("snd-reconnect", "sp.snd.reconnect"),
        ],
    )];

    pub const GAMES: &'static [B<H>] = &[
        B::Title("sp.rg.current"),
        B::Custom("sp.rg.none", crate::games::current::<H>),
        B::Divider,
        B::Title("sp.rg.added"),
        B::Lead("sp.rg.igdb"),
        B::Custom("sp.rg.added", crate::games::added::<H>),
        B::Divider,
        B::Related("user-profile", "settings.page.activity", "sp.rg.related_d", Page::ActivityPrivacy),
    ];

    pub const NITRO: &'static [B<H>] = &[B::Custom("sp.ni.title", crate::nitro::page::<H>)];

    pub const BOOST: &'static [B<H>] = &[B::Custom("sp.bo.title", crate::boost::page::<H>)];

    pub const SUBSCRIPTIONS: &'static [B<H>] = &[B::Custom("sp.su.title", crate::gift::subscriptions::<H>)];

    pub const GIFTS: &'static [B<H>] = &[
        B::Custom("sp.gi.buy", crate::gift::promo::<H>),
        B::Divider,
        B::Title("sp.gi.codes"),
        B::Custom("sp.gi.code_label", crate::gift::redeem::<H>),
        B::Divider,
        B::Title("sp.gi.badge"),
        B::Custom("sp.gi.footer", crate::gift::badges::<H>),
        B::Divider,
        B::Title("sp.gi.bought"),
        B::Custom("sp.gi.none", crate::gift::purchased::<H>),
    ];

    pub const BILLING: &'static [B<H>] = crate::billing_view::Billing::<H>::PAGE;

    pub const DATA: &'static [B<H>] = &[
        B::Title("sp.data.t1"),
        B::Custom("sp.data.core", |_, _| {
            item(tr("sp.data.core"), Some(crate::widgets::linked_desc(tr("sp.data.core_d"))), None, false)
                .mx(z(-12.))
                .p(z(12.))
                .into_any_element()
        }),
        B::Switch("data-improve", "sp.data.improve", "sp.data.improve_d", Bind::Proto),
        B::Switch("data-personalize", "sp.data.personalize", "sp.data.personalize_d", Bind::Proto),
        B::Switch("data-sponsored", "sp.data.sponsored", "sp.data.sponsored_d", Bind::Proto),
        B::Switch("data-third", "sp.data.third", "sp.data.third_d", Bind::Proto),
        B::Switch("data-discovery", "sp.data.discovery", "sp.data.discovery_d", Bind::Proto),
        B::Switch("data-clips", "sp.data.clips", "sp.data.clips_d", Bind::Proto),
        B::Action("sp.data.request", "sp.data.request_d", "sp.data.request_b", false),
        B::Related("game-controller", "sp.games", "sp.games_d", Page::RegisteredGames),
        B::Divider,
        B::Title("sp.data.t2"),
        B::Lead("sp.data.t2_d"),
        B::Radios(
            "share-profile",
            "sp.data.share_profile",
            "",
            &[("sp.data.sp_all", "sp.data.sp_all_d"), ("sp.data.sp_small", "sp.data.sp_small_d"), ("sp.data.sp_friends", "sp.data.sp_friends_d")],
            Pick::Proto,
        ),
        B::Switch("share-update", "sp.data.share_update", "sp.data.share_update_d", Bind::Proto),
        B::Related("user-profile", "settings.page.activity", "sp.activity_related_d", Page::ActivityPrivacy),
        B::Divider,
        B::Title("sp.data.t3"),
        B::Switch("e2ee-codes", "sp.data.codes", "sp.data.codes_d", Bind::Pref(false)),
    ];

    pub const APPEARANCE: &'static [B<H>] = &[
        B::Custom("sp.ap.t1", crate::appearance::theme_title::<H>),
        B::Switch("theme-sync", "sp.ap.sync", "sp.ap.sync_d", Bind::Pref(false)),
        B::Custom("sp.ap.defaults", theme_row::<H>),
        B::Custom("sp.ap.banner", crate::appearance::theme_banner::<H>),
        B::Custom("sp.ap.limited", crate::appearance::limited_theme::<H>),
        B::Custom("sp.ap.colors", crate::appearance::nitro_themes::<H>),
        B::Switch("theme-devices", "sp.ap.sync_devices", "", Bind::Pref(true)),
        B::Switch("theme-profiles", "sp.ap.apply_profiles", "", Bind::Pref(false)),
        B::Related("help", "settings.page.accessibility", "sp.ap.a11y_d", Page::Accessibility),
        B::Divider,
        B::Custom("sp.ap.icon", crate::appearance::nitro_app_icon::<H>),
        B::Divider,
        B::Title("sp.ap.t2"),
        B::Legend("sp.ap.media"),
        B::Switch("media-links", "sp.ap.links", "", Bind::Proto),
        B::Switch("media-uploads", "sp.ap.uploads", "", Bind::Proto),
        B::Switch("embeds", "sp.ap.embeds", "", Bind::Proto),
        B::Switch("reactions", "sp.ap.reactions", "", Bind::Proto),
        B::Select("spoilers", "sp.ap.spoilers", "", &["sp.ap.sp_click", "sp.ap.sp_always", "sp.ap.sp_mod"], Pick::Proto),
        B::Switch("split-threads", "sp.ap.split", "", Bind::Proto),
        B::Switch("avatars", "sp.ap.avatars", "sp.ap.avatars_d", Bind::Proto),
        B::Switch("favs", "sp.ap.favs", "sp.ap.favs_d", Bind::Proto),
        B::Related("help", "settings.page.accessibility", "sp.ap.density_d", Page::Accessibility),
        B::Divider,
        B::Title("sp.ap.t3"),
        B::Switch("md-preview", "sp.ap.preview", "", Bind::Proto),
        B::Switch("emoticons", "sp.ap.emoticons", "sp.ap.emoticons_d", Bind::Proto),
        B::Switch("ac-stickers", "sp.ap.stickers", "", Bind::Proto),
        B::Switch("ac-games", "sp.ap.games_ac", "", Bind::Proto),
        B::Switch("send-btn", "sp.ap.send_btn", "", Bind::Pref(false)),
        B::Divider,
        B::Title("sp.ap.t4"),
        B::Radios("dm-search", "sp.ap.dm_search", "", &[("sp.ap.dm_sel", ""), ("sp.ap.dm_all", "")], Pick::Proto),
        B::Divider,
        B::Title("sp.ap.t5"),
        B::Switch("streamer", "sp.ap.streamer", "sp.ap.streamer_d", Bind::Pref(false)),
        B::Switch("streamer-auto", "sp.ap.streamer_auto", "", Bind::Pref(true)),
        B::Legend("sp.ap.streamer_when"),
        B::Switch("st-info", "sp.ap.hide_info", "", Bind::Pref(true)),
        B::Switch("st-invites", "sp.ap.hide_invites", "", Bind::Pref(true)),
        B::Switch("st-sounds", "sp.ap.no_sounds", "", Bind::Pref(true)),
        B::Switch("st-notifs", "sp.ap.no_notifs", "", Bind::Pref(true)),
    ];

    pub const A11Y: &'static [B<H>] = &[
        B::Custom("sp.ac.preview", crate::system_view::a11y_preview::<H>),
        B::Title("sp.ac.t1"),
        B::Custom("sp.ac.font", |app, cx| {
            let fs = app.prefs().local.font_size;
            slider_row(
                "sp.ac.font",
                "sp.ac.font_d",
                crate::view::slider("font", &[12., 14., 15., 16., 18., 20., 24.], "px", fs, 16., |a, v, cx| update_local(a, |p| p.font_size = v, cx), cx),
            )
        }),
        B::Switch("underline", "sp.ac.underline", "sp.ac.underline_d", Bind::Pref(false)),
        B::Switch("name-styles", "sp.ac.name_styles", "sp.ac.name_styles_d", Bind::Pref(true)),
        B::Divider,
        B::Title("sp.ac.t2"),
        B::Radios(
            "density",
            "settings.appearance.density",
            "sp.ac.density_d",
            &[("settings.density.compact", ""), ("settings.density.default", ""), ("settings.density.cozy", "")],
            Pick::Synced(density_idx, |i| SettingsPatch::Density(phoenix_theme::Density::ALL[i.min(2)])),
        ),
        B::Radios(
            "display",
            "sp.ac.display",
            "sp.ac.display_d",
            &[("sp.ac.d_default", ""), ("sp.ac.d_compact", "")],
            Pick::Synced(|s| s.compact as usize, |i| SettingsPatch::Compact(i == 1)),
        ),
        B::Custom("sp.ac.zoom", |app, cx| {
            let zoom = app.prefs().local.zoom as f32;
            slider_row(
                "sp.ac.zoom",
                "sp.ac.zoom_d",
                crate::view::slider(
                    "zoom",
                    &phoenix_desktop::shortcuts::ZOOM_SCALES.map(|v| v as f32),
                    "",
                    zoom,
                    phoenix_desktop::shortcuts::ZOOM_DEFAULT as f32,
                    |a, v, cx| update_local(a, |p| p.zoom = v as _, cx),
                    cx,
                ),
            )
        }),
        B::Divider,
        B::Title("sp.ac.t3"),
        B::Custom("sp.ac.sat", |app, cx| {
            let sat = app.prefs().local.saturation as f32;
            slider_row(
                "sp.ac.sat",
                "sp.ac.sat_d",
                crate::view::slider(
                    "sat",
                    &[0., 10., 20., 30., 40., 50., 60., 70., 80., 90., 100.],
                    "%",
                    sat,
                    100.,
                    |a, v, cx| update_local(a, |p| p.saturation = v as _, cx),
                    cx,
                ),
            )
        }),
        B::Switch("sat-custom", "sp.ac.sat_custom", "sp.ac.sat_custom_d", Bind::Pref(false)),
        B::Switch("contrast", "sp.ac.contrast", "sp.ac.contrast_d", Bind::Pref(false)),
        B::Select("roles", "sp.ac.roles", "sp.ac.roles_d", &["sp.ac.r_names", "sp.ac.r_next", "sp.ac.r_none"], Pick::Pref(0)),
        B::Switch("indicators", "sp.ac.indicators", "sp.ac.indicators_d", Bind::Pref(false)),
        B::Related("emoji", "settings.page.appearance", "sp.ac.appearance_d", Page::Appearance),
        B::Divider,
        B::Title("sp.ac.t4"),
        B::Switch("reduced-motion", "sp.ac.motion", "sp.ac.motion_d", Bind::Local(|p| effective_reduced_motion(p, phoenix_base::prefs::os_reduced_motion()), |p, v| {
            p.reduced_motion = v;
            p.ui.insert("motion-sync".into(), 0);
        })),
        B::Switch("motion-sync", "sp.ac.motion_sync", "", Bind::Local(|p| p.flag("motion-sync", true), |p, v| {
            if !v {
                p.reduced_motion = phoenix_base::prefs::os_reduced_motion();
            }
            p.ui.insert("motion-sync".into(), u64::from(v));
        })),
        B::Switch("gifs", "sp.ac.gifs", "", Bind::Proto),
        B::Switch("anim-emoji", "sp.ac.anim_emoji", "", Bind::Proto),
        B::Radios(
            "stickers",
            "sp.ac.stickers",
            "",
            &[("sp.ac.st_always", ""), ("sp.ac.st_inter", "sp.ac.st_inter_d"), ("sp.ac.st_never", "")],
            Pick::Proto,
        ),
        B::Divider,
        B::Title("sp.ac.t5"),
        B::Switch("alt-text", "sp.ac.alt", "sp.ac.alt_d", Bind::Proto),
        B::Switch("legacy-input", "sp.ac.legacy", "sp.ac.legacy_d", Bind::Proto),
    ];

    pub const SYSTEM: &'static [B<H>] = &[
        B::Title("sp.sy.t1"),
        B::Switch("startup", "sp.sy.startup", "", Bind::Os(phoenix_desktop::autostart::is_installed, phoenix_desktop::autostart::set)),
        B::Switch("tray", "sp.sy.tray", "sp.sy.tray_d", Bind::Local(|p| p.minimize_to_tray, |p, v| p.minimize_to_tray = v)),
        B::Switch("hwaccel", "sp.sy.hwaccel", "sp.sy.hwaccel_d", Bind::Pref(true)),
        B::Divider,
        B::Title("sp.sy.updates"),
        B::Switch("beta-channel", "sp.sy.beta_channel", "sp.sy.beta_channel_d", Bind::Local(|p| p.beta_channel, |p, v| p.beta_channel = v)),
        B::Custom("sp.sy.updates", updates_section::<H>),
        B::Divider,
        B::Custom("sp.sy.t2", crate::keybinds_view::custom_keybinds::<H>),
        B::Divider,
        B::Title("sp.sy.t3"),
        B::KeyGroup("", "", &[("sp.kb.show", &["ctrl", "/"])]),
        B::KeyGroup(
            "sp.kb.g_msg",
            "sp.kb.g_msg_d",
            &[
                ("sp.kb.edit", &["e"]),
                ("sp.kb.delete", &["backspace"]),
                ("sp.kb.pin", &["p"]),
                ("sp.kb.react", &["+"]),
                ("sp.kb.reply", &["r"]),
                ("sp.kb.forward", &["f"]),
                ("sp.kb.copy", &["ctrl", "c"]),
                ("sp.kb.unread", &["alt", "enter"]),
                ("sp.kb.focus", &["esc"]),
            ],
        ),
        B::KeyGroup(
            "sp.kb.g_nav",
            "",
            &[
                ("sp.kb.servers", &["ctrl", "alt", "↑ ↓"]),
                ("sp.kb.channels", &["alt", "↑ ↓"]),
                ("sp.kb.history", &["alt", "← →"]),
                ("sp.kb.unreads", &["alt", "shift", "↑ ↓"]),
                ("sp.kb.mentions", &["ctrl", "shift", "alt", "↑ ↓"]),
                ("sp.kb.call", &["ctrl", "shift", "alt", "v"]),
                ("sp.kb.last", &["ctrl", "alt", "→"]),
                ("sp.kb.switcher", &["ctrl", "k"]),
                ("sp.kb.create", &["ctrl", "shift", "n"]),
            ],
        ),
        B::KeyGroup(
            "sp.kb.g_chat",
            "",
            &[
                ("sp.kb.server_read", &["shift", "esc"]),
                ("sp.kb.channel_read", &["esc"]),
                ("sp.kb.group", &["ctrl", "shift", "t"]),
                ("sp.kb.pins", &["ctrl", "p"]),
                ("sp.kb.inbox", &["ctrl", "i"]),
                ("sp.kb.members", &["ctrl", "u"]),
                ("sp.kb.emoji", &["ctrl", "e"]),
                ("sp.kb.gif", &["ctrl", "g"]),
                ("sp.kb.sticker", &["ctrl", "s"]),
                ("sp.kb.scroll", &["page up", "page down"]),
                ("sp.kb.oldest", &["shift", "page up"]),
                ("sp.kb.upload", &["ctrl", "shift", "u"]),
            ],
        ),
        B::KeyGroup(
            "sp.kb.g_voice",
            "",
            &[
                ("sp.kb.mute", &["ctrl", "shift", "m"]),
                ("sp.kb.deafen", &["ctrl", "shift", "d"]),
                ("sp.kb.answer", &["ctrl", "enter"]),
                ("sp.kb.decline", &["esc"]),
            ],
        ),
        B::KeyGroup(
            "sp.kb.g_misc",
            "",
            &[("sp.kb.help", &["ctrl", "shift", "h"]), ("sp.kb.search", &["ctrl", "f"]), ("sp.kb.settings", &["ctrl", ","])],
        ),
        B::Divider,
        B::Title("sp.sy.t4"),
        B::Action("sp.sy.perf", "sp.sy.perf_d", "sp.sy.capture", false),
    ];

    pub const LANGUAGE: &'static [B<H>] = &[
        B::Custom("sp.la.select", crate::system_view::language_row::<H>),
        B::Radios("time-format", "sp.la.time", "", &[("sp.la.auto", ""), ("sp.la.h12", ""), ("sp.la.h24", "")], Pick::Proto),
    ];

    pub const ACTIVITY: &'static [B<H>] = &[
        B::Title("sp.at.t1"),
        B::Switch("act-share", "sp.at.share", "sp.at.share_d", Bind::Proto),
        B::Switch("act-online", "sp.at.online", "sp.at.online_d", Bind::Proto),
        B::Switch("act-status", "sp.at.status", "sp.at.status_d", Bind::Proto),
        B::Switch("act-stream", "sp.at.stream", "sp.at.stream_d", Bind::Proto),
        B::Related("game-controller", "sp.games", "sp.games_d", Page::RegisteredGames),
        B::Divider,
        B::Title("sp.at.t2"),
        B::Radios("act-where", "sp.at.auto", "sp.at.auto_d", &[("sp.at.a_all", ""), ("sp.at.a_small", ""), ("sp.at.a_none", "")], Pick::Proto),
        B::Related("lock", "settings.page.privacy", "sp.data.t2_d", Page::DataPrivacy),
        B::Divider,
        B::Title("sp.at.t3"),
        B::Lead("sp.at.t3_d"),
        B::Switch("act-friends", "sp.at.friends", "sp.at.friends_d", Bind::Proto),
        B::Switch("act-voice", "sp.at.voice", "sp.at.voice_d", Bind::Proto),
    ];

    pub const CONNECTIONS: &'static [B<H>] = &[
        B::Title("sp.cn.t1"),
        B::Lead("sp.cn.t1_d"),
        B::Custom("sp.cn.add", crate::system_view::connection_tiles::<H>),
        B::Custom("sp.cn.empty", H::connections),
        B::Divider,
        B::Title("sp.cn.t2"),
        B::Lead("sp.cn.t2_d"),
        B::Custom("sp.cn.t2", H::authorized_apps),
    ];

    pub const DEVELOPER: &'static [B<H>] = &[
        B::Switch(
            "dev-mode",
            "settings.advanced.dev_mode",
            "sp.dv.mode_d",
            Bind::Synced(|s| s.developer_mode, SettingsPatch::DeveloperMode),
        ),
        B::Switch(crate::test_mode::ID, "sp.dv.test", "sp.dv.test_d", Bind::Os(crate::test_mode::is_active, crate::test_mode::request)),
        B::Switch(
            PROTECTED_WRITES,
            "sp.dv.protected",
            "sp.dv.protected_d",
            Bind::Local(LocalPrefs::protected_writes, |p, v| {
                p.ui.insert(PROTECTED_WRITES.to_owned(), u64::from(v));
                phoenix_api::rest::guard::set_writes_enabled(v);
            }),
        ),
        B::Custom("sp.dv.mcp", mcp_row::<H>),
    ];

    pub const PROFILES: &'static [B<H>] = &[B::Custom("sp.pf.main", |app, _| crate::view::profiles(app).into_any_element())];

    const NONE: &'static [B<H>] = &[];

    pub fn blocks(p: Page) -> &'static [B<H>] {
        match p {
            Page::DataPrivacy => Self::DATA,
            Page::PrivacySafety => crate::privacy_notifications::Pages::<H>::PRIVACY,
            Page::Notifications => crate::privacy_notifications::Pages::<H>::NOTIFICATIONS,
            Page::Appearance => Self::APPEARANCE,
            Page::Accessibility => Self::A11Y,
            Page::System | Page::Keybinds => Self::SYSTEM,
            Page::Language => Self::LANGUAGE,
            Page::ActivityPrivacy => Self::ACTIVITY,
            Page::Connections => Self::CONNECTIONS,
            Page::Advanced => Self::DEVELOPER,
            Page::Profiles => Self::PROFILES,
            Page::RegisteredGames => Self::GAMES,
            Page::Clips => H::CLIPS,
            Page::GameOverlay => H::OVERLAY,
            Page::Nitro => Self::NITRO,
            Page::ServerBoost => Self::BOOST,
            Page::Subscriptions => Self::SUBSCRIPTIONS,
            Page::GiftInventory => Self::GIFTS,
            Page::Billing => Self::BILLING,
            _ => Self::NONE,
        }
    }

    pub fn titles(p: Page) -> Vec<SharedString> {
        Self::blocks(p).iter().filter_map(|b| if let B::Title(t) = b { Some(tr(t)) } else { None }).collect()
    }

    pub fn matches(p: Page, q: &str) -> bool {
        if q.is_empty() || p.label().to_lowercase().contains(q) {
            return true;
        }
        let mut keys = Vec::new();
        push_texts(Self::blocks(p), &mut keys);
        keys.extend(extra_search(p).iter().copied());
        keys.iter().filter(|k| !k.is_empty()).any(|k| tr(k).to_lowercase().contains(q))
    }
}

pub fn effective_reduced_motion(local: &LocalPrefs, os: bool) -> bool {
    if local.flag("motion-sync", true) { os } else { local.reduced_motion }
}

fn extra_search(p: Page) -> &'static [&'static str] {
    match p {
        Page::MyAccount => &[
            "settings.account.mfa",
            "settings.account.devices",
            "settings.account.age_group",
            "settings.account.family",
            "settings.account.family_setup",
            "settings.account.disable",
            "settings.account.close",
            "settings.account.info",
            "settings.account.display_name",
            "settings.account.username",
            "settings.account.email",
            "settings.account.phone",
            "settings.account.security",
            "settings.account.password",
            "settings.account.status",
        ],
        Page::Profiles => &["sp.pf.nameplate", "sp.pf.avatar", "sp.pf.name_style", "sp.pf.theme", "sp.pf.effect"],
        Page::VoiceVideo => &[
            "sp.vo.t1",
            "sp.vo.t2",
            "voice.input_device",
            "voice.output_device",
            "voice.input_volume",
            "voice.output_volume",
            "voice.mic_test",
            "voice.input_mode",
            "voice.sensitivity",
            "voice.echo",
            "voice.noise",
            "voice.agc",
            "voice.attenuation",
        ],
        Page::Devices => &["settings.devices.current"],
        _ => &[],
    }
}

fn theme_row<H: PagesHost>(app: &H, cx: &mut Context<H>) -> AnyElement {
    let theme = phoenix_theme::active();
    let gradient = client_source(app.prefs()).is_some();
    div()
        .flex()
        .flex_col()
        .pt(z(phoenix_theme::space::md()))
        .child({
            let title = tr("sp.ap.defaults");
            let hid = phoenix_ui_kit::tag::id_for(|| format!("heading-{}", phoenix_ui_kit::tag::slug(&title)));
            div().pb(z(24.)).child(title_text(title).font_weight(FontWeight::SEMIBOLD).node_opt("heading", hid))
        })
        .child(
            div()
                .flex()
                .gap(z(8.))
                .children(AppTheme::ALL.map(|t| {
                    crate::view::theme_card(t, t == theme && !gradient).on_click(cx.listener(move |a, _, _, cx| pick_theme(a, t, cx)))
                }))
                .child(
                    div()
                        .id("theme-sync-os")
                        .a11y_button(|| phoenix_i18n::t!("a11y.sync_theme"))
                        .size(z(48.))
                        .flex_none()
                        .rounded(z(8.))
                        .bg(c(theme.swatch()))
                        .border_1()
                        .border_color(c(tok(idx::INTERACTIVE_TEXT_DEFAULT)))
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .on_click(cx.listener(|a, _, _, cx| {
                            update_local(a, |p| {
                                p.ui.insert("theme-sync".into(), 1);
                            }, cx)
                        }))
                        .node("swatch", || "theme-swatch-sync".into())
                        .child(gpui::svg().path(phoenix_theme::icons::path("refresh")).size(z(24.)).text_color(c(tok(idx::INTERACTIVE_TEXT_DEFAULT)))),
                ),
        )
        .into_any_element()
}

fn pick_theme<H: PagesHost>(app: &mut H, t: AppTheme, cx: &mut Context<H>) {
    if client_source(app.prefs()).is_some() {
        update_local(app, |p| {
            p.ui.insert(LOCAL_CLIENT_THEME.into(), 0);
        }, cx);
    }
    if app.prefs().local.flag("theme-sync", false) {
        update_local(app, |p| {
            p.ui.insert("theme-sync".into(), 0);
        }, cx);
    }
    if app.prefs().local.flag("theme-devices", true) {
        app.save_settings(SettingsPatch::Theme(t), cx);
    } else {
        let ix = AppTheme::ALL.iter().position(|x| *x == t).unwrap_or(0) as u64;
        update_local(app, |p| {
            p.ui.insert(LOCAL_THEME.into(), ix);
        }, cx);
    }
}

fn density_idx(p: &SyncedSettings) -> usize {
    phoenix_theme::Density::ALL.iter().position(|d| *d == p.density).unwrap_or(0)
}

fn updates_section<H: PagesHost>(app: &H, cx: &mut Context<H>) -> AnyElement {
    use phoenix_desktop::updater::{self, UpdateStatus};
    let status = updater::status();
    let beta = app.prefs().local.beta_channel;
    let status_text: SharedString = match &status {
        UpdateStatus::Idle => format!("Discord Phoenix v{}", env!("CARGO_PKG_VERSION")).into(),
        UpdateStatus::Checking => phoenix_i18n::t!("update.checking"),
        UpdateStatus::UpToDate => format!("{} (v{})", phoenix_i18n::t!("update.up_to_date"), env!("CARGO_PKG_VERSION")).into(),
        UpdateStatus::Available(r)
        | UpdateStatus::Downloading { release: r, .. }
        | UpdateStatus::Verifying(r)
        | UpdateStatus::ReadyToRestart { release: r, .. }
        | UpdateStatus::Installed { release: r, .. } => format!("{} {}", phoenix_i18n::t!("update.available_short"), r.tag).into(),
        UpdateStatus::Error(e) => e.clone().into(),
    };
    let status_color = match &status {
        UpdateStatus::Available(_) | UpdateStatus::ReadyToRestart { .. } | UpdateStatus::Installed { .. } => idx::TEXT_FEEDBACK_WARNING,
        UpdateStatus::Error(_) => idx::TEXT_FEEDBACK_CRITICAL,
        _ => idx::TEXT_SUBTLE,
    };
    let check_btn = controls::button(eid("check-updates"), phoenix_i18n::t!("update.check_now"), BtnKind::Secondary)
        .on_click(cx.listener(move |_, _, _, cx| updater::spawn_check(beta, cx)));
    let has_release = status.release().is_some();
    let mut row = div()
        .flex()
        .items_center()
        .justify_between()
        .gap(z(12.))
        .child(div().flex_1().min_w_0().text_size(z(14.)).line_height(z(18.)).text_color(c(tok(status_color))).child(status_text))
        .child(check_btn);
    if has_release {
        row = row.child(
            controls::button(eid("view-update"), phoenix_i18n::t!("update.view_update"), BtnKind::Warning).on_click(cx.listener(|_, _, w, cx| {
                H::open_update(w);
                cx.notify();
            })),
        );
    }
    row.into_any_element()
}

pub const MCP_DOC_URL: &str = "https://github.com/RoxasYTB/project-phoenix/blob/main/docs/MCP.md";

fn mcp_row<H: PagesHost>(app: &H, cx: &mut Context<H>) -> AnyElement {
    let style = gpui::HighlightStyle { color: Some(c(tok(idx::TEXT_LINK))), ..Default::default() };
    let (text, highlights) = crate::widgets::bracket_runs(&tr("sp.dv.mcp_d"), style);
    let links = highlights.iter().map(|(range, _)| range.clone()).collect();
    let desc = div().text_size(z(14.)).line_height(z(18.)).text_color(c(tok(idx::TEXT_SUBTLE))).child(
        gpui::InteractiveText::new("mcp-doc-link", gpui::StyledText::new(text).with_highlights(highlights)).on_click(links, |_, _, cx| {
            cx.stop_propagation();
            cx.open_url(MCP_DOC_URL);
        }),
    );
    let bind = Bind::Local(LocalPrefs::mcp_automation, |p, v| {
        p.ui.insert(MCP_AUTOMATION.to_owned(), u64::from(v));
    });
    switch_row(app, MCP_AUTOMATION, tr("sp.dv.mcp"), Some(desc.into_any_element()), bind, cx)
}
