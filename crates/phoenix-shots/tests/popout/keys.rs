use phoenix_app::ui::chat::state::ChatActionsHost;
use super::*;

#[gpui::test]
fn up_edits_the_last_message_the_client_lets_you_edit(cx: &mut TestAppContext) {
    let mut h = keyed(cx);
    let here = h.channels[0];
    let (text, voice, pin) = (Id(9_300_101), Id(9_300_102), Id(9_300_103));
    h.act(|a, _, cx| {
        let me = a.me.id;
        a.append_message(Message { id: text, channel: here, author: me, content: "mine".into(), ..Default::default() }, cx);
        let flags = phoenix_voice::audio::voice_message::FLAG_IS_VOICE_MESSAGE;
        a.append_message(Message { id: voice, channel: here, author: me, flags, ..Default::default() }, cx);
        a.append_message(Message { id: pin, channel: here, author: me, type_id: 6, ..Default::default() }, cx);
    });
    h.act(|a, w, cx| a.composer.update(cx, |s, cx| s.focus(w, cx)));
    h.keys("up");
    assert_eq!(h.read(|a| a.chat.edit.as_ref().map(|e| e.id)), Some(text), "Up did not skip the voice message and the pin notice");
    let mut caret = None;
    h.act(|a, _, cx| caret = a.chat.edit.as_ref().map(|e| e.input.read(cx).cursor()));
    assert_eq!(caret, Some("mine".len()), "the edit caret is not at the end");
}

#[gpui::test]
fn escape_from_the_composer_walks_the_client_stack(cx: &mut TestAppContext) {
    let mut h = keyed(cx);
    let here = h.channels[0];
    let id = Id(9_300_001);
    h.act(|a, w, cx| {
        let me = a.me.id;
        a.append_message(Message { id, channel: here, author: me, content: "mine".into(), ..Default::default() }, cx);
        a.start_edit(id, w, cx);
    });
    h.make_unread();
    h.act(|a, w, cx| a.composer.update(cx, |s, cx| s.focus(w, cx)));
    h.act(|a, _, cx| {
        a.composing.replying_to = Some(id);
        a.parity.inbox.tab = phoenix_app::commands::state::InboxTab::Mentions;
        a.parity.inbox.open = false;
        a.toggle_inbox(cx);
    });
    assert!(h.read(|a| a.parity.inbox.open));
    let base = h.acks();

    h.keys("escape");
    assert!(!h.read(|a| a.parity.inbox.open), "Esc did not close the inbox first");
    assert!(h.read(|a| a.chat.edit.is_some() && a.composing.replying_to.is_some()));

    h.keys("escape");
    assert!(h.read(|a| a.chat.edit.is_none()), "Esc did not cancel the edit");
    assert!(h.read(|a| a.composing.replying_to.is_some()), "Esc cancelled the reply together with the edit");

    h.act(|a, w, cx| a.composer.update(cx, |s, cx| s.focus(w, cx)));
    h.keys("escape");
    assert!(h.read(|a| a.composing.replying_to.is_none()), "Esc did not cancel the reply");
    assert_eq!(h.acks(), base, "Esc acked before the layers above the chat were closed");

    h.keys("escape");
    assert_eq!(h.acks(), base + 1, "Esc in the chat did not mark the channel read");
    assert!(h.read(|a| !a.channels[&here].unread));

    h.keys("escape");
    assert_eq!(h.acks(), base + 1, "Esc acked a channel that was already read");
}

#[gpui::test]
fn escape_closes_the_rules_screen_without_acking(cx: &mut TestAppContext) {
    let mut h = keyed(cx);
    h.make_unread();
    let base = h.acks();
    h.act(|a, _, cx| {
        let guild = a.guilds[0].id;
        phoenix_app::ui::join_flow::open_rules(a, guild, cx);
    });
    h.keys("escape");
    assert!(!h.ask(|_, _, cx| phoenix_app::ui::join_flow::escape_screen(cx)), "Esc did not close the rules screen");
    assert_eq!(h.acks(), base, "Esc marked the hidden channel read");
}

#[gpui::test]
fn escape_closes_search_and_modals_without_acking(cx: &mut TestAppContext) {
    let mut h = keyed(cx);
    let here = h.channels[0];
    h.make_unread();
    let base = h.acks();
    h.act(phoenix_app::ui::search::open);
    assert!(h.ask(|_, _, cx| phoenix_app::ui::search::is_open(cx)));
    h.act(|a, w, cx| a.composer.update(cx, |s, cx| s.focus(w, cx)));
    h.keys("escape");
    assert!(!h.ask(|_, _, cx| phoenix_app::ui::search::is_open(cx)), "Esc did not close the search");

    h.act(|_, _, _| phoenix_app::ui::modals::member::open_call(here, Id(2)));
    h.keys("escape");
    assert!(phoenix_app::actions::with_modal(|m| m.is_none()), "Esc did not close the modal");

    h.act(|_, _, _| phoenix_app::shortcuts::open_help());
    h.keys("escape");
    assert!(!phoenix_app::shortcuts::help_open(), "Esc did not close the shortcuts modal");
    assert_eq!(h.acks(), base);
}

#[gpui::test]
fn escape_works_after_the_focused_field_goes_away(cx: &mut TestAppContext) {
    let mut h = keyed(cx);
    let base = h.acks();
    h.act(|_, w, cx| {
        let gone = cx.focus_handle();
        w.focus(&gone, cx);
    });
    h.act(|a, _, cx| {
        a.parity.inbox.tab = phoenix_app::commands::state::InboxTab::Mentions;
        a.parity.inbox.open = false;
        a.toggle_inbox(cx);
    });
    h.keys("escape");
    assert!(!h.read(|a| a.parity.inbox.open), "Esc was lost once the focused element was dropped");
    h.keys("ctrl-/");
    assert!(phoenix_app::shortcuts::help_open(), "Ctrl+/ was lost once the focused element was dropped");
    h.keys("escape");
    assert!(!phoenix_app::shortcuts::help_open());
    assert_eq!(h.acks(), base);
}

