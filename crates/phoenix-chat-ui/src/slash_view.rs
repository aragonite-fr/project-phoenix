use gpui::{AnyElement, Context, FontWeight, ParentElement, SharedString, Styled, Window, div, prelude::*};
use phoenix_backend::{slash, types::commands::SlashCommand};
use phoenix_theme::{Palette, c, fz, generated::idx, tok, z};
use phoenix_ui_kit::scrollbar;
use serde_json::Value;

use crate::{
    slash::{app_icon, popup, type_hint},
    tk,
};

pub struct Events<H> {
    pub fill: fn(&mut H, &SlashCommand, &mut Window, &mut Context<H>),
    pub fill_option: fn(&mut H, &str, &str, Option<&str>, &mut Window, &mut Context<H>),
}

impl<H> Clone for Events<H> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<H> Copy for Events<H> {}

fn anchor(inner: gpui::Div) -> AnyElement {
    div().relative().h(z(0.)).child(inner).into_any_element()
}

pub fn loading() -> AnyElement {
    anchor(popup().p(z(12.)).text_size(z(14.)).text_color(c(Palette::TEXT_MUTED)).child(phoenix_i18n::t!("slash.loading")))
}

fn command_row<H: 'static>(i: usize, sel: usize, cmd: &SlashCommand, ev: Events<H>, cx: &mut Context<H>) -> AnyElement {
    let c2 = cmd.clone();
    crate::slash::command_row(i, sel, cmd).on_click(cx.listener(move |a, _, w, cx| (ev.fill)(a, &c2, w, cx))).into_any_element()
}

fn scrolled(list: gpui::Stateful<gpui::Div>) -> gpui::Div {
    scrollbar::host(scrollbar::Bar::Thin)
        .flex_1()
        .min_w_0()
        .h_full()
        .child(list)
        .children(scrollbar::bar_for("slash-list", scrollbar::Bar::Thin))
}

