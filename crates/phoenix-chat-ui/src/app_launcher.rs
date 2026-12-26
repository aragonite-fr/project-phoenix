use std::cell::{Cell, RefCell};

use gpui::{AnyElement, Bounds, Context, Entity, FontWeight, IntoElement, ParentElement, Pixels, SharedString, Styled, Window, div, img, prelude::*, px};
use gpui_component::input::{InputEvent, InputState};
use serde_json::Value;

use phoenix_backend::backend::Backend as _;
use phoenix_backend::types::commands::SlashCommand;
use phoenix_host::AppHost;
pub use phoenix_home_ui::app_launcher::*;
pub use phoenix_home_ui::app_launcher_view::{app_icon, details, header};
use phoenix_model::Id;
use phoenix_theme::generated::idx;
use phoenix_ui_kit::scrollbar;

use crate::tk;

pub trait LauncherHost: AppHost + phoenix_home_ui::slices::UiSlices {
    fn launcher_guild(&self) -> Option<Id>;
    fn launcher_prepare(&mut self, cx: &mut Context<Self>);
    fn launcher_commands(&self, cx: &gpui::App) -> Vec<SlashCommand>;
    fn launcher_stub(&mut self, what: &str, cx: &mut Context<Self>);
    fn launcher_activity(&mut self, application: Id, name: SharedString, cx: &mut Context<Self>);
}

pub const W: f32 = 500.;
pub const H: f32 = 680.;
const ROWS: usize = 4;

struct Open {
    input: Entity<InputState>,
    _sub: gpui::Subscription,
    voice: bool,
}

thread_local! {
    static OPEN: RefCell<Option<Open>> = const { RefCell::new(None) };
    static DATA: RefCell<Option<Vec<Collection>>> = const { RefCell::new(None) };
    static REQUESTED: Cell<bool> = const { Cell::new(false) };
    static EXPANDED: RefCell<Vec<SharedString>> = const { RefCell::new(Vec::new()) };
    static ANCHOR: Cell<Option<Bounds<Pixels>>> = const { Cell::new(None) };
    static PENDING_VOICE: Cell<bool> = const { Cell::new(false) };
    static SHELF: RefCell<Option<Collection>> = const { RefCell::new(None) };
    static SHELF_GUILD: Cell<Option<Option<u64>>> = const { Cell::new(None) };
}

pub fn voice_open() -> bool {
    PENDING_VOICE.get() || OPEN.with(|o| o.borrow().as_ref().is_some_and(|o| o.voice))
}

pub fn open_activities<H: LauncherHost>(app: &mut H, cx: &mut Context<H>) {
    if voice_open() {
        PENDING_VOICE.set(false);
        OPEN.with(|o| o.borrow_mut().take());
        cx.notify();
        return;
    }
    OPEN.with(|o| o.borrow_mut().take());
    PENDING_VOICE.set(true);
    let guild = app.launcher_guild().map(|g| g.0);
    if SHELF_GUILD.get() != Some(guild) {
        SHELF_GUILD.set(Some(guild));
        SHELF.with(|s| *s.borrow_mut() = None);
        let fut = app.backend().activity_shelf(guild.map(Id));
        cx.spawn(async move |this, cx| {
            let v = fut.await.unwrap_or(Value::Null);
            let col = parse_shelf(&v, phoenix_i18n::t!("launcher.activities"));
            if col.is_none() {
                SHELF_GUILD.set(None);
            }
            SHELF.with(|s| *s.borrow_mut() = col);
            let _ = this.update(cx, |_, cx| cx.notify());
        })
        .detach();
    }
    cx.notify();
}

fn make_input<H: LauncherHost>(window: &mut Window, cx: &mut Context<H>, voice: bool) {
    let input = cx.new(|cx| InputState::new(window, cx).placeholder(phoenix_i18n::t!("launcher.search")));
    let sub = cx.subscribe_in(&input, window, |_, _, ev: &InputEvent, _, cx| {
        if matches!(ev, InputEvent::Change) {
            cx.notify();
        }
    });
    input.update(cx, |s, cx| s.focus(window, cx));
    OPEN.with(|o| *o.borrow_mut() = Some(Open { input, _sub: sub, voice }));
}

