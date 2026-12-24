use gpui::{AnyElement, App, ClickEvent, Context, Div, Entity, InteractiveElement, IntoElement, MouseDownEvent, ParentElement, Pixels, Point, SharedString, Stateful, Styled, Window, div, prelude::*};
use gpui_component::{Sizable as _, input::Input};
use phoenix_model::{Id, ImageRef, Message, Reaction, SendState, ThreadRef};
use phoenix_theme::{Palette, c, generated::idx, tok, z};
use phoenix_ui_kit::icon::Icon;
use phoenix_ui_kit::tag::Tag as _;

use crate::burst;
use crate::burst_tip::{self, BurstTipHost};
use crate::state::{ChatState, EmojiTarget};
use crate::tk;
use crate::toolbar::{CROSSPOSTED, ToolbarButton, ToolbarCaps, ToolbarEvent, ToolbarProps, toolbar_layout};

use phoenix_backend::backend::Backend as _;
use phoenix_backend::perms::{MANAGE_GUILD, MANAGE_MESSAGES};

const PIN_MESSAGES: u64 = 1 << 51;

pub trait MessageExtHost: BurstTipHost<Chat = ChatState> + phoenix_host::SharedHost {
    fn is_local(msg: &Message) -> bool;
    fn can_edit(&self, msg: &Message) -> bool;
    fn bookmarked(&self, msg: Id) -> bool;
    fn engagement_section() -> usize;
    fn reaction_a11y(token: &str, count: u32, me: bool, burst: bool) -> SharedString;
    fn edit_box_probe() -> AnyElement;
    fn textarea_menu(area: &Entity<gpui_component::input::TextareaState>, window: &mut Window);
    fn composer_button(id: &'static str, icon: Icon, glyph: f32, hover_bg: bool) -> Stateful<Div>;
    fn thread_author_avatar(&self, thread: Id) -> Option<ImageRef>;
    fn reaction_access(&self, channel: Id) -> ReactionAccess;

    fn retry_send(&mut self, channel: Id, msg: Id, cx: &mut Context<Self>);
    fn discard_local(&mut self, channel: Id, msg: Id, cx: &mut Context<Self>);
    fn react_with(&mut self, channel: Id, msg: Id, emoji: SharedString, emoji_id: Option<Id>, cx: &mut Context<Self>);
    fn mark_unread_from(&mut self, channel: Id, msg: Id, cx: &mut Context<Self>);
    fn set_bookmark(&mut self, channel: Id, msg: Id, on: bool, cx: &mut Context<Self>);
    fn request_pin(&mut self, channel: Id, msg: Id, skip_confirm: bool, cx: &mut Context<Self>);
    fn open_create_thread_from(&mut self, channel: Id, msg: Id, window: &mut Window, cx: &mut Context<Self>);
    fn start_reply(&mut self, msg: Id, window: &mut Window, cx: &mut Context<Self>);
    fn open_emoji_picker(&mut self, target: EmojiTarget, cx: &mut Context<Self>);
    fn open_thread_link(&mut self, thread: ThreadRef, window: &mut Window, cx: &mut Context<Self>);
    fn publish(&mut self, channel: Id, msg: Id, cx: &mut Context<Self>);
    fn request_delete(&mut self, channel: Id, msg: Id, skip_confirm: bool, cx: &mut Context<Self>);
    fn open_message_menu(&mut self, channel: Id, msg: Id, pos: Point<Pixels>, cx: &mut Context<Self>);
    fn cancel_edit(&mut self, window: &mut Window, cx: &mut Context<Self>);
    fn save_edit(&mut self, window: &mut Window, cx: &mut Context<Self>);
    fn open_profile(&mut self, user: Id, guild: Option<Id>, pos: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>);
    fn open_profile_beside(&mut self, user: Id, guild: Option<Id>, pos: Point<Pixels>, beside: gpui::Bounds<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let _ = beside;
        self.open_profile(user, guild, pos, window, cx);
    }
    fn open_user_menu(user: Id, guild: Option<Id>, pos: Point<Pixels>, window: &mut Window);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReactionAccess {
    pub private: bool,
    pub system_dm: bool,
    pub lurking: bool,
    pub timed_out: bool,
    pub can_add: bool,
    pub active: bool,
    pub media_thread: bool,
}

impl Default for ReactionAccess {
    fn default() -> Self {
        Self { private: false, system_dm: false, lurking: false, timed_out: false, can_add: true, active: true, media_thread: false }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ReactionGate {
    pub creates_off: bool,
    pub updates_off: bool,
    pub lurking: bool,
}

pub fn reaction_gate(a: ReactionAccess) -> ReactionGate {
    let can_chat = a.private || !a.timed_out;
    let open = a.active && !a.media_thread;
    let chat = can_chat && open;
    let create = (a.private || (can_chat && a.can_add)) && !a.system_dm && open;
    ReactionGate { creates_off: a.lurking || !chat || !create, updates_off: a.system_dm || a.lurking || !chat || (!a.private && a.timed_out), lurking: a.lurking }
}

pub fn gate_for<H: MessageExtHost>(app: &H, channel: Id) -> ReactionGate {
    reaction_gate(app.reaction_access(channel))
}

fn guild_of<H: MessageExtHost>(app: &H, ch: Id) -> Option<Id> {
    app.channel(ch).and_then(|c| c.guild)
}

pub fn toolbar_caps<H: MessageExtHost>(app: &H, msg: &Message, shift: bool) -> ToolbarCaps {
    if H::is_local(msg) {
        return ToolbarCaps::default();
    }
    let own = msg.author == app.me().id;
    let channel = app.channel(msg.channel);
    let guild = channel.and_then(|c| c.guild);
    let manage = app.has_permission(guild, MANAGE_MESSAGES);
    let announcement = channel.is_some_and(|c| c.kind == phoenix_model::ChannelKind::Announcement);
    let rules = crate::panels::type_rules(crate::panels::wire_type(msg));
    let voice = msg.flags & phoenix_voice::audio::voice_message::FLAG_IS_VOICE_MESSAGE != 0;
    ToolbarCaps {
        expanded: shift,
        dev: app.synced().developer_mode,
        own,
        can_edit: app.can_edit(msg),
        can_pin: rules.pin && (guild.is_none() || app.has_permission(guild, MANAGE_MESSAGES | PIN_MESSAGES)),
        can_start_thread: rules.thread && guild.is_some() && msg.thread.is_none(),
        can_view_thread: msg.thread.is_some(),
        can_delete: rules.delete && (own || manage),
        can_publish: announcement && (own || manage) && guild.is_some_and(|g| app.backend().guild_features(g).iter().any(|f| f == "NEWS")),
        can_configure_join: guild.is_some() && rules.configure && app.has_permission(guild, MANAGE_GUILD),
        can_reply: rules.reply,
        can_forward: rules.forward && !voice,
        no_reactions: gate_for(app, msg.channel).creates_off,
    }
}

pub fn toolbar<H: MessageExtHost>(app: &H, entity: &Entity<H>, msg: &Message, shift: bool) -> AnyElement {
    let (ch, id) = (msg.channel, msg.id);
    let local = H::is_local(msg);
    let guild = guild_of(app, ch);
    let caps = toolbar_caps(app, msg, shift);
    let quick = if !local && toolbar_layout(caps).contains(&ToolbarButton::Quick) {
        app.chat().quick_reactions_for(guild, app.backend().has_premium(), 3).into_iter().map(|q| (q.emoji, q.id)).collect()
    } else {
        Vec::new()
    };
    let props = ToolbarProps {
        msg: id,
        menu_open: app.chat().menu.is_some_and(|m| m.msg == id),
        local,
        failed: msg.send_state == SendState::Failed,
        caps,
        quick,
        bookmarked: app.bookmarked(id),
        pinned: msg.pinned,
        crossposted: msg.flags & CROSSPOSTED != 0,
    };
    let e = entity.clone();
    let thread = msg.thread.clone();
    crate::toolbar::toolbar(props, move |ev, w, cx| {
        let thread = thread.clone();
        e.update(cx, |a, cx| match ev {
            ToolbarEvent::Retry => a.retry_send(ch, id, cx),
            ToolbarEvent::Discard => a.discard_local(ch, id, cx),
            ToolbarEvent::React(emoji, eid) => a.react_with(ch, id, emoji, eid, cx),
            ToolbarEvent::CopyLink => a.copy_message_link(ch, id, cx),
            ToolbarEvent::Configure => {
                if let Some(g) = guild {
                    a.open_server_settings(g, H::engagement_section(), cx);
                }
            }
            ToolbarEvent::MarkUnread => a.mark_unread_from(ch, id, cx),
            ToolbarEvent::Bookmark(on) => a.set_bookmark(ch, id, !on, cx),
            ToolbarEvent::Pin { skip_confirm } => a.request_pin(ch, id, skip_confirm, cx),
            ToolbarEvent::Thread => a.open_create_thread_from(ch, id, w, cx),
            ToolbarEvent::Reply => a.start_reply(id, w, cx),
            ToolbarEvent::AddReaction => a.open_emoji_picker(EmojiTarget::Reaction { channel: ch, msg: id }, cx),
            ToolbarEvent::Edit => a.start_edit(id, w, cx),
            ToolbarEvent::Forward => a.open_forward(ch, id, cx),
            ToolbarEvent::ViewThread => {
                if let Some(t) = thread {
                    a.open_thread(t, w, cx);
                }
            }
            ToolbarEvent::Publish => a.publish(ch, id, cx),
            ToolbarEvent::Delete { skip_confirm } => a.request_delete(ch, id, skip_confirm, cx),
            ToolbarEvent::More(pos) => a.open_message_menu(ch, id, pos, cx),
        })
    })
}

pub fn on_right_click<H: MessageExtHost>(entity: &Entity<H>, msg: &Message) -> impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static {
    let e = entity.clone();
    let (ch, id) = (msg.channel, msg.id);
    move |ev, _, cx| {
        cx.stop_propagation();
        let pos = ev.position;
        e.update(cx, |a, cx| a.open_message_menu(ch, id, pos, cx));
    }
}

pub fn reactions<H: MessageExtHost>(app: &H, entity: &Entity<H>, msg: &Message, after_accessory: bool) -> AnyElement {
    let (ch, id) = (msg.channel, msg.id);
    let gate = gate_for(app, ch);
    let mut row = div().tag(move || format!("message-reactions-{}", id.0)).pt(z(if after_accessory { 8. } else { 4. })).pb(z(10.)).mb(z(-8.)).flex().flex_wrap().gap(z(4.)).items_center();
    for (ix, r) in msg.reactions.iter().enumerate() {
        if r.burst_count > 0 {
            row = row.child(burst_pill(app, entity, msg, ix, r));
        }
        if r.count > 0 {
            row = row.child(normal_pill(app, entity, msg, ix, r));
        }
    }
    if gate.creates_off {
        return row.into_any_element();
    }
    let e = entity.clone();
    row.child(
        crate::reactions::AddReaction::new(move |_, cx| {
            e.update(cx, |a, cx| a.open_emoji_picker(EmojiTarget::Reaction { channel: ch, msg: id }, cx))
        })
        .node_id(phoenix_ui_kit::tag::id_for(|| format!("message-reaction-add-{}", id.0))),
    )
    .into_any_element()
}

pub fn normal_pill<H: MessageExtHost>(app: &H, entity: &Entity<H>, msg: &Message, ix: usize, r: &Reaction) -> AnyElement {
    let (ch, id) = (msg.channel, msg.id);
    let fade_key = burst_tip::pill_key(ch, id, r, false);
    let (e, e_hover) = (entity.clone(), entity.clone());
    let (rc, rh) = (r.clone(), r.clone());
    let gate = gate_for(app, ch);
    let pill = crate::reactions::ReactionPill::new(ix, r.clone(), fade_key, H::reaction_a11y(&r.emoji, r.count, r.me, false), burst_tip::probe(fade_key))
        .node_id(phoenix_ui_kit::tag::id_for(|| format!("message-reaction-{}-{ix}", id.0)));
    if gate.updates_off {
        return pill.read_only(!gate.lurking).into_any_element();
    }
    pill.tip(burst_tip::layer(app, entity, msg, r, false))
        .on_hover(move |on, _, cx| burst_tip::on_pill_hover(&e_hover, ch, id, &rh, false, on, cx))
        .on_click(move |window, cx| {
            burst_tip::dismiss::<H>(fade_key);
            window.refresh();
            e.update(cx, |a, cx| a.toggle_reaction(ch, id, &rc, cx));
        })
        .into_any_element()
}

pub fn burst_pill<H: MessageExtHost>(app: &H, entity: &Entity<H>, msg: &Message, ix: usize, r: &Reaction) -> AnyElement {
    let (ch, id) = (msg.channel, msg.id);
    let fade_key = burst_tip::pill_key(ch, id, r, true);
    let accent = burst::palette(&r.burst_colors, !phoenix_theme::is_light()).map(|p| p.accent);
    let (e_hover, e_click) = (entity.clone(), entity.clone());
    let (rh, rc) = (r.clone(), r.clone());
    let gate = gate_for(app, ch);
    let ro = gate.updates_off;
    let props = crate::reactions::BurstPillProps {
        channel: ch,
        msg: id,
        ix,
        reaction: r.clone(),
        fade_key,
        label: H::reaction_a11y(&r.emoji, r.burst_count, r.me_burst, true),
        probe: burst_tip::probe(fade_key),
        tip: (!ro).then(|| burst_tip::layer(app, entity, msg, r, true)).flatten(),
        read_only: ro && !gate.lurking,
    };
    crate::reactions::burst_pill(
        props,
        move |on, changed, _, cx| {
            if changed && !ro {
                burst_tip::on_pill_hover(&e_hover, ch, id, &rh, true, on, cx);
            }
            if on && let Some(accent) = accent {
                let rh = rh.clone();
                e_hover.update(cx, |_, cx| burst::play(burst::Play { channel: ch, msg: id, token: &rh.emoji, emoji_id: rh.emoji_id, accent, kind: burst::Kind::Hover }, cx));
            }
        },
        move |window, cx| {
            if ro {
                return;
            }
            burst_tip::dismiss::<H>(fade_key);
            window.refresh();
            e_click.update(cx, |a, cx| a.toggle_burst(ch, id, &rc, cx));
        },
    )
}

pub fn edit_box<H: MessageExtHost>(app: &H, entity: &Entity<H>, msg: &Message, cx: &App) -> Option<Div> {
    let ed = app.chat().edit.as_ref().filter(|e| e.id == msg.id)?;
    let input = ed.input.clone();
    let len = input.read(cx).value().chars().count() as i64;
    let (remaining, show_count) = crate::composer::char_count(app.backend().premium_tier2(), len);
    let emoji_open = matches!(phoenix_pickers_ui::frame::open_tab(cx), Some((_, phoenix_pickers_ui::state::EmojiTarget::Edit)));
    let fz = |v: f32| z(v * phoenix_theme::font_scale());
    let pad_y = ((56. - 22. * phoenix_theme::font_scale()) / 2.).max(0.);
    let e_cancel = entity.clone();
    let e_emoji = entity.clone();
    let area = div()
        .id("edit-box")
        .mt(z(8.))
        .relative()
        .rounded(z(8.))
        .border_1()
        .border_color(tk(idx::BORDER_MUTED))
        .bg(tk(idx::CHAT_BACKGROUND_DEFAULT))
        .child(H::edit_box_probe())
        .on_mouse_down(gpui::MouseButton::Right, |_, _, cx| cx.stop_propagation())
        .capture_key_down(move |ev, w, cx| {
            if ev.keystroke.key == "escape" && !ev.keystroke.modifiers.shift {
                cx.stop_propagation();
                e_cancel.update(cx, |a, cx| a.cancel_edit(w, cx));
            }
        })
        .child(
            div()
                .relative()
                .min_h(z(if show_count { 88. } else { 56. }))
                .pl(z(15.))
                .flex()
                .items_start()
                .when(show_count, |d| {
                    d.child(
                        div()
                            .absolute()
                            .right(z(14.))
                            .bottom(z(10.))
                            .text_size(z(14.))
                            .line_height(z(18.))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(tk(if remaining < 0 { idx::TEXT_FEEDBACK_CRITICAL } else { idx::TEXT_DEFAULT }))
                            .child(SharedString::from(remaining.to_string())),
                    )
                })
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .pr(z(10.))
                        .py(z(pad_y))
                        .text_size(fz(16.))
                        .line_height(fz(22.))
                        .text_color(c(Palette::TEXT_NORMAL))
                        .children(crate::format_bar::render(&input, true, cx))
                        .child(
                            crate::format_bar::track(div().mx(z(-4.)), &input).child(
                                gpui_component::input::Textarea::new(&input).aria_label(phoenix_i18n::t!("a11y.edit_message"))
                                    .token(crate::rich_input::render_token)
                                    .context_menu({
                                        let area = input.clone();
                                        move |_, w, _| {
                                            H::textarea_menu(&area, w);
                                            gpui_component::native_menu::NativeMenu::new()
                                        }
                                    })
                                    .appearance(false)
                                    .bordered(false)
                                    .xsmall()
                                    .text_size(fz(16.))
                                    .line_height(fz(22.)),
                            ),
                        ),
                )
                .child(
                    div().mr(z(10.4)).h(z(56.)).flex().items_center().child(
                        H::composer_button("edit-emoji", Icon::Emoji, 18., true)
                            .when(emoji_open, |d| d.bg(c(tok(idx::INTERACTIVE_BACKGROUND_SELECTED))))
                            .on_click(move |_, _, cx| e_emoji.update(cx, |a, cx| a.open_emoji_picker(EmojiTarget::Edit, cx))),
                    ),
                ),
        );
    Some(div().flex().flex_col().min_w_0().child(area).child(operations(entity, |a: &mut H, w, cx| a.cancel_edit(w, cx), |a: &mut H, w, cx| a.save_edit(w, cx))))
}

fn operations<H: 'static>(
    entity: &Entity<H>,
    cancel: impl Fn(&mut H, &mut Window, &mut Context<H>) + 'static,
    save: impl Fn(&mut H, &mut Window, &mut Context<H>) + 'static,
) -> Div {
    let e1 = entity.clone();
    let e2 = entity.clone();
    let link = |id: &'static str, label: SharedString| {
        phoenix_ui_kit::a11y::named(div().id(id), gpui::Role::Button, || label.clone())
            .text_color(tk(idx::TEXT_LINK))
            .cursor_pointer()
            .hover(|s| s.underline())
            .child(label)
    };
    div()
        .py(z(7.))
        .flex()
        .text_size(z(12.))
        .line_height(z(12.))
        .font_weight(gpui::FontWeight::NORMAL)
        .text_color(tk(idx::TEXT_DEFAULT))
        .whitespace_nowrap()
        .child(phoenix_i18n::t!("edit.escape_to"))
        .child(link("edit-cancel", phoenix_i18n::t!("edit.cancel")).on_click(move |_, w, cx| e1.update(cx, |a, cx| cancel(a, w, cx))))
        .child(phoenix_i18n::t!("edit.enter_to"))
        .child(link("edit-save", phoenix_i18n::t!("edit.save")).on_click(move |_, w, cx| e2.update(cx, |a, cx| save(a, w, cx))))
}

pub fn edit_frame<H: 'static>(
    input: &Entity<gpui_component::input::InputState>,
    entity: &Entity<H>,
    cancel: impl Fn(&mut H, &mut Window, &mut Context<H>) + Clone + 'static,
    save: impl Fn(&mut H, &mut Window, &mut Context<H>) + 'static,
) -> Div {
    let cancel2 = cancel.clone();
    div()
        .flex()
        .flex_col()
        .min_w_0()
        .child(
            div()
                .id("edit-box")
                .mt(z(8.))
                .min_h(z(56.))
                .px(z(16.))
                .rounded(z(8.))
                .border_1()
                .border_color(tk(idx::BORDER_SUBTLE))
                .bg(tk(idx::CHAT_BACKGROUND_DEFAULT))
                .flex()
                .items_center()
                .text_size(z(16.))
                .text_color(c(Palette::TEXT_NORMAL))
                .capture_key_down({
                    let e = entity.clone();
                    move |ev, w, cx| {
                        if ev.keystroke.key == "escape" {
                            cx.stop_propagation();
                            let cancel = cancel.clone();
                            e.update(cx, |a, cx| cancel(a, w, cx));
                        }
                    }
                })
                .child(div().flex_1().min_w_0().child(Input::new(input).aria_label(phoenix_i18n::t!("a11y.edit_message")).appearance(false).bordered(false)))
                .child(phoenix_ui_kit::icon::icon(Icon::Emoji, 22., c(Palette::INTERACTIVE))),
        )
        .child(operations(entity, cancel2, save))
}

