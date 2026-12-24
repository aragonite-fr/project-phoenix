use chrono::NaiveDate;
use gpui::{AnyElement, App, Context, Entity, FontWeight, ParentElement, SharedString, Styled, Subscription, Window, div, prelude::*};
use gpui_component::input::{Input, InputState};
use phoenix_backend::{
    backend::Backend as _,
    rest::search::PAGE,
    types::search::{SearchPage, SearchRequest, SortOrder},
};
use phoenix_host::AppHost;
use phoenix_model::{Id, Message};
use phoenix_text::search_highlight::Highlighter;
use phoenix_theme::{Palette, c, generated::idx, m as layout, z};
use phoenix_ui_kit::{
    avatar::avatar,
    tag::Tag as _,
    tokens::{named, tk},
};

use crate::parts::{
    INDEX_RETRIES, OnDmScope, dm_popover, empty_state, group_digits, header_name, icon_secondary, indexing_text, pager_with, results_width,
    sm_secondary, sort_popover,
};

pub struct SearchState {
    pub input: Entity<InputState>,
    pub request: Option<SearchRequest>,
    pub page: Option<SearchPage>,
    pub loading: bool,
    pub error: Option<SharedString>,
    pub sort_menu: bool,
    pub dm_menu: bool,
    pub seq: u64,
    pub idle: bool,
    pub ac: (String, Option<usize>),
    pub cal: Option<(usize, NaiveDate)>,
    pub attempts: u32,
    pub _sub: Subscription,
}

#[derive(Default)]
pub struct SearchHistory(pub Vec<String>);

impl gpui::Global for SearchHistory {}

#[derive(Default)]
pub struct Search(pub Option<SearchState>);

impl gpui::Global for Search {}

pub fn results_shown(cx: &App) -> bool {
    cx.try_global::<Search>().and_then(|s| s.0.as_ref()).is_some_and(|s| s.page.is_some() && s.request.is_some())
}

pub fn is_open(cx: &App) -> bool {
    cx.try_global::<Search>().is_some_and(|s| s.0.is_some())
}

pub fn is_focused(window: &Window, cx: &App) -> bool {
    cx.try_global::<Search>()
        .and_then(|s| s.0.as_ref())
        .is_some_and(|s| gpui::Focusable::focus_handle(s.input.read(cx), cx).is_focused(window))
}

static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

pub fn close<H: AppHost>(app: &mut H, window: &mut Window, cx: &mut Context<H>) {
    if cx.has_global::<Search>() {
        cx.global_mut::<Search>().0 = None;
    }
    app.focus_chat_composer(window, cx);
    cx.notify();
}

pub fn run<H: AppHost>(app: &mut H, req: SearchRequest, cx: &mut Context<H>) {
    run_attempt(app, req, 0, cx);
}

fn run_attempt<H: AppHost>(app: &mut H, req: SearchRequest, attempts: u32, cx: &mut Context<H>) {
    let Some(s) = cx.global_mut::<Search>().0.as_mut() else { return };
    s.seq = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let seq = s.seq;
    s.loading = attempts == 0;
    s.error = None;
    s.attempts = attempts;
    s.request = Some(req.clone());
    let fut = app.backend().search_messages(req.clone());
    cx.spawn(async move |this, cx| {
        let res = fut.await;
        let retry = this
            .update(cx, |app, cx| {
                if let Ok(p) = &res {
                    app.adopt_search_threads(p, cx);
                }
                let live = cx.global::<Search>().0.as_ref().is_some_and(|s| s.seq == seq);
                let s = if live { cx.global_mut::<Search>().0.as_mut()? } else { crate::scope::kept_state_mut(cx, seq)? };
                s.loading = false;
                let mut retry = None;
                match res {
                    Ok(p) => {
                        if let Some(wait) = p.indexing {
                            s.attempts += 1;
                            retry = (s.attempts <= INDEX_RETRIES).then_some((wait, s.attempts));
                        }
                        s.page = Some(p);
                    }
                    Err(e) => {
                        s.page = None;
                        s.error = Some(e.0.into());
                    }
                }
                cx.notify();
                retry
            })
            .ok()
            .flatten();
        let Some((wait, attempts)) = retry else { return };
        cx.background_executor().timer(std::time::Duration::from_secs_f64(wait)).await;
        let _ = this.update(cx, |app, cx| {
            if cx.try_global::<Search>().and_then(|s| s.0.as_ref()).is_some_and(|s| s.seq == seq) {
                run_attempt(app, req, attempts, cx);
            }
        });
    })
    .detach();
    cx.notify();
}