pub fn is_open() -> bool {
    OPEN.with(|o| o.borrow().is_some())
}

pub fn anchor_probe() -> impl IntoElement {
    gpui::canvas(|b, _, _| ANCHOR.set(Some(b)), |_, _, _, _| {}).absolute().top_0().left_0().size_full()
}

pub fn toggle<H: LauncherHost>(app: &mut H, window: &mut Window, cx: &mut Context<H>) {
    if is_open() {
        close(app, window, cx);
        return;
    }
    PENDING_VOICE.set(false);
    make_input(window, cx, false);
    EXPANDED.with(|e| e.borrow_mut().clear());
    app.launcher_prepare(cx);
    if !REQUESTED.with(|r| r.replace(true)) {
        let fut = app.backend().app_directory_collections(phoenix_i18n::locale().to_owned());
        cx.spawn(async move |this, cx| {
            let v = fut.await.unwrap_or(Value::Null);
            let cols = parse(&v);
            if cols.is_empty() {
                REQUESTED.set(false);
            }
            DATA.with(|d| *d.borrow_mut() = Some(cols));
            let _ = this.update(cx, |_, cx| cx.notify());
        })
        .detach();
    }
    cx.notify();
}

pub fn close<H: LauncherHost>(app: &mut H, window: &mut Window, cx: &mut Context<H>) -> bool {
    let pending = PENDING_VOICE.replace(false);
    let was = OPEN.with(|o| o.borrow_mut().take());
    if let Some(o) = &was
        && !o.voice
    {
        app.composer().clone().update(cx, |s, cx| s.focus(window, cx));
    }
    if was.is_some() || pending {
        cx.notify();
    }
    was.is_some() || pending
}

fn pick<H: LauncherHost>(a: &LauncherApp, cx: &mut Context<H>) -> impl Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static {
    let name = a.name.clone();
    let id = a.id;
    cx.listener(move |app, _, w, cx| picked(app, Id(id), name.clone(), w, cx))
}

pub fn picked<H: LauncherHost>(app: &mut H, application: Id, name: SharedString, window: &mut Window, cx: &mut Context<H>) {
    if voice_open() {
        close(app, window, cx);
        app.launcher_activity(application, name, cx);
    } else {
        app.launcher_stub(&name, cx)
    }
}

fn app_label(a: &LauncherApp) -> SharedString {
    if a.description.is_empty() { a.name.clone() } else { format!("{}, {}", a.name, a.description).into() }
}

fn card<H: LauncherHost>(i: usize, a: &LauncherApp, cx: &mut Context<H>) -> AnyElement {
    let banner = div().w_full().h(px(126.)).flex_none().bg(tk(idx::BACKGROUND_SURFACE_HIGHEST)).when_some(a.cover.clone(), |d, u| d.child(img(u).size_full().object_fit(gpui::ObjectFit::Cover)));
    div()
        .id(SharedString::from(format!("launcher-card-{}-{i}", a.id)))
        .w(px(224.))
        .h(px(180.))
        .rounded(px(12.))
        .overflow_hidden()
        .bg(tk(idx::BACKGROUND_SURFACE_HIGH))
        .hover(|s| s.bg(tk(idx::INTERACTIVE_BACKGROUND_HOVER)))
        .active(|s| s.bg(tk(idx::INTERACTIVE_BACKGROUND_ACTIVE)))
        .cursor_pointer()
        .flex()
        .flex_col()
        .child(banner)
        .child(div().p(px(8.)).flex().items_center().gap(px(12.)).child(app_icon(a, 38.)).child(details(a)))
        .map(|d| phoenix_ui_kit::a11y::named(d, gpui::Role::Button, || app_label(a)))
        .on_click(pick(a, cx))
        .into_any_element()
}