pub fn thread_chip<H: MessageExtHost>(app: &H, entity: &Entity<H>, t: &ThreadRef, system: bool) -> AnyElement {
    let e = entity.clone();
    let t2 = t.clone();
    crate::thread_chip::thread_chip(t, system, app.thread_author_avatar(t.id), move |w, cx| {
        let t = t2.clone();
        e.update(cx, |a, cx| a.open_thread_link(t, w, cx));
    })
}

thread_local! {
    static AUTHOR_ANCHORS: std::cell::RefCell<std::collections::HashMap<u64, [Option<gpui::Bounds<Pixels>>; 2]>> = std::cell::RefCell::new(std::collections::HashMap::new());
}

pub const AVATAR_ANCHOR: usize = 0;
pub const NAME_ANCHOR: usize = 1;

pub fn note_author_anchor(msg: Id, slot: usize, b: gpui::Bounds<Pixels>) {
    AUTHOR_ANCHORS.with(|m| {
        let mut m = m.borrow_mut();
        if m.len() > 512 {
            m.clear();
        }
        m.entry(msg.0).or_default()[slot] = Some(b);
    });
}

pub fn author_anchor(msg: Id, at: Point<Pixels>) -> Option<gpui::Bounds<Pixels>> {
    AUTHOR_ANCHORS.with(|m| m.borrow().get(&msg.0).and_then(|s| s.iter().flatten().find(|b| b.contains(&at)).copied()))
}

