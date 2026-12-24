use std::rc::Rc;

use gpui::{AnyElement, Context, ListOffset, ParentElement, SharedString, Styled, Window, div, list, prelude::*, px};
use phoenix_backend::backend::Backend;
use phoenix_media::emoji::emoji_element;
use phoenix_text::emoji_table as emoji;
use phoenix_theme::generated::idx;
use phoenix_ui_kit::{icon::{Icon, icon}, scrollbar, tooltip::Tipped as _};

use crate::{
    grid::{BURST_EDU_DELAY, BURST_EDU_KEY, CellEvents, PickItem, Row, SectionIcon, begin_burst_education, burst_education_started, inspector, item_element, newly_badge, popular_badge, rail, rail_guild_icon, rail_item, rail_lock, rail_shell, render_row},
    host::{PickerHost, with_host},
    parts::{empty_state, tk},
    state::Pickers,
};

fn cell_events<H: PickerHost>() -> CellEvents {
    CellEvents {
        hover: Rc::new(|i, w, cx| {
            with_host::<H>(cx, w, move |a, _, cx| {
                if let Some(op) = cx.global_mut::<Pickers>().open.as_mut()
                    && (op.hovered != Some(i) || op.selected != i)
                {
                    op.hovered = Some(i);
                    op.selected = i;
                    a.picker_notify(cx);
                }
            });
        }),
        pick: Rc::new(|item, keep, w, cx| with_host::<H>(cx, w, move |a, w, cx| crate::control::pick(a, item, keep, w, cx))),
    }
}