fn rows<H: LauncherHost>(apps: &[LauncherApp], cx: &mut Context<H>) -> AnyElement {
    let n = apps.len();
    div()
        .flex()
        .flex_col()
        .children(apps.iter().enumerate().map(|(i, a)| {
            let (first, last) = (i == 0, i + 1 == n);
            div()
                .id(SharedString::from(format!("launcher-row-{}-{i}", a.id)))
                .h(px(64.))
                .p(px(12.))
                .flex()
                .items_center()
                .gap(px(12.))
                .bg(tk(idx::BACKGROUND_SURFACE_HIGH))
        .hover(|s| s.bg(tk(idx::INTERACTIVE_BACKGROUND_HOVER)))
        .active(|s| s.bg(tk(idx::INTERACTIVE_BACKGROUND_ACTIVE)))
                .when(first, |d| d.rounded_tl(px(12.)).rounded_tr(px(12.)))
                .when(last, |d| d.rounded_bl(px(12.)).rounded_br(px(12.)))
                .when(!last, |d| d.border_b_1().border_color(tk(idx::BACKGROUND_MOD_SUBTLE)))
                .cursor_pointer()
                .child(app_icon(a, 40.))
                .child(details(a))
                .map(|d| phoenix_ui_kit::a11y::named(d, gpui::Role::Button, || app_label(a)))
                .on_click(pick(a, cx))
        }))
        .into_any_element()
}

fn section<H: LauncherHost>(ix: usize, col: &Collection, cx: &mut Context<H>) -> AnyElement {
    let expanded = EXPANDED.with(|e| e.borrow().contains(&col.title));
    let more = (!col.cards && col.apps.len() > ROWS && !expanded).then(|| {
        let title = col.title.clone();
        div()
            .id(SharedString::from(format!("launcher-more-{}", col.title)))
            .cursor_pointer()
            .text_color(tk(idx::TEXT_BRAND))
            .child(phoenix_i18n::t!("launcher.view_more"))
            .map(|d| phoenix_ui_kit::a11y::named(d, gpui::Role::Button, || format!("{}, {}", phoenix_i18n::t!("launcher.view_more"), col.title).into()))
            .on_click(cx.listener(move |_, _, _, cx| {
                EXPANDED.with(|e| e.borrow_mut().push(title.clone()));
                cx.notify();
            }))
            .into_any_element()
    });
    let body = if col.cards {
        div().flex().flex_wrap().gap(px(12.)).children(col.apps.iter().enumerate().map(|(i, a)| card(i, a, cx))).into_any_element()
    } else {
        let shown = if expanded { col.apps.len() } else { col.apps.len().min(ROWS) };
        rows(&col.apps[..shown], cx)
    };
    div().id(("launcher-section", ix)).flex().flex_col().gap(px(8.)).child(header(col.title.clone(), more)).child(body).into_any_element()
}

fn recents_section<H: LauncherHost>(apps: &[LauncherApp], cx: &mut Context<H>) -> AnyElement {
    let body = div()
        .flex()
        .flex_wrap()
        .gap(px(12.))
        .children(apps.iter().map(|a| {
            div()
                .id(SharedString::from(format!("launcher-recent-{}", a.id)))
                .rounded(px(12.))
                .overflow_hidden()
                .bg(tk(idx::BACKGROUND_SURFACE_HIGH))
                .hover(|s| s.bg(tk(idx::INTERACTIVE_BACKGROUND_HOVER)))
                .active(|s| s.bg(tk(idx::INTERACTIVE_BACKGROUND_ACTIVE)))
                .cursor_pointer()
                .child(app_icon(a, 48.))
                .map(|d| phoenix_ui_kit::a11y::named(d, gpui::Role::Button, || a.name.clone()))
                .on_click(pick(a, cx))
        }))
        .into_any_element();
    div().flex().flex_col().gap(px(8.)).child(header(phoenix_i18n::t!("launcher.recents"), None)).child(body).into_any_element()
}

