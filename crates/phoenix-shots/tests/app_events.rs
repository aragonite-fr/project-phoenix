use phoenix_app::app::PhoenixApp as App;
use phoenix_app::backend::Backend;
use phoenix_app::commands::{Resync, on_resync};
use phoenix_app::mock::MockBackend;
use phoenix_app::model::Id;

#[cfg(target_os = "linux")]
#[used]
#[unsafe(link_section = ".init_array")]
static ARM_BEFORE_MAIN: extern "C" fn() = {
    extern "C" fn arm_before_main() {
        phoenix_api::paths::sandbox();
        phoenix_app::i18n::use_test_defaults();
    }
    arm_before_main
};

#[gpui::test]
fn forum_loads_again_after_resync(cx: &mut gpui::TestAppContext) {
    let backend = std::sync::Arc::new(MockBackend::synchronous());
    let ready = || futures::executor::block_on(backend.login(phoenix_app::backend::Credentials::Token("x".into()))).unwrap();
    let first = ready();
    cx.update(gpui_component::init);
    let window = cx.add_window(|w, cx| App::new(backend.clone(), w, cx));
    window
        .update(cx, |app, _, cx| {
            app.apply_ready(first, cx);
            let forum = Id(4_242_424);
            let v = app.parity.forums.entry(forum).or_default();
            v.loading = true;
            v.archived_loading = true;
            v.error = Some("Not logged in.".into());
            on_resync(app, Resync(ready()), cx);
            let v = &app.parity.forums[&forum];
            assert!(!v.loading && !v.loaded && !v.archived_loading && v.error.is_none());
            assert_eq!(v.generation, 1);
        })
        .unwrap();
}

#[gpui::test]
fn voice_users_survive_ready_after_supplemental(cx: &mut gpui::TestAppContext) {
    use phoenix_app::backend::AppEvent;
    let backend = std::sync::Arc::new(MockBackend::synchronous());
    let ready = || futures::executor::block_on(backend.login(phoenix_app::backend::Credentials::Token("x".into()))).unwrap();
    let first = ready();
    cx.update(gpui_component::init);
    let window = cx.add_window(|w, cx| App::new(backend.clone(), w, cx));
    window
        .update(cx, |app, _, cx| {
            app.apply_ready(first, cx);
            let vc = app.channels.values().find(|c| c.kind == phoenix_app::model::ChannelKind::Voice && c.guild.is_some()).map(|c| c.id).unwrap();
            let user = phoenix_app::model::Id(4242);
            app.handle_event(AppEvent::VoiceStateUpdate { guild: None, channel: Some(vc), user, own: false }, cx);
            let flags = phoenix_app::model::VoiceFlags { self_mute: true, self_deaf: true, ..Default::default() };
            app.handle_event(AppEvent::VoiceFlags { user, flags }, cx);
            let mut live = ready();
            for c in live.channels.iter_mut().filter(|c| c.guild.is_some()) {
                c.voice_users.clear();
            }
            on_resync(app, Resync(live), cx);
            assert!(app.channels[&vc].voice_users.contains(&user), "voice row lost by the ReadyData after READY_SUPPLEMENTAL");
            let f = phoenix_app::ui::voice_panel::flags(user);
            assert!(f.self_mute && f.self_deaf);
            app.handle_event(AppEvent::VoiceStateUpdate { guild: app.channels[&vc].guild, channel: None, user, own: false }, cx);
            assert!(!app.channels[&vc].voice_users.contains(&user));
        })
        .unwrap();
}

fn voice_app(cx: &mut gpui::TestAppContext) -> gpui::WindowHandle<App> {
    let backend = std::sync::Arc::new(MockBackend::synchronous());
    let first = futures::executor::block_on(backend.login(phoenix_app::backend::Credentials::Token("x".into()))).unwrap();
    cx.update(gpui_component::init);
    let window = cx.add_window(|w, cx| App::new(backend.clone(), w, cx));
    window.update(cx, |app, _, cx| app.apply_ready(first, cx)).unwrap();
    window
}

fn guild_voice(app: &App) -> (phoenix_app::model::Id, phoenix_app::model::Id) {
    let c = app.channels.values().find(|c| c.kind == phoenix_app::model::ChannelKind::Voice && c.guild.is_some()).unwrap();
    (c.id, c.guild.unwrap())
}