pub fn render_body<H: PickerHost>(cx: &mut Context<H>) -> AnyElement {
    let p = cx.global::<Pickers>();
    let Some(op) = p.open.as_ref() else { return div().into_any_element() };
    let tone = p.prefs.tone;
    let list_state = op.list.clone();
    let active = op.grid.section_at_row(op.list.logical_scroll_top().item_ix);
    let preview_ix = op.hovered.or(Some(op.selected));
    let preview = preview_ix.and_then(|i| op.grid.items.get(i).cloned());
    let popular = preview_ix.is_some_and(|i| op.grid.top.contains(&i));
    let newly = preview_ix.is_some_and(|i| op.grid.newly.contains(&i));
    let preview_from: Option<SharedString> = match &preview {
        Some(PickItem::Custom(e)) => op.grid.guild_names.iter().find(|(g, _)| *g == e.guild).map(|(_, n)| n.clone()),
        _ => None,
    };
    let preview_guild = preview_from.as_ref().and_then(|n| {
        op.grid.sections.iter().find_map(|s| match &s.icon {
            SectionIcon::Guild(icon, acr) if s.title == *n => Some((icon.clone(), acr.clone())),
            _ => None,
        })
    });
    let empty = op.grid.items.is_empty();
    let searching = op.grid.rows.first().is_some_and(|r| matches!(r, Row::Cells { .. }));

    let mut list_el = rail();
    let mut first_unicode = None;
    if !searching {
        list_el = list_el.child(
            div().flex_none().flex().justify_center().pb(px(8.)).mb(px(8.)).border_b_1().border_color(tk(idx::BORDER_SUBTLE)).child(
                rail_item(("emoji-nitro", 0), false, false, 0.)
                    .child(
                        gpui::svg()
                            .path(phoenix_theme::icons::path("picker/nitro"))
                            .size(px(24.))
                            .text_color(tk(idx::INTERACTIVE_TEXT_DEFAULT)),
                    )
                    .tip(phoenix_i18n::t!("picker.see_nitro_emoji"))
                    .map(|d| phoenix_ui_kit::a11y::named(d, gpui::Role::Button, || phoenix_i18n::t!("picker.see_nitro_emoji"))),
            ),
        );
    }
    if !searching {
        for (si, s) in op.grid.sections.iter().enumerate() {
            let first = s.first_row;
            let is_active = si == active;
            let (guild, content): (bool, AnyElement) = match &s.icon {
                SectionIcon::Top => (
                    false,
                    gpui::svg()
                        .path(phoenix_theme::icons::path("picker/trophy"))
                        .size(px(24.))
                        .text_color(tk(if is_active { idx::INTERACTIVE_TEXT_ACTIVE } else { idx::INTERACTIVE_TEXT_DEFAULT }))
                        .into_any_element(),
                ),
                SectionIcon::Frequent => (
                    false,
                    gpui::svg()
                        .path(phoenix_theme::icons::path("picker/clock"))
                        .size(px(24.))
                        .text_color(tk(if is_active { idx::INTERACTIVE_TEXT_ACTIVE } else { idx::INTERACTIVE_TEXT_DEFAULT }))
                        .into_any_element(),
                ),
                SectionIcon::Category(cat) => {
                    first_unicode.get_or_insert(first);
                    (false, div().when(!is_active, |d| d.opacity(0.6)).child(emoji_element(emoji::CATEGORY_ICON[*cat], 24.)).into_any_element())
                }
                SectionIcon::Guild(icon, acr) => (true, rail_guild_icon(icon, acr)),
            };
            if matches!(s.icon, SectionIcon::Category(0)) && si > 0 {
                list_el = list_el.child(div().flex_none().w(px(32.)).h(px(1.)).mt(px(4.)).mb(px(12.)).bg(tk(idx::BORDER_SUBTLE)));
            }
            let ls = list_state.clone();
            let locked = guild && op.grid.section_locked(si);
            list_el = list_el.child(
                rail_item(("emoji-section", si), guild, is_active, 8.)
                    .on_click(move |_, w, cx| {
                        ls.scroll_to(ListOffset { item_ix: first, offset_in_item: px(0.) });
                        with_host::<H>(cx, w, |_, _, cx| cx.notify());
                    })
                    .child(content)
                    .when(locked, |d| d.child(rail_lock()))
                    .map(|d| phoenix_ui_kit::a11y::named(d, gpui::Role::Button, || phoenix_ui_kit::a11y::locked(s.title.clone(), locked)))
                    .when(phoenix_ui_kit::a11y::on(), |d| d.aria_selected(is_active)),
            );
        }
    }
    let ls = list_state.clone();
    let shortcut = div()
        .id("emoji-unicode-shortcut")
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .on_click(move |_, w, cx| {
            if let Some(f) = first_unicode {
                ls.scroll_to(ListOffset { item_ix: f, offset_in_item: px(0.) });
                with_host::<H>(cx, w, |_, _, cx| cx.notify());
            }
        })
        .map(|d| phoenix_ui_kit::a11y::named(d, gpui::Role::Button, || phoenix_i18n::t!("a11y.emoji_categories")))
        .child(icon(Icon::Emoji, 24., tk(idx::INTERACTIVE_TEXT_DEFAULT)));
    let sidebar = rail_shell(list_el, shortcut);

    let grid_el = if empty {
        empty_state(phoenix_i18n::t!("picker.no_emoji"))
    } else {
        div()
            .relative()
            .size_full()
            .child({
                let ev = cell_events::<H>();
                list(list_state.clone(), move |ix, _w, cx| render_row(ix, &ev, cx)).size_full()
            })
            .children(scrollbar::thin_list_scrollbar("picker-grid", &list_state))
            .into_any_element()
    };

    let footer = match preview {
        Some(item) => inspector(
            Some(item_element(&item, tone, 28.)),
            Some(SharedString::from(format!(":{}:", item.name()))),
            preview_from,
            if popular {
                Some(popular_badge().into_any_element())
            } else if newly {
                Some(newly_badge().into_any_element())
            } else {
                preview_guild.map(|(icon, acr)| div().ml(px(8.)).flex_none().child(rail_guild_icon(&icon, &acr)).into_any_element())
            },
        ),
        None => inspector(None, None, None, None),
    };

    div()
        .size_full()
        .flex()
        .flex_row()
        .when(!searching, |d| d.child(sidebar))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(div().flex_1().min_h_0().when(searching, |d| d.pt(px(8.))).child(grid_el))
                .child(footer),
        )
        .into_any_element()
}

fn start_burst_education<H: PickerHost>(app: &H, cx: &mut Context<H>) {
    if !app.backend().has_premium() || app.local_prefs().flag(BURST_EDU_KEY, false) || burst_education_started() {
        return;
    }
    begin_burst_education();
    cx.spawn(async move |this, cx| {
        let _ = this.update(cx, |a, _| a.picker_mark_burst_education());
        cx.background_executor().timer(BURST_EDU_DELAY).await;
        let _ = this.update(cx, |_, cx| cx.notify());
    })
    .detach();
}

pub fn burst_toggle<H: PickerHost>(app: &H, on: bool, room_above: bool, window: &mut Window, cx: &mut Context<H>) -> AnyElement {
    start_burst_education(app, cx);
    let premium = app.backend().has_premium();
    let reduced = phoenix_base::prefs::reduced_motion();
    crate::grid::burst_toggle(premium, on, room_above, reduced, window, cx)
}