fn command_rows<H: LauncherHost>(cmds: &[SlashCommand], cx: &mut Context<H>) -> AnyElement {
    let n = cmds.len();
    div()
        .flex()
        .flex_col()
        .children(cmds.iter().enumerate().map(|(i, cmd)| {
            let (first, last) = (i == 0, i + 1 == n);
            let icon = LauncherApp {
                id: 0,
                name: cmd.app_name.clone().into(),
                description: SharedString::default(),
                icon: cmd.app_icon.clone().map(Into::into),
                cover: None,
            };
            let cmd_name = cmd.name.clone();
            let spoken: Option<SharedString> = phoenix_ui_kit::a11y::on().then(|| format!("/{}, {}, {}", cmd.name, cmd.app_name, cmd.description).into());
            div()
                .id(SharedString::from(format!("launcher-cmd-{i}-{}", cmd.name)))
                .h(px(64.))
                .p(px(12.))
                .flex()
                .items_center()
                .gap(px(12.))
                .bg(tk(idx::BACKGROUND_SURFACE_HIGH))
        .hover(|s| s.bg(tk(idx::INTERACTIVE_BACKGROUND_HOVER)))
        .active(|s| s.bg(tk(idx::INTERACTIVE_BACKGROUND_ACTIVE)))
                .when(first, |d| d.rounded_tl(px(12.)).rounded_tr(px(12.)))
                .when(last, |d| d.rounded_bl(px(12.)).rounded_br(px(12.)))
                .when(!last, |d| d.border_b_1().border_color(tk(idx::BACKGROUND_MOD_SUBTLE)))
                .cursor_pointer()
                .child(app_icon(&icon, 40.))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .h(px(20.))
                                .flex()
                                .items_center()
                                .gap(px(8.))
                                .child(
                                    div()
                                        .text_size(px(16.))
                                        .line_height(px(20.))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(tk(idx::TEXT_STRONG))
                                        .truncate()
                                        .child(format!("/{}", cmd.name)),
                                )
                                .child(
                                    div()
                                        .flex_none()
                                        .text_size(px(12.))
                                        .line_height(px(16.))
                                        .text_color(tk(idx::TEXT_MUTED))
                                        .child(cmd.app_name.clone()),
                                ),
                        )
                        .child(
                            div()
                                .h(px(18.))
                                .text_size(px(14.))
                                .line_height(px(18.))
                                .text_color(tk(idx::TEXT_SUBTLE))
                                .truncate()
                                .child(cmd.description.clone()),
                        ),
                )
                .map(|d| match spoken {
                    Some(s) => phoenix_ui_kit::a11y::named(d, gpui::Role::Button, || s),
                    None => d,
                })
                .on_click(cx.listener(move |app, _, window, cx| {
                    let v = format!("/{cmd_name} ");
                    app.composer().clone().update(cx, |s, cx| {
                        s.set_value(v, window, cx);
                        s.focus(window, cx);
                    });
                    close(app, window, cx);
                }))
        }))
        .into_any_element()
}