#[gpui::test]
fn dm_call_lists_ourselves_next_to_the_peer(cx: &mut gpui::TestAppContext) {
    use phoenix_app::backend::AppEvent;
    let window = voice_app(cx);
    window
        .update(cx, |app, _, cx| {
            let dm = app.channels.values().find(|c| c.guild.is_none() && !c.voice_users.is_empty()).unwrap();
            let (dm, peer) = (dm.id, dm.voice_users[0]);
            let me = app.me.id;
            app.handle_event(AppEvent::VoiceStateUpdate { guild: None, channel: Some(dm), user: peer, own: false }, cx);
            app.handle_event(AppEvent::VoiceStateUpdate { guild: None, channel: Some(dm), user: me, own: true }, cx);
            assert_eq!(app.vc.voice_channel, Some(dm));
            assert_eq!(phoenix_app::ui::call_view::members(app, &app.channels[&dm]), [peer, me]);
            assert_eq!(app.channels[&dm].voice_users, [peer], "the DM recipient was overwritten");
            app.handle_event(AppEvent::VoiceStateUpdate { guild: None, channel: None, user: me, own: true }, cx);
            assert_eq!(phoenix_app::ui::call_view::members(app, &app.channels[&dm]), [peer]);
        })
        .unwrap();
}

#[gpui::test]
fn leaving_voice_in_another_guild_or_a_dm_keeps_the_member(cx: &mut gpui::TestAppContext) {
    use phoenix_app::backend::AppEvent;
    let window = voice_app(cx);
    window
        .update(cx, |app, _, cx| {
            let (vc, g) = guild_voice(app);
            let dm = app.channels.values().find(|c| c.guild.is_none()).map(|c| c.id).unwrap();
            let user = Id(5151);
            app.handle_event(AppEvent::VoiceStateUpdate { guild: Some(g), channel: Some(vc), user, own: false }, cx);
            app.handle_event(AppEvent::VoiceStateUpdate { guild: Some(Id(999_001)), channel: None, user, own: false }, cx);
            assert!(app.channels[&vc].voice_users.contains(&user), "a null voice state from another guild removed the member");
            app.handle_event(AppEvent::VoiceStateUpdate { guild: None, channel: Some(dm), user, own: false }, cx);
            app.handle_event(AppEvent::VoiceStateUpdate { guild: None, channel: None, user, own: false }, cx);
            assert!(app.channels[&vc].voice_users.contains(&user), "a DM call leave removed the guild member");
            assert!(!phoenix_app::ui::call_view::members(app, &app.channels[&dm]).contains(&user), "the DM call leave kept the member in the call");
            let me = app.me.id;
            app.handle_event(AppEvent::VoiceStateUpdate { guild: Some(g), channel: Some(vc), user: me, own: true }, cx);
            app.handle_event(AppEvent::VoiceStateUpdate { guild: Some(Id(999_001)), channel: Some(Id(999_002)), user: me, own: false }, cx);
            app.handle_event(AppEvent::VoiceStateUpdate { guild: Some(Id(999_001)), channel: None, user: me, own: true }, cx);
            assert!(app.channels[&vc].voice_users.contains(&me), "our other session in another guild hid us");
            assert_eq!(app.vc.voice_channel, Some(vc), "a stale leave from another guild ended our call");
            app.handle_event(AppEvent::VoiceStateUpdate { guild: Some(g), channel: None, user, own: false }, cx);
            assert!(!app.channels[&vc].voice_users.contains(&user));
            app.handle_event(AppEvent::VoiceStateUpdate { guild: Some(g), channel: None, user: me, own: true }, cx);
            assert_eq!(app.vc.voice_channel, None);
        })
        .unwrap();
}

#[gpui::test]
fn a_leave_without_guild_or_channel_drops_a_guild_voice_member(cx: &mut gpui::TestAppContext) {
    use phoenix_app::backend::AppEvent;
    let window = voice_app(cx);
    window
        .update(cx, |app, _, cx| {
            let (vc, g) = guild_voice(app);
            let user = Id(5252);
            app.handle_event(AppEvent::VoiceStateUpdate { guild: Some(g), channel: Some(vc), user, own: false }, cx);
            app.handle_event(AppEvent::VoiceStateUpdate { guild: None, channel: None, user, own: false }, cx);
            assert!(!app.channels[&vc].voice_users.contains(&user), "a leave with no guild or channel kept the guild member");
        })
        .unwrap();
}

