use gpui::{AnyElement, App, Context, Div, Entity, FontWeight, IntoElement, ParentElement, SharedString, Styled, div, prelude::*};
use phoenix_host::AppHost;
use crate::icons::ChatIcon;
use phoenix_backend::{backend::Backend as _, role_gradient::RoleGradient};
use phoenix_model::{Id, Message, MessageKind, ThreadRef, User};
use phoenix_text::richtext::RenderedMessage;
use phoenix_theme::{Palette, c, generated::idx, tok, z};
use phoenix_ui_kit::bidi;

use crate::system::{
    ASSET_CALL, ASSET_CALL_MISSED, ASSET_JOIN, ASSET_LEAVE, AUTOMOD_AVATAR, AUTOMOD_TYPES, CallState, FALLBACK_TYPES, Generic, INTEGRATIONS_ARTICLE,
    SUPPRESS_JOIN_NOTIFICATION_REPLIES, Seg, SysCtx, SysIcon, SysLink, call_state, generic_in, humanize_text, is_system, join_text, poll_field,
    split_punct, split_words, truncate_question, wave_sticker,
};

#[derive(Clone, Copy, Debug)]
pub struct LinkTarget {
    pub channel: Id,
    pub author: Id,
    pub ref_guild: Option<Id>,
    pub ref_channel: Option<Id>,
}

pub type ClickHandler = Box<dyn Fn(&gpui::ClickEvent, &mut gpui::Window, &mut App) + 'static>;

pub trait SysHost: AppHost {
    fn sys_author(&self, entity: &Entity<Self>, msg: &Message) -> AnyElement;
    fn sys_link(&mut self, link: SysLink, target: LinkTarget, cx: &mut Context<Self>);
    fn sys_bot_tag(verified: bool, label: SharedString) -> Div;
    fn sys_user_click(entity: &Entity<Self>, user: Id, channel: Id) -> ClickHandler;
    fn sys_name_text(&self, name: SharedString, user: Option<&User>, gradient: Option<RoleGradient>) -> AnyElement;
    fn sys_ctx<'a>(&'a self, msg: &'a Message) -> SysCtx<'a>;
    fn sys_call_active(&self, msg: &Message) -> bool;
    fn sys_thread(&self, msg: &Message) -> Option<ThreadRef>;
    fn sys_thread_chip(&self, entity: &Entity<Self>, thread: &ThreadRef) -> AnyElement;
    fn sys_thread_spine(top: f32) -> Div;
    fn sys_open_thread(&mut self, thread: ThreadRef, window: &mut gpui::Window, cx: &mut Context<Self>);
    fn sys_threads_popout(&mut self, cx: &mut Context<Self>);
    fn sys_jump(&mut self, channel: Id, msg: Id, cx: &mut Context<Self>);
    fn sys_toggle_pins(&mut self, cx: &mut Context<Self>);
    fn sys_join_call(&mut self, channel: Id, cx: &mut Context<Self>);
    fn sys_automod_card(&self, entity: &Entity<Self>, msg: &Message, r: &RenderedMessage) -> AnyElement;
    fn sys_send_blocked(&self, channel: Id) -> bool;
}

pub fn author_name<H: AppHost>(app: &H, msg: &Message) -> SharedString {
    msg.author_nick
        .clone()
        .or_else(|| app.member_nick(msg.author))
        .or_else(|| app.user(msg.author).map(|u| u.display_name.clone()))
        .unwrap_or_else(|| phoenix_i18n::t!("sys.someone"))
}