pub fn render<H: LauncherHost>(app: &H, window: &mut Window, cx: &mut Context<H>) -> Option<AnyElement> {
    if PENDING_VOICE.replace(false) {
        make_input(window, cx, true);
    }
    let (input, voice) = OPEN.with(|o| o.borrow().as_ref().map(|o| (o.input.clone(), o.voice)))?;
    let vp = window.viewport_size();
    let (vw, vh) = (f32::from(vp.width), f32::from(vp.height));
    let (left, top, h) = if voice {
        let h = H.min(vh - 16.).max(200.);
        (((vw - W) / 2.).max(8.), ((vh - h) / 2.).max(8.), h)
    } else {
        let (right, bottom) = ANCHOR.get().map_or((vw - 16., vh - 75.), |b| (f32::from(b.right()), f32::from(b.top()) - 8.));
        let h = if bottom - 8. < H { (bottom - 8.).max(200.) } else { H };
        ((right - W).max(8.), bottom - h, h)
    };
    if voice {
        let shelf = SHELF.with(|s| s.borrow().clone());
        let q = input.read(cx).value().to_string();
        let content: Vec<AnyElement> = match shelf {
            None => vec![],
            Some(col) if !q.trim().is_empty() => {
                let hits = search(std::slice::from_ref(&col), &q);
                if hits.is_empty() {
                    vec![div().pt(px(24.)).text_center().text_size(px(16.)).text_color(tk(idx::TEXT_SUBTLE)).child(phoenix_i18n::t!("launcher.no_results")).into_any_element()]
                } else {
                    vec![rows(&hits, cx)]
                }
            }
            Some(col) => vec![section(0, &col, cx)],
        };
        return Some(shell(left, top, h, &input, content, cx));
    }
    let q = input.read(cx).value().to_string();
    let cmds = app.launcher_commands(cx);
    let freq_ids: Vec<u64> = cx
        .try_global::<phoenix_pickers_ui::state::Pickers>()
        .and_then(|p| p.frecency.as_ref())
        .map(|f| f.applications.clone())
        .unwrap_or_default();
    let content: Vec<AnyElement> = DATA.with(|d| match d.borrow().as_ref() {
        None => vec![],
        Some(cols) if !q.trim().is_empty() => {
            let app_hits = search(cols, &q);
            let cmd_hits = search_commands(&cmds, &q);
            if app_hits.is_empty() && cmd_hits.is_empty() {
                vec![div().pt(px(24.)).text_center().text_size(px(16.)).text_color(tk(idx::TEXT_SUBTLE)).child(phoenix_i18n::t!("launcher.no_results")).into_any_element()]
            } else {
                let mut sections = Vec::new();
                if !app_hits.is_empty() {
                    if !cmd_hits.is_empty() {
                        sections.push(div().flex().flex_col().gap(px(8.)).child(header(phoenix_i18n::t!("launcher.apps"), None)).child(rows(&app_hits, cx)).into_any_element());
                    } else {
                        sections.push(rows(&app_hits, cx));
                    }
                }
                if !cmd_hits.is_empty() {
                    sections.push(div().flex().flex_col().gap(px(8.)).child(header(phoenix_i18n::t!("launcher.commands"), None)).child(command_rows(&cmd_hits, cx)).into_any_element());
                }
                sections
            }
        }
        Some(cols) => {
            let mut sections = Vec::new();
            let recent_apps = recents(&freq_ids, cols, &cmds);
            if !recent_apps.is_empty() {
                sections.push(recents_section(&recent_apps, cx));
            }
            sections.extend(cols.iter().enumerate().map(|(i, c)| section(i, c, cx)));
            sections
        }
    });
    Some(shell(left, top, h, &input, content, cx))
}

fn shell<H: LauncherHost>(left: f32, top: f32, h: f32, input: &Entity<InputState>, content: Vec<AnyElement>, cx: &mut Context<H>) -> AnyElement {
    div()
        .id("launcher-layer")
        .absolute()
        .inset_0()
        .occlude()
        .on_mouse_down(
            gpui::MouseButton::Left,
            cx.listener(|a, _, w, cx| {
                close(a, w, cx);
            }),
        )
        .child(
            div()
                .id("launcher")
                .map(|d| phoenix_ui_kit::a11y::named(d, gpui::Role::Dialog, || phoenix_i18n::t!("launcher.apps")))
                .absolute()
                .left(px(left))
                .top(px(top))
                .w(px(W))
                .h(px(h))
                .rounded(px(8.))
                .bg(tk(idx::BACKGROUND_BASE_LOWER))
                .shadow(phoenix_ui_kit::shadow::popout_shadow())
                .overflow_hidden()
                .flex()
                .flex_col()
                .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(div().flex_none().p(px(16.)).flex().child(phoenix_pickers_ui::parts::search_box(input, phoenix_i18n::t!("launcher.search"))))
                .child(
                    scrollbar::host(scrollbar::Bar::ThinFade)
                        .flex_1()
                        .min_h_0()
                        .child(
                            div()
                                .id("launcher-scroll")
                                .flex_1()
                                .min_h_0()
                                .overflow_y_scroll()
                                .track_scroll(&scrollbar::handle("launcher-scroll"))
                                .px(px(16.))
                                .pb(px(16.))
                                .flex()
                                .flex_col()
                                .gap(px(32.))
                                .children(content),
                        )
                        .children(scrollbar::bar_for("launcher-scroll", scrollbar::Bar::ThinFade)),
                ),
        )
        .into_any_element()
}
