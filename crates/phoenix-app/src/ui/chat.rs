use crate::ui::chat::state::ChatActionsHost;
use gpui::{
    AnyElement, App, Context, Entity, IntoElement, ParentElement,
    SharedString, Styled, Window, div, list, prelude::*,
};

use crate::{
    app::PhoenixApp,
    model::Attachment,
    theme::{Palette, generated::idx, z},
    ui::members,
};

pub mod announce;
pub mod app_launcher;
pub mod attach;
pub mod automod;
pub mod gif_favorite;
pub mod plaintext;
pub mod composer;
pub use phoenix_chat_ui::icons;
pub use phoenix_chat_ui::invite_cards;
pub mod invite_embed;
pub mod mention;
pub use phoenix_chat_ui::forward;
pub mod list_message;
pub mod message_ext;
pub mod media_actions;
pub mod mosaic;
pub mod panels;
pub use phoenix_chat_ui::page_scroll;
pub mod pending;
pub mod rich_input;
pub mod rows;
pub mod scheduled;
pub use phoenix_chat_ui::selection;
pub use phoenix_ui_kit::scrollbar;
pub mod alt_text;
pub mod emoji_popout;
pub mod sticker_popout;
pub mod state;
pub mod thread_banner;
pub use phoenix_chat_ui::video_player;
pub mod voice_message;
pub(crate) mod welcome;
mod chat_host;
pub mod blocked;
pub mod burst_tip;
pub mod reaction_emoji;
pub mod command_msg;
pub mod slash;
pub use phoenix_chat_ui::spoiler;
pub use phoenix_chat_ui::upload_preview;
pub mod system;
pub use phoenix_chat_ui::embed_rules;
pub use phoenix_chat_ui::files;
pub use phoenix_chat_ui::safety_notice;
pub mod file_drop;
pub use phoenix_chat_ui::skeleton;
pub use state::ChatState;

pub(crate) use phoenix_chat_ui::tk;
pub use phoenix_chat_ui::row::*;
pub use phoenix_chat_ui::message_bits::{discovery_notice_text, edited_marker, edited_overlay, embed_player, format_time_tooltip, time_tooltip};

const MIN_CHAT_W: f32 = 320.;

static MEMBERS_FIT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

pub fn members_fit() -> bool {
    MEMBERS_FIT.load(std::sync::atomic::Ordering::Relaxed)
}

fn members_fit_in(chat_w: gpui::Pixels) -> bool {
    chat_w - z(crate::theme::m::member_list_w()) >= z(MIN_CHAT_W)
}