pub fn icon_el(glyph: SysIcon) -> AnyElement {
    match glyph {
        SysIcon::Named(name, size, tint) => div()
            .absolute()
            .left(z(44. - size / 2.))
            .top(z(15. - size / 2.))
            .child(
                gpui::svg()
                    .path(phoenix_theme::icons::path(name))
                    .size(z(size))
                    .text_color(tint.map_or_else(|| c(Palette::TEXT_MUTED), |t| c(tok(t)))),
            )
            .into_any_element(),
        SysIcon::Asset(url) => div().absolute().left(z(36.)).top(z(7.)).child(gpui::img(SharedString::new_static(url)).size(z(16.))).into_any_element(),
        SysIcon::Glyph(icon, color) => div().absolute().left(z(36.)).top(z(7.)).child(crate::icons::icon(icon, 16., c(color))).into_any_element(),
        SysIcon::Live => div()
            .absolute()
            .left(z(8.))
            .top(z(2.))
            .w(z(72.))
            .h(z(22.))
            .flex()
            .items_center()
            .justify_center()
            .child(
                div()
                    .flex_none()
                    .h(z(16.))
                    .px(z(8.))
                    .rounded_full()
                    .bg(c(tok(idx::BADGE_NOTIFICATION_BACKGROUND)))
                    .flex()
                    .items_center()
                    .text_size(z(12.))
                    .line_height(z(16.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(c(tok(idx::BADGE_NOTIFICATION_TEXT)))
                    .child(phoenix_i18n::t!("voice.live").to_uppercase()),
            )
            .into_any_element(),
    }
}

pub fn generic_line<H: SysHost>(app: &H, entity: &Entity<H>, msg: &Message, r: &RenderedMessage, g: Generic) -> AnyElement {
    let text_color = if g.strong_text { c(tok(idx::TEXT_STRONG)) } else { c(Palette::TEXT_MUTED) };
    let target = LinkTarget {
        channel: msg.channel,
        author: msg.author,
        ref_guild: msg.sys.as_ref().and_then(|d| d.ref_guild),
        ref_channel: msg.sys.as_ref().and_then(|d| d.ref_channel),
    };
    let rtl_text = phoenix_i18n::is_rtl() && g.segs.iter().any(|s| matches!(s, Seg::Text(t) if bidi::has_rtl(t)));
    let words = |t: &str| if rtl_text { split_words(t).into_iter().flat_map(split_punct).collect() } else { split_words(t) };
    let mut children: Vec<(String, AnyElement)> = Vec::new();
    for seg in g.segs {
        match seg {
            Seg::Text(t) => children.extend(words(&t).into_iter().map(|w| (w.clone(), div().child(w).into_any_element()))),
            Seg::Strong(t) => children.extend(words(&t).into_iter().map(|w| (w.clone(), div().font_weight(FontWeight::SEMIBOLD).child(w).into_any_element()))),
            Seg::Name(t) => children.extend(
                split_words(&t).into_iter().map(|w| (w.clone(), div().font_weight(FontWeight::MEDIUM).text_color(c(tok(idx::TEXT_STRONG))).child(w).into_any_element())),
            ),
            Seg::Author => children.push((author_name(app, msg).to_string(), app.sys_author(entity, msg))),
            Seg::Link(i, label) => {
                let text = label.to_string();
                let kind = g.links.get(i).copied();
                let color = if matches!(kind, Some(SysLink::EditGroup | SysLink::Learn)) { idx::TEXT_LINK } else { idx::INTERACTIVE_TEXT_ACTIVE };
                let e = entity.clone();
                let el = phoenix_ui_kit::a11y::named(div().id(("sys-link", msg.id.0.wrapping_mul(8).wrapping_add(i as u64))), gpui::Role::Link, || text.clone().into())
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(c(tok(color)))
                    .cursor_pointer()
                    .hover(|s| s.underline())
                    .child(label)
                    .on_click(move |_, _, cx: &mut App| match kind {
                        Some(SysLink::HelpCenter) => {
                            cx.open_url(&format!("https://support.discord.com/hc/{}/articles/{INTEGRATIONS_ARTICLE}", phoenix_i18n::locale().to_lowercase()));
                        }
                        Some(SysLink::Followed | SysLink::Learn | SysLink::Inert) | None => {}
                        Some(link) => e.update(cx, |a, cx| a.sys_link(link, target, cx)),
                    });
                children.push((text, el.into_any_element()));
            }
        }
    }
    let children = rtl_pieces(children);
    let rtl = children.1;
    div()
        .id(("sysmsg", msg.id.0))
        .relative()
        .pl(z(80.))
        .pr(z(48.))
        .py(z(2.))
        .mt(z(if r.group_start { 17. } else { 0. }))
        .min_h(z(22.))
        .flex()
        .flex_wrap()
        .items_center()
        .text_size(z(16.))
        .line_height(z(22.))
        .text_color(text_color)
        .when(rtl, |d| d.flex_row_reverse())
        .child(icon_el(g.icon))
        .children(children.0)
        .child(div().when(rtl, |d| d.mr(z(6.))).when(!rtl, |d| d.ml(z(6.))).text_size(z(12.)).text_color(c(Palette::TEXT_MUTED)).child(r.time_full.clone()))
        .into_any_element()
}

fn rtl_pieces(items: Vec<(String, AnyElement)>) -> (Vec<AnyElement>, bool) {
    let text: String = items.iter().map(|(t, _)| t.as_str()).collect();
    if !phoenix_i18n::is_rtl() || !bidi::has_rtl(&text) {
        return (items.into_iter().map(|(_, e)| e).collect(), false);
    }
    let mut at = 0;
    let mut ranges = Vec::with_capacity(items.len());
    let mut els = Vec::with_capacity(items.len());
    for (t, e) in items {
        ranges.push(at..at + t.len());
        at += t.len();
        els.push(e);
    }
    let levels = bidi::item_levels(&text, &ranges, &[], true);
    let base = || div().flex_wrap().items_center();
    (bidi::nest(levels.into_iter().zip(els).collect(), 1, &base), true)
}

pub fn automod_line<H: SysHost>(app: &H, entity: &Entity<H>, msg: &Message, r: &RenderedMessage, g: Generic) -> AnyElement {
    let mut children: Vec<AnyElement> = Vec::new();
    for seg in g.segs {
        match seg {
            Seg::Author => children.push(app.sys_author(entity, msg)),
            Seg::Text(t) | Seg::Strong(t) | Seg::Name(t) | Seg::Link(_, t) => children.extend(split_words(&t).into_iter().map(|w| div().child(w).into_any_element())),
        }
    }
    let header = div()
        .flex()
        .items_center()
        .h(z(22.))
        .child(div().mr(z(4.)).font_weight(FontWeight::SEMIBOLD).text_color(c(tok(idx::TEXT_BRAND))).child(phoenix_i18n::t!("sys.automod")))
        .child(H::sys_bot_tag(true, phoenix_i18n::t!("sys.official")).ml_0().mr(z(2.)).mt(z(2.)))
        .child(div().ml(z(4.)).text_size(z(12.)).text_color(c(Palette::TEXT_MUTED)).child(r.time_full.clone()));
    div()
        .id(("sysmsg", msg.id.0))
        .relative()
        .pl(z(80.))
        .pr(z(48.))
        .py(z(2.))
        .mt(z(if r.group_start { 17. } else { 0. }))
        .min_h(z(44.))
        .flex()
        .flex_col()
        .text_size(z(16.))
        .line_height(z(22.))
        .child(div().absolute().left(z(24.)).top(z(2.)).child(gpui::img(SharedString::new_static(AUTOMOD_AVATAR)).size(z(40.)).rounded_full()))
        .child(header)
        .child(div().flex().flex_wrap().items_center().line_height(z(24.)).text_color(c(tok(idx::TEXT_DEFAULT))).children(children))
        .into_any_element()
}
pub fn nitro_notification(msg: &Message, r: &RenderedMessage) -> AnyElement {
    let pink = c(tok(idx::PREMIUM_NITRO_PINK_LIGHT));
    let grad = gpui::linear_gradient(
        90.,
        gpui::linear_color_stop(c(tok(idx::PREMIUM_TIER_2_PURPLE_FOR_GRADIENTS)), 0.),
        gpui::linear_color_stop(c(tok(idx::PREMIUM_TIER_2_PINK_FOR_GRADIENTS)), 1.),
    );
    let button = div()
        .id(("nitro-notif", msg.id.0))
        .flex()
        .items_center()
        .h(z(32.))
        .px(z(16.))
        .gap(z(4.))
        .rounded(z(8.))
        .bg(grad)
        .cursor_pointer()
        .whitespace_nowrap()
        .text_size(z(14.))
        .line_height(z(16.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(gpui::white())
        .child(gpui::svg().path(phoenix_theme::icons::path("nitro")).flex_none().size(z(16.)).text_color(gpui::white()))
        .child(phoenix_i18n::t!("sys.get_nitro"));
    div()
        .id(("sysmsg", msg.id.0))
        .relative()
        .pl(z(80.))
        .pr(z(48.))
        .py(z(2.))
        .mt(z(if r.group_start { 17. } else { 0. }))
        .child(div().absolute().left(z(36.)).top(z(14.)).child(gpui::svg().path(phoenix_theme::icons::path("bell")).size(z(16.)).text_color(pink)))
        .child(
            div().pt(z(12.)).flex().child(
                div()
                    .flex_1()
                    .flex()
                    .p(z(16.))
                    .rounded(z(8.))
                    .bg(c(tok(idx::BACKGROUND_MOD_NORMAL)))
                    .text_color(c(tok(idx::TEXT_STRONG)))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(div().text_size(z(14.)).line_height(z(18.)).font_weight(FontWeight::MEDIUM).child(msg.content.clone()))
                            .child(
                                div()
                                    .mt(z(2.))
                                    .flex()
                                    .items_center()
                                    .child(gpui::svg().path(phoenix_theme::icons::path("nitro")).flex_none().size(z(16.)).text_color(pink))
                                    .child(div().ml(z(4.)).text_size(z(12.)).line_height(z(16.)).font_weight(FontWeight::MEDIUM).text_color(pink).child(phoenix_i18n::t!("sys.nitro_powered"))),
                            ),
                    )
                    .child(div().flex_none().ml(z(24.)).pt(z(2.)).child(button)),
            ),
        )
        .into_any_element()
}


pub fn with_divider(r: &RenderedMessage, line: AnyElement) -> AnyElement {
    match r.day_divider.clone() {
        Some(label) => div().child(crate::row::day_divider(label)).child(line).into_any_element(),
        None => line,
    }
}

pub fn hidden<H: SysHost>(app: &H, msg: &Message) -> bool {
    msg.kind == MessageKind::OtherSystem
        && !matches!(msg.type_id, 24 | 48)
        && (msg.content.is_empty() || !FALLBACK_TYPES.contains(&msg.type_id))
        && generic_in(phoenix_i18n::locale(), &app.sys_ctx(msg)).is_none()
}

pub fn render<H: SysHost>(app: &H, entity: &Entity<H>, msg: &Message, r: &RenderedMessage) -> Option<AnyElement> {
    if !is_system(msg.kind) {
        return None;
    }
    if let MessageKind::PollResult(poll) = msg.kind {
        let line = poll_result(app, entity, msg, r, poll);
        return Some(with_divider(r, line));
    }
    if msg.type_id == 24 {
        let card = app.sys_automod_card(entity, msg, r);
        return Some(with_divider(r, card));
    }
    if msg.type_id == 48 {
        return Some(with_divider(r, nitro_notification(msg, r)));
    }
    if let Some(g) = generic_in(phoenix_i18n::locale(), &app.sys_ctx(msg)) {
        let line = if AUTOMOD_TYPES.contains(&msg.type_id) { automod_line(app, entity, msg, r, g) } else { generic_line(app, entity, msg, r, g) };
        return Some(with_divider(r, line));
    }
    if msg.kind == MessageKind::OtherSystem && (msg.content.is_empty() || !FALLBACK_TYPES.contains(&msg.type_id)) {
        return Some(match r.day_divider.clone() {
            Some(label) => crate::row::day_divider(label).into_any_element(),
            None => div().into_any_element(),
        });
    }
    let target = |t: Option<Id>| t.filter(|t| *t != msg.author);
    let other: Option<(Id, SharedString, SharedString)> = match msg.kind {
        MessageKind::RecipientAdd(t) | MessageKind::RecipientRemove(t) => target(t).map(|t| {
            let n = app.user(t).map(|u| u.display_name.clone()).unwrap_or_else(|| phoenix_i18n::t!("sys.someone"));
            let tail = if matches!(msg.kind, MessageKind::RecipientAdd(_)) { "sys.recipient_add_tail" } else { "sys.recipient_kick_tail" };
            (t, n, phoenix_i18n::t(tail, &[]))
        }),
        _ => None,
    };
    let call = (msg.kind == MessageKind::Call).then(|| {
        let active = app.sys_call_active(msg);
        call_state(msg.call.as_ref(), active, app.me().id, app.voice_channel() == Some(msg.channel))
    });
    let (icon, color, before, after): (ChatIcon, u32, SharedString, SharedString) = match msg.kind {
        MessageKind::Join => {
            let (b, a) = join_text(msg.id.0);
            (ChatIcon::Join, Palette::GREEN, b, a)
        }
        MessageKind::Pin => (ChatIcon::Join, Palette::INTERACTIVE, "".into(), phoenix_i18n::t!("sys.pin_lead")),
        MessageKind::ThreadCreated => (
            ChatIcon::Thread,
            Palette::INTERACTIVE,
            "".into(),
            phoenix_i18n::t!("sys.thread_prefix"),
        ),
        MessageKind::RecipientAdd(t) => match target(t) {
            Some(_) => (ChatIcon::Join, Palette::GREEN, "".into(), phoenix_i18n::t!("sys.recipient_add_named")),
            None => (ChatIcon::Join, Palette::GREEN, "".into(), phoenix_i18n::t!("sys.recipient_add")),
        },
        MessageKind::RecipientRemove(t) => match target(t) {
            Some(_) => (ChatIcon::Join, Palette::RED, "".into(), phoenix_i18n::t!("sys.recipient_kick_named")),
            None => (ChatIcon::Join, Palette::RED, "".into(), phoenix_i18n::t!("sys.recipient_remove")),
        },
        MessageKind::Call => {
            let dur = msg.call.as_ref().and_then(|c| c.duration_ms).map(humanize_text);
            match (call, dur) {
                (Some(CallState::Missed), Some(d)) => (ChatIcon::Join, Palette::GREEN, phoenix_i18n::t!("sys.call_missed_lead"), phoenix_i18n::t!("sys.call_missed_lasted", d = d)),
                (Some(CallState::Missed), None) => (ChatIcon::Join, Palette::GREEN, phoenix_i18n::t!("sys.call_missed_lead"), ".".into()),
                (_, Some(d)) => (ChatIcon::Join, Palette::GREEN, "".into(), phoenix_i18n::t!("sys.call_lasted", d = d)),
                (_, None) => (ChatIcon::Join, Palette::GREEN, "".into(), phoenix_i18n::t!("sys.call")),
            }
        }
        _ => (
            ChatIcon::More,
            Palette::INTERACTIVE,
            "".into(),
            if msg.content.is_empty() { "".into() } else { format!(": {}", msg.content).into() },
        ),
    };
    let glyph = match msg.kind {
        MessageKind::Pin => SysIcon::Named("pin", 18., None),
        MessageKind::Join | MessageKind::RecipientAdd(_) => SysIcon::Asset(ASSET_JOIN),
        MessageKind::RecipientRemove(_) => SysIcon::Asset(ASSET_LEAVE),
        MessageKind::Call if call == Some(CallState::Missed) => SysIcon::Asset(ASSET_CALL_MISSED),
        MessageKind::Call => SysIcon::Asset(ASSET_CALL),
        _ => SysIcon::Glyph(icon, color),
    };
    let joinable = call == Some(CallState::Joinable);
    let thread = if msg.kind == MessageKind::ThreadCreated {
        msg.thread.clone().or_else(|| app.sys_thread(msg))
    } else {
        None
    };
    let line = div()
        .id(("sysmsg", msg.id.0))
        .relative()
        .pl(z(80.))
        .pr(z(48.))
        .py(z(2.))
        .mt(z(if r.group_start { 17. } else { 0. }))
        .min_h(z(22.))
        .flex()
        .flex_wrap()
        .items_center()
        .text_size(z(16.))
        .line_height(z(22.))
        .text_color(c(Palette::TEXT_MUTED))
        .child(icon_el(glyph))
        .children(flow(before))
        .child(app.sys_author(entity, msg))
        .children(flow(after))
        .when_some(thread.clone(), |d, t| {
            let (e1, e2) = (entity.clone(), entity.clone());
            let link = |id: (&'static str, u64), text: SharedString| {
                phoenix_ui_kit::a11y::named(div().id(id), gpui::Role::Link, || text.clone())
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(c(tok(idx::INTERACTIVE_TEXT_ACTIVE)))
                    .cursor_pointer()
                    .hover(|s| s.underline())
                    .child(text)
            };
            let t2 = t.clone();
            d.child(link(("sys-thread-name", msg.id.0), t.name.clone()).on_click(move |_, w, cx| {
                let t = t2.clone();
                e1.update(cx, |a, cx| a.sys_open_thread(t, w, cx));
            }))
            .children(flow(phoenix_i18n::t!("sys.thread_see_all")))
            .child(link(("sys-thread-all", msg.id.0), phoenix_i18n::t!("sys.thread_all_link")).on_click(move |_, _, cx| {
                e2.update(cx, |a, cx| a.sys_threads_popout(cx));
            }))
            .child(".")
        })
        .when(thread.is_none() && msg.kind == MessageKind::ThreadCreated && !msg.content.is_empty(), |d| {
            let e2 = entity.clone();
            let active = c(tok(idx::INTERACTIVE_TEXT_ACTIVE));
            d.child(div().font_weight(FontWeight::MEDIUM).text_color(active).child(msg.content.clone()))
                .children(flow(phoenix_i18n::t!("sys.thread_see_all")))
                .child(
                    phoenix_ui_kit::a11y::named(div().id(("sys-thread-all", msg.id.0)), gpui::Role::Link, || phoenix_i18n::t!("sys.thread_all_link"))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(active)
                        .cursor_pointer()
                        .hover(|s| s.underline())
                        .child(phoenix_i18n::t!("sys.thread_all_link"))
                        .on_click(move |_, _, cx| {
                            e2.update(cx, |a, cx| a.sys_threads_popout(cx));
                        }),
                )
                .child(".")
        })
        .when(msg.kind == MessageKind::Pin, |d| {
            let (e1, e2) = (entity.clone(), entity.clone());
            let (ch, pinned) = (msg.channel, msg.reply_to);
            let link = |id: (&'static str, u64), text: SharedString| {
                phoenix_ui_kit::a11y::named(div().id(id), gpui::Role::Link, || text.clone())
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(c(tok(idx::TEXT_STRONG)))
                    .cursor_pointer()
                    .hover(|s| s.underline())
                    .child(text)
            };
            d.child(link(("sys-pin-msg", msg.id.0), phoenix_i18n::t!("sys.pin_link")).on_click(move |_, _, cx| {
                if let Some(id) = pinned {
                    e1.update(cx, |a, cx| a.sys_jump(ch, id, cx));
                }
            }))
            .children(flow(phoenix_i18n::t!("sys.pin_tail")))
            .child(link(("sys-pin-all", msg.id.0), phoenix_i18n::t!("sys.pin_all")).on_click(move |_, _, cx| {
                e2.update(cx, |a, cx| a.sys_toggle_pins(cx));
            }))
            .child(".")
        })
        .when_some(other, |d, (uid, n, tail)| {
            d.child(
                phoenix_ui_kit::a11y::named(div().id(("sys-target", msg.id.0)), gpui::Role::Button, || n.clone())
                    .on_click(H::sys_user_click(entity, uid, msg.channel))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(c(Palette::TEXT_HEADER))
                    .cursor_pointer()
                    .hover(|s| s.underline())
                    .child(n),
            )
            .children(flow(tail))
        })
        .when(joinable, |d| {
            let e = entity.clone();
            let ch = msg.channel;
            d.child(div().ml(z(3.)).child("\u{2014}")).child(
                phoenix_ui_kit::a11y::named(div().id(("sys-join-call", msg.id.0)), gpui::Role::Button, || phoenix_i18n::t!("sys.call_join"))
                    .ml(z(3.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(c(tok(idx::TEXT_LINK)))
                    .cursor_pointer()
                    .hover(|s| s.underline())
                    .child(phoenix_i18n::t!("sys.call_join"))
                    .on_click(move |_, _, cx| {
                        e.update(cx, |a, cx| a.sys_join_call(ch, cx));
                    }),
            )
        })
        .child(
            div()
                .ml(z(6.))
                .text_size(z(12.))
                .text_color(c(Palette::TEXT_MUTED))
                .child(r.time_full.clone()),
        );
    let cta = if msg.kind == MessageKind::Join { welcome_cta(app, entity, msg) } else { None };
    let line: AnyElement = match (cta, thread) {
        (Some(b), _) => div().child(line).child(b).into_any_element(),
        (None, Some(t)) => div()
            .relative()
            .child(line)
            .child(div().pl(z(80.)).pr(z(30.)).pb(z(2.)).flex().child(app.sys_thread_chip(entity, &t)))
            .child(H::sys_thread_spine(28. + if r.group_start { 17. } else { 0. }))
            .into_any_element(),
        (None, None) => line.into_any_element(),
    };
    Some(match r.day_divider.clone() {
        Some(label) => div().child(crate::row::day_divider(label)).child(line).into_any_element(),
        None => line,
    })
}

fn welcome_cta<H: SysHost>(app: &H, entity: &Entity<H>, msg: &Message) -> Option<AnyElement> {
    let bot = app.user(msg.author).is_some_and(|u| u.bot);
    let blocked = app.sys_send_blocked(msg.channel);
    let guild = app.channel(msg.channel).and_then(|c| c.guild)?;
    let suppressed = app.guild(guild).is_none_or(|g| g.system_channel_flags & SUPPRESS_JOIN_NOTIFICATION_REPLIES != 0);
    if bot || blocked || suppressed {
        return None;
    }
    let (sticker, apng) = wave_sticker(app.me().id.0, msg.id.0);
    let label = phoenix_i18n::t!("sys.wave");
    let icon = if apng {
        gpui::img(SharedString::from(format!("https://media.discordapp.net/stickers/{sticker}.png?size=40")))
    } else {
        phoenix_media::lottie::image(phoenix_media::lottie::url(sticker), 40, true)
    };
    let button = phoenix_ui_kit::controls::button(("wave-cta", msg.id.0), SharedString::default(), phoenix_ui_kit::controls::BtnKind::Secondary)
        .h(z(32.))
        .px(z(12.))
        .text_size(z(14.))
        .gap(z(4.))
        .child(icon.flex_none().size(z(20.)))
        .child(label);
    let button = phoenix_ui_kit::a11y::named(button, gpui::Role::Button, || phoenix_i18n::t!("sys.wave"));
    let (e, channel, target) = (entity.clone(), msg.channel, msg.id);
    Some(
        div()
            .flex()
            .pl(z(80.))
            .pt(z(4.))
            .mb(z(2.))
            .child(button.on_click(move |_, _, cx| {
                e.update(cx, |a, cx| phoenix_pickers_ui::frame::detach(a.backend().greet(channel, Some(guild), target, Id(sticker)), cx));
            }))
            .into_any_element(),
    )
}

fn poll_result<H: SysHost>(app: &H, entity: &Entity<H>, msg: &Message, r: &RenderedMessage, poll: Option<Id>) -> AnyElement {
    let tk = |i: usize| c(tok(i));
    let name: SharedString = msg
        .author_nick
        .clone()
        .or_else(|| app.member_nick(msg.author))
        .or_else(|| app.user(msg.author).map(|u| u.display_name.clone()))
        .unwrap_or_else(|| phoenix_i18n::t!("sys.someone"));
    let (name_color, name_gradient) = app.author_role_style(msg.author);
    let name_color = name_color.map(c).unwrap_or_else(|| tk(idx::INTERACTIVE_TEXT_ACTIVE));
    let question = truncate_question(poll_field(msg, "poll_question_text").unwrap_or(""));
    let votes: u32 = poll_field(msg, "victor_answer_votes").and_then(|v| v.parse().ok()).unwrap_or(0);
    let total: u32 = poll_field(msg, "total_votes").and_then(|v| v.parse().ok()).unwrap_or(0);
    let victor = poll_field(msg, "victor_answer_text").map(str::to_string);
    let emoji = poll_field(msg, "victor_answer_emoji_name").map(str::to_string);
    let emoji_id = poll_field(msg, "victor_answer_emoji_id").map(str::to_string);
    let (ch, e1, e2) = (msg.channel, entity.clone(), entity.clone());
    let link = |id: (&'static str, u64), text: SharedString, color: gpui::Hsla| {
        div().id(id).font_weight(FontWeight::MEDIUM).text_color(color).cursor_pointer().hover(|s| s.underline()).child(text)
    };
    let line = div()
        .id(("sysmsg", msg.id.0))
        .relative()
        .pl(z(80.))
        .pr(z(48.))
        .py(z(2.))
        .min_h(z(22.))
        .flex()
        .flex_wrap()
        .items_center()
        .text_size(z(16.))
        .line_height(z(22.))
        .text_color(c(Palette::TEXT_MUTED))
        .child(
            div().absolute().left(z(36.)).top(z(7.)).child(gpui::svg().path(phoenix_theme::icons::path("attach/poll")).size(z(16.)).text_color(tk(idx::INTERACTIVE_ICON_DEFAULT))),
        )
        .children({
            let q = link(("sys-poll-q", msg.id.0), question.into(), tk(idx::INTERACTIVE_TEXT_ACTIVE))
                .on_click(move |_, _, cx| {
                    if let Some(p) = poll {
                        e1.update(cx, |a, cx| a.sys_jump(ch, p, cx));
                    }
                })
                .into_any_element();
            let author_user = app.user(msg.author);
            let author = phoenix_text::fonts::styled_name(
                phoenix_ui_kit::a11y::named(div().id(("sys-poll-author", msg.id.0)), gpui::Role::Button, || name.clone()).font_weight(FontWeight::MEDIUM).text_color(name_color).cursor_pointer().hover(|s| s.underline()),
                author_user,
                false,
            )
            .on_click(H::sys_user_click(entity, msg.author, msg.channel))
            .child(app.sys_name_text(name, author_user, name_gradient))
            .into_any_element();
            let t = |k: &str| phoenix_i18n::t(k, &[]).into_any_element();
            if phoenix_i18n::locale() == "en" {
                vec![author, t("sys.poll_closed_b"), q, t("sys.poll_closed_c")]
            } else {
                vec![t("sys.poll_closed_a"), q, t("sys.poll_closed_b"), author, t("sys.poll_closed_c")]
            }
        })
        .child(div().ml(z(6.)).text_size(z(12.)).text_color(c(Palette::TEXT_MUTED)).child(r.time_full.clone()));
    let pct = if total == 0 { 0 } else { (votes as f64 * 100. / total as f64).round() as u32 };
    let emoji_el = emoji.map(|n| {
        let src: SharedString = match emoji_id {
            Some(id) => format!("https://cdn.discordapp.com/emojis/{id}.webp?size=48").into(),
            None => phoenix_text::emoji::twemoji_url(&n).unwrap_or_default(),
        };
        div()
            .size(z(40.))
            .flex_none()
            .rounded(z(8.))
            .bg(tk(idx::BACKGROUND_MOD_SUBTLE))
            .flex()
            .items_center()
            .justify_center()
            .child(gpui::img(src).size(z(22.)))
    });
    let has_image = emoji_el.is_some();
    let description = if victor.is_some() && votes > 0 {
        div()
            .flex()
            .flex_col()
            .gap(z(2.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(z(4.))
                    .child(
                        div()
                            .min_w_0()
                            .overflow_hidden()
                            .text_ellipsis()
                            .whitespace_nowrap()
                            .text_size(z(14.))
                            .line_height(z(18.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(tk(idx::TEXT_DEFAULT))
                            .child(victor.unwrap_or_default()),
                    )
                    .child(phoenix_ui_kit::message_controls::voted_check(16. * phoenix_theme::zoom(), true, true)),
            )
            .child(div().text_size(z(12.)).line_height(z(16.)).font_weight(FontWeight::MEDIUM).text_color(tk(idx::TEXT_MUTED)).child(phoenix_i18n::t!("sys.poll_winner", pct = pct)))
    } else {
        div().text_size(z(14.)).line_height(z(18.)).font_weight(FontWeight::SEMIBOLD).text_color(tk(idx::TEXT_DEFAULT)).child(phoenix_i18n::t!("sys.poll_no_winner"))
    };
    let card = div()
        .ml(z(80.))
        .mt(z(8.))
        .mb(z(2.))
        .w_full()
        .max_w(z(376. + (if has_image { 24. } else { 32. }) + 2.))
        .py(z(8.))
        .pl(z(if has_image { 8. } else { 16. }))
        .pr(z(16.))
        .rounded(z(8.))
        .bg(tk(idx::BACKGROUND_SURFACE_HIGH))
        .border_1()
        .border_color(tk(idx::BORDER_SUBTLE))
        .flex()
        .items_center()
        .gap(z(8.))
        .children(emoji_el)
        .child(div().flex_1().min_w_0().overflow_hidden().child(description))
        .child(phoenix_ui_kit::controls::button_sm(("sys-poll-view", msg.id.0), phoenix_i18n::t!("sys.poll_view"), phoenix_ui_kit::controls::BtnKind::Secondary).on_click(move |_, _, cx| {
            if let Some(p) = poll {
                e2.update(cx, |a, cx| a.sys_jump(ch, p, cx));
            }
        }));
    let mentioned = msg.author == app.me().id;
    let (bg, hover) = if mentioned {
        (Some(idx::MESSAGE_MENTIONED_BACKGROUND_DEFAULT), idx::MESSAGE_MENTIONED_BACKGROUND_HOVER)
    } else {
        (None, idx::MESSAGE_BACKGROUND_HOVER)
    };
    div()
        .id(("sysmsg-poll", msg.id.0))
        .relative()
        .mt(z(if r.group_start { 17. } else { 0. }))
        .py(z(2.))
        .flex()
        .flex_col()
        .when_some(bg, |d, b| d.bg(tk(b)))
        .hover(move |s| s.bg(tk(hover)))
        .when(mentioned, |d| d.child(div().absolute().left_0().top_0().bottom_0().w(z(2.)).bg(tk(idx::ICON_FEEDBACK_WARNING))))
        .child(line)
        .child(div().flex().pr(z(48.)).child(card))
        .into_any_element()
}

fn flow(text: SharedString) -> Vec<SharedString> {
    crate::text_runs::words(&text, 0..text.len()).into_iter().map(|r| SharedString::from(text[r].to_owned())).collect()
}
