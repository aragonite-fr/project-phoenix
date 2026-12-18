use phoenix_app::ui::chat::state::{ChatActionsHost, ChatStateHost};
use std::{cell::RefCell, rc::Rc, sync::Arc, time::Duration};

use gpui::{AppContext, Entity, HeadlessAppContext, px, size};
use gpui_component::Root;
use phoenix_app::{app::PhoenixApp, assets::Assets, mock::MockBackend, ui::settings::AppTheme};

fn main() -> anyhow::Result<()> {

    phoenix_shots::isolate_prefs();
    if std::env::var_os("PHX_FIXED_NOW").is_none() {
        unsafe { std::env::set_var("PHX_FIXED_NOW", "1764590400") };
    }
    let mut args = std::env::args().skip(1);
    let out = args.next().unwrap_or_else(|| "phoenix.png".into());
    let theme = match args.next().as_deref() {
        Some("light") => AppTheme::Light,
        Some("ash") => AppTheme::Ash,
        Some("onyx") => AppTheme::Onyx,
        _ => AppTheme::Dark,
    };
    let scene = args.next().unwrap_or_else(|| "appearance".into());
    let login_only = scene.starts_with("login");
    if login_only {
        phoenix_app::ui::title_bar::FORCE_CLIENT_DECORATIONS.store(true, std::sync::atomic::Ordering::Relaxed);
    }

    let text = gpui_platform::current_platform(true).text_system();
    let mut cx = HeadlessAppContext::with_platform(text, Arc::new(Assets), || {
        gpui_platform::current_headless_renderer()
    });
    let fonts: Vec<std::borrow::Cow<'static, [u8]>> = [
        "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
        "/usr/share/fonts/truetype/noto/NotoSans-Medium.ttf",
        "/usr/share/fonts/truetype/noto/NotoSans-SemiBold.ttf",
        "/usr/share/fonts/truetype/noto/NotoSans-Bold.ttf",
        "/usr/share/fonts/truetype/noto/NotoSans-Italic.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
    ]
    .iter()
    .filter_map(|p| std::fs::read(p).ok().map(Into::into))
    .collect();
    cx.update(|cx| {
        let _ = cx.text_system().add_fonts(fonts);
        phoenix_app::init(cx);
        phoenix_app::demo_media::install(cx);
    });
    let view: Rc<RefCell<Option<Entity<PhoenixApp>>>> = Rc::default();
    let v2 = view.clone();
    let h: f32 = std::env::var("PHOENIX_SHOT_H").ok().and_then(|v| v.parse().ok()).unwrap_or(800.);
    let w: f32 = std::env::var("PHOENIX_SHOT_W").ok().and_then(|v| v.parse().ok()).unwrap_or(1280.);
    let win = cx.open_window(size(px(w), px(h)), move |window, cx| {
        let v = cx.new(|cx| PhoenixApp::new(Arc::new(MockBackend::new()), window, cx));
        *v2.borrow_mut() = Some(v.clone());
        cx.new(|cx| Root::new(v, window, cx))
    })?;
    if let Some(scale) = std::env::var("PHX_SCALE").ok().and_then(|v| v.parse::<f32>().ok()).filter(|s| *s > 0.) {
        cx.update_window(win.into(), |_, window, cx| {
            window.set_scale_factor(scale);
            window.resize(size(px(w), px(h)));
            window.bounds_changed(cx);
        })?;
    }
    let pump = |cx: &mut HeadlessAppContext, n: usize| {
        for _ in 0..n {
            std::thread::sleep(Duration::from_millis(50));
            cx.run_until_parked();
        }
    };
    if login_only {
        let v = view.borrow().clone().expect("view");
        cx.update_window(win.into(), |_, _, cx| {
            v.update(cx, |app, cx| {
                app.prefs.local.zoom = std::env::var("PHX_ZOOM").ok().and_then(|v| v.parse().ok()).unwrap_or(100);
                app.prefs.local.font_size = 16.;
                cx.notify();
            });
        })?;
    }
    pump(&mut cx, 2);
    if !login_only {
        let v = view.borrow().clone().expect("view");
        cx.update_window(win.into(), |_, window, cx| {
            v.update(cx, |app, cx| {
                app.login.with_token = true;
                app.login.token.update(cx, |s, cx| s.set_value("mock-token", window, cx));
                app.submit_login(window, cx);
            });
        })?;
        pump(&mut cx, 30);
        cx.update_window(win.into(), |_, window, cx| {
            v.update(cx, |app, cx| {
                use phoenix_app::ui::{pickers, settings};
                app.prefs.synced.theme = theme;
                app.prefs.local.zoom = std::env::var("PHX_ZOOM").ok().and_then(|v| v.parse().ok()).unwrap_or(100);
                app.prefs.local.font_size = 16.;
                let page = |app: &mut PhoenixApp, p, cx: &mut gpui::Context<PhoenixApp>| {
                    settings::open(app, cx);
                    if let Some(s) = app.settings.as_mut() {
                        s.page = p;
                    }
                };
                if let Ok(code) = std::env::var("PHX_LOCALE") {
                    phoenix_app::i18n::set_locale(&code);
                }
                match scene.as_str() {
                    "account" => page(app, settings::Page::MyAccount, cx),
                    "status" => app.toggle_status_picker(window, cx),
                    "switcher" => app.open_switcher(window, cx),
                    m if m.starts_with("ctx-") => {
                        use phoenix_app::{model::Id, ui::extra_menus::{Target, open}};
                        let g = app.guilds.first().map(|g| g.id);
                        app.select_guild(g, cx);
                        if let Some(general) = app.channels.values().filter(|c| c.guild == g && c.name.as_ref() == "general").map(|c| c.id).min_by_key(|i| i.0) {
                            app.select_channel(general, cx);
                        }
                        app.prefs.synced.developer_mode = true;
                        let at = gpui::point(px(560.), px(260.));
                        let ch = app.sel.channel.unwrap_or_default();
                        match &m["ctx-".len()..] {
                            "channel-mention" => open(Target::ChannelMention(ch), at, window),
                            "role-mention" => open(Target::RoleMention { guild: g.unwrap_or_default(), role: 1 }, at, window),
                            "unknown-user" => phoenix_app::ui::user_menu::open(Id(424242424242), g, at, window),
                            "sound" => open(Target::Sound { id: Id(1), guild: g }, at, window),
                            "attachment-link" => open(
                                Target::AttachmentLink { url: "https://cdn.discordapp.com/attachments/1/2/notes.txt".into(), name: "notes.txt".into() },
                                at,
                                window,
                            ),
                            _ => {}
                        }
                    }
                    "emoji" => pickers::open(app, pickers::Tab::Emoji, pickers::EmojiTarget::Composer, window, cx),
                    "reaction" => {
                        let g = app.guilds.first().map(|g| g.id);
                        app.select_guild(g, cx);
                        let channel = app.sel.channel.unwrap_or_default();
                        pickers::open(app, pickers::Tab::Emoji, pickers::EmojiTarget::Reaction { channel, message: phoenix_app::model::Id(1) }, window, cx);
                    }
                    m if m.starts_with("rtip-") => {
                        use phoenix_app::model::{Id, Reaction};
                        let g = app.guilds.first().map(|g| g.id);
                        app.select_guild(g, cx);
                        if let Some(general) = app.channels.values().filter(|c| c.guild == g && c.name.as_ref() == "general").map(|c| c.id).min_by_key(|i| i.0) {
                            app.select_channel(general, cx);
                        }
                        let ch = app.sel.channel.unwrap_or_default();
                        let variant = m["rtip-".len()..].to_string();
                        let custom = variant.starts_with("custom");
                        let burst = variant == "burst";
                        let count = match variant.as_str() {
                            "1" | "custom" | "custom-open" => 1,
                            "2" => 2,
                            "3" => 3,
                            _ => 7,
                        };
                        let r = Reaction {
                            emoji: if custom { "<:ship_it:1107789271366119486>".into() } else { "😅".into() },
                            emoji_id: custom.then_some(Id(1107789271366119486)),
                            count: if burst { 0 } else { count },
                            burst_count: if burst { count } else { 0 },
                            ..Default::default()
                        };
                        let picked = app.messages.get_mut(&ch).and_then(|x| {
                            let m = x.msgs.iter_mut().rev().nth(1)?;
                            m.reactions = vec![r.clone()];
                            Some(m.id)
                        });
                        if let Some(id) = picked {
                            let key = phoenix_app::ui::chat::burst_tip::pill_key(ch, id, &r, burst);
                            phoenix_app::ui::states::set_hover(key, true);
                            phoenix_app::ui::chat::burst_tip::load_names(app, ch, id, &r, burst, cx);
                            if variant == "custom-open" {
                                phoenix_app::ui::chat::reaction_emoji::expand(key, app, 1107789271366119486, cx);
                            }
                        }
                    }
                    "gif" => pickers::open(app, pickers::Tab::Gif, pickers::EmojiTarget::Composer, window, cx),
                    "sticker" => pickers::open(app, pickers::Tab::Sticker, pickers::EmojiTarget::Composer, window, cx),
                    "friends" => app.select_guild(None, cx),
                    "requests" | "requests-spam" => {
                        app.select_guild(None, cx);
                        app.nav.home = phoenix_app::ui::home::data::HomeView::MessageRequests;
                        app.nav.requests_spam_tab = scene.as_str() == "requests-spam";
                        app.sel.channel = None;
                    }
                    "friends-all" | "friends-pending" | "friends-add" => {
                        app.select_guild(None, cx);
                        app.nav.friends_tab = match scene.as_str() {
                            "friends-all" => phoenix_app::ui::home::data::FriendsTab::All,
                            "friends-add" => phoenix_app::ui::home::data::FriendsTab::AddFriend,
                            _ => phoenix_app::ui::home::data::FriendsTab::Pending,
                        };
                        phoenix_app::ui::quest_bar::force_expanded(std::env::var_os("PHX_QUEST_EXPANDED").is_some());
                    }
                    "inbox" | "pins" | "threads" | "search" => {
                        let g = app.guilds.first().map(|g| g.id);
                        app.select_guild(g, cx);
                        match scene.as_str() {
                            "inbox" => app.toggle_inbox(cx),
                            "pins" => app.toggle_pins(cx),
                            "threads" => app.toggle_threads_popout(cx),
                            _ => phoenix_app::ui::search::open(app, window, cx),
                        }
                    }
                    "thread-more" => {
                        let g = app.guilds.first().map(|g| g.id);
                        app.select_guild(g, cx);
                        let parent = g
                            .and_then(|g| app.guild_channels.get(&g))
                            .into_iter()
                            .flatten()
                            .copied()
                            .find(|c| app.channels.get(c).is_some_and(|c| c.kind == phoenix_app::model::ChannelKind::Text));
                        if let Some(parent) = parent {
                            let base = (1_764_590_400_000u64 - 1_420_070_400_000) << 22;
                            let names = ["release notes draft", "bug triage for the voice panel", "weekend game night", "screenshots"];
                            let threads = names
                                .iter()
                                .enumerate()
                                .map(|(i, n)| phoenix_app::model::Channel {
                                    id: phoenix_app::model::Id(base - (((i as u64 + 1) * 2_700_000) << 22)),
                                    guild: g,
                                    parent: Some(parent),
                                    name: (*n).into(),
                                    topic: None,
                                    kind: phoenix_app::model::ChannelKind::Text,
                                    position: 0,
                                    unread: false,
                                    muted: false,
                                    mentions: 0,
                                    voice_users: Vec::new(),
                                })
                                .collect();
                            app.nav.other_threads.insert(parent, threads);
                            phoenix_app::ui::thread_more::show(parent);
                        }
                    }
                    "pin-confirm" | "unpin-confirm" => {
                        let g = app.guilds.first().map(|g| g.id);
                        app.select_guild(g, cx);
                        if scene == "unpin-confirm" {
                            app.toggle_pins(cx);
                        }
                    }
                    m if m.starts_with("modal-") => {
                        use phoenix_app::ui::modals::{self, Modal};
                        let g = app.guilds.first().map(|g| g.id);
                        app.select_guild(g, cx);
                        let ch = app.sel.channel;
                        let user = app.users.keys().copied().filter(|u| *u != app.me.id).min_by_key(|u| u.0);
                        match &m["modal-".len()..] {
                            "shortcuts" => phoenix_app::shortcuts::open_help(),
                            "delete" => {
                                if let Some(ch) = ch {
                                    let id = app.messages.get(&ch).and_then(|x| x.msgs.last()).map(|m| m.id);
                                    app.chat.confirm_delete = id.map(|id| (ch, id));
                                }
                            }
                            "poll" => {
                                if let Some(ch) = ch {
                                    phoenix_app::actions::open_modal(Modal::CreatePoll(modals::poll_create::State::new(ch)), Some(&mut *window));
                                }
                            }
                            "report-message" => {
                                if let Some(ch) = ch {
                                    let id = app.messages.get(&ch).and_then(|x| x.msgs.last()).map(|m| m.id);
                                    if let Some(id) = id {
                                        app.open_report(
                                            phoenix_api::rest::reporting::ReportTarget::Message { channel: phoenix_api::models::Snowflake(ch.0), message: phoenix_api::models::Snowflake(id.0) },
                                            cx,
                                        );
                                    }
                                }
                            }
                            "viewer" => {
                                let url: gpui::SharedString = "https://cdn.discordapp.com/embed/avatars/0.png".into();
                                phoenix_app::media::open_viewer(
                                    phoenix_app::media::ViewerImage { url: url.clone(), original: url, filename: "0.png".into(), width: 256, height: 256, author: None, video: None },
                                    cx,
                                );
                            }
                            "onboarding" | "onboarding-q" | "onboarding-picked" | "onboarding-dd" | "onboarding-rules" | "onboarding-conn" => {
                                if let Some(g) = g {
                                    let role = app.roles.get(&g).and_then(|r| r.iter().find(|r| r.name != "@everyone")).map(|r| r.id.0.to_string()).unwrap_or_default();
                                    let chan = app.guild_channels.get(&g).and_then(|c| c.first()).map(|c| c.0.to_string()).unwrap_or_default();
                                    let mut v = serde_json::json!({"guild_id": g.0.to_string(), "enabled": true, "prompts": [
                                        {"id": "1", "title": "What brings you here?", "single_select": false, "required": true, "options": [
                                            {"id": "11", "title": "Rust", "description": "Talk about the client", "emoji": {"name": "\u{1F980}"}, "role_ids": [role], "channel_ids": [chan]},
                                            {"id": "12", "title": "Design", "description": "Pixels and parity", "emoji": {"name": "\u{1F3A8}"}},
                                            {"id": "13", "title": "Testing", "emoji": {"name": "\u{1F9EA}"}}]},
                                        {"id": "2", "type": 1, "title": "Which languages do you speak?", "single_select": false, "required": false, "options": [
                                            {"id": "21", "title": "English", "emoji": {"name": "\u{1F1EC}\u{1F1E7}"}},
                                            {"id": "22", "title": "Fran\u{e7}ais", "emoji": {"name": "\u{1F1EB}\u{1F1F7}"}, "role_ids": [role]}]}]});
                                    if m == "modal-onboarding-conn" {
                                        v["connections"] = serde_json::json!([
                                            {"connection_type": 1, "provider_id": "twitch"},
                                            {"connection_type": 1, "provider_id": "youtube"},
                                            {"connection_type": 0, "application_id": "1402418491272986635", "description": "Link your game account to get your rank role."}]);
                                        phoenix_app::ui::join_flow::preview_applications(vec![("1402418491272986635".into(), "Phoenix Arena".into(), None)]);
                                    }
                                    phoenix_app::ui::join_flow::open_onboarding_preview(g, phoenix_app::ui::join_flow::parse_onboarding(&v), cx);
                                    let rules = phoenix_app::ui::join_flow::parse_member_verification(&serde_json::json!({"version": "1", "form_fields": [
                                        {"field_type": "TERMS", "values": ["Be kind to everyone", "No spam or self promotion", "Keep it in the right channel"]}]}));
                                    match &m["modal-".len()..] {
                                        "onboarding-q" => phoenix_app::ui::join_flow::preview_jump(phoenix_app::ui::join_flow::Step::Prompt(0), Some((g, rules))),
                                        "onboarding-picked" => {
                                            phoenix_app::ui::join_flow::preview_jump(phoenix_app::ui::join_flow::Step::Prompt(0), Some((g, rules)));
                                            phoenix_app::ui::join_flow::preview_select("1", "11", Some((g, [(role, 1284u64)].into_iter().collect())), false);
                                        }
                                        "onboarding-dd" => {
                                            phoenix_app::ui::join_flow::preview_jump(phoenix_app::ui::join_flow::Step::Prompt(1), Some((g, rules)));
                                            phoenix_app::ui::join_flow::preview_select("2", "22", None, true);
                                        }
                                        "onboarding-rules" => phoenix_app::ui::join_flow::preview_jump(phoenix_app::ui::join_flow::Step::Rules, Some((g, rules))),
                                        "onboarding-conn" => phoenix_app::ui::join_flow::preview_jump(phoenix_app::ui::join_flow::Step::Connections, Some((g, rules))),
                                        _ => {}
                                    }
                                }
                            }
                            "application" => {
                                if let Some(g) = g {
                                    let form = phoenix_app::ui::member_application::parse_form(&serde_json::json!({"version": "1", "form_fields": [
                                        {"field_type": "TERMS", "label": "Read and agree to the server rules", "values": ["Be kind to everyone", "No spam or self promotion"], "required": true},
                                        {"field_type": "TEXT_INPUT", "label": "How did you find this server?", "required": true},
                                        {"field_type": "PARAGRAPH", "label": "Tell us a bit about yourself", "required": false},
                                        {"field_type": "MULTIPLE_CHOICE", "label": "Which platform do you use?", "choices": ["Linux", "Windows", "macOS"], "required": true}]}));
                                    phoenix_app::ui::member_application::open(g, form, true, cx);
                                    phoenix_app::ui::member_application::preview_answer(0, phoenix_app::ui::member_application::Answer::Agree(true));
                                    phoenix_app::ui::member_application::preview_answer(3, phoenix_app::ui::member_application::Answer::Choice(0));
                                }
                            }
                            "report" => app.open_report(phoenix_api::rest::reporting::ReportTarget::Guild { guild: phoenix_api::models::Snowflake(g.map_or(1, |g| g.0)) }, cx),
                            "golive" => modals::go_live::open(Some(&mut *window)),
                            "follow" => {
                                if let Some(ch) = ch {
                                    modals::follow::open(ch, window);
                                }
                            }
                            "folder" => {
                                let id = app.nav.folders.iter().find_map(|f| f.id).unwrap_or(1);
                                app.open_folder_settings(id, cx);
                            }
                            "ignore" => {
                                if let Some(u) = user {
                                    phoenix_app::actions::open_modal(Modal::Ignore(u), Some(&mut *window));
                                }
                            }
                            "tag" => {
                                if let Some(g) = g {
                                    phoenix_app::ui::modals::guild_tag::open(g, Some(&mut *window));
                                }
                            }
                            "accounts" => phoenix_app::ui::modals::accounts::open(Some(&mut *window)),
                            "addaccount" => app.add_account(cx),
                            "accounts-limit" => {
                                app.open_switch_accounts(cx);
                                modals::accounts::request_add(app, modals::accounts::MAX_ACCOUNTS, window, cx);
                            }
                            "update" => phoenix_app::actions::open_modal(Modal::Update, Some(&mut *window)),
                            "captcha" => phoenix_captcha::preview(),
                            _ => phoenix_app::actions::open_modal(Modal::BurstUpsell, Some(&mut *window)),
                        }
                    }
                    m if m.starts_with("mod-") => {
                        use phoenix_app::commands::state::ModKind;
                        let g = app.guilds.first().map(|g| g.id);
                        app.select_guild(g, cx);
                        let user = app.users.keys().copied().filter(|u| *u != app.me.id).min_by_key(|u| u.0);
                        if let (Some(g), Some(u)) = (g, user) {
                            let kind = match &m["mod-".len()..] {
                                "kick" => ModKind::Kick,
                                "ban" | "ban-other" => ModKind::Ban(phoenix_app::ui::inbox::BAN_DEFAULT_DELETE),
                                "untimeout" => ModKind::Timeout(0),
                                _ => ModKind::Timeout(60),
                            };
                            app.open_moderation(g, u, kind, cx);
                            if m == "mod-ban-other"
                                && let Some(d) = app.parity.moderation.as_mut()
                            {
                                d.ban_reason = Some(3);
                            }
                        }
                    }
                    m if m.starts_with("gs-onboarding") => {
                        let g = phoenix_app::model::Id(100);
                        let me = app.me.id;
                        if let Some(guild) = app.guilds.iter_mut().find(|x| x.id == g) {
                            guild.owner = Some(me);
                        }
                        phoenix_app::ui::server_pages::mock::set_onboarding_enabled(m == "gs-onboarding-on");
                        phoenix_app::ui::server_pages::set_flag(g, "onboarding-wizard", m != "gs-onboarding");
                        let step = if m == "gs-onboarding-on" { 4 } else { m.strip_prefix("gs-onboarding-").and_then(|n| n.parse().ok()).unwrap_or(0) };
                        phoenix_app::ui::server_pages::onboarding::set_step(g, step);
                        app.open_server_settings(g, phoenix_app::ui::modals::server_settings::section_index("menu.gs.onboarding"), cx);
                    }
                    m if m.starts_with("gs-community") => {
                        let g = phoenix_app::model::Id(100);
                        let me = app.me.id;
                        if let Some(guild) = app.guilds.iter_mut().find(|x| x.id == g) {
                            guild.owner = Some(me);
                            guild.member_count = Some(1500);
                        }
                        app.open_server_settings(g, phoenix_app::ui::modals::server_settings::section_index("menu.gs.community"), cx);
                        if let Some(step) = m.strip_prefix("gs-community-wizard-").and_then(|n| n.parse().ok()) {
                            phoenix_app::ui::server_pages::community::request_wizard(step);
                        }
                        if m == "gs-community-intro" {
                            phoenix_app::ui::server_pages::community::preview_without_community(g);
                        }
                        if m == "gs-community-dirty" {
                            phoenix_app::ui::server_pages::community::preview_edit(g);
                        }
                    }
                    m if m.starts_with("gs-tag") => {
                        let g = phoenix_app::model::Id(100);
                        let me = app.me.id;
                        if let Some(guild) = app.guilds.iter_mut().find(|x| x.id == g) {
                            guild.owner = Some(me);
                        }
                        app.open_server_settings(g, phoenix_app::ui::modals::server_settings::section_index("menu.gs.tag"), cx);
                        if m != "gs-tag" && m != "gs-tag-enter" {
                            phoenix_app::ui::server_pages::tag::set_badge(g, 3);
                        }
                    }
                    m if m.starts_with("gs-role-") => {
                        let g = phoenix_app::model::Id(100);
                        let me = app.me.id;
                        if let Some(guild) = app.guilds.iter_mut().find(|x| x.id == g) {
                            guild.owner = Some(me);
                        }
                        app.open_server_settings(g, phoenix_app::ui::modals::server_settings::section_index("menu.gs.roles"), cx);
                    }
                    m if m.starts_with("pills-") => pills_scene(app, &m["pills-".len()..], cx),
                    "members" => {
                        let g = app.guilds.first().map(|g| g.id);
                        app.select_guild(g, cx);
                    }
                    "dm-profile" => {
                        app.select_guild(None, cx);
                        let dm = app.channels.values().filter(|c| c.guild.is_none() && c.voice_users.len() == 1).map(|c| c.id).min_by_key(|i| i.0);
                        if let Some(id) = dm {
                            app.select_channel(id, cx);
                        }
                        app.view.show_members = true;
                    }
                    "dm-menu" | "dm-submenu" => {
                        app.select_guild(None, cx);
                        let dm = app.channels.values().filter(|c| c.guild.is_none() && !c.voice_users.is_empty()).map(|c| c.id).min_by_key(|i| i.0);
                        if let Some(id) = dm {
                            phoenix_app::ui::nav_menus::open(phoenix_app::ui::nav_menus::Target::Channel(id), gpui::point(px(232.), px(88.)), window);
                            if scene == "dm-submenu" {
                                phoenix_app::ui::context_menu::debug_open_submenu(3);
                            }
                        }
                    }
                    "guild-menu" => {
                        if let Some(g) = app.guilds.first().map(|g| g.id) {
                            phoenix_app::ui::nav_menus::open(phoenix_app::ui::nav_menus::Target::Guild(g), gpui::point(px(40.), px(120.)), window);
                        }
                    }
                    "channel-menu" => {
                        let g = app.guilds.first().map(|g| g.id);
                        app.select_guild(g, cx);
                        if let Some(id) = app.sel.channel {
                            phoenix_app::ui::nav_menus::open(phoenix_app::ui::nav_menus::Target::Channel(id), gpui::point(px(200.), px(120.)), window);
                        }
                    }
                    "friends-menu" => {
                        app.select_guild(None, cx);
                        if let Some(u) = app.nav.relationships.iter().find(|r| r.kind == phoenix_app::ui::home::data::RelationshipKind::Friend).map(|r| r.user) {
                            phoenix_app::ui::user_menu::open(u, None, gpui::point(gpui::px(700.), gpui::px(160.)), window);
                        }
                    }
                    "member-menu" => {
                        let g = app.guilds.first().map(|g| g.id);
                        app.select_guild(g, cx);
                        let uid = g.and_then(|g| app.members.get(&g)).and_then(|m| m.iter().map(|m| m.user).find(|u| *u != app.me.id));
                        if let Some(uid) = uid {
                            phoenix_app::ui::user_menu::open(uid, g, gpui::point(px(900.), px(120.)), window);
                        }
                    }
                    "voice-user-menu" | "voice-self-menu" => {
                        app.prefs.synced.developer_mode = true;
                        let own = scene == "voice-self-menu";
                        let me = app.me.id;
                        let hit = app.channels.values().filter_map(|c| {
                            let u = c.voice_users.iter().copied().filter(|u| (*u == me) == own).min_by_key(|u| u.0)?;
                            Some((c.id.0, c.guild, u))
                        }).min_by_key(|h| h.0).map(|(_, g, u)| (g, u));
                        if let Some((g, u)) = hit {
                            app.select_guild(g, cx);
                            phoenix_app::ui::user_menu::open(u, g, gpui::point(px(250.), px(90.)), window);
                        }
                    }
                    "games" => page(app, settings::Page::RegisteredGames, cx),
                    "developer" => page(app, settings::Page::Advanced, cx),
                    "profile" | "profile-modal" => {
                        let g = app.guilds.first().map(|g| g.id);
                        app.select_guild(g, cx);
                        let me = app.me.id;
                        let uid = if std::env::var_os("PHX_PROFILE_SELF").is_some() {
                            Some(me)
                        } else {
                            g.and_then(|g| app.members.get(&g)).and_then(|m| m.iter().map(|m| m.user).find(|u| *u != me))
                        };
                        if let Some(uid) = uid {
                            if let Ok(text) = std::env::var("PHX_PROFILE_STATUS") {
                                if uid == me {
                                    app.people.custom_status = Some(text.into());
                                } else {
                                    app.people.activities.insert(
                                        uid,
                                        vec![phoenix_app::presence::Activity {
                                            kind: phoenix_app::presence::ActivityKind::Custom,
                                            name: "Custom Status".into(),
                                            details: None,
                                            state: Some(text.into()),
                                            emoji: None,
                                            url: None,
                                            display_type: None,
                                            image: None,
                                            start: None,
                                            application_id: None,
                                            party: None,
                                            platform: None,
                                            flags: 0,
                                            ..Default::default()
                                        }],
                                    );
                                }
                            }
                            app.open_profile(uid, g, gpui::point(px(1000.), px(200.)), window, cx);
                            let roles = g.and_then(|g| app.roles.get(&g)).map(|r| r.iter().take(3).map(|r| r.id).collect()).unwrap_or_default();
                            app.people.profiles.insert(
                                uid,
                                phoenix_app::presence::Profile {
                                    user: uid,
                                    banner: None,
                                    accent: Some(0x5865F2),
                                    decoration: None,
                                    pronouns: "they/them".into(),
                                    bio: std::env::var("PHX_BIO").unwrap_or_else(|_| "Building native clients in Rust. Coffee first.".into()).into(),
                                    roles,
                                    nick: None,
                                    created: 1_500_000_000,
                                    joined: Some(1_650_000_000),
                                    note: "".into(),
                                    mutual_guilds: 3,
                                    mutual_friends_count: 2,
                                    mutual_friends: {
                                        let mut f: Vec<_> = app.users.values().filter(|u| u.id != uid && u.id != app.me.id).cloned().collect();
                                        f.sort_by_key(|u| u.id.0);
                                        f.truncate(2);
                                        f
                                    },
                                    mutual_guild_ids: app.guilds.iter().take(3).map(|g| g.id).collect(),
                                    badges: Vec::new(),
                                    theme: std::env::var("PHX_PROFILE_THEME").ok().and_then(|v| {
                                        let (a, b) = v.split_once(',')?;
                                        Some((u32::from_str_radix(a, 16).ok()?, u32::from_str_radix(b, 16).ok()?))
                                    }),
                                    ..Default::default()
                                },
                            );
                            if scene == "profile-modal" {
                                app.open_profile_modal(uid, cx);
                            }
                        }
                    }
                    "boost" => page(app, settings::Page::ServerBoost, cx),
                    "guild-notify" => {
                        let g = app.guilds[0].id;
                        let st = phoenix_app::ui::modals::guild_notify::State::new(app, g);
                        phoenix_app::actions::open_modal(phoenix_app::ui::modals::Modal::GuildNotify(st), None);
                    }
                    "incoming-call" => {
                        app.select_guild(None, cx);
                        app.parity.incoming_call = app.dms.first().copied();
                    }
                    "voice-elsewhere" => {
                        if let Some(id) = app.vc.voice_channel {
                            let guild = app.channels.get(&id).and_then(|c| c.guild);
                            let me = app.me.id;
                            app.apply_voice_state(guild, Some(id), me, false);
                            app.sel.guild = guild;
                            app.sel.channel = Some(id);
                        }
                    }
                    "emoji-pop" => {
                        let g = app.guilds.first().map(|g| g.id);
                        app.select_guild(g, cx);
                        let id = app.channels.values().filter(|c| c.guild == g && c.name.as_ref() == "showcase").map(|c| c.id).min_by_key(|i| i.0);
                        if let Some(id) = id {
                            app.select_channel(id, cx);
                        }
                    }
                    "join" => {
                        let id = app.channels.values().filter(|c| c.name.as_ref() == "showcase").map(|c| c.id).min_by_key(|i| i.0);
                        if let Some(id) = id {
                            app.select_channel(id, cx);
                        }
                    }
                    "events" | "browse" | "guide" => {
                        let g = app.guilds.first().map(|g| g.id);
                        app.select_guild(g, cx);
                        if let Some(g) = g {
                            match scene.as_str() {
                                "events" => phoenix_app::ui::events::open(app, g, cx),
                                "browse" => phoenix_app::ui::community::open_tab(app, g, true, cx),
                                _ => phoenix_app::ui::guide::open(app, g, cx),
                            }
                        }
                    }
                    "drop-chat" | "drop-thread" => {
                        use phoenix_app::ui::chat::file_drop::accepts;
                        let gids: Vec<_> = app.guilds.iter().map(|g| g.id).collect();
                        let pick = gids.into_iter().find_map(|g| {
                            let text: Vec<_> = app
                                .guild_channels
                                .get(&g)?
                                .iter()
                                .copied()
                                .filter(|c| app.channels[c].kind == phoenix_app::model::ChannelKind::Text && accepts(app, *c))
                                .collect();
                            (text.len() >= 2).then_some((g, text))
                        });
                        if let Some((g, text)) = pick {
                            app.select_guild(Some(g), cx);
                            let ch = text[0];
                            app.select_channel(ch, cx);
                            if scene == "drop-thread" {
                                let (id, name) = (text[1], app.channels[&text[1]].name.clone());
                                app.open_thread(phoenix_app::model::ThreadRef { id, name, message_count: 0 }, window, cx);
                            }
                        }
                    }
                    "forum" | "post" => {
                        let id = app.channels.values().filter(|c| c.kind == phoenix_app::model::ChannelKind::Forum).map(|c| c.id).min_by_key(|i| i.0);
                        if let Some(id) = id {
                            app.select_channel(id, cx);
                        }
                    }
                    _ => page(app, settings::Page::Appearance, cx),
                }
                cx.notify();
            });
        })?;
        pump(&mut cx, 4);
        if scene == "pin-confirm" || scene == "unpin-confirm" {
            let unpin = scene == "unpin-confirm";
            for _ in 0..40 {
                let ready = cx.update_window(win.into(), |_, _, cx| {
                    let app = v.read(cx);
                    app.sel.channel.and_then(|ch| app.messages.get(&ch)).is_some_and(|x| x.msgs.iter().any(|m| !m.content.is_empty()))
                })?;
                if ready {
                    break;
                }
                pump(&mut cx, 2);
            }
            for _ in 0..10 {
                cx.update_window(win.into(), |_, _, cx| {
                    v.update(cx, |app, cx| {
                        if app.chat.confirm_pin.is_some() {
                            return;
                        }
                        if let Some(ch) = app.sel.channel {
                            let last = app.messages.get(&ch).and_then(|x| x.msgs.iter().rev().find(|m| !m.content.is_empty()).cloned());
                            if let Some(mut m) = last {
                                m.pinned = unpin;
                                app.request_pin_message(ch, m, false, cx);
                            }
                        }
                    });
                })?;
                pump(&mut cx, 6);
            }
        }
        if scene == "voice-elsewhere" {
            cx.update_window(win.into(), |_, _, cx| {
                v.update(cx, |app, cx| {
                    eprintln!("voice-elsewhere: taken={:?} voice={:?} selected={:?}", app.vc.voice_taken_elsewhere, app.vc.voice_channel, app.sel.channel);
                    if app.vc.voice_taken_elsewhere.is_none() && app.vc.voice_channel.is_none() {
                        app.vc.voice_taken_elsewhere = app.sel.channel;
                    }
                    cx.notify();
                });
            })?;
            pump(&mut cx, 2);
        }
        if scene == "post" {
            cx.update_window(win.into(), |_, window, cx| {
                v.update(cx, |app, cx| {
                    let post = app
                        .sel.channel
                        .and_then(|f| app.parity.forums.get(&f))
                        .and_then(|f| f.posts.first())
                        .map(|p| phoenix_app::model::ThreadRef { id: p.thread, name: p.title.clone().into(), message_count: p.message_count });
                    if let Some(r) = post {
                        app.open_thread(r, window, cx);
                    }
                });
            })?;
            pump(&mut cx, 4);
        }
    }
    if login_only {
        let v = view.borrow().clone().expect("view");
        let who = match scene.as_str() {
            "login-mfa-sms" => "sms@phoenix.demo",
            "login-mfa-key" => "key@phoenix.demo",
            "login-mfa" | "login-mfa-error" => "totp@phoenix.demo",
            "login-invalid" => "invalid@phoenix.demo",
            "login-disabled" => "disabled@phoenix.demo",
            "login-deletion" => "deleted@phoenix.demo",
            "login-location" | "login-location-partial" | "login-location-error" => "location@phoenix.demo",
            "login-suspended" | "login-suspended-open" | "login-suspended-detail" | "login-suspended-appeal" | "login-suspended-appeal-confirm"
            | "login-suspended-appeal-sent" | "login-suspended-appeal-note" | "login-suspended-appeal-confirm-note" | "login-suspended-too-late" => {
                "suspended@phoenix.demo"
            }
            "login-suspended-coppa" | "login-suspended-coppa-appeal" => "coppa@phoenix.demo",
            "login-suspended-underage" => "underage@phoenix.demo",
            "login-suspended-expired" => "suspended-expired@phoenix.demo",
            _ => "mfa@phoenix.demo",
        };
        if !scene.starts_with("login-qr") && scene != "login" {
            cx.update_window(win.into(), |_, window, cx| {
                v.update(cx, |app, cx| {
                    app.login.email.update(cx, |s, cx| s.set_value(who, window, cx));
                    app.login.password.update(cx, |s, cx| s.set_value("demo", window, cx));
                    app.submit_login(window, cx);
                });
            })?;
            pump(&mut cx, 10);
        }
        cx.update_window(win.into(), |_, window, cx| {
            v.update(cx, |app, cx| {
                use phoenix_app::auth::{self, MfaSlide};
                match scene.as_str() {
                    "login-mfa-select" => auth::set_slide(app, MfaSlide::Select, cx),
                    "login-mfa-backup" => auth::set_slide(app, MfaSlide::Backup, cx),
                    "login-mfa-backup-code" => auth::set_slide(app, MfaSlide::BackupAck, cx),
                    "login-qr" => {
                        if let Some((modules, size)) = auth::qr_matrix("https://discord.com/ra/PhoenixDemoFingerprintPhoenixDemoFingerprin") {
                            app.login_ui.qr = auth::QrState::Code { url: String::new(), modules, size };
                        }
                    }
                    "login-qr-scanned" => {
                        app.login_ui.qr = auth::QrState::Scanned { name: "phoenix".into(), avatar: auth::scanned_avatar("80351110224678912", None) };
                    }
                    "login-qr-loading" => app.login_ui.qr = auth::QrState::Connecting,
                    "login-mfa-error" => {
                        app.login.mfa.update(cx, |s, cx| s.set_value("000000", window, cx));
                        auth::submit_mfa(app, cx);
                    }
                    "login-location-partial" => app.login.phone.update(cx, |s, cx| s.set_value("123", window, cx)),
                    "login-location-error" => {
                        app.login.phone.update(cx, |s, cx| s.set_value("000000", window, cx));
                        auth::gate::submit_phone(app, "000000".into(), window, cx);
                    }
                    "login-suspended-open" => {
                        auth::gate::toggle(app, 0, cx);
                        auth::gate::toggle(app, 1, cx);
                    }
                    sc if sc.starts_with("login-suspended-") && sc != "login-suspended-expired" => {
                        auth::gate::toggle(app, 0, cx);
                        let active = match &app.login_ui.suspended.hub {
                            auth::gate::HubState::Ready(hub) => hub.split(chrono::Utc::now()).0,
                            _ => Vec::new(),
                        };
                        let pick = if sc == "login-suspended-too-late" { active.get(3) } else { active.first() };
                        if let Some(id) = pick.map(|v| v.id) {
                            auth::gate::open_detail(app, id, cx);
                            let appeal = sc.contains("appeal");
                            if appeal {
                                auth::gate::let_us_know(app, window, cx);
                            }
                            if appeal && !sc.starts_with("login-suspended-coppa") {
                                auth::gate::appeal_next(app, cx);
                                let note = sc.ends_with("note");
                                auth::gate::select_signal(app, if note { auth::gate::SOMETHING_ELSE } else { 0 }, window, cx);
                                if note && let Some(n) = app.login_ui.suspended.appeal.as_ref().and_then(|a| a.note.clone()) {
                                    n.update(cx, |s, cx| s.set_value("The message was a joke between friends, not an advert.", window, cx));
                                }
                                if sc.contains("confirm") || sc.ends_with("sent") {
                                    auth::gate::appeal_next(app, cx);
                                }
                                if sc.ends_with("sent") {
                                    auth::gate::appeal_next(app, cx);
                                }
                            }
                        }
                    }
                    _ => {}
                }
                cx.notify();
            });
        })?;
        pump(&mut cx, 10);
    }
    if std::env::var_os("PHX_UPDATE_MOCK").is_some() {
        phoenix_app::updater::set_mock_available(phoenix_app::updater::ReleaseInfo {
            tag: "v0.2.0-beta.4".into(),
            name: "Discord Phoenix v0.2.0-beta.4".into(),
            body: String::new(),
            html_url: String::new(),
            prerelease: true,
            published_at: "2026-11-28T12:00:00Z".into(),
            asset: None,
            sha256sums_url: None,
        });
        cx.update_window(win.into(), |_, window, _| window.refresh())?;
        pump(&mut cx, 4);
    }
    if scene.starts_with("gs-tag-") {
        let v = view.borrow().clone().expect("view");
        pump(&mut cx, 10);
        cx.update_window(win.into(), |_, _, cx| {
            v.update(cx, |_, cx| {
                match scene.as_str() {
                    "gs-tag-enter" => phoenix_app::ui::server_pages::tag::set_badge(phoenix_app::model::Id(100), 3),
                    "gs-tag-emph" => {
                        phoenix_app::ui::unsaved::block();
                    }
                    _ => {}
                }
                cx.notify();
            });
        })?;
        let delay: u64 = std::env::var("PHX_DELAY_MS").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
        std::thread::sleep(Duration::from_millis(delay));
        cx.update_window(win.into(), |_, window, _| window.refresh())?;
        pump(&mut cx, 1);
        if scene == "gs-tag-changed" {
            let key = (phoenix_app::model::Id(100), "tag".to_owned());
            for _ in 0..20 {
                if let Some(e) = phoenix_app::ui::server_pages::with(|s| s.inputs.get(&key).cloned()) {
                    cx.update_window(win.into(), |_, window, cx| e.update(cx, |s, cx| s.set_value("RUST", window, cx)))?;
                    break;
                }
                pump(&mut cx, 5);
            }
            pump(&mut cx, 5);
            cx.update_window(win.into(), |_, window, _| window.refresh())?;
            pump(&mut cx, 1);
        }
    }
    if scene.starts_with("gs-role-") {
        use phoenix_app::ui::modals::server_settings as ss;
        let v = view.borrow().clone().expect("view");
        pump(&mut cx, 10);
        cx.update_window(win.into(), |_, _, cx| {
            v.update(cx, |app, cx| {
                let role = ss::with_state(|s| ss::roles::sorted_roles(s).iter().map(|r| ss::kit::n(r, "id")).find(|id| *id != s.guild.0)).flatten();
                if let Some(id) = role {
                    ss::roles::open_role(id, app, cx);
                    ss::with_state(|s| {
                        if let Some(e) = s.role.as_mut() {
                            if scene == "gs-role-members" {
                                e.tab = ss::roles::Tab::Members;
                                s.data.insert("counts", serde_json::json!({ id.to_string(): 500 }));
                            } else {
                                e.hoist = !e.hoist;
                            }
                        }
                    });
                }
                cx.notify();
            });
        })?;
        pump(&mut cx, 10);
        if scene == "gs-role-saved" {
            cx.update_window(win.into(), |_, window, cx| {
                v.update(cx, |app, cx| ss::save(app, window, cx));
            })?;
            pump(&mut cx, 20);
        }
        cx.update_window(win.into(), |_, window, _| window.refresh())?;
        pump(&mut cx, 4);
    }
    if scene.starts_with("pills-") {
        let frames: usize = std::env::var("PHX_PILL_FRAMES").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
        for f in 0..frames.max(3) {
            std::thread::sleep(Duration::from_millis(if frames > 0 { 16 } else { 300 }));
            cx.update_window(win.into(), |_, window, _| window.refresh())?;
            pump(&mut cx, 1);
            if frames > 0 {
                if std::env::var_os("PHX_PILL_REBUILD").is_some() {
                    let v = view.borrow().clone().expect("view");
                    cx.update_window(win.into(), |_, _, cx| {
                        v.update(cx, |app, cx| {
                            app.rebuild_sidebar();
                            cx.notify();
                        });
                    })?;
                }
                eprintln!("frame {f} {}", phoenix_app::ui::channel_unread_bar::trace());
            }
        }
    }
    if scene.starts_with("rtip-") {
        std::thread::sleep(Duration::from_millis(900));
        for _ in 0..4 {
            cx.update_window(win.into(), |_, window, _| window.refresh())?;
            pump(&mut cx, 4);
        }
    }
    if let Some((x, y)) = std::env::var("PHX_MOUSE").ok().and_then(|v| {
        let (x, y) = v.split_once(',')?;
        Some((x.trim().parse::<f32>().ok()?, y.trim().parse::<f32>().ok()?))
    }) {
        for _ in 0..2 {
            let ev = gpui::PlatformInput::MouseMove(gpui::MouseMoveEvent { position: gpui::point(px(x), px(y)), pressed_button: None, modifiers: gpui::Modifiers::default() });
            cx.update_window(win.into(), |_, window, cx| {
                window.dispatch_event(ev, cx);
            })?;
            pump(&mut cx, 4);
        }
    }
    if let Some((x, y)) = std::env::var("PHX_CLICK").ok().and_then(|v| {
        let (x, y) = v.split_once(',')?;
        Some((x.trim().parse::<f32>().ok()?, y.trim().parse::<f32>().ok()?))
    }) {
        let position = gpui::point(px(x), px(y));
        let modifiers = gpui::Modifiers::default();
        let evs = [
            gpui::PlatformInput::MouseMove(gpui::MouseMoveEvent { position, pressed_button: None, modifiers }),
            gpui::PlatformInput::MouseDown(gpui::MouseDownEvent { button: gpui::MouseButton::Left, position, modifiers, click_count: 1, first_mouse: false }),
            gpui::PlatformInput::MouseUp(gpui::MouseUpEvent { button: gpui::MouseButton::Left, position, modifiers, click_count: 1 }),
        ];
        for ev in evs {
            cx.update_window(win.into(), |_, window, cx| {
                window.dispatch_event(ev, cx);
            })?;
            pump(&mut cx, 4);
        }
        pump(&mut cx, 40);
    }
    if let Some((x, y, shift)) = std::env::var("PHX_FILE_DRAG").ok().and_then(|v| {
        let mut it = v.split(',');
        let x = it.next()?.trim().parse::<f32>().ok()?;
        let y = it.next()?.trim().parse::<f32>().ok()?;
        Some((x, y, it.next().is_some_and(|m| m.trim() == "shift")))
    }) {
        let position = gpui::point(px(x), px(y));
        let modifiers = gpui::Modifiers { shift, ..Default::default() };
        let paths = gpui::ExternalPaths(vec![std::path::PathBuf::from("/tmp/phoenix-drop.png")].into());
        let events = [
            gpui::PlatformInput::ModifiersChanged(gpui::ModifiersChangedEvent { modifiers, capslock: Default::default() }),
            gpui::PlatformInput::FileDrop(gpui::FileDropEvent::Entered { position, paths }),
            gpui::PlatformInput::FileDrop(gpui::FileDropEvent::Pending { position }),
        ];
        for ev in events {
            cx.update_window(win.into(), |_, window, cx| {
                window.dispatch_event(ev, cx);
            })?;
            pump(&mut cx, 2);
        }
        for _ in 0..5 {
            std::thread::sleep(Duration::from_millis(300));
            cx.update_window(win.into(), |_, window, cx| {
                window.dispatch_event(gpui::PlatformInput::FileDrop(gpui::FileDropEvent::Pending { position }), cx);
            })?;
            pump(&mut cx, 2);
        }
    }
    if let Ok(list) = std::env::var("PHX_TRAY_FILES") {
        let v = view.borrow().clone().expect("view");
        for item in list.split(',').filter(|s| !s.is_empty()) {
            let (spoiler, path) = item.strip_prefix('!').map_or((false, item), |p| (true, p));
            let (path, alt) = path.split_once('=').map_or((path, None), |(p, a)| (p, Some(a.to_string())));
            let bytes = std::fs::read(path)?;
            let name = std::path::Path::new(path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            cx.update(|cx| {
                v.update(cx, |app, cx| {
                    app.push_upload(name, bytes);
                    if let Some(f) = app.chat.uploads.last_mut() {
                        f.spoiler = spoiler;
                        f.description = alt.unwrap_or_default();
                    }
                    cx.notify();
                })
            });
        }
        for _ in 0..30 {
            cx.update_window(win.into(), |_, window, _| window.refresh())?;
            pump(&mut cx, 4);
        }
    }
    let frames = if std::env::var_os("PHX_MOCK_DECO").is_some() || std::env::var_os("PHX_WAIT_IMAGES").is_some() { 20 } else { 1 };
    for _ in 0..frames {
        cx.update_window(win.into(), |_, window, _| window.refresh())?;
        pump(&mut cx, 2);
    }
    cx.advance_clock(std::time::Duration::from_secs(2));
    let _ = cx.capture_screenshot(win.into())?;
    cx.update_window(win.into(), |_, window, _| window.refresh())?;
    pump(&mut cx, 2);
    cx.advance_clock(std::time::Duration::from_secs(2));
    let img = cx.capture_screenshot(win.into())?;
    img.save(&out)?;
    println!("wrote {out} ({}x{})", img.width(), img.height());
    if let Ok(spec) = std::env::var("PHX_INBOX_SCROLL") {
        let v = view.borrow().clone().expect("view");
        let stem = out.trim_end_matches(".png").to_string();
        for y in phoenix_app::ui::inbox::inbox_scroll_frames(&spec) {
            cx.update(|cx| {
                phoenix_app::ui::inbox::set_inbox_scroll(y);
                v.update(cx, |_, cx| cx.notify());
            });
            for _ in 0..2 {
                cx.update_window(win.into(), |_, window, _| window.refresh())?;
                pump(&mut cx, 2);
            }
            let img = cx.capture_screenshot(win.into())?;
            img.save(format!("{stem}-s{:04}.png", y as u32))?;
        }
    }
    Ok(())
}

