use crate::{
    actions::with_modal,
    app::PhoenixApp,
    ui::modals::{Modal, channel_settings::{Section, pick_section, with_state}},
};

#[gpui::test]
fn channel_settings_tabs_switch(cx: &mut gpui::TestAppContext) {
    use crate::{backend::{Backend, Credentials}, mock::MockBackend};
    let mock = MockBackend::synchronous();
    let ready = futures::executor::block_on(mock.login(Credentials::Token("test".into()))).unwrap();
    cx.update(gpui_component::init);
    let window = cx.add_window(|w, cx| PhoenixApp::new(std::sync::Arc::new(mock), w, cx));
    window.update(cx, |app, _, cx| {
        app.apply_ready(ready, cx);
        phoenix_modals_ui::slot::install(super::visit_state);
        let channel = app.channels.values().find(|c| c.guild.is_some() && c.kind == crate::model::ChannelKind::Text).map(|c| c.id).unwrap();
        app.open_channel_settings(channel, cx);
        assert!(with_modal(|m| matches!(m, Some(Modal::ChannelSettings(s)) if s.channel == channel && s.section == Section::Overview)));
        for sec in [Section::Permissions, Section::Invites, Section::Integrations, Section::Webhooks, Section::Followed, Section::Overview] {
            pick_section(app, sec, cx);
            assert!(with_modal(|m| matches!(m, Some(Modal::ChannelSettings(s)) if s.section == sec)));
        }
        let mut seen = None;
        with_state(|s| seen = Some(s.channel));
        assert_eq!(seen, Some(channel));
        crate::actions::close_modal();
    }).unwrap();
}

#[gpui::test]
fn a_created_channel_shows_the_messages_it_receives(cx: &mut gpui::TestAppContext) {
    use crate::{backend::{Backend, Credentials}, mock::MockBackend, model::{ChannelKind, Id, Message}};
    let mock = MockBackend::synchronous();
    let ready = futures::executor::block_on(mock.login(Credentials::Token("test".into()))).unwrap();
    cx.update(gpui_component::init);
    let window = cx.add_window(|w, cx| PhoenixApp::new(std::sync::Arc::new(mock), w, cx));
    window.update(cx, |app, _, cx| {
        app.apply_ready(ready, cx);
        let guild = app.guilds[1].id;
        app.select_guild(Some(guild), cx);
        app.create_channel(guild, None, ChannelKind::Announcement, "essai".into(), false, Vec::new(), cx);
    }).unwrap();
    cx.run_until_parked();
    window.update(cx, |app, _, cx| {
        let channel = app.sel.channel.unwrap();
        assert_eq!(app.channels[&channel].name.as_ref() as &str, "essai");
        let message = Message { id: Id(u64::MAX - 1), channel, author: app.me.id, content: "bonjour".into(), ..Default::default() };
        app.append_message(message, cx);
        assert!(app.messages.get(&channel).is_some_and(|e| e.msgs.iter().any(|m| m.id == Id(u64::MAX - 1))));
    }).unwrap();
}