pub fn anchor_probe(msg: Id, slot: usize) -> impl IntoElement {
    gpui::canvas(move |b, _, _| note_author_anchor(msg, slot, b), |_, _, _, _| {}).absolute().inset_0()
}

pub fn open_author<H: MessageExtHost>(entity: &Entity<H>, msg: &Message) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    let e = entity.clone();
    let (user, ch, id) = (msg.author, msg.channel, msg.id);
    move |ev, w, cx| {
        let pos = ev.position();
        let Some(beside) = author_anchor(id, pos).filter(|_| !ev.modifiers().shift) else {
            return open_user(&e, user, ch)(ev, w, cx);
        };
        cx.stop_propagation();
        e.update(cx, |a, cx| {
            let guild = guild_of(a, ch);
            a.open_profile_beside(user, guild, pos, beside, w, cx)
        });
    }
}

pub fn open_user<H: MessageExtHost>(entity: &Entity<H>, user: Id, ch: Id) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    let e = entity.clone();
    move |ev, w, cx| {
        cx.stop_propagation();
        let pos = ev.position();
        let shift = ev.modifiers().shift;
        e.update(cx, |a, cx| {
            if shift {
                if a.selected_channel().is_some() {
                    a.insert_mention(format!("<@{}>", user.0), w, cx);
                }
                return;
            }
            let guild = guild_of(a, ch);
            a.open_profile(user, guild, pos, w, cx)
        });
    }
}

