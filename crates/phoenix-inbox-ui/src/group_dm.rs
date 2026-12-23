use gpui::{AnyElement, Context, FontWeight, ParentElement, Styled, div, prelude::*};
use gpui_component::input::Input;
use phoenix_model::Id;
use phoenix_theme::{Palette, c, generated::idx, z};
use phoenix_ui_kit::{avatar::avatar, tokens::tk};

use crate::{
    helpers::{picker_room, picker_texts},
    host::InboxHost,
};

pub fn group_dm<H: InboxHost>(app: &H, cx: &mut Context<H>) -> Option<AnyElement> {
    let p = app.group_dm()?;
    let q = p.search.as_ref().map(|s| s.read(cx).value().to_lowercase()).unwrap_or_default();
    let friends: Vec<Id> = app
        .friend_ids()
        .into_iter()
        .filter(|u| !p.with.contains(u))
        .filter(|u| {
            q.is_empty()
                || app.user(*u).is_some_and(|u| u.name.to_lowercase().contains(&q) || u.display_name.to_lowercase().contains(&q))
        })
        .collect();
    let left = picker_room(p.picked.len(), p.with.len());
    let mut list = div().id("gdm-list").size_full().pr(z(16.)).overflow_y_scroll().track_scroll(&phoenix_ui_kit::scrollbar::handle("gdm-list")).flex().flex_col();
    if friends.is_empty() {
        list = list.child(div().p(z(16.)).text_color(tk(idx::TEXT_MUTED)).child(phoenix_i18n::t!("groupdm.none")));
    }
    for u in friends {
        let on = p.picked.contains(&u);
        let user = app.user(u);
        let spoken = user.map(|u| format!("{}, {}", u.display_name, u.name)).unwrap_or_default();
        list = list.child(
            phoenix_ui_kit::a11y::check(phoenix_ui_kit::hover::track(div().id(("gdm-friend", u.0)), phoenix_ui_kit::hover::key(("gdm-friend", u.0))), gpui::Role::CheckBox, spoken.into(), on)
                .relative()
                .child(phoenix_ui_kit::hover::fade_layer(
                    phoenix_ui_kit::hover::key(("gdm-friend", u.0)),
                    gpui::transparent_black(),
                    tk(idx::BACKGROUND_MOD_SUBTLE),
                    200,
                    phoenix_ui_kit::hover::EASE,
                    8.,
                ))
                .h(z(48.))
                .p(z(8.))
                .rounded(z(8.))
                .cursor_pointer()
                .text_color(tk(idx::TEXT_MUTED))
                .hover(|s| s.text_color(tk(idx::TEXT_STRONG)))
                .flex()
                .items_center()
                .gap(z(8.))
                .on_click(cx.listener(move |a, _, _, cx| {
                    if let Some(p) = a.group_dm_slot().as_mut() {
                        if let Some(i) = p.picked.iter().position(|x| *x == u) {
                            p.picked.remove(i);
                        } else if picker_room(p.picked.len(), p.with.len()) > 0 {
                            p.picked.push(u);
                        }
                    }
                    cx.notify();
                }))
                .child(avatar(user, 32.))
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .gap(z(6.))
                        .items_baseline()
                        .child(div().text_size(z(16.)).child(user.map(|u| u.display_name.clone()).unwrap_or_default()))
                        .child(div().text_size(z(14.)).text_color(tk(idx::TEXT_MUTED)).child(user.map(|u| u.name.clone()).unwrap_or_default())),
                )
                .child(
                    div()
                        .size(z(22.))
                        .rounded(z(4.))
                        .border_1()
                        .border_color(tk(idx::INTERACTIVE_TEXT_DEFAULT))
                        .when(on, |d| d.bg(tk(idx::CONTROL_BRAND_FOREGROUND)).border_color(tk(idx::CONTROL_BRAND_FOREGROUND)))
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_color(gpui::white())
                        .when(on, |d| d.child("✓")),
                ),
        );
    }
    let (title, label) = picker_texts(p.channel.is_some(), p.group, p.picked.len());
    let can = !p.picked.is_empty() && !p.sending;
    let new = p.channel.is_none();
    let e = cx.entity();
    let close: phoenix_ui_kit::modal::Action = std::rc::Rc::new(move |_, cx| {
        e.update(cx, |a, cx| {
            *a.group_dm_slot() = None;
            cx.notify();
        })
    });
    let card = div()
        .w(z(440.))
        .rounded(z(8.))
        .overflow_hidden()
        .bg(c(Palette::BG_PRIMARY))
        .shadow_lg()
        .flex()
        .flex_col()
        .child(
            div()
                .p(z(16.))
                .flex()
                .flex_col()
                .gap(z(4.))
                .child(div().text_size(z(20.)).font_weight(FontWeight::SEMIBOLD).text_color(c(Palette::TEXT_HEADER)).child(title))
                .child(div().text_size(z(12.)).text_color(c(Palette::TEXT_MUTED)).child(if left == 1 { phoenix_i18n::t!("groupdm.left_one") } else { phoenix_i18n::t!("groupdm.left_many", left = left) }))
                .child(
                    div()
                        .mt(z(12.))
                        .h(z(40.))
                        .px(z(8.))
                        .rounded(z(4.))
                        .bg(c(Palette::INPUT_BG))
                        .flex()
                        .items_center()
                        .text_size(z(16.))
                        .when_some(p.search.clone(), |d, s| d.child(Input::new(&s).aria_label(phoenix_i18n::t!("groupdm.placeholder")).appearance(false).bordered(false))),
                ),
        )
        .child(
            div().px(z(8.)).child(
                phoenix_ui_kit::scrollbar::host(phoenix_ui_kit::scrollbar::Bar::AutoFade)
                    .h(z(240.))
                    .child(list)
                    .children(phoenix_ui_kit::scrollbar::bar_for("gdm-list", phoenix_ui_kit::scrollbar::Bar::AutoFade)),
            ),
        )
        .child({
            let cancel = close.clone();
            div()
                .p(z(16.))
                .border_t_1()
                .border_color(c(Palette::DIVIDER))
                .flex()
                .gap(z(8.))
                .when(new, |d| {
                    d.child(
                        phoenix_ui_kit::controls::button("gdm-cancel", phoenix_i18n::t!("common.cancel"), phoenix_ui_kit::controls::BtnKind::Secondary)
                            .flex_1()
                            .on_click(move |_, w, cx| cancel(w, cx)),
                    )
                })
                .child(
                    phoenix_ui_kit::controls::button("gdm-create", label, phoenix_ui_kit::controls::BtnKind::Primary)
                        .flex_1()
                        .when(can, |d| d.on_click(cx.listener(|a, _, _, cx| a.create_group_dm(cx))))
                        .when(!can, |d| d.opacity(0.5).cursor_not_allowed()),
                )
        });
    Some(phoenix_ui_kit::modal::frame("group-dm-modal", close, card))
}

