use std::rc::Rc;

use chrono::Local;
use gpui::{AnyElement, App, Context, IntoElement, ParentElement, SharedString, Styled, div, prelude::*};
use phoenix_host::AppHost;
use phoenix_model::Id;
use phoenix_modals_ui::{
    card::{card, close_action},
    fields::field_label,
};
use phoenix_theme::{c, generated::idx, tok, z};
use phoenix_ui_kit::{
    context_menu::MenuItem,
    controls::{BtnKind, button},
    tag::Tag as _,
};

use crate::scheduled::*;

pub trait ScheduledHost: AppHost {
    fn with_picker(f: &mut dyn FnMut(&mut Picker));
    fn drop_modal();
    fn restore_poll(at: Option<Option<i64>>);
    fn close_attach_menu(&mut self);
    fn open_schedule(&mut self, channel: Id, cx: &mut Context<Self>);
    fn reschedule(&mut self, id: Id, at: i64, cx: &mut Context<Self>);
}

thread_local! {
    static LIST_SCROLL: gpui::ScrollHandle = gpui::ScrollHandle::new();
}

pub fn menu_items<H: ScheduledHost>(e: &gpui::Entity<H>, channel: Id) -> Vec<MenuItem> {
    let mut items: Vec<MenuItem> = presets(Local::now())
        .into_iter()
        .map(|(key, at)| {
            let e = e.clone();
            MenuItem::action(phoenix_i18n::t!(key), None, move |_, _, cx: &mut App| {
                set_draft(channel, Some(at));
                e.update(cx, |a, cx| {
                    a.close_attach_menu();
                    cx.notify();
                });
            })
        })
        .collect();
    items.push(MenuItem::Separator);
    let e = e.clone();
    items.push(MenuItem::action(
        phoenix_i18n::t!("sched.custom"),
        None,
        move |_, _, cx: &mut App| {
            e.update(cx, |a, cx| {
                a.close_attach_menu();
                a.open_schedule(channel, cx)
            })
        },
    ));
    items
}

