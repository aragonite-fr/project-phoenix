use crate::ui::chat::state::ChatActionsHost;

use gpui::{AnyElement, App, Context, Entity, FontWeight, Hsla, Pixels, Point, SharedString, Window};
use phoenix_api::rest::frecency::NewFavoriteGif;
use phoenix_chat_ui::host::ChatHost;

use super::{message_ext, gif_favorite, media_actions, mention, mosaic, panels, plaintext, sticker_popout};
use crate::app::PhoenixApp;
use crate::media::StickerFormat;
use crate::markdown::Mention;
use crate::model::{Attachment, Id};
use crate::richtext::{RBlock, RichText};
use crate::theme::{Palette, c};

impl ChatHost for PhoenixApp {
    fn mono_font() -> &'static str {
        crate::theme::FONT_MONO()
    }
    fn inline_rich(&self, src: &str, base: Hsla, links: bool, weight: FontWeight) -> RichText {
        crate::ui::emoji_text::inline_rich(self, src, base, links, weight)
    }
    fn parse_embed_blocks(&self, src: &str) -> Vec<RBlock> {
        let parsed = crate::markdown::parse_emoji_links(src, &self.resolver());
        crate::richtext::render_blocks(&parsed, &|_| true, c(Palette::TEXT_NORMAL))
    }
    fn open_link(&mut self, shown: &str, url: &str, window: &mut Window, cx: &mut Context<Self>) {
        crate::ui::modals::leave_link::click(self, shown, url, window, cx)
    }
    fn link_tip(entity: &Entity<Self>, label: &str, url: &str, cx: &App) -> SharedString {
        mention::link_tip(entity, label, url, cx)
    }
    fn mention_click(entity: &Entity<Self>, m: &Mention, window: &mut Window, cx: &mut App) {
        mention::click(entity, m, window, cx)
    }
    fn open_classification(entity: &Entity<Self>, id: u64, cx: &mut App) {
        entity.update(cx, |a, cx| crate::ui::safety_detail::open(a, id, cx));
    }
    fn rich_context_menu(entity: &Entity<Self>, msg: Id, bi: usize, pos: Point<Pixels>, window: &mut Window, cx: &mut App) {
        if let Some(u) = mention::hovered_user(msg, bi, 0) {
            cx.stop_propagation();
            let g = entity.read(cx).sel.guild;
            crate::ui::user_menu::open(Id(u), g, pos, window);
        } else if let Some((role, id)) = mention::hovered_tag(msg, bi, 0) {
            let g = entity.read(cx).sel.guild;
            let target = match (role, g) {
                (true, Some(guild)) => Some(crate::ui::extra_menus::Target::RoleMention { guild, role: id }),
                (false, _) => Some(crate::ui::extra_menus::Target::ChannelMention(Id(id))),
                _ => None,
            };
            if let Some(t) = target {
                cx.stop_propagation();
                crate::ui::extra_menus::open(t, pos, window);
            }
        } else if let Some(url) = mention::hovered_link(msg, bi, 0) {
            if let Some((_, name)) = crate::markdown::attachment_link(&url) {
                cx.stop_propagation();
                let t = crate::ui::extra_menus::Target::AttachmentLink { url: url.clone(), name: name.to_owned().into() };
                crate::ui::extra_menus::open(t, pos, window);
                return;
            }
            panels::set_menu_link(url);
        }
    }
    fn rich_with_emoji(entity: &Entity<Self>, msg: Id, bi: usize, t: &RichText, k: f32) -> AnyElement {
        message_ext::rich_with_emoji_scaled(entity, msg, bi, t, k)
    }
    fn reveal_spoiler(&mut self, msg: Id, spoiler: usize, cx: &mut Context<Self>) {
        PhoenixApp::reveal_spoiler(self, msg, spoiler, cx)
    }
    fn sticker_wrap(entity: &Entity<Self>, key: SharedString, id: u64, name: SharedString, format: StickerFormat, el: AnyElement) -> AnyElement {
        sticker_popout::wrap(entity, key, id, name, format, el)
    }
    fn text_preview(a: &Attachment, cx: &App) -> Option<AnyElement> {
        plaintext::render(a, cx)
    }
    fn mosaic(items: &[&Attachment], cx: &App) -> AnyElement {
        mosaic::render(items, cx)
    }
    fn gif_favorite(id: SharedString, gif: NewFavoriteGif, group: SharedString, cx: &App) -> gpui::Stateful<gpui::Div> {
        gif_favorite::in_media(id, gif, group, cx)
    }
}