pub fn rerun<H: AppHost>(app: &mut H, f: impl FnOnce(&mut SearchRequest), cx: &mut Context<H>) {
    let Some(mut req) = cx.global::<Search>().0.as_ref().and_then(|s| s.request.clone()) else { return };
    f(&mut req);
    run(app, req, cx);
}

pub fn set_query<H: AppHost>(q: &str, window: &mut Window, cx: &mut Context<H>) {
    let Some(input) = cx.try_global::<Search>().and_then(|s| s.0.as_ref()).map(|s| s.input.clone()) else { return };
    let q = q.to_string();
    input.update(cx, |s, cx| s.set_value(q, window, cx));
}

fn excerpt(content: &str) -> String {
    if content.contains("||") {
        content.to_owned()
    } else {
        content.chars().take(400).collect()
    }
}

fn result_card<H: AppHost>(app: &H, ix: usize, m: &Message, query: &str, cx: &mut Context<H>) -> AnyElement {
    let guild = app.channel_guild(m.channel).or(app.selected_guild());
    let author_cow = app.member_user(guild, m.author);
    let author = author_cow.as_deref();
    let channel = m.channel;
    let id = m.id;
    let content = excerpt(&m.content);
    let rich = !content.is_empty();
    let extras: Vec<AnyElement> = app.message_extras(m, cx);
    let shown: SharedString = m
        .author_nick
        .clone()
        .or_else(|| app.guild_nick(guild, m.author))
        .or_else(|| author.map(|u| u.display_name.clone()))
        .unwrap_or_else(|| phoenix_i18n::t!("common.unknown"));
    let (role_color, role_gradient) = app.author_role_style_in(guild, m.author);
    let reply = m.reply_to.is_some().then(|| reply_line(app, m, cx));
    let text: Option<AnyElement> = rich.then(|| app.markdown_highlighted(&content, m.id, query, cx));
    let open_author = app.open_user_click(m.author, m.channel, cx);
    let badges = app.author_badges(guild, m.author, author);
    let deco = app.avatar_deco(author, 40. * phoenix_theme::zoom());
    let time = app.format_timestamp_full(m.timestamp);
    let spoken: Option<SharedString> = phoenix_ui_kit::a11y::on().then(|| {
        let content = phoenix_ui_kit::a11y::spoken_source(&content, &phoenix_ui_kit::a11y::spoiler_label());
        phoenix_ui_kit::a11y::message(&phoenix_ui_kit::a11y::MessageParts {
            author: &shown,
            replied_author: None,
            content: &content,
            edited: false,
            accessories: &[],
            time: &time,
        })
    });
    div()
        .id(("search-hit", ix))
        .mb(z(8.))
        .rounded(z(8.))
        .bg(tk(idx::BACKGROUND_BASE_LOWEST))
        .border_1()
        .border_color(tk(idx::BORDER_SUBTLE))
        .node("listitem", move || format!("search-result-{ix}"))
        .relative()
        .group("search-hit")
        .pt(z(6.))
        .pb(z(5.))
        .pl(z(80.))
        .pr(z(20.))
        .cursor_pointer()
        .on_click(cx.listener(move |a, _, _, cx| a.jump_to_message(channel, id, cx)))
        .on_mouse_down(gpui::MouseButton::Right, {
            let hit = m.clone();
            cx.listener(move |a, ev: &gpui::MouseDownEvent, w, cx| {
                cx.stop_propagation();
                a.open_search_result_menu(&hit, ev.position, w, cx);
            })
        })
        .map(|d| match spoken {
            Some(s) => phoenix_ui_kit::a11y::named(d, gpui::Role::ListItem, || s),
            None => d,
        })
        .children(reply)
        .child(
            div()
                .absolute()
                .left(z(20.))
                .top(z(if m.reply_to.is_some() { 30. } else { 8. }))
                .child(avatar(author, 40.))
                .children(deco),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .min_h(z(22.))
                .min_w_0()
                .child(
                    phoenix_text::fonts::styled_name(
                        div()
                            .max_w_full()
                            .text_size(z(16.))
                            .line_height(z(22.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(role_color.map(c).unwrap_or_else(|| tk(idx::TEXT_STRONG))),
                        author,
                        false,
                    )
                    .id(("search-author", ix))
                    .map(|d| phoenix_ui_kit::a11y::named(d, gpui::Role::Link, || shown.clone()))
                    .cursor_pointer()
                    .hover(|s| s.underline())
                    .on_click(open_author)
                    .child(app.role_name_label(shown, author, 16., guild.is_some(), role_gradient)),
                )
                .children(badges)
                .child(
                    div()
                        .flex_none()
                        .ml(z(4.))
                        .text_size(z(12.))
                        .line_height(z(22.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(tk(idx::TEXT_MUTED))
                        .child(time),
                ),
        )
        .when_some(text, |d, t| d.child(div().text_size(z(16.)).line_height(z(22.)).text_color(tk(idx::TEXT_DEFAULT)).child(t)))
        .children(extras)
        .child(
            div().absolute().top(z(8.)).right(z(8.)).invisible().group_hover("search-hit", |s| s.visible()).child(
                div()
                    .id(("search-jump", ix))
                    .h(z(24.))
                    .p(z(4.))
                    .rounded(z(3.))
                    .flex()
                    .items_center()
                    .bg(tk(idx::BACKGROUND_BASE_LOWEST))
                    .text_size(z(12.))
                    .line_height(z(16.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(tk(idx::TEXT_DEFAULT))
                    .hover(|s| s.text_color(tk(idx::INTERACTIVE_TEXT_HOVER)))
                    .active(|s| s.text_color(tk(idx::INTERACTIVE_TEXT_ACTIVE)).mt(z(1.)))
                    .on_click(cx.listener(move |a, _, _, cx| {
                        cx.stop_propagation();
                        a.jump_to_message(channel, id, cx)
                    }))
                    .map(|d| phoenix_ui_kit::a11y::named(d, gpui::Role::Button, || phoenix_i18n::t!("pins.jump")))
                    .child(phoenix_i18n::t!("pins.jump")),
            ),
        )
        .into_any_element()
}

fn reply_line<H: AppHost>(app: &H, m: &Message, cx: &mut Context<H>) -> gpui::Div {
    let spine = div()
        .absolute()
        .left(z(-41.))
        .top(z(9.))
        .w(z(37.))
        .h(z(13.))
        .border_l_2()
        .border_t_2()
        .rounded_tl(z(6.))
        .border_color(tk(idx::SPINE_DEFAULT));
    let row = div().relative().h(z(18.)).mb(z(4.)).flex().items_center().gap(z(4.)).text_size(z(14.)).line_height(z(18.)).text_color(tk(idx::TEXT_DEFAULT)).child(spine);
    match &m.reply_preview {
        Some((a, nick, text)) => {
            let guild = app.channel_guild(m.channel).or(app.selected_guild());
            let ru_cow = app.member_user(guild, *a);
            let ru = ru_cow.as_deref();
            let name: SharedString = nick.clone().or_else(|| app.guild_nick(guild, *a)).or_else(|| ru.map(|u| u.display_name.clone())).unwrap_or_else(|| phoenix_i18n::t!("common.unknown"));
            let (reply_color, reply_gradient) = app.author_role_style_in(guild, *a);
            let preview: String = text.chars().take(200).collect::<String>().replace('\n', " ");
            let open_author = app.open_user_click(*a, m.channel, cx);
            let (placeholder, trailing) = app.reply_placeholder(m, preview.trim().is_empty());
            row.child(avatar(ru, 16.))
                .child(
                    phoenix_text::fonts::styled_name(
                        div().flex_none().font_weight(FontWeight::MEDIUM).opacity(0.64).text_color(reply_color.map(c).unwrap_or_else(|| tk(idx::TEXT_STRONG))),
                        ru,
                        false,
                    )
                    .id(("search-reply-author", m.id.0))
                    .map(|d| phoenix_ui_kit::a11y::named(d, gpui::Role::Link, || name.clone()))
                    .cursor_pointer()
                    .hover(|s| s.underline())
                    .on_click(open_author)
                    .child(app.role_name_label(name, ru, 14., guild.is_some(), reply_gradient)),
                )
                .map(|r| match placeholder {
                    Some(k) => r.child(div().flex_initial().min_w_0().truncate().italic().pr(z(2.)).child(phoenix_i18n::t!(k))).children(trailing),
                    None => r.child(div().flex_initial().min_w_0().truncate().child(preview)).children(trailing),
                })
        }
        None => row
            .child(div().size(z(16.)).flex().items_center().justify_center().child(named("reply", 12., tk(idx::TEXT_DEFAULT))))
            .child(div().italic().truncate().child(phoenix_i18n::t!("search.reply_unloaded"))),
    }
}

pub fn close_dm_menu(cx: &mut App) -> bool {
    let Some(s) = cx.try_global::<Search>().and_then(|s| s.0.as_ref()) else { return false };
    if !s.dm_menu {
        return false;
    }
    if let Some(s) = cx.global_mut::<Search>().0.as_mut() {
        s.dm_menu = false;
    }
    cx.refresh_windows();
    true
}

pub fn close_sort_menu(cx: &mut App) -> bool {
    let open = cx.try_global::<Search>().and_then(|s| s.0.as_ref()).is_some_and(|s| s.sort_menu);
    if open {
        if let Some(s) = cx.global_mut::<Search>().0.as_mut() {
            s.sort_menu = false;
        }
        cx.refresh_windows();
    }
    open
}

pub fn live_bar<H: AppHost>(input: &Entity<InputState>, active: bool, cx: &mut Context<H>) -> gpui::Stateful<gpui::Div> {
    div()
        .id("search-bar-live")
        .absolute()
        .top(z(layout::TITLE_BAR_H + 8.))
        .right(z(8.))
        .w(z(244.))
        .h(z(32.))
        .rounded(z(8.))
        .bg(c(Palette::BG_PRIMARY))
        .border_1()
        .border_color(tk(if active { idx::INPUT_BORDER_ACTIVE } else { idx::INPUT_BORDER_DEFAULT }))
        .node("searchbox", || "search-bar".into())
        .occlude()
        .flex()
        .items_center()
        .child(div().flex_1().min_w_0().px(z(6.)).text_size(z(14.)).font_weight(FontWeight::MEDIUM).child(Input::new(input).aria_label(phoenix_i18n::t!("search.placeholder")).appearance(false).bordered(false)))
        .child(
            div()
                .id("search-bar-close")
                .map(|d| phoenix_ui_kit::a11y::named(d, gpui::Role::Button, || phoenix_i18n::t!("common.close")))
                .node("button", || "search-bar-close".into())
                .size(z(24.))
                .p(z(4.))
                .flex()
                .items_center()
                .cursor_pointer()
                .on_click(cx.listener(|a, _, w, cx| close(a, w, cx)))
                .child(named("close", 16., tk(idx::ICON_DEFAULT))),
        )
}

#[allow(clippy::too_many_arguments)]
pub fn results_panel<H: AppHost>(
    app: &H,
    input: Entity<InputState>,
    page: SearchPage,
    req: SearchRequest,
    error: Option<SharedString>,
    loading: bool,
    sort_menu: bool,
    on_dm_scope: OnDmScope<H>,
    window: &mut Window,
    cx: &mut Context<H>,
) -> AnyElement {
    let total = page.total;
    let dm_scope = req.all_dms || (req.guild.is_none() && req.channel.is_some());
    let dm_menu = cx.try_global::<Search>().and_then(|s| s.0.as_ref()).is_some_and(|s| s.dm_menu);
    let title: SharedString = if loading || page.indexing.is_some() {
        phoenix_i18n::t!("search.searching")
    } else if total == 0 {
        phoenix_i18n::t!("search.no_result_title")
    } else if total == 1 {
        phoenix_i18n::t!("search.result_one")
    } else {
        phoenix_i18n::t!("search.results", n = group_digits(total))
    };
    let header = div()
        .flex_none()
        .h(z(48.))
        .px(z(16.))
        .py(z(8.))
        .flex()
        .items_center()
        .justify_between()
        .gap(z(8.))
        .node("header", || "search-results-header".into())
        .child(div().min_w_0().truncate().text_size(z(16.)).line_height(z(20.)).font_weight(FontWeight::MEDIUM).text_color(tk(idx::TEXT_STRONG)).node("heading", || "search-results-title".into()).child(title))
        .child(
            div()
                .flex_none()
                .flex()
                .gap(z(8.))
                .child(sm_secondary("search-results-filters", "inbox/filter", phoenix_i18n::t!("search.filters")).on_click(cx.listener(|a, _, w, cx| {
                    a.open_search_filters(w, cx);
                })))
                .child(phoenix_ui_kit::a11y::pressed(sm_secondary("search-results-sort", "sort", phoenix_i18n::t!("search.sort"))).on_mouse_down(
                    gpui::MouseButton::Left,
                    cx.listener(|_, _, _, cx| {
                        cx.stop_propagation();
                        if let Some(s) = cx.global_mut::<Search>().0.as_mut() {
                            s.sort_menu = !s.sort_menu;
                            s.dm_menu = false;
                        }
                        cx.notify();
                    }),
                ))
                .when(dm_scope, |d| {
                    let gear = phoenix_ui_kit::a11y::named(icon_secondary("search-results-dm-settings", "gear"), gpui::Role::Button, || phoenix_i18n::t!("a11y.search_dm_settings"));
                    d.child(phoenix_ui_kit::a11y::pressed(gear).on_mouse_down(
                        gpui::MouseButton::Left,
                        cx.listener(|_, _, _, cx| {
                            cx.stop_propagation();
                            if let Some(s) = cx.global_mut::<Search>().0.as_mut() {
                                s.dm_menu = !s.dm_menu;
                                s.sort_menu = false;
                            }
                            cx.notify();
                        }),
                    ))
                }),
        );
    let results_scroll = phoenix_ui_kit::scrollbar::handle("search-results");
    let mut body = div().flex().flex_col().pt(z(16.)).pl(z(16.)).pr(z(24.));
    if let Some(e) = error.filter(|_| !loading) {
        body = body.child(empty_state(e, true));
    } else if page.indexing.is_some() && page.messages.is_empty() && !loading {
        body = body.child(empty_state(indexing_text(&req), false));
    } else if page.messages.is_empty() && !loading {
        body = body.child(empty_state(phoenix_i18n::t!("search.no_results"), false));
    } else {
        let query = req.content.clone().unwrap_or_default();
        let hl = Highlighter::new(&query, false);
        let mut i = 0;
        while i < page.messages.len() {
            let ch = page.messages[i].channel;
            let mut group = div().mb(z(24.)).flex().flex_col().child(channel_group_header(app, ch, &hl));
            while i < page.messages.len() && page.messages[i].channel == ch {
                group = group.child(result_card(app, i, &page.messages[i], &query, cx));
                i += 1;
            }
            body = body.child(group);
        }
    }
    let pages = total.div_ceil(PAGE).max(1);
    let cur = req.offset / PAGE + 1;
    let pager = (pages > 1).then(|| pager(cur, pages, cx));
    let mut panel = div()
        .id("search-popout")
        .absolute()
        .top(z(layout::TITLE_BAR_H + layout::HEADER_H))
        .right_0()
        .bottom_0()
        .w(results_width())
        .bg(tk(idx::BACKGROUND_BASE_LOWEST))
        .border_l_1()
        .border_color(tk(idx::APP_FRAME_BORDER))
        .tag(|| "search-results".into())
        .occlude()
        .on_mouse_down(gpui::MouseButton::Left, cx.listener(|_, _, _, cx| {
            close_sort_menu(cx);
            close_dm_menu(cx);
        }))
        .flex()
        .flex_col()
        .child(header)
        .child(
            div()
                .relative()
                .flex_1()
                .min_h_0()
                .flex()
                .flex_col()
                .child(div().id("search-scroll").flex_1().min_h_0().overflow_y_scroll().track_scroll(&results_scroll).node("list", || "search-results-list".into()).child(body))
                .children(phoenix_ui_kit::scrollbar::thin_scrollbar_div(&results_scroll)),
        )
        .children(pager);
    if sort_menu {
        panel = panel.child(sort_popover(
            req.sort,
            std::rc::Rc::new(|a: &mut H, o: SortOrder, _: &mut Window, cx: &mut Context<H>| {
                close_sort_menu(cx);
                rerun(
                    a,
                    |r| {
                        r.sort = o;
                        r.offset = 0
                    },
                    cx,
                )
            }),
            cx,
        ));
    }
    if dm_menu && dm_scope {
        panel = panel.child(dm_popover(req.all_dms, on_dm_scope, cx));
    }
    let modal = app.search_filters_modal(window, cx);
    div().absolute().top_0().left_0().right_0().bottom_0().child(live_bar(&input, false, cx)).child(panel).children(modal).into_any_element()
}

pub fn grouped_results<H: AppHost>(app: &H, messages: &[Message], cx: &mut Context<H>) -> gpui::Div {
    let hl = Highlighter::new("", false);
    let mut out = div().flex().flex_col();
    let mut i = 0;
    while i < messages.len() {
        let ch = messages[i].channel;
        let mut group = div().mb(z(24.)).flex().flex_col().child(channel_group_header(app, ch, &hl));
        while i < messages.len() && messages[i].channel == ch {
            group = group.child(result_card(app, i, &messages[i], "", cx));
            i += 1;
        }
        out = out.child(group);
    }
    out
}

fn channel_group_header<H: AppHost>(app: &H, ch: Id, hl: &Highlighter) -> gpui::Div {
    let channel = app.find_channel(ch);
    let private = channel.is_some_and(|c| c.guild.is_none());
    let name: SharedString = match channel {
        Some(_) if private => app.dm_label(ch),
        Some(c) => c.name.clone(),
        None => phoenix_i18n::t!("common.unknown_lower"),
    };
    let glyph = match channel {
        Some(_) if private => phoenix_theme::icons::path("search/at"),
        Some(c) => app.channel_kind_svg(c.kind),
        None => phoenix_ui_kit::icon::Icon::Hash.path(),
    };
    let parent = channel.and_then(|c| c.parent).and_then(|p| app.channel(p)).map(|p| p.name.clone());
    div()
        .h(z(22.))
        .mb(z(8.))
        .flex()
        .items_center()
        .node("heading", move || format!("search-result-channel-{}", ch.0))
        .child(div().w(z(20.)).flex_none().pr(z(4.)).child(gpui::svg().path(glyph).size(z(16.)).text_color(tk(idx::TEXT_STRONG))))
        .child(div().flex_1().min_w_0().truncate().text_size(z(16.)).line_height(z(20.)).font_weight(FontWeight::MEDIUM).text_color(tk(idx::TEXT_STRONG)).child(header_name(name, hl)))
        .when_some(parent, |d, p| {
            d.child(
                div()
                    .max_w(z(190.))
                    .min_w_0()
                    .flex()
                    .items_center()
                    .child(named("folder", 14., tk(idx::TEXT_DEFAULT)).ml(z(4.)).mr(z(4.)))
                    .child(div().min_w_0().truncate().text_size(z(12.)).line_height(z(16.)).font_weight(FontWeight::MEDIUM).text_color(tk(idx::TEXT_DEFAULT)).child(p)),
            )
        })
}

fn pager<H: AppHost>(cur: u32, pages: u32, cx: &mut Context<H>) -> gpui::Div {
    pager_with(cur, pages, std::rc::Rc::new(go_page::<H>), cx)
}

fn go_page<H: AppHost>(app: &mut H, p: u32, cx: &mut Context<H>) {
    phoenix_ui_kit::scrollbar::handle("search-results").set_offset(gpui::point(gpui::px(0.), gpui::px(0.)));
    rerun(app, |r| r.offset = p.saturating_sub(1) * PAGE, cx);
}

#[cfg(test)]
mod excerpt_tests {
    use super::excerpt;

    #[test]
    fn long_spoiler_keeps_its_closing_marks() {
        let long = format!("||{}||", "a".repeat(500));
        assert_eq!(excerpt(&long), long);
        assert_eq!(excerpt(&"b".repeat(500)).len(), 400);
    }
}