#[gpui::test]
fn escape_closes_the_shortcuts_modal_over_an_open_inbox(cx: &mut TestAppContext) {
    let mut h = keyed(cx);
    h.act(|a, _, cx| {
        a.parity.inbox.open = false;
        a.toggle_inbox(cx);
    });
    h.keys("ctrl-/");
    assert!(phoenix_app::shortcuts::help_open());
    h.keys("escape");
    assert!(!phoenix_app::shortcuts::help_open(), "Esc closed the hidden inbox instead of the shortcuts modal");
}

#[gpui::test]
fn shift_escape_only_acks_an_unread_server(cx: &mut TestAppContext) {
    let mut h = keyed(cx);
    h.act(|a, _, _| {
        let g = a.sel.guild.unwrap();
        for id in a.guild_channels[&g].clone() {
            if let Some(c) = a.channels.get_mut(&id) {
                c.unread = false;
                c.mentions = 0;
            }
        }
    });
    let base = h.acks();
    h.keys("shift-escape");
    assert_eq!(h.acks(), base, "Shift+Esc acked a server with nothing unread");
    h.make_unread();
    h.keys("shift-escape");
    assert_eq!(h.acks(), base + 1, "Shift+Esc did not mark the server read");
}

#[gpui::test]
fn quit_shortcut_leaves_voice_and_quits(cx: &mut TestAppContext) {
    let mut h = keyed(cx);
    let base = h.acks();
    phoenix_app::shortcuts::escape::reset_quitting();
    h.act(phoenix_app::ui::search::open);
    h.act(|a, _, _| a.vc.voice_channel = Some(Id(424_242)));
    h.keys(phoenix_app::shortcuts::QUIT_KEY);
    assert!(phoenix_app::shortcuts::escape::quitting(), "{} was eaten by the search field", phoenix_app::shortcuts::QUIT_KEY);
    assert_eq!(h.probe.leaves.load(Ordering::SeqCst), 1, "quitting did not leave the voice channel");
    assert!(h.read(|a| a.vc.voice_channel.is_none()));
    assert_eq!(h.acks(), base);
    phoenix_app::shortcuts::escape::reset_quitting();
}

#[gpui::test]
fn ctrl_shift_a_collapses_then_expands_every_category(cx: &mut TestAppContext) {
    let mut h = keyed(cx);
    let cats = h.read(|a| {
        let g = a.sel.guild.unwrap();
        a.guild_channels[&g].iter().copied().filter(|id| a.channels[id].kind == ChannelKind::Category).collect::<Vec<_>>()
    });
    assert!(!cats.is_empty());
    h.keys("ctrl-shift-a");
    assert!(h.read(|a| cats.iter().all(|c| a.side.collapsed.contains(c))), "Ctrl+Shift+A did not collapse every category");
    h.keys("ctrl-shift-a");
    assert!(h.read(|a| cats.iter().all(|c| !a.side.collapsed.contains(c))), "Ctrl+Shift+A did not expand them back");
}

#[gpui::test]
fn ctrl_t_opens_the_quick_switcher_from_the_composer(cx: &mut TestAppContext) {
    let mut h = keyed(cx);
    h.keys("ctrl-t");
    assert!(h.read(|a| a.switcher.is_some()), "Ctrl+T did not open the quick switcher");
    h.keys("escape");
    assert!(h.read(|a| a.switcher.is_none()));
}

#[gpui::test]
fn ctrl_k_closes_an_open_profile_popout(cx: &mut TestAppContext) {
    let mut h = keyed(cx);
    let other = h.read(|a| a.users.keys().copied().find(|u| *u != a.me.id).unwrap());
    h.act(|a, w, cx| a.open_profile(other, None, gpui::point(gpui::px(900.), gpui::px(200.)), w, cx));
    assert!(h.read(|a| a.people.popout.is_some()));
    h.keys("ctrl-k");
    assert!(h.read(|a| a.switcher.is_some()), "Ctrl+K did not open the quick switcher");
    assert!(h.read(|a| a.people.popout.is_none()), "profile popout stayed open over the quick switcher");
}

#[gpui::test]
fn escape_closes_the_search_and_brings_the_hidden_thread_back(cx: &mut TestAppContext) {
    let mut h = keyed(cx);
    let t = h.channels[1];
    h.act(|a, w, cx| a.open_thread(phoenix_app::model::ThreadRef { id: t, name: "t".into(), message_count: 0 }, w, cx));
    h.act(phoenix_app::ui::search::open);
    h.act(|_, _, cx| {
        if let Some(s) = cx.global_mut::<phoenix_app::ui::search::Search>().0.as_mut() {
            s.request = Some(phoenix_app::ui::search::SearchRequest { content: Some("mire".into()), ..Default::default() });
            s.page = Some(phoenix_app::ui::search::SearchPage::default());
        }
    });
    assert!(h.ask(|_, _, cx| phoenix_app::ui::search::results_shown(cx)));
    h.act(phoenix_app::ui::search::open);
    assert!(h.ask(|_, w, cx| phoenix_app::ui::search::is_focused(w, cx)));
    h.keys("escape");
    assert!(!h.ask(|_, _, cx| phoenix_app::ui::search::is_open(cx)), "Esc did not close the search");
    assert!(h.read(|a| a.chat.thread.as_ref().is_some_and(|p| p.thread.id == t)), "Esc closed the thread hidden behind the search");
}