fn pills_scene(app: &mut PhoenixApp, case: &str, cx: &mut gpui::Context<PhoenixApp>) {
    use phoenix_app::model::{ChannelKind, Id};
    let legacy = case.starts_with("legacy-");
    let case = case.trim_start_matches("legacy-");
    let Some(g) = app.guilds.get(usize::from(case == "voice")).map(|g| g.id) else { return };
    if let Some(x) = app.guilds.iter_mut().find(|x| x.id == g) {
        x.community = !legacy;
    }
    app.select_guild(Some(g), cx);
    app.side.collapsed.clear();
    let ids = app.guild_channels.get(&g).cloned().unwrap_or_default();
    let mut text = Vec::new();
    let mut voice = Vec::new();
    for id in &ids {
        let Some(c) = app.channels.get_mut(id) else { continue };
        c.unread = false;
        c.mentions = 0;
        c.muted = false;
        match c.kind {
            ChannelKind::Text | ChannelKind::Announcement | ChannelKind::Forum => text.push(*id),
            ChannelKind::Voice | ChannelKind::Stage => {
                c.voice_users.clear();
                voice.push(*id);
            }
            ChannelKind::Category => {}
        }
    }
    let mut set = |id: Option<&Id>, unread: bool, mentions: u32| {
        if let Some(c) = id.and_then(|id| app.channels.get_mut(id)) {
            c.unread = unread;
            c.mentions = mentions;
        }
    };
    let to_end = match case {
        "mention-top" => {
            set(text.first(), true, 2);
            set(text.get(1), true, 1);
            true
        }
        "unread-bottom" => {
            set(text.last(), true, 0);
            false
        }
        "both" => {
            set(text.first(), false, 2);
            set(text.last(), true, 0);
            phoenix_app::ui::sidebar::build_rows(app);
            app.lists.sidebar_list.scroll_to(gpui::ListOffset { item_ix: 4, offset_in_item: px(0.) });
            return;
        }
        "none" => {
            set(text.first(), true, 1);
            false
        }
        "voice" => {
            let users: Vec<Id> = app.users.keys().copied().filter(|u| u.0 != 1).take(3).collect();
            if let Some(c) = voice.last().and_then(|id| app.channels.get_mut(id)) {
                c.voice_users = users;
            }
            false
        }
        _ => false,
    };
    phoenix_app::ui::sidebar::build_rows(app);
    if to_end {
        app.lists.sidebar_list.scroll_to(gpui::ListOffset { item_ix: app.lists.sidebar_rows.len() + 1, offset_in_item: px(0.) });
    }
}
