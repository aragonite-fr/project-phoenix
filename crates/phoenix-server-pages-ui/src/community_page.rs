use phoenix_ui_kit::a11y::A11yExt as _;
use gpui::{AnyElement, App, Context, Entity, FontWeight, IntoElement, ParentElement, SharedString, Styled, Window, div, prelude::*, px};
use gpui_component::input::{Input, InputEvent, InputState};

use phoenix_backend::backend::Backend as _;
use phoenix_backend::types::commands::{OnboardingOption, OnboardingPrompt, ParityReply, ParityRequest};
use phoenix_model::{ChannelKind, Id};
use phoenix_theme::{c, generated::idx, tok, z};

use crate::guide::{GuideHost, parity};

#[derive(Default)]
struct Slot(Option<Page>);
impl gpui::Global for Slot {}

struct Search(Id, Entity<InputState>, #[allow(dead_code)] gpui::Subscription);
impl gpui::Global for Search {}

struct Page {
    guild: Id,
    from: Option<Id>,
    prompts: Option<Vec<OnboardingPrompt>>,
    error: Option<SharedString>,
    browse: bool,
    intro_closed: bool,
}

fn t(i: usize) -> gpui::Hsla {
    c(tok(i))
}

pub fn is_open<H: GuideHost>(app: &H, cx: &App) -> bool {
    cx.try_global::<Slot>().and_then(|s| s.0.as_ref()).is_some_and(|p| Some(p.guild) == app.selected_guild() && p.from == app.selected_channel())
}

pub fn close(cx: &mut App) {
    cx.set_global(Slot(None));
}

pub fn open<H: GuideHost>(app: &mut H, guild: Id, cx: &mut Context<H>) {
    open_tab(app, guild, false, cx);
}

pub fn open_tab<H: GuideHost>(app: &mut H, guild: Id, browse: bool, cx: &mut Context<H>) {
    crate::guide::close(cx);
    cx.set_global(Slot(Some(Page { guild, from: app.selected_channel(), prompts: None, error: None, browse, intro_closed: false })));
    parity(app, ParityRequest::Onboarding { guild }, cx, move |a, r, cx| {
        let from = a.selected_channel();
        let (prompts, error) = match r {
            Ok(ParityReply::Onboarding(p)) => (Some(p), None),
            Ok(_) => (Some(vec![]), None),
            Err(e) => (Some(vec![]), Some(SharedString::from(e.0))),
        };
        let keep = cx.try_global::<Slot>().and_then(|s| s.0.as_ref()).filter(|p| p.guild == guild).map(|p| (p.browse, p.intro_closed));
        if let Some((browse, intro_closed)) = keep {
            cx.set_global(Slot(Some(Page { guild, from, prompts, error, browse, intro_closed })));
        }
        cx.notify();
    });
    cx.notify();
}

fn emoji_token(o: &OnboardingOption) -> Option<String> {
    match (o.emoji_id, o.emoji_name.as_deref()) {
        (Some(id), n) => Some(format!("<{}:{}:{}>", if o.animated { "a" } else { "" }, n.unwrap_or("e"), id.0)),
        (None, Some(n)) if !n.is_empty() => Some(n.to_owned()),
        _ => None,
    }
}

const NEW_BORDER_DELAY: f32 = 500.;
const NEW_BORDER_FADE: f32 = 300.;

fn new_border_fade(ms: f32) -> f32 {
    ((ms - NEW_BORDER_DELAY) / NEW_BORDER_FADE).clamp(0., 1.)
}

fn new_border(o: &OnboardingOption) -> AnyElement {
    use gpui::AnimationExt;
    let from = t(idx::BRAND_500);
    let to = gpui::Hsla { a: if phoenix_theme::is_light() { 0.25 } else { 0.5 }, ..t(idx::BORDER_SUBTLE) };
    let total = NEW_BORDER_DELAY + NEW_BORDER_FADE;
    div()
        .absolute()
        .top(z(-1.))
        .bottom(z(-1.))
        .left(z(-1.))
        .right(z(-1.))
        .rounded(z(12.))
        .border_1()
        .border_color(from)
        .with_animation(
            gpui::ElementId::NamedInteger("onboarding-new-border".into(), o.id.0),
            gpui::Animation::new(std::time::Duration::from_millis(total as u64)),
            move |d, p| d.border_color(phoenix_ui_kit::hover::mix(from, to, new_border_fade(p * total))),
        )
        .into_any_element()
}

fn option(p: &OnboardingPrompt, o: &OnboardingOption) -> gpui::Div {
    let new = phoenix_backend::reducers::parse::shows_new_badge(p, o, false);
    div()
        .relative()
        .rounded(z(12.))
        .border_1()
        .border_color(if new { gpui::transparent_black() } else { t(idx::BORDER_SUBTLE) })
        .bg(t(idx::BACKGROUND_MOD_SUBTLE))
        .hover(|s| s.bg(t(idx::BACKGROUND_MOD_NORMAL)))
        .cursor_pointer()
        .py(z(12.))
        .px(z(16.))
        .flex()
        .items_center()
        .when_some(emoji_token(o), |d, tk| d.child(div().flex_none().mr(z(12.)).child(phoenix_media::emoji::emoji_element(&tk, 22.))))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(
                    div()
                        .text_size(z(16.))
                        .line_height(z(20.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(t(idx::TEXT_STRONG))
                        .child(o.title.clone()),
                )
                .when(!o.description.is_empty(), |d| {
                    d.child(div().mt(z(4.)).text_size(z(12.)).line_height(z(16.)).text_color(t(idx::TEXT_DEFAULT)).child(o.description.clone()))
                }),
        )
        .when(new, |d| {
            d.child(new_border(o)).child(div().absolute().top(z(-10.)).right(z(-10.)).flex().child(phoenix_nav_ui::channel_list::text_badge(phoenix_i18n::t!("dm.quests_new"), idx::BADGE_PRIMARY_BACKGROUND, idx::BADGE_PRIMARY_TEXT)))
        })
}

fn prompt(p: &OnboardingPrompt) -> gpui::Div {
    let mut grid = div().mt(z(16.)).flex().flex_col().gap(z(8.));
    for pair in p.options.chunks(2) {
        let mut row = div().flex().gap(z(8.));
        for o in pair {
            row = row.child(option(p, o).flex_1().min_w_0());
        }
        if pair.len() == 1 {
            row = row.child(div().flex_1());
        }
        grid = grid.child(row);
    }
    div()
        .mt(z(16.))
        .p(z(16.))
        .rounded(z(8.))
        .border_1()
        .border_color(t(idx::BORDER_SUBTLE))
        .bg(t(idx::BACKGROUND_SURFACE_HIGH))
        .flex()
        .flex_col()
        .child(div().text_size(z(16.)).line_height(z(20.)).font_weight(FontWeight::SEMIBOLD).text_color(t(idx::TEXT_STRONG)).child(p.title.clone()))
        .child(grid)
        .child(div().mt(z(16.)).text_size(z(12.)).line_height(z(16.)).text_color(t(idx::TEXT_MUTED)).child(if p.single_select {
            phoenix_i18n::t!("community.pick_one")
        } else {
            phoenix_i18n::t!("community.pick_all")
        }))
}

fn update_page(cx: &mut App, f: impl FnOnce(&mut Page)) {
    let next = cx.try_global::<Slot>().and_then(|s| s.0.as_ref()).map(|p| Page {
        guild: p.guild,
        from: p.from,
        prompts: p.prompts.clone(),
        error: p.error.clone(),
        browse: p.browse,
        intro_closed: p.intro_closed,
    });
    if let Some(mut p) = next {
        f(&mut p);
        cx.set_global(Slot(Some(p)));
    }
}

fn browse_groups<H: GuideHost>(app: &H, guild: Id) -> Vec<(Option<Id>, Vec<Id>)> {
    browse_groups_matching(app, guild, "")
}

fn browse_groups_matching<H: GuideHost>(app: &H, guild: Id, query: &str) -> Vec<(Option<Id>, Vec<Id>)> {
    let q = query.trim().to_lowercase();
    let hit = |id: Option<Id>| id.and_then(|id| app.channel(id)).is_some_and(|c| c.name.to_lowercase().contains(&q));
    let list = app.guild_channel_ids(guild);
    let kind = |id: Id| app.channel(id).map(|c| c.kind);
    let mut out: Vec<(Option<Id>, Vec<Id>)> = vec![(None, Vec::new())];
    for &id in &list {
        if kind(id) == Some(ChannelKind::Category) {
            out.push((Some(id), Vec::new()));
        }
    }
    for &id in &list {
        if kind(id).is_none_or(|k| k == ChannelKind::Category) {
            continue;
        }
        let parent = app.channel(id).and_then(|c| c.parent);
        if !q.is_empty() && !hit(Some(id)) {
            continue;
        }
        let at = parent.and_then(|p| out.iter().position(|(cat, _)| *cat == Some(p))).unwrap_or(0);
        out[at].1.push(id);
    }
    out.retain(|(_, v)| !v.is_empty());
    out
}

fn browse_body<H: GuideHost>(app: &H, page: &Page, groups: Vec<(Option<Id>, Vec<Id>)>, input: Option<Entity<InputState>>, cx: &Context<H>) -> AnyElement {
    let now = chrono::Utc::now().timestamp();
    let opted = |id: Id| app.backend().channel_opted_in(id);
    let search = div()
        .mt(z(16.))
        .ml(z(16.))
        .mr(z(32.))
        .mb(z(20.))
        .h(z(40.))
        .flex_none()
        .pl(z(4.))
        .rounded(z(8.))
        .border_1()
        .border_color(t(idx::INPUT_BORDER_DEFAULT))
        .bg(t(idx::INPUT_BACKGROUND_DEFAULT))
        .flex()
        .items_center()
        .gap(z(4.))
        .child(div().size(z(30.)).flex().items_center().justify_center().child(
            gpui::svg().path(phoenix_theme::icons::path("search")).size(z(16.)).flex_none().text_color(t(idx::TEXT_DEFAULT)),
        ))
        .when_some(input.clone(), |d, i| {
            d.child(div().flex_1().min_w_0().child(Input::new(&i).appearance(false).bordered(false).pl(z(0.)).text_size(z(16.)).line_height(z(20.))))
        })
        .when_some(input.filter(|i| !i.read(cx).value().is_empty()), |d, i| {
            d.child(
                div()
                    .id("cr-search-clear")
                    .size(z(30.))
                    .flex_none()
                    .mr(z(4.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .child(gpui::svg().path(phoenix_theme::icons::path("close")).size(z(16.)).text_color(t(idx::INTERACTIVE_ICON_DEFAULT)))
                    .a11y_button(|| phoenix_i18n::t!("settings.search_clear"))
                    .on_click(cx.listener(move |_, _, window, cx| {
                        i.update(cx, |s, cx| s.set_value("", window, cx));
                        cx.notify();
                    })),
            )
        });
    let mut list = div().pl(z(16.)).pr(z(8.)).pb(z(4.)).flex().flex_col();
    if !page.intro_closed {
        list = list.child(
            div()
                .mb(z(24.))
                .p(z(16.))
                .rounded(z(8.))
                .bg(t(idx::BACKGROUND_BASE_LOW))
                .flex()
                .items_start()
                .gap(z(16.))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(div().mb(z(8.)).text_size(z(20.)).line_height(z(24.)).font_weight(FontWeight::SEMIBOLD).text_color(t(idx::TEXT_STRONG)).child(phoenix_i18n::t!("community.browse_intro_title")))
                        .child(div().text_size(z(16.)).line_height(z(20.)).text_color(t(idx::TEXT_DEFAULT)).child(phoenix_i18n::t!("community.browse_intro")))
                        .child(
                            div()
                                .mt(z(4.))
                                .flex()
                                .flex_wrap()
                                .text_size(z(16.))
                                .line_height(z(20.))
                                .text_color(t(idx::TEXT_DEFAULT))
                                .child(div().mr(z(4.)).font_weight(FontWeight::SEMIBOLD).child(phoenix_i18n::t!("community.browse_tip_lead")))
                                .child(phoenix_i18n::t!("community.browse_tip")),
                        ),
                )
                .child(
                    div()
                        .id("cr-intro-close")
                        .size(z(24.))
                        .flex_none()
                        .cursor_pointer()
                        .child(gpui::svg().path(phoenix_theme::icons::path("close")).size(z(24.)).text_color(t(idx::INTERACTIVE_ICON_DEFAULT)))
                        .a11y_button(|| phoenix_i18n::t!("common.close"))
                        .on_click(cx.listener(|_, _, _, cx| {
                            update_page(cx, |p| p.intro_closed = true);
                            cx.notify();
                        })),
                ),
        );
    }
    for (cat, ids) in groups {
        let followed = cat.and_then(opted).unwrap_or(false);
        if let Some(cat) = cat.and_then(|c| app.channel(c)) {
            list = list.child(
                div()
                    .pt(z(20.))
                    .pb(z(10.))
                    .flex()
                    .items_center()
                    .child(div().flex_1().min_w_0().text_ellipsis().text_size(z(20.)).line_height(z(24.)).font_weight(FontWeight::MEDIUM).text_color(t(idx::TEXT_STRONG)).child(phoenix_ui_kit::emoji_text::label(cat.name.clone(), 20.)))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(z(24.))
                            .child(div().text_size(z(16.)).line_height(z(20.)).font_weight(FontWeight::MEDIUM).text_color(t(idx::TEXT_STRONG)).child(phoenix_i18n::t!("community.follow_category")))
                            .child(phoenix_ui_kit::controls::switch(("cr-follow", cat.id.0), followed).cursor_default()),
                    ),
            );
        }
        let n = ids.len();
        for (i, id) in ids.into_iter().enumerate() {
            let Some(ch) = app.channel(id) else { continue };
            let on = followed || opted(id).unwrap_or(true);
            let last = app.backend().channel_last_message(id).map(|m| (((m.0 >> 22) + 1_420_070_400_000) / 1000) as i64);
            let mut sub = div().flex().items_center().min_w_0().text_size(z(12.)).line_height(z(16.)).text_color(t(idx::TEXT_DEFAULT));
            if let Some(ts) = last {
                sub = sub.child(div().flex_none().child(phoenix_i18n::t!("community.last_activity", when = phoenix_i18n::relative_long(ts - now))));
            }
            if let Some(topic) = ch.topic.clone() {
                if last.is_some() {
                    sub = sub.child(div().flex_none().mx(z(8.)).size(z(4.)).rounded(z(4.)).bg(t(idx::BORDER_SUBTLE)));
                }
                sub = sub.child(div().flex_1().min_w_0().text_ellipsis().child(phoenix_ui_kit::emoji_text::label(topic.lines().next().unwrap_or("").to_owned().into(), 12.)));
            }
            let mut row = div()
                .py(z(10.))
                .px(z(16.))
                .border_l_1()
                .border_r_1()
                .border_t_1()
                .border_color(t(idx::BORDER_SUBTLE))
                .bg(t(idx::BACKGROUND_BASE_LOWER))
                .flex()
                .items_center()
                .when(i == 0, |d| d.rounded_t(z(8.)))
                .when(i + 1 == n, |d| d.border_b_1().rounded_b(z(8.)))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .mr(z(16.))
                        .flex()
                        .flex_col()
                        .gap(z(4.))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(z(10.))
                                .child(phoenix_ui_kit::icon::icon(phoenix_nav_ui::channel_list::channel_icon(ch.kind), 20., t(idx::CHANNEL_ICON)))
                                .child(
                                    div()
                                        .min_w_0()
                                        .text_ellipsis()
                                        .text_size(z(16.))
                                        .line_height(z(20.))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(t(if followed { idx::TEXT_MUTED } else { idx::TEXT_DEFAULT }))
                                        .child(phoenix_ui_kit::emoji_text::label(ch.name.clone(), 16.)),
                                ),
                        )
                        .when(last.is_some() || ch.topic.is_some(), |d| d.child(sub)),
                );
            row = row.child(checkbox(on).when(followed, |d| d.opacity(0.5).cursor(gpui::CursorStyle::OperationNotAllowed)));
            list = list.child(row);
        }
    }
    div()
        .id("community-browse")
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .child(search)
        .child(
            phoenix_ui_kit::scrollbar::host(phoenix_ui_kit::scrollbar::Bar::Auto)
                .flex_1()
                .min_h_0()
                .child(div().id("community-browse-scroll").flex_1().min_h_0().overflow_y_scroll().track_scroll(&phoenix_ui_kit::scrollbar::handle("community-browse-scroll")).pr(z(24.)).child(list))
                .children(phoenix_ui_kit::scrollbar::bar_for("community-browse-scroll", phoenix_ui_kit::scrollbar::Bar::Auto)),
        )
        .into_any_element()
}

