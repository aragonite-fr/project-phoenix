use gpui::{AnyElement, Context, Entity, FontWeight, IntoElement, ParentElement, SharedString, Styled, Window, div, prelude::*, px};
use gpui_component::input::{Input, InputState};
use phoenix_i18n::t;
use phoenix_theme::{c, generated::idx, tok};
use phoenix_ui_kit::{avatar::avatar, icon::icon, scrollbar};

use crate::{
    channel_list::channel_icon,
    switcher::{Row, Target},
    switcher_rank::SwitcherSource,
};

pub trait SwitcherHost: SwitcherSource + Sized + 'static {
    fn hover_switcher_row(&mut self, ix: usize) -> bool;
    fn activate_switcher(&mut self, target: Target, window: &mut Window, cx: &mut Context<Self>);
    fn close_switcher_overlay(&mut self, window: &mut Window, cx: &mut Context<Self>);
}

const W: f32 = 679.;

fn tk(i: usize) -> gpui::Hsla {
    c(tok(i))
}

type Line = (AnyElement, SharedString, Option<SharedString>, Option<SharedString>, Option<SharedString>);

pub fn render<H: SwitcherHost>(app: &H, input: &Entity<InputState>, results: &[Row], selected: usize, cx: &mut Context<H>) -> impl IntoElement {
    let fg = tk(idx::INTERACTIVE_TEXT_DEFAULT);
    let mut rows = div().id("switcher-results").mt(px(16.)).h(px(236.)).pr(px(16.)).overflow_y_scroll().track_scroll(&scrollbar::handle("switcher-results")).flex().flex_col();
    if results.is_empty() {
        rows = rows.child(
            div()
                .size_full()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .text_size(px(16.))
                .line_height(px(20.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(tk(idx::TEXT_MUTED))
                .child(t!("switcher.cant_find"))
                .child(div().text_color(tk(idx::TEXT_LINK)).child(t!("switcher.learn_more_qs"))),
        );
    }
    for (i, row) in results.iter().enumerate() {
        let t = match row {
            Row::Header(text) => {
                rows = rows.child(
                    div()
                        .h(px(34.))
                        .flex_none()
                        .px(px(10.))
                        .pt(px(4.))
                        .text_size(px(14.))
                        .line_height(px(30.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(fg)
                        .child(text.clone()),
                );
                continue;
            }
            Row::Hit(t) => *t,
        };
        let unread = match t {
            Target::Channel(id) | Target::Dm(id) => app.channels().get(&id).is_some_and(|c| c.unread),
            Target::Guild(id) => app.guilds().iter().any(|g| g.id == id && g.unread),
            Target::User(_) => false,
        };
        let (lead, name, user, note, misc): Line = match t {
            Target::Channel(id) => {
                let Some(ch) = app.channels().get(&id) else { continue };
                let guild = ch.guild.and_then(|g| app.guilds().iter().find(|x| x.id == g)).map(|g| g.name.clone());
                let note = ch.parent.and_then(|p| app.channels().get(&p)).map(|p| p.name.clone());
                let lead = div().w(px(20.)).h(px(16.)).flex().justify_center().child(icon(channel_icon(ch.kind), 16., fg)).into_any_element();
                (lead, ch.name.clone(), None, note, guild)
            }
            Target::Dm(id) => {
                let Some(ch) = app.channels().get(&id) else { continue };
                let user = app.users().values().find(|u| u.display_name == ch.name || u.name == ch.name);
                (avatar(user, 20.), ch.name.clone(), user.map(|u| u.name.clone()), None, None)
            }
            Target::User(id) => {
                let u = app.users().get(&id);
                (avatar(u, 20.), u.map(|u| u.display_name.clone()).unwrap_or_default(), u.map(|u| u.name.clone()), None, None)
            }
            Target::Guild(id) => {
                let Some(g) = app.guilds().iter().find(|g| g.id == id) else { continue };
                let lead = match &g.icon {
                    phoenix_model::ImageRef::Url(u) => gpui::img(u.clone()).size(px(20.)).rounded(px(3.)).into_any_element(),
                    _ => div()
                        .size(px(20.))
                        .rounded(px(3.))
                        .bg(tk(idx::BACKGROUND_BASE_LOW))
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(8.))
                        .child(g.acronym.clone())
                        .into_any_element(),
                };
                (lead, g.name.clone(), None, Some(t!("switcher.guild")), None)
            }
        };
        let selected = i == selected;
        let spoken: Option<SharedString> = phoenix_ui_kit::a11y::on().then(|| {
            let mut parts: Vec<String> = Vec::new();
            if unread {
                parts.push(t!("a11y.unread").to_string());
            }
            parts.push(name.to_string());
            parts.extend([&user, &note, &misc].into_iter().flatten().map(ToString::to_string));
            parts.join(", ").into()
        });
        rows = rows.child(
            div()
                .id(("sw", i))
                .h(px(34.))
                .flex_none()
                .px(px(10.))
                .rounded(px(3.))
                .flex()
                .items_center()
                .cursor_pointer()
                .text_size(px(16.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(if unread { tk(idx::TEXT_STRONG) } else { fg })
                .when(selected, |d| d.bg(tk(idx::INTERACTIVE_BACKGROUND_SELECTED)))
                .on_mouse_move(cx.listener(move |a, _, _, cx| {
                    if a.hover_switcher_row(i) {
                        cx.notify();
                    }
                }))
                .on_click(cx.listener(move |a, _, w, cx| a.activate_switcher(t, w, cx)))
                .map(|d| match spoken {
                    Some(s) => phoenix_ui_kit::a11y::option(d, selected, || s),
                    None => d,
                })
                .child(div().flex_none().mr(px(5.)).child(lead))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .items_center()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .child(div().mr(px(4.)).flex_shrink(1.).min_w_0().overflow_hidden().text_ellipsis().child(name))
                        .children(user.map(|u| div().flex_none().font_weight(FontWeight::NORMAL).opacity(0.6).child(u)))
                        .children(note.map(|n| {
                            div()
                                .flex_shrink(1.)
                                .min_w_0()
                                .mt(px(1.))
                                .overflow_hidden()
                                .text_ellipsis()
                                .text_size(px(10.))
                                .line_height(px(14.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(tk(idx::TEXT_MUTED))
                                .child(n)
                        })),
                )
                .children(misc.map(|m| {
                    div()
                        .ml(px(4.))
                        .flex_none()
                        .max_w(px(140.))
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .text_size(px(14.))
                        .line_height(px(18.))
                        .opacity(0.6)
                        .child(m)
                })),
        );
    }
    let rows = phoenix_ui_kit::a11y::named(rows, gpui::Role::ListBox, || t!("switcher.placeholder"));
    let sym = |s: &'static str| {
        div()
            .mx(px(1.))
            .p(px(2.))
            .rounded(px(4.))
            .bg(tk(idx::BACKGROUND_BASE_LOWEST))
            .font_family(phoenix_text::fonts::mono_family())
            .child(s)
    };
    let protip = div()
        .pt(px(10.))
        .border_t_1()
        .border_color(tk(idx::BORDER_SUBTLE))
        .flex()
        .items_center()
        .flex_wrap()
        .text_size(px(12.))
        .line_height(px(16.))
        .text_color(tk(idx::TEXT_DEFAULT))
        .child(
            div()
                .mr(px(3.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(tk(idx::TEXT_FEEDBACK_POSITIVE))
                .child(t!("switcher.protip_label")),
        )
        .child(div().mr(px(3.)).child(t!("switcher.protip")))
        .children(["@", "#", "!", "*", "$"].map(sym))
        .child(div().ml(px(3.)).mr(px(3.)).child(t!("switcher.protip_after")))
        .child(div().text_color(tk(idx::TEXT_LINK)).child(t!("switcher.learn_more")));
    div()
        .id("switcher-backdrop")
        .absolute()
        .inset_0()
        .occlude()
        .bg(tk(idx::BACKGROUND_SCRIM))
        .flex()
        .justify_center()
        .items_center()
        .on_click(cx.listener(|a, _, w, cx| a.close_switcher_overlay(w, cx)))
        .child(
            div()
                .id("switcher")
                .map(|d| phoenix_ui_kit::a11y::named(d, gpui::Role::Dialog, || t!("switcher.placeholder")))
                .w(px(W))
                .pt(px(12.))
                .px(px(20.))
                .rounded(px(8.))
                .bg(tk(idx::MODAL_BACKGROUND))
                .border_1()
                .border_color(tk(idx::BORDER_SUBTLE))
                .shadow_lg()
                .text_color(tk(idx::TEXT_DEFAULT))
                .flex()
                .flex_col()
                .on_click(|_, _, cx| cx.stop_propagation())
                .child(
                    div()
                        .h(px(70.))
                        .flex_none()
                        .px(px(12.))
                        .rounded(px(8.))
                        .bg(tk(idx::INPUT_BACKGROUND_DEFAULT))
                        .border_1()
                        .border_color(tk(idx::INPUT_BORDER_DEFAULT))
                        .flex()
                        .items_center()
                        .text_size(px(22.))
                        .text_color(tk(idx::TEXT_DEFAULT))
                        .child(Input::new(input).aria_label(t!("switcher.placeholder")).appearance(false).bordered(false).px(px(0.)).text_size(px(22.))),
                )
                .child(div().h(px(262.)).flex_none().child(scrollbar::host(scrollbar::Bar::Auto).mr(px(-17.)).child(rows).children(scrollbar::bar_for("switcher-results", scrollbar::Bar::Auto))))
                .child(protip.pb(px(1.))),
        )
}