pub fn command_list<H: 'static>(q: &str, items: &[SlashCommand], sel: usize, ev: Events<H>, cx: &mut Context<H>) -> AnyElement {
    let mut list = div()
        .id("slash-list")
        .map(|d| phoenix_ui_kit::a11y::named(d, gpui::Role::ListBox, || phoenix_i18n::t!("launcher.commands")))
        .flex_1()
        .min_w_0()
        .h_full()
        .overflow_y_scroll()
        .track_scroll(&scrollbar::handle("slash-list"))
        .p(z(8.))
        .flex()
        .flex_col();
    if !q.is_empty() {
        list = list.child(
            div()
                .px(z(8.))
                .py(z(4.))
                .text_size(fz(14.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(c(tok(idx::TEXT_MUTED)))
                .child(phoenix_i18n::t!("slash.matching", q = q)),
        );
        for (i, cmd) in items.iter().enumerate() {
            list = list.child(command_row(i, sel, cmd, ev, cx));
        }
        return anchor(popup().max_h(z(490.)).h(z((items.len() as f32 * 56. + 52.).min(490.))).child(scrolled(list)));
    }
    let mut rail = div()
        .w(z(48.))
        .h_full()
        .flex_none()
        .bg(tk(idx::BACKGROUND_BASE_LOWEST))
        .pt(z(16.))
        .pb(z(8.))
        .flex()
        .flex_col()
        .items_center()
        .gap(z(8.));
    let mut last_app: Option<&str> = None;
    for (i, cmd) in items.iter().enumerate() {
        if last_app != Some(cmd.app_name.as_str()) {
            if last_app.is_some() {
                list = list.child(div().h(z(12.)).flex_none());
            }
            last_app = Some(cmd.app_name.as_str());
            rail = rail.child(div().size(z(32.)).flex_none().rounded(z(4.)).cursor_pointer().child(app_icon(cmd, 32.)));
            list = list.child(
                div()
                    .h(z(32.))
                    .flex_none()
                    .pl(z(8.))
                    .pr(z(4.))
                    .flex()
                    .items_center()
                    .gap(z(6.))
                    .child(app_icon(cmd, 16.))
                    .child(
                        div()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .text_size(fz(14.))
                            .line_height(fz(18.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(c(tok(idx::TEXT_DEFAULT)))
                            .child(SharedString::from(cmd.app_name.clone())),
                    ),
            );
        }
        list = list.child(command_row(i, sel, cmd, ev, cx));
    }
    anchor(popup().h(z(420.)).flex_row().child(rail).child(scrolled(list)))
}

pub fn options_bar<H: 'static>(cmd: &SlashCommand, args: &str, auto_choices: Option<Vec<(String, Value)>>, ev: Events<H>, cx: &mut Context<H>) -> AnyElement {
    let given: Vec<String> = slash::pairs(args).into_iter().map(|(k, _)| k.to_lowercase()).collect();
    let active_opt = slash::option_at(args, args.len());
    let mut chips = div().flex().flex_wrap().gap(z(6.)).items_center();
    chips = chips.child(
        div()
            .mr(z(4.))
            .text_size(fz(14.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(c(tok(idx::TEXT_STRONG)))
            .child(SharedString::from(format!("/{}", cmd.name))),
    );
    let mut desc: Option<String> = None;
    for (i, o) in cmd.options().iter().enumerate() {
        let n = slash::name(o);
        let kind = slash::kind(o);
        let req = slash::required(o);
        let d = slash::description(o);
        let filled = given.iter().any(|g| g == n);
        if active_opt.as_ref().is_some_and(|(k, _)| k == n) || (!filled && desc.is_none()) {
            desc = Some(d.to_owned());
        }
        let cn = cmd.name.clone();
        let on = n.to_owned();
        chips = chips.child(
            div()
                .id(("slash-opt", i))
                .cursor_pointer()
                .rounded(z(4.))
                .border_1()
                .border_color(tk(idx::BACKGROUND_BASE_LOWEST))
                .bg(tk(idx::BACKGROUND_MOD_NORMAL))
                .flex()
                .text_size(fz(14.))
                .child(div().px(z(8.)).py(z(1.)).rounded_l(z(4.)).bg(tk(idx::BACKGROUND_SURFACE_HIGH)).text_color(c(tok(idx::TEXT_DEFAULT))).child(SharedString::from(n.to_owned())))
                .child(div().px(z(8.)).py(z(1.)).text_color(c(tok(idx::TEXT_MUTED))).child(type_hint(kind)))
                .when(req && !filled, |d| d.child(div().pr(z(6.)).text_color(c(Palette::RED)).child("*")))
                .map(|d| phoenix_ui_kit::a11y::named(d, gpui::Role::Button, || if req && !filled { format!("{n}, {d_}, *", d_ = slash::description(o)).into() } else { format!("{n}, {}", slash::description(o)).into() }))
                .on_click(cx.listener(move |a, _, w, cx| (ev.fill_option)(a, &cn, &on, None, w, cx))),
        );
    }
    let mut choices_el: Option<gpui::Div> = None;
    if let Some((opt_name, raw_val)) = &active_opt
        && let Some(o) = cmd.options().iter().find(|o| slash::name(o) == opt_name)
    {
        let q = raw_val.to_lowercase();
        let mut items: Vec<(String, String)> = Vec::new();
        if let Some(ch_list) = slash::choices(o) {
            for c_val in ch_list {
                let label = slash::choice_name(c_val).to_owned();
                let val = c_val.get("value").map(|v| v.as_str().map(str::to_owned).unwrap_or_else(|| v.to_string())).unwrap_or_default();
                if q.is_empty() || label.to_lowercase().contains(&q) || val.to_lowercase().contains(&q) {
                    items.push((label, val));
                }
            }
        } else if slash::kind(o) == slash::BOOLEAN {
            for b in ["true", "false"] {
                if q.is_empty() || b.starts_with(&q) {
                    items.push((b.to_owned(), b.to_owned()));
                }
            }
        } else if slash::autocomplete(o)
            && let Some(choices) = &auto_choices
        {
            for (label, v) in choices {
                let val = v.as_str().map(str::to_owned).unwrap_or_else(|| v.to_string());
                items.push((label.clone(), val));
            }
        }
        if !items.is_empty() {
            let mut list = div().mt(z(6.)).pt(z(6.)).border_t_1().border_color(tk(idx::BORDER_SUBTLE)).flex().flex_col().gap(z(2.));
            for (i, (label, val)) in items.into_iter().take(10).enumerate() {
                let cn = cmd.name.clone();
                let on = opt_name.clone();
                let v2 = val.clone();
                list = list.child(
                    div()
                        .id(("slash-choice", i))
                        .px(z(8.))
                        .py(z(4.))
                        .rounded(z(3.))
                        .cursor_pointer()
                        .hover(|s| s.bg(tk(idx::INTERACTIVE_BACKGROUND_HOVER)))
                        .text_size(fz(14.))
                        .text_color(c(tok(idx::TEXT_DEFAULT)))
                        .map(|d| phoenix_ui_kit::a11y::option(d, false, || label.clone().into()))
                        .child(SharedString::from(label))
                        .on_click(cx.listener(move |a, _, w, cx| (ev.fill_option)(a, &cn, &on, Some(&v2), w, cx))),
                );
            }
            choices_el = Some(list);
        }
    }
    let bar = popup()
        .p(z(12.))
        .gap(z(6.))
        .child(chips)
        .child(div().text_size(fz(12.)).text_color(c(tok(idx::TEXT_MUTED))).child(SharedString::from(desc.unwrap_or(cmd.description.clone()))))
        .children(choices_el);
    anchor(bar)
}