pub fn checkbox(on: bool) -> gpui::Div {
    let (bg, border) = if on {
        (idx::CHECKBOX_BACKGROUND_SELECTED_DEFAULT, idx::CHECKBOX_BORDER_SELECTED_DEFAULT)
    } else {
        (idx::CHECKBOX_BACKGROUND_DEFAULT, idx::CHECKBOX_BORDER_DEFAULT)
    };
    div()
        .size(z(20.))
        .flex_none()
        .rounded(z(4.))
        .border_1()
        .border_color(t(border))
        .bg(t(bg))
        .flex()
        .items_center()
        .justify_center()
        .when(on, |d| d.child(gpui::svg().path(phoenix_theme::icons::path("check")).size(z(18.)).text_color(t(idx::CHECKBOX_ICON_ACTIVE))))
}

fn search_input<H: GuideHost>(guild: Id, window: &mut Window, cx: &mut Context<H>) -> Entity<InputState> {
    if let Some(s) = cx.try_global::<Search>().filter(|s| s.0 == guild) {
        return s.1.clone();
    }
    let input = cx.new(|cx| InputState::new(window, cx).placeholder(phoenix_i18n::t!("community.search_channels")));
    let sub = cx.subscribe_in(&input, window, |_: &mut H, _, ev: &InputEvent, _w, cx| {
        if let InputEvent::Change = ev {
            cx.notify();
        }
    });
    cx.set_global(Search(guild, input.clone(), sub));
    input
}