pub fn open_author_menu<H: MessageExtHost>(entity: &Entity<H>, msg: &Message) -> impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static {
    open_user_menu(entity, msg.author, msg.channel)
}

pub fn open_user_menu<H: MessageExtHost>(entity: &Entity<H>, user: Id, ch: Id) -> impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static {
    let e = entity.clone();
    move |ev, w, cx| {
        cx.stop_propagation();
        let guild = guild_of(e.read(cx), ch);
        H::open_user_menu(user, guild, ev.position, w);
    }
}

#[cfg(test)]
mod gate_tests {
    use super::{ReactionAccess, ReactionGate, reaction_gate};

    #[test]
    fn reactions_follow_the_client_rules() {
        let open = ReactionAccess::default();
        assert_eq!(reaction_gate(open), ReactionGate::default());
        let no_perm = reaction_gate(ReactionAccess { can_add: false, ..open });
        assert!(no_perm.creates_off && !no_perm.updates_off);
        let dm = reaction_gate(ReactionAccess { private: true, can_add: false, ..open });
        assert!(!dm.creates_off && !dm.updates_off);
        let system = reaction_gate(ReactionAccess { private: true, system_dm: true, ..open });
        assert!(system.creates_off && system.updates_off);
        let timeout = reaction_gate(ReactionAccess { timed_out: true, ..open });
        assert!(timeout.creates_off && timeout.updates_off);
        let lurk = reaction_gate(ReactionAccess { lurking: true, ..open });
        assert!(lurk.creates_off && lurk.updates_off && lurk.lurking);
        let locked = reaction_gate(ReactionAccess { active: false, ..open });
        assert!(locked.creates_off && locked.updates_off);
        let media = reaction_gate(ReactionAccess { media_thread: true, ..open });
        assert!(media.creates_off && media.updates_off);
    }
}