impl phoenix_chat_ui::intro::IntroHost for PhoenixApp {
    fn intro_welcome(&self, entity: &gpui::Entity<Self>, ch: Id) -> Option<gpui::Div> {
        super::welcome::render(self, entity, ch)
    }
    fn intro_is_group(&self, ch: Id) -> bool {
        crate::ui::dm_profile_panel::is_group_dm(self, ch)
    }
    fn intro_group_avatar(&self, ch: Id, size: f32, ring: Hsla) -> AnyElement {
        crate::ui::group_dm::group_avatar(self, ch, size, ring)
    }
    fn intro_is_thread(&self, ch: Id) -> bool {
        self.nav.thread_parent(ch).is_some()
    }
    fn intro_channel_icon(kind: crate::model::ChannelKind) -> crate::assets::Icon {
        crate::ui::sidebar::channel_icon(kind)
    }
    fn intro_is_friend(&self, user: Id) -> bool {
        self.nav.relationship(user).is_some_and(|r| r.kind == crate::ui::home::data::RelationshipKind::Friend)
    }
    fn intro_open_mutual(&mut self, user: Id, cx: &mut Context<Self>) {
        self.open_profile_modal_at(user, crate::ui::profile::TAB_SERVERS, cx)
    }
    fn intro_add_to_group(&mut self, ch: Id, cx: &mut Context<Self>) {
        self.open_add_to_dm(ch, cx)
    }
    fn intro_edit_group(&mut self, ch: Id, cx: &mut Context<Self>) {
        self.open_edit_group(ch, cx)
    }
    fn intro_toggle_friend(&mut self, user: Id, is_friend: bool, cx: &mut Context<Self>) {
        if is_friend {
            phoenix_menus_ui::host::MenusHost::confirm_remove_friend(self, user, cx)
        } else {
            self.relationship_action(user, crate::ui::home::data::RelAction::Accept, cx)
        }
    }
    fn intro_block(&mut self, user: Id, cx: &mut Context<Self>) {
        phoenix_host::SharedHost::confirm_block(self, user, cx)
    }
}

impl phoenix_chat_ui::header::ChatHeaderHost for PhoenixApp {
    fn hdr_channel_name(&self, ch: &crate::model::Channel) -> SharedString {
        crate::ui::dm_profile_panel::channel_name(self, ch)
    }
    fn hdr_nav_thread_parent(&self, ch: Id) -> Option<Id> {
        self.nav.thread_parent(ch)
    }
    fn hdr_locked(&self, ch: Id) -> bool {
        self.nav.extras.get(&ch).is_some_and(|e| e.locked)
    }
    fn hdr_is_rules(&self, ch: &crate::model::Channel) -> bool {
        crate::ui::sidebar::is_rules_channel(self, ch)
    }
    fn hdr_icon_override(kind: crate::model::ChannelKind, rules: bool, locked: bool) -> Option<&'static str> {
        crate::ui::sidebar::channel_icon_override(kind, rules, locked)
    }
    fn hdr_cross_dm(&self) -> bool {
        crate::ui::search::cross_dm(self)
    }
    fn hdr_peer_in_voice(&self) -> bool {
        crate::ui::dm_profile_panel::peer(self).is_some_and(|uid| {
            !crate::ui::voice_panel::flags(uid).undiscoverable && self.channels.values().any(|ch| ch.guild.is_some() && ch.voice_users.contains(&uid))
        })
    }
    fn hdr_topic_preview(&self, topic: &SharedString) -> SharedString {
        super::reply_preview_text(self, topic)
    }
    fn hdr_pins_open(&self) -> bool {
        self.chat.pins.is_some()
    }
    fn hdr_toggle_members(&mut self) {
        self.view.show_members = !self.view.show_members;
    }
    fn hdr_members_shown(&self) -> bool {
        self.view.show_members && (self.sel.guild.is_none() || crate::ui::chat::members_fit())
    }
    fn hdr_ring_call(&mut self, ch: Id, cx: &mut Context<Self>) {
        self.join_voice(Some(ch), cx);
        crate::ui::call_view::show(ch);
        if crate::actions::guard::writes_enabled() {
            self.blocked_write(crate::actions::guard::GuardedWrite::ring_call(ch.0), cx);
        }
        cx.notify();
    }
    fn hdr_toggle_pins(&mut self, cx: &mut Context<Self>) {
        PhoenixApp::toggle_pins(self, cx)
    }
    fn hdr_add_to_dm(&mut self, ch: Id, cx: &mut Context<Self>) {
        self.open_add_to_dm(ch, cx)
    }
    fn hdr_toggle_threads(&mut self, cx: &mut Context<Self>) {
        self.toggle_threads_popout(cx)
    }
    fn hdr_open_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        crate::ui::search::open(self, window, cx)
    }
    fn hdr_follow_button(ch: Id) -> AnyElement {
        gpui::IntoElement::into_any_element(crate::ui::forum::follow_button(ch))
    }
    fn hdr_dm_profile_fits() -> bool {
        crate::ui::title_bar::dm_profile_fits(crate::ui::title_bar::viewport_w_css())
    }
    fn hdr_channel_menu(ch: Id, pos: Point<Pixels>, window: &mut Window) {
        crate::ui::nav_menus::open(crate::ui::nav_menus::Target::ChannelHeader(ch), pos, window)
    }
    fn hdr_bell_open() -> bool {
        crate::ui::nav_menus::is_bell_open()
    }
    fn hdr_toggle_bell(ch: Id, pos: Point<Pixels>, window: &mut Window) {
        crate::ui::nav_menus::toggle_bell(ch, pos, window)
    }
    fn hdr_thread_menu(thread: Id, pos: Point<Pixels>, window: &mut Window) {
        crate::ui::thread_menu::open(thread, pos, window)
    }
    fn hdr_note_pin_button(bounds: gpui::Bounds<Pixels>, viewport: gpui::Size<Pixels>) {
        crate::ui::inbox::note_pin_button(bounds, viewport)
    }
    fn hdr_close_call_chat(ch: Id) {
        crate::ui::call_view::set_chat_open(ch, false);
    }
}