pub fn render<H: GuideHost>(app: &H, window: &mut Window, cx: &mut Context<H>) -> Option<AnyElement> {
    if !is_open(app, cx) {
        return None;
    }
    let browse_input = {
        let p = cx.try_global::<Slot>()?.0.as_ref()?;
        p.browse.then_some(p.guild)
    }
    .map(|g| search_input(g, window, cx));
    if let Some(i) = &browse_input {
        H::keep_placeholder(i, "community.search_channels", window, cx);
    }
    let query = browse_input.as_ref().map(|i| i.read(cx).value().to_string()).unwrap_or_default();
    if browse_input.is_none() {
        let guild = cx.try_global::<Slot>()?.0.as_ref()?.guild;
        app.ensure_my_profile(guild, cx);
    }
    let page = cx.try_global::<Slot>()?.0.as_ref()?;
    let header = div()
        .h(z(48.))
        .flex_none()
        .px(z(16.))
        .flex()
        .items_center()
        .border_b_1()
        .border_color(t(idx::BORDER_SUBTLE))
        .child(div().size(z(32.)).flex().items_center().justify_center().child(
            gpui::svg().path(phoenix_theme::icons::path("channel-browse")).size(z(20.)).flex_none().text_color(t(idx::ICON_MUTED)),
        ))
        .child(
            div()
                .mr(z(8.))
                .text_size(z(16.))
                .line_height(z(20.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(t(idx::TEXT_STRONG))
                .child(phoenix_i18n::t!("guild.top.channels_roles")),
        );
    let browse = page.browse;
    let count: usize = browse_groups(app, page.guild).iter().map(|(_, v)| v.len()).sum();
    let channels = browse_groups_matching(app, page.guild, &query);
    let tab = |id: &'static str, label: SharedString, on: bool, to_browse: bool| {
        div()
            .id(id)
            .a11y_selected(gpui::Role::Tab, on, || label.clone())
            .cursor_pointer()
            .on_click(cx.listener(move |_, _, _, cx| {
                update_page(cx, |p| p.browse = to_browse);
                cx.notify();
            }))
            .flex()
            .gap(z(8.))
            .pb(z(16.))
            .mb(px(-1.))
            .text_size(z(16.))
            .line_height(z(14.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(if on { t(idx::TEXT_BRAND) } else { t(idx::TEXT_MUTED) })
            .when(on, |d| d.border_b_2().border_color(t(idx::TEXT_BRAND)))
            .child(label)
    };
    let tabs = div()
        .mt(z(32.))
        .mx(z(32.))
        .flex_none()
        .flex()
        .gap(z(24.))
        .border_b_1()
        .border_color(t(idx::BORDER_SUBTLE))
        .child(tab("cr-tab-customize", phoenix_i18n::t!("community.customize"), !browse, false))
        .child(tab("cr-tab-browse", phoenix_i18n::t!("community.browse"), browse, true).child(
            div()
                .h(z(16.))
                .px(z(4.))
                .rounded_full()
                .bg(t(idx::BADGE_SECONDARY_BACKGROUND))
                .text_color(t(idx::BADGE_SECONDARY_TEXT))
                .text_size(z(12.))
                .line_height(z(16.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(SharedString::from(count.to_string())),
        ));
    if browse {
        return Some(
            div()
                .flex_1()
                .min_w_0()
                .h_full()
                .flex()
                .flex_col()
                .bg(t(idx::BACKGROUND_BASE_LOWER))
                .child(header)
                .child(tabs)
                .child(browse_body(app, page, channels, browse_input, cx))
                .into_any_element(),
        );
    }
    let mut body = div()
        .flex_1()
        .min_w_0()
        .pr(z(16.))
        .flex()
        .flex_col()
        .child(div().text_size(z(16.)).line_height(z(20.)).font_weight(FontWeight::SEMIBOLD).text_color(t(idx::TEXT_STRONG)).child(phoenix_i18n::t!("community.questions")))
        .child(div().text_size(z(12.)).line_height(z(16.)).text_color(t(idx::TEXT_MUTED)).child(phoenix_i18n::t!("community.questions_sub")));
    match &page.prompts {
        None => body = body.child(div().mt(z(16.)).text_color(t(idx::TEXT_MUTED)).child(phoenix_i18n::t!("common.loading"))),
        Some(list) => {
            for p in list {
                body = body.child(prompt(p));
            }
            if let Some(er) = page.error.clone() {
                body = body.child(div().mt(z(16.)).text_size(z(14.)).text_color(t(idx::TEXT_FEEDBACK_CRITICAL)).child(er));
            }
        }
    }
    Some(
        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .bg(t(idx::BACKGROUND_BASE_LOWER))
            .child(header)
            .child(tabs)
            .child(
                phoenix_ui_kit::scrollbar::host(phoenix_ui_kit::scrollbar::Bar::ThinFade)
                    .flex_1()
                    .min_h_0()
                    .child(
                        div()
                            .id("community-scroll")
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scroll()
                            .track_scroll(&phoenix_ui_kit::scrollbar::handle("community-scroll"))
                            .pt(z(32.))
                            .px(z(32.))
                            .child(div().flex().items_start().gap(z(16.)).child(body.pb(z(32.))).child(app.my_profile_column(page.guild))),
                    )
                    .children(phoenix_ui_kit::scrollbar::bar_for("community-scroll", phoenix_ui_kit::scrollbar::Bar::ThinFade)),
            )
            .into_any_element(),
    )
}

#[cfg(test)]
mod tests {
    use super::new_border_fade;

    #[test]
    fn new_option_border_waits_then_fades_in_300_ms() {
        assert_eq!(new_border_fade(0.), 0.);
        assert_eq!(new_border_fade(500.), 0.);
        assert!((new_border_fade(650.) - 0.5).abs() < 1e-6);
        assert_eq!(new_border_fade(800.), 1.);
        assert_eq!(new_border_fade(2000.), 1.);
    }
}