pub fn bar<H: ScheduledHost>(app: &H, cx: &mut Context<H>) -> Option<AnyElement> {
    let ch = app.selected_channel()?;
    let at = draft(ch)?;
    Some(
        div()
            .id("sched-bar")
            .map(|d| phoenix_ui_kit::a11y::named(d, gpui::Role::Button, || bar_text(at)))
            .h(z(34.))
            .rounded_t(z(8.))
            .flex()
            .items_center()
            .cursor_pointer()
            .on_click(cx.listener(move |a, _, _, cx| a.open_schedule(ch, cx)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .ml(z(16.))
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .text_size(z(14.))
                    .line_height(z(18.))
                    .text_color(c(tok(idx::TEXT_DEFAULT)))
                    .child(bar_text(at)),
            )
            .child(
                div()
                    .id("sched-clear")
                    .map(|d| phoenix_ui_kit::a11y::named(d, gpui::Role::Button, || phoenix_i18n::t!("sched.clear")))
                    .mr(z(4.))
                    .px(z(12.))
                    .h(z(32.))
                    .flex()
                    .items_center()
                    .cursor_pointer()
                    .on_click(cx.listener(move |_, _, _, cx| {
                        cx.stop_propagation();
                        set_draft(ch, None);
                        cx.notify();
                    }))
                    .child(
                        gpui::svg()
                            .path(phoenix_theme::icons::path("close"))
                            .size(z(16.))
                            .text_color(c(tok(idx::INTERACTIVE_TEXT_DEFAULT))),
                    ),
            )
            .into_any_element(),
    )
}

fn field<H: ScheduledHost>(
    id: &'static str,
    value: SharedString,
    open: bool,
    which: u8,
    cx: &mut Context<H>,
) -> gpui::Stateful<gpui::Div> {
    let spoken = phoenix_ui_kit::a11y::on().then(|| value.clone());
    let base = if which == 0 {
        date_field(id, value)
    } else {
        phoenix_ui_kit::controls::select_field(id, phoenix_i18n::t!("sched.time"), value)
    };
    let base = match spoken {
        Some(value) => phoenix_ui_kit::a11y::named(base, gpui::Role::ComboBox, || phoenix_i18n::t(if which == 0 { "sched.date" } else { "sched.time" }, &[]))
            .aria_value(value)
            .aria_expanded(open),
        None => base,
    };
    base.tag(move || id.into())
        .when(open, |d| d.border_color(c(tok(idx::INPUT_BORDER_ACTIVE))))
        .on_click(cx.listener(move |_, _, _, cx| {
            let mut at = None;
            H::with_picker(&mut |p| {
                    p.open = if p.open == Some(which) {
                        None
                    } else {
                        Some(which)
                    };
                    p.month = None;
                    at = (p.open == Some(1)).then_some(p.at);
            });
            if let Some(at) = at {
                let ix = slots(local(at).date_naive())
                    .iter()
                    .position(|t| *t == at)
                    .unwrap_or(0);
                LIST_SCROLL.with(|h| h.scroll_to_top_of_item(ix));
            }
            cx.notify();
        }))
}

fn list<H: ScheduledHost>(options: Vec<(SharedString, i64, bool)>, cx: &mut Context<H>) -> AnyElement {
    let scroll = LIST_SCROLL.with(|h| h.clone());
    time_list(
        options,
        &scroll,
        Rc::new(|at| {
            set_picker::<H>(|p| {
                p.at = at;
                p.open = None;
            })
        }),
        cx,
    )
}

fn set_picker<H: ScheduledHost>(f: impl FnOnce(&mut Picker)) {
    let mut f = Some(f);
    H::with_picker(&mut |p| {
        if let Some(f) = f.take() {
            f(p);
        }
    });
}

fn calendar<H: ScheduledHost>(p: &Picker, now: i64, cx: &mut Context<H>) -> AnyElement {
    let (first, last) = p.bounds(now);
    let pick: Rc<dyn Fn(CalPick)> = Rc::new(|pk| {
        set_picker::<H>(|p| match pk {
            CalPick::Day(d) => {
                p.at = with_day(p.at, d);
                p.open = None;
                p.month = None;
            }
            CalPick::Month(m) => p.month = Some(m),
        })
    });
    calendar_view(
        local(p.at).date_naive(),
        p.month,
        first,
        last,
        now,
        pick,
        cx,
    )
}

pub fn render<H: ScheduledHost>(p: &Picker, cx: &mut Context<H>) -> AnyElement {
    let now = Local::now().timestamp();
    let cur = local(p.at);
    let err = p.problem(now);
    let time_opts = slots(cur.date_naive())
        .into_iter()
        .map(|t| {
            (
                SharedString::from(phoenix_i18n::clock(local(t))),
                t,
                t == p.at,
            )
        })
        .collect();
    let date = div()
        .flex_1()
        .relative()
        .flex()
        .flex_col()
        .child(field_label(phoenix_i18n::t!("sched.date"), true))
        .child(field(
            "sched-date",
            phoenix_i18n::medium_date(cur.date_naive()).into(),
            p.open == Some(0),
            0,
            cx,
        ))
        .when(p.open == Some(0), |d| {
            d.child(div().relative().child(calendar(p, now, cx)))
        });
    let time = div()
        .flex_1()
        .relative()
        .flex()
        .flex_col()
        .child(field_label(phoenix_i18n::t!("sched.time"), true))
        .child(field(
            "sched-time",
            p.time_label(),
            p.open == Some(1),
            1,
            cx,
        ))
        .when_some(err, |d, k| {
            d.child(
                div()
                    .mt(z(8.))
                    .text_size(z(12.))
                    .line_height(z(16.))
                    .text_color(c(tok(idx::TEXT_FEEDBACK_CRITICAL)))
                    .child(phoenix_i18n::t!(k)),
            )
        })
        .when(p.open == Some(1), |d| {
            d.child(div().relative().child(list(time_opts, cx)))
        });
    let body = div().flex().gap(z(16.)).pb(z(16.)).child(date).child(time);
    let (channel, at, editing, existing, reminder, poll) = (
        p.channel,
        p.at,
        p.editing && p.existing.is_none(),
        p.existing,
        p.reminder,
        p.poll,
    );
    let close = close_action(cx);
    let secondary = if editing {
        phoenix_i18n::t!("sched.clear")
    } else {
        phoenix_i18n::t!("common.cancel")
    };
    let (title, primary) = if reminder.is_some() {
        (
            phoenix_i18n::t!("msg.remind_custom_title"),
            phoenix_i18n::t!("common.save"),
        )
    } else if existing.is_some() {
        (phoenix_i18n::t!("sched.update_title"), phoenix_i18n::t!("sched.update"))
    } else {
        (phoenix_i18n::t!("sched.title"), phoenix_i18n::t!("sched.set"))
    };
    let footer = div()
        .w_full()
        .flex()
        .gap(z(8.))
        .child(
            button("sched-cancel", secondary, BtnKind::Secondary)
                .flex_1()
                .on_click(move |_, w, cx| {
                    if poll {
                        H::drop_modal();
                        H::restore_poll(editing.then_some(None));
                        w.refresh();
                        return;
                    }
                    if editing {
                        set_draft(channel, None);
                    }
                    close(w, cx)
                }),
        )
        .child(
            button("sched-set", primary, BtnKind::Primary)
                .flex_1()
                .when(err.is_some(), |d| d.opacity(0.5).cursor_default())
                .on_click(cx.listener(move |a, _, _, cx| {
                    if let Some(msg) = reminder {
                        H::drop_modal();
                        a.remind_message(channel, msg, at.max(0) as u64, cx);
                    } else if problem(at, Local::now().timestamp()).is_none() && poll {
                        H::drop_modal();
                        H::restore_poll(Some(Some(at)));
                    } else if problem(at, Local::now().timestamp()).is_none() {
                        H::drop_modal();
                        match existing {
                            Some(id) => a.reschedule(id, at, cx),
                            None => set_draft(channel, Some(at)),
                        }
                    }
                    cx.notify();
                })),
        );
    card(
        480.,
        title,
        None,
        body.into_any_element(),
        Some(footer.into_any_element()),
        cx,
    )
}