impl phoenix_chat_ui::message_view::ChatViewHost for PhoenixApp {
    fn mv_suppress_embeds(&mut self, channel: Id, id: Id, shift: bool, cx: &mut Context<Self>) {
        ChatActionsHost::request_suppress_embeds(self, channel, id, shift, cx)
    }
    fn mv_messages(&self, ch: Id) -> Option<&crate::app::ChannelMessages> {
        self.messages.get(&ch)
    }
    fn mv_blocked_row(&self, entity: &Entity<Self>, entry: &crate::app::ChannelMessages, i: usize) -> phoenix_chat_ui::message_view::BlockedRow {
        use phoenix_chat_ui::message_view::BlockedRow as R;
        match super::blocked::row(self, entity, entry, i) {
            super::blocked::Row::Normal => R::Normal,
            super::blocked::Row::Hidden => R::Hidden,
            super::blocked::Row::Collapsed(bar) => R::Collapsed(bar),
            super::blocked::Row::Expanded(bar) => R::Expanded(bar),
        }
    }
    fn mv_wave_block(&self, entity: &Entity<Self>, ch: Id, entry: &crate::app::ChannelMessages) -> Option<AnyElement> {
        crate::ui::wave::chat_block(self, entity, ch, entry)
    }
    fn mv_top_row_probe() -> AnyElement {
        super::rows::top_row_probe()
    }
    fn mv_system(&self, entity: &Entity<Self>, msg: &crate::model::Message, r: &crate::richtext::RenderedMessage) -> Option<AnyElement> {
        super::system::render(self, entity, msg, r)
    }
    fn mv_system_hidden(&self, msg: &crate::model::Message) -> bool {
        super::system::hidden(self, msg)
    }
    fn mv_ui_font() -> &'static str {
        crate::theme::FONT_UI()
    }
    fn mv_harm_context(&self, msg: &crate::model::Message) -> crate::ui::settings::effects::HarmContext {
        super::harm_context(self, msg)
    }
    fn mv_set_media_owner(msg: Option<&crate::model::Message>) {
        media_actions::set_owner(msg.map(|m| media_actions::Owner {
            channel: m.channel,
            message: m.id,
            attachments: m.attachments.clone(),
            has_content: !m.content.is_empty(),
        }));
    }
    fn mv_mosaic(items: &[&Attachment], cx: &App) -> AnyElement {
        mosaic::render(items, cx)
    }
    fn mv_reactions(&self, entity: &Entity<Self>, msg: &crate::model::Message, after_accessory: bool) -> AnyElement {
        message_ext::reactions(self, entity, msg, after_accessory)
    }
    fn mv_thread_chip(&self, entity: &Entity<Self>, t: &crate::model::ThreadRef) -> AnyElement {
        message_ext::thread_chip(self, entity, t, false)
    }
    fn mv_command_status(&self, entity: &Entity<Self>, msg: &crate::model::Message) -> Vec<AnyElement> {
        let Some(st) = super::command_msg::status(self, msg) else { return Vec::new() };
        let mut out = vec![super::command_msg::status_line(st)];
        out.extend(super::command_msg::dismiss_button(entity, msg));
        out
    }
    fn mv_ephemeral_footer(entity: &Entity<Self>, msg: &crate::model::Message) -> AnyElement {
        super::pending::ephemeral_footer(entity, msg)
    }
    fn mv_edit_box(&self, entity: &Entity<Self>, msg: &crate::model::Message, cx: &App) -> Option<gpui::Div> {
        message_ext::edit_box(self, entity, msg, cx)
    }
    fn mv_upload_card(&self, entity: &Entity<Self>, msg: &crate::model::Message) -> Option<AnyElement> {
        crate::ui::chat::attach::upload_progress_card(self, entity, msg)
    }
    fn mv_reply_preview(&self, id: crate::model::Id, text: &str) -> (SharedString, Vec<crate::richtext::PreviewSpan>) {
        super::reply_preview_cached(id, text, || crate::richtext::preview_with_mentions(&crate::markdown::parse(text, &self.resolver())))
    }
    fn mv_reply_placeholder(&self, referenced: Option<&crate::model::Message>, voice: bool, preview_empty: bool) -> (Option<&'static str>, Option<AnyElement>) {
        let (k, t) = super::reply_placeholder(self, referenced, voice, preview_empty);
        (k, t.map(crate::ui::call_toasts::themed_trailing_icon))
    }
    fn mv_command_header(&self, entity: &Entity<Self>, msg: &crate::model::Message, compact: bool, cx: &App) -> Option<AnyElement> {
        msg.interaction.as_ref().map(|cu| gpui::IntoElement::into_any_element(super::command_msg::header(self, entity, msg, cu, compact, cx)))
    }
    fn mv_bot_tag(user: Option<&crate::model::User>) -> gpui::Div {
        super::bot_tag(user)
    }
    fn mv_role_name(text: SharedString, user: Option<&crate::model::User>, size: f32, in_guild: bool, gradient: Option<[u32; 3]>, show_effect: bool, motion: crate::fonts::Motion) -> AnyElement {
        crate::fonts::role_name_text_moving(text, user, size, in_guild, gradient, show_effect, motion)
    }
    fn mv_open_user(entity: &Entity<Self>, user: Id, channel: Id) -> phoenix_chat_ui::message_view::ClickFn {
        Box::new(message_ext::open_user(entity, user, channel))
    }
    fn mv_open_user_menu(entity: &Entity<Self>, user: Id, channel: Id) -> phoenix_chat_ui::message_view::MouseFn {
        Box::new(message_ext::open_user_menu(entity, user, channel))
    }
    fn mv_open_author(entity: &Entity<Self>, msg: &crate::model::Message) -> phoenix_chat_ui::message_view::ClickFn {
        Box::new(message_ext::open_author(entity, msg))
    }
    fn mv_open_author_menu(entity: &Entity<Self>, msg: &crate::model::Message) -> phoenix_chat_ui::message_view::MouseFn {
        Box::new(message_ext::open_author_menu(entity, msg))
    }
    fn mv_on_right_click(entity: &Entity<Self>, msg: &crate::model::Message) -> phoenix_chat_ui::message_view::MouseFn {
        Box::new(message_ext::on_right_click(entity, msg))
    }
    fn mv_plays(key: u64) -> bool {
        crate::ui::avatar_deco::plays(key)
    }
    fn mv_deco_src(deco: &SharedString, key: u64) -> SharedString {
        crate::ui::avatar_deco::src_for(deco, key)
    }
    fn mv_focused() -> Option<(Id, Id)> {
        crate::shortcuts::message::focused()
    }
    fn mv_notify_pane(entity: &Entity<Self>, cx: &mut App) {
        crate::ui::region::notify_pane(entity, cx)
    }
    fn mv_mark_unread_from(&mut self, channel: Id, msg: Id, cx: &mut Context<Self>) {
        self.mark_unread_from(channel, msg, cx)
    }
    fn mv_jump_to_reply(&mut self, channel: Id, msg: Id, from: Id, cx: &mut Context<Self>) {
        self.jump_to_reply(channel, msg, from, cx)
    }
    fn mv_tag_chip(chip: gpui::Div, id: (&'static str, u64), guild: Option<Id>, tag: &(SharedString, Option<SharedString>), entity: Entity<Self>) -> AnyElement {
        gpui::IntoElement::into_any_element(crate::ui::tag_popout::clickable(chip, id, guild, tag, entity))
    }
    fn mv_role_icon(&self, user: Id) -> Option<(SharedString, SharedString)> {
        self.author_role_icon(user)
    }
    fn mv_is_new_member(&self, user: Id) -> bool {
        self.is_new_member(user)
    }
    fn mv_is_op(&self, channel: Id, user: Id) -> bool {
        crate::ui::forum::is_op(self, channel, user)
    }
    fn mv_op_tag() -> AnyElement {
        gpui::IntoElement::into_any_element(crate::ui::forum::op_tag())
    }
    fn mv_toolbar(&self, entity: &Entity<Self>, msg: &crate::model::Message, shift: bool) -> AnyElement {
        message_ext::toolbar(self, entity, msg, shift)
    }
}
