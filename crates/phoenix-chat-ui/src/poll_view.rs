use gpui::{AnyElement, App, Entity, FontWeight, IntoElement, ParentElement, SharedString, Styled, div, prelude::*, px};
use phoenix_model::Message;
use phoenix_theme::{c, generated::{global, idx}, tok};
use phoenix_ui_kit::controls::{BtnKind, button_sm};
use phoenix_ui_kit::message_controls::{checkbox, radio, voted_check};

pub use crate::components_view::ComponentsHost;
use crate::message_components::{answer_style, percent, time_left, votes_text};

pub fn render_poll<H: ComponentsHost>(app: &H, entity: &Entity<H>, msg: &Message) -> Option<AnyElement> {
    let poll = H::poll_of(msg.id)?;
    let now = chrono::Utc::now().timestamp();
    let expired = poll.ended(now);
    let voted = poll.voted();
    let show_votes = app.poll_results_shown(msg.id);
    let results = voted || expired || show_votes;
    let total = poll.total();
    let choice = app.poll_choice(msg.id);
    let (ch, id) = (msg.channel, msg.id);
    let top = poll.answers.iter().map(|a| a.count).max().unwrap_or(0);

    let mut answers = div().mt(px(8.)).mb(px(16.)).flex().flex_col().gap(px(8.));
    for a in &poll.answers {
        let pct = percent(a.count, total);
        let ticked = choice.contains(&a.id);
        let leader = a.count >= top && a.count != 0;
        let self_vote = voted && a.me;
        let (style_border, fill) = answer_style(expired, leader, self_vote);
        let e = entity.clone();
        let aid = a.id;
        let multi = poll.multi;
        let gid: SharedString = format!("poll-answer-{}-{}", id.0, a.id).into();
        let outline = if !results && ticked { Some(idx::CONTROL_BRAND_FOREGROUND) } else { style_border };
        let mut inner = div()
            .relative()
            .min_h(px(50.))
            .px(px(16.))
            .py(px(8.))
            .flex()
            .items_center()
            .gap(px(8.))
            .rounded(px(global::RADIUS_SM))
            .overflow_hidden()
            .bg(c(tok(idx::BACKGROUND_MOD_MUTED)))
            .text_color(c(tok(idx::TEXT_DEFAULT)));
        if results {
            let r = px(global::RADIUS_SM);
            inner = inner.child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .h_full()
                    .w(gpui::relative(pct as f32 / 100.))
                    .rounded_l(r)
                    .when(pct >= 99, |d| d.rounded_r(r))
                    .bg(c(tok(fill))),
            );
        }
        inner = inner
            .when_some(a.emoji.as_ref(), |d, em| d.child(div().mr(px(2.)).flex_none().child(phoenix_media::emoji::emoji_element(&em.token(), 24.))))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .text_size(px(14.))
                    .line_height(px(18.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(app.inline_markdown(&a.text, c(tok(idx::TEXT_DEFAULT)), FontWeight::SEMIBOLD, 14., false)),
            )
            .when(results, |d| {
                d.child(
                    div()
                        .relative()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .whitespace_nowrap()
                        .child(
                            div()
                                .text_size(px(12.))
                                .line_height(px(16.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(c(tok(idx::TEXT_STRONG)))
                                .child(votes_text(a.count)),
                        )
                        .child(div().text_size(px(16.)).line_height(px(20.)).font_weight(FontWeight::SEMIBOLD).child(format!("{pct}%"))),
                )
            })
            .when(results && self_vote, |d| d.child(voted_check(24., leader && expired, expired)))
            .when(!results, |d| d.child(if poll.multi { checkbox(ticked) } else { radio(ticked) }));
        let mut row = if results { div().id(gpui::ElementId::Name(gid.clone())) } else { phoenix_ui_kit::a11y::check(div().id(gpui::ElementId::Name(gid.clone())), if poll.multi { gpui::Role::CheckBox } else { gpui::Role::RadioButton }, a.text.clone().into(), ticked) }.group(gid.clone()).relative().child(inner).child(
            div()
                .absolute()
                .top(px(-1.))
                .left(px(-1.))
                .right(px(-1.))
                .bottom(px(-1.))
                .rounded(px(global::RADIUS_SM + 1.))
                .border_1()
                .border_color(outline.map(|o| c(tok(o))).unwrap_or_else(gpui::transparent_black))
                .when(!results && !ticked, |d| d.group_hover(gid.clone(), |s| s.border_color(c(tok(idx::BORDER_STRONG))))),
        );
        if !results {
            row = row.cursor_pointer().on_click(move |_, _, cx: &mut App| {
                e.update(cx, |a, cx| a.tick_poll_answer(id, aid, multi, cx));
            });
        }
        answers = answers.child(row);
    }

    let muted = c(tok(idx::TEXT_MUTED));
    let label = if expired { phoenix_i18n::t!("poll.closed").to_string() } else { poll.expiry.map(|e| time_left(e - now)).unwrap_or_default() };
    let details = div()
        .mr_auto()
        .flex()
        .whitespace_nowrap()
        .text_size(px(14.))
        .line_height(px(18.))
        .child(div().font_weight(FontWeight::MEDIUM).text_color(c(tok(idx::TEXT_STRONG))).child(votes_text(total)))
        .when(!label.is_empty(), |d| d.child(div().mx(px(8.)).text_color(muted).child("\u{2219}")).child(div().text_color(muted).child(label)));
    let tertiary = (!expired && !voted && !show_votes).then(|| {
        let e = entity.clone();
        phoenix_ui_kit::a11y::named(div().id(("poll-show-results", id.0)), gpui::Role::Button, || phoenix_i18n::t!("poll.show_results"))
            .cursor_pointer()
            .text_size(px(14.))
            .line_height(px(18.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(c(tok(idx::TEXT_STRONG)))
            .hover(|s| s.underline())
            .child(phoenix_i18n::t!("poll.show_results"))
            .on_click(move |_, _, cx: &mut App| e.update(cx, |a, cx| a.poll_show_results(ch, id, true, cx)))
    });
    let e = entity.clone();
    let primary: Option<AnyElement> = if expired {
        None
    } else if voted {
        Some(
            button_sm(("poll-remove", id.0), phoenix_i18n::t!("poll.remove_vote"), BtnKind::Secondary)
                .on_click(move |_, _, cx: &mut App| e.update(cx, |a, cx| a.vote_poll(ch, id, Vec::new(), cx)))
                .into_any_element(),
        )
    } else if show_votes {
        Some(
            button_sm(("poll-back", id.0), phoenix_i18n::t!("poll.back_to_vote"), BtnKind::Secondary)
                .on_click(move |_, _, cx: &mut App| e.update(cx, |a, cx| a.poll_show_results(ch, id, false, cx)))
                .into_any_element(),
        )
    } else {
        let can_vote = !choice.is_empty();
        Some(
            button_sm(("poll-vote", id.0), phoenix_i18n::t!("poll.vote"), BtnKind::Primary)
                .when(!can_vote, |b| b.opacity(0.5).cursor_not_allowed())
                .when(can_vote, |b| {
                    b.on_click(move |_, _, cx: &mut App| {
                        e.update(cx, |a, cx| {
                            let mut picks: Vec<u32> = a.poll_choice(id).into_iter().collect();
                            picks.sort_unstable();
                            a.vote_poll(ch, id, picks, cx)
                        })
                    })
                })
                .into_any_element(),
        )
    };

    let prompt = (!expired).then(|| if poll.multi { phoenix_i18n::t!("poll.multi") } else { phoenix_i18n::t!("poll.single") });
    Some(
        div()
            .my(px(4.))
            .w_full()
            .max_w(px(472.))
            .min_w(px(302.))
            .p(px(16.))
            .rounded(px(global::RADIUS_SM))
            .bg(c(tok(idx::BACKGROUND_SURFACE_HIGH)))
            .border_1()
            .border_color(c(tok(idx::BORDER_SUBTLE)))
            .flex()
            .flex_col()
            .child(
                div()
                    .pr(px(32.))
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .text_size(px(16.))
                            .line_height(px(20.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(c(tok(idx::TEXT_STRONG)))
                            .child(app.inline_markdown(&poll.question, c(tok(idx::TEXT_STRONG)), FontWeight::MEDIUM, 16., false)),
                    )
                    .when_some(prompt, |d, p| d.child(div().mt(px(4.)).text_size(px(14.)).line_height(px(18.)).text_color(muted).child(p))),
            )
            .child(answers)
            .child(
                div()
                    .min_h(px(global::CUSTOM_BUTTON_BUTTON_MD_HEIGHT))
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(16.))
                    .child(details)
                    .children(tertiary)
                    .children(primary),
            )
            .into_any_element(),
    )
}