pub fn render(app: &PhoenixApp, window: &mut Window, cx: &mut Context<PhoenixApp>, in_voice_panel: bool) -> impl IntoElement {
    let entity = cx.entity();
    skeleton::set_window_height(f32::from(window.viewport_size().height));
    if let Some(channel) = app.sel.channel.and_then(|id| app.channels.get(&id))
        && channel.guild.is_none()
        && !crate::ui::dm_profile_panel::is_group_dm(app, channel.id)
        && let Some(&peer) = channel.voice_users.first()
    {
        crate::ui::dm_profile_panel::ensure_profile(app, peer, cx);
    }
    let show_members = app.view.show_members && app.sel.guild.is_some();
    let show_members = show_members && app.chat.thread.is_none() && app.active_thread_form().is_none();
    let show_members = show_members && !in_voice_panel && !crate::ui::call_view::active(app);
    let search_results = crate::ui::search::results_shown(cx);
    app.backend.set_members_shown(app.view.show_members && app.chat.thread.is_none() && !search_results);
    let mod_view = crate::ui::mod_view::render(app, window, cx);
    let search_width = crate::ui::search::results_width();
    let chat_w = crate::ui::search::chat_width(window);
    let members_fit = members_fit_in(chat_w);
    MEMBERS_FIT.store(members_fit, std::sync::atomic::Ordering::Relaxed);
    let show_members = show_members && members_fit;
    let (thread_width, thread_floating) = phoenix_forum_ui::thread_resize::sidebar_layout(in_voice_panel, chat_w, crate::ui::thread_resize::saved());
    let thread_max = chat_w - z(THREAD_SIDEBAR_RESERVED_W);
    let thread_sidebar = if search_results {
        None
    } else {
        panels::thread_panel(app, thread_width, cx).or_else(|| crate::ui::thread_create::panel(app, thread_width, cx))
    };
    let (thread_sidebar, floating_thread) = match thread_sidebar {
        Some(tp) if thread_floating && mod_view.is_none() => (None, Some(tp)),
        other => (other, None),
    };
    let has_split = mod_view.is_some() || thread_sidebar.is_some();
    let a11y_channel = || app.sel.channel.and_then(|c| app.channels.get(&c)).map(|c| c.name.clone()).unwrap_or_default();
    let main = crate::ui::a11y::named(div().id("chat-main"), gpui::Role::Main, || crate::t!("a11y.channel_main", name = a11y_channel()))
        .flex_1()
        .min_w_0()
        .h_full()
        .relative()
        .flex()
        .flex_col()
        .when(has_split, |d| d.border_r_1().border_color(tk(idx::BORDER_SUBTLE)).rounded_tr(z(12.)).overflow_hidden())
        .bg(crate::theme::client_theme::surface(crate::theme::client_theme::Level::Chat, Some(crate::theme::client_theme::Level::AppFrame), Palette::BG_PRIMARY))
        .map(|d| {
            if crate::ui::call_view::private_split(app) {
                d.children(crate::ui::call_view::render_private(app, phoenix_chat_ui::header::header(app, cx, false), window, cx))
            } else {
                let header = match app.regions.as_ref().filter(|_| !in_voice_panel) {
                    Some(r) => r.header(),
                    None => phoenix_chat_ui::header::header(app, cx, in_voice_panel).into_any_element(),
                };
                d.child(header).children(crate::ui::dm_call::render(app, cx))
            }
        })
        .child(
            div()
                .flex_1()
                .min_h_0()
                .flex()
                .flex_row()
                .child(
                    panels::track_drop(div().id("chat-column"), file_drop::Zone::Chat)
                        .group("chat-drop")
                        .relative()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .on_drop(cx.listener(|a, paths: &gpui::ExternalPaths, window, cx| {
                            let direct = file_drop::shift_held() || window.modifiers().shift;
                            panels::drop_ended();
                            a.drop_files(paths.paths().to_vec(), direct, window, cx)
                        }))
                        .children(thread_banner::render(app, cx))
                        .children(crate::ui::join_flow::verification_banner(app, cx))
                        .children(phoenix_chat_ui::header::discovery_notice(app, cx))
                        .child(
                            crate::ui::a11y::named(div().id("chat-messages"), gpui::Role::List, || crate::t!("a11y.messages_in", name = a11y_channel()))
                                .flex_1()
                                .min_h_0()
                                .relative()
                                .mb(z(-16.))
                                .on_mouse_down(gpui::MouseButton::Left, selection::on_down)
                                .map(|d| match app.regions.as_ref() {
                                    Some(r) => d.child(r.messages()),
                                    None => d.children(message_list_parts(entity.clone(), app.lists.message_list.clone())),
                                })
                                .child(rows::load_when_visible(cx.entity()))
                                .child(selection::listener(app.lists.message_list.clone()))
                                .children(scrollbar::auto_scrollbar(&app.lists.message_list, app.sel.channel.map_or(0, |c| c.0)))
                                .children(panels::new_messages_bar(app, cx))
                                .children(panels::jump_bar(app, cx)),
                        )
                        .children(crate::ui::join_flow::rules_banner(app, cx))
                        .child(match app.regions.as_ref().filter(|_| !in_voice_panel) {
                            Some(r) => r.composer(),
                            None => composer::render(app, window, cx),
                        })
                        .children(panels::drop_overlay(app, file_drop::Zone::Chat, app.sel.channel, cx))
                        .children(crate::ui::forum::render(app, cx))
                        .children(crate::ui::join_flow::nsfw_gate(app, cx))
                        .children(crate::ui::join_flow::spoiler_gate(app, cx)),
                )
                .when(search_results && !has_split, |d| d.child(div().flex_none().w(search_width)))
                .when(show_members && !search_results, |d| match app.regions.as_ref() {
                    Some(r) => d.child(r.members()),
                    None => d.child(members::render(app, cx)),
                })
                .when(!search_results, |d| {
                    d.children(crate::ui::dm_profile_panel::render(app, cx)).children(crate::ui::group_dm::members_panel(app, cx))
                }),
        )
        .children(panels::pins_popout(app, cx));
    if has_split {
        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_row()
            .child(main)
            .when_some(thread_sidebar, |d, tp| {
                let spacer = if in_voice_panel {
                    div().w(z(crate::ui::thread_resize::HANDLE_W)).flex_none().h_full().into_any_element()
                } else {
                    crate::ui::thread_resize::handle(thread_width, thread_max, cx).into_any_element()
                };
                d.child(spacer).child(tp)
            })
            .children(mod_view)
            .when(search_results, |d| d.child(div().flex_none().w(search_width)))
            .into_any_element()
    } else if let Some(tp) = floating_thread {
        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .relative()
            .child(main)
            .child(
                div()
                    .absolute()
                    .top_0()
                    .right_0()
                    .bottom_0()
                    .flex()
                    .shadow(vec![gpui::BoxShadow {
                        color: gpui::hsla(0., 0., 0., 0.52),
                        offset: gpui::point(gpui::px(0.), z(8.)),
                        blur_radius: z(40.),
                        spread_radius: gpui::px(0.),
                        inset: false,
                    }])
                    .child(tp),
            )
            .into_any_element()
    } else {
        main.into_any_element()
    }
}