#[gpui::test]
fn another_client_taking_voice_in_our_guild_ends_our_call(cx: &mut gpui::TestAppContext) {
    use phoenix_app::backend::AppEvent;
    let window = voice_app(cx);
    window
        .update(cx, |app, _, cx| {
            let (vc, g) = guild_voice(app);
            let me = app.me.id;
            app.handle_event(AppEvent::VoiceStateUpdate { guild: Some(g), channel: Some(vc), user: me, own: true }, cx);
            assert_eq!(app.vc.voice_channel, Some(vc));
            app.handle_event(AppEvent::VoiceStateUpdate { guild: Some(g), channel: None, user: me, own: false }, cx);
            assert_eq!(app.vc.voice_channel, Some(vc), "a leave of another client ended our call");
            app.handle_event(AppEvent::VoiceStateUpdate { guild: Some(g), channel: Some(vc), user: me, own: false }, cx);
            assert_eq!(app.vc.voice_channel, None, "another client took our voice and we stayed in the call");
        })
        .unwrap();
}

#[gpui::test]
fn members_heard_on_the_voice_gateway_join_the_list(cx: &mut gpui::TestAppContext) {
    use phoenix_app::backend::AppEvent;
    use phoenix_app::voice::VoiceUiEvent;
    let window = voice_app(cx);
    window
        .update(cx, |app, _, cx| {
            let (vc, g) = guild_voice(app);
            let (a, b, c) = (Id(6161), Id(6262), Id(6363));
            for u in [a, b, c] {
                phoenix_app::voice::roster::forget(u);
            }
            let me = app.me.id;
            app.handle_event(AppEvent::VoiceStateUpdate { guild: Some(g), channel: Some(vc), user: me, own: true }, cx);
            app.handle_event(AppEvent::VoiceStateUpdate { guild: Some(g), channel: Some(vc), user: a, own: false }, cx);
            app.handle_event(AppEvent::Voice(VoiceUiEvent::Clients { users: vec![a, b, me], connected: true }), cx);
            app.handle_event(AppEvent::Voice(VoiceUiEvent::SpeakingFlags { user: c, flags: 1 }), cx);
            let users = app.channels[&vc].voice_users.clone();
            for u in [a, b, c, me] {
                assert_eq!(users.iter().filter(|x| **x == u).count(), 1, "{u:?} missing or doubled in {users:?}");
            }
            let channels: Vec<_> = app.guild_channels[&g].iter().map(|id| {
                let mut ch = app.channels[id].clone();
                ch.voice_users.retain(|u| *u == a || *u == me);
                ch
            }).collect();
            app.handle_event(AppEvent::GuildChannels { guild: g, channels }, cx);
            assert!(app.channels[&vc].voice_users.contains(&b), "a channel rebuild dropped a member only known from the voice gateway");
            app.handle_event(AppEvent::Voice(VoiceUiEvent::Clients { users: vec![b], connected: false }), cx);
            assert!(!app.channels[&vc].voice_users.contains(&b));
            app.handle_event(AppEvent::VoiceStateUpdate { guild: Some(g), channel: Some(vc), user: c, own: false }, cx);
            app.handle_event(AppEvent::Voice(VoiceUiEvent::Clients { users: vec![a, c], connected: false }), cx);
            assert!(app.channels[&vc].voice_users.contains(&a) && app.channels[&vc].voice_users.contains(&c), "the voice gateway overrode a voice state");
            app.handle_event(AppEvent::Voice(VoiceUiEvent::Clients { users: vec![b], connected: true }), cx);
            app.handle_event(AppEvent::VoiceStateUpdate { guild: Some(g), channel: None, user: me, own: true }, cx);
            assert!(!app.channels[&vc].voice_users.contains(&b), "leaving kept a member only known from the voice gateway");
        })
        .unwrap();
}

#[gpui::test]
fn ready_supplemental_replaces_stale_voice_rows(cx: &mut gpui::TestAppContext) {
    use phoenix_app::backend::AppEvent;
    let window = voice_app(cx);
    window
        .update(cx, |app, _, cx| {
            let (vc, g) = guild_voice(app);
            let (gone, here) = (Id(7171), Id(7272));
            app.handle_event(AppEvent::VoiceStateUpdate { guild: Some(g), channel: Some(vc), user: gone, own: false }, cx);
            app.handle_event(AppEvent::GuildVoiceReset(g), cx);
            app.handle_event(AppEvent::VoiceStateUpdate { guild: Some(g), channel: Some(vc), user: here, own: false }, cx);
            assert!(!app.channels[&vc].voice_users.contains(&gone));
            assert!(app.channels[&vc].voice_users.contains(&here));
        })
        .unwrap();
}