fn message_list_parts(entity: Entity<PhoenixApp>, state: gpui::ListState) -> [AnyElement; 3] {
    [
        rows::keep_anchor(entity.clone(), row),
        rows::measure_ahead(entity.clone(), row),
        list(state, move |ix, _w, cx| row(&entity, ix, cx)).size_full().pr(z(16.)).pb(z(16.)).into_any_element(),
    ]
}

pub(crate) fn message_list(app: &PhoenixApp, cx: &mut Context<PhoenixApp>) -> AnyElement {
    div().size_full().children(message_list_parts(cx.entity(), app.lists.message_list.clone())).into_any_element()
}

fn row(entity: &Entity<PhoenixApp>, ix: usize, cx: &mut App) -> AnyElement {
    phoenix_chat_ui::message_view::row(entity, ix, cx)
}

pub(crate) use phoenix_members_ui::parts::{bot_tag, bot_tag_label};

pub(crate) use phoenix_chat_ui::message_view::message;

pub(crate) use phoenix_chat_ui::message_view::harm_context;

pub(crate) fn attachment(a: &Attachment, cx: &App) -> AnyElement {
    phoenix_chat_ui::embed::attachment::<PhoenixApp>(a, cx)
}

pub(crate) fn reply_placeholder(app: &PhoenixApp, referenced: Option<&crate::model::Message>, voice: bool, preview_empty: bool) -> (Option<&'static str>, Option<crate::ui::call_toasts::Trailing>) {
    match referenced {
        Some(m) => crate::ui::call_toasts::placeholder(m, app.nav.is_blocked(m.author), app.nav.is_ignored(m.author)),
        None if !preview_empty => (None, None),
        None if voice => (Some("chat.reply_click_to_see_voice"), Some(crate::ui::call_toasts::Trailing::Voice)),
        None => (Some("chat.reply_click_to_see"), Some(crate::ui::call_toasts::Trailing::Image)),
    }
}

pub(crate) fn reply_preview_text(app: &PhoenixApp, content: &SharedString) -> SharedString {
    let m = crate::model::Message { content: content.clone(), ..Default::default() };
    app.render_msg(&m, None).preview
}

pub(crate) use phoenix_chat_ui::message_bits::{clear_reply_previews, reply_preview_cached};
