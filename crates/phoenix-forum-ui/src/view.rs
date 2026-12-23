use std::collections::HashMap;

use gpui::{AnyElement, App, Context, Entity, FontWeight, IntoElement, ParentElement, SharedString, Window, div, img, prelude::*, px};
use gpui_component::input::{Input, InputState, Textarea};
use phoenix_backend::{
    backend::Backend as _,
    perms::has_perm,
    types::commands::{ForumPost, ForumTag, PostFile},
};
use phoenix_model::Id;
use phoenix_theme::{Palette, c, generated::idx, tok, z};
use phoenix_ui_kit::{
    context_menu::MenuItem,
    icon::{Icon, icon},
};

use crate::{
    ForumHost,
    cards::*,
    forum_kit::*,
    state::{ForumCompose, ForumSort, ForumView},
};

thread_local! {
    static SEARCH: std::cell::RefCell<Option<(Id, Entity<InputState>)>> = const { std::cell::RefCell::new(None) };
    static LIST_SCROLL: gpui::ScrollHandle = gpui::ScrollHandle::new();
    static GUIDE_HEIGHT: std::cell::Cell<f32> = const { std::cell::Cell::new(0.) };
    static GRID_WIDTH: std::cell::Cell<f32> = const { std::cell::Cell::new(0.) };
    static SORT_ANCHOR: std::cell::Cell<gpui::Point<gpui::Pixels>> = const { std::cell::Cell::new(gpui::point(gpui::px(330.), gpui::px(170.))) };
    static TAGS_ANCHOR: std::cell::Cell<gpui::Point<gpui::Pixels>> = const { std::cell::Cell::new(gpui::point(gpui::px(900.), gpui::px(170.))) };
    static TAG_PROBE: std::cell::Cell<(f32, f32, f32, bool)> = const { std::cell::Cell::new((0., 0., 0., false)) };
    static TAG_ROW: std::cell::Cell<(bool, f32)> = const { std::cell::Cell::new((false, 0.)) };
}

pub fn search_input(forum: Id) -> Option<Entity<InputState>> {
    SEARCH.with(|s| s.borrow().as_ref().filter(|(f, _)| *f == forum).map(|(_, e)| e.clone()))
}

pub fn set_search_input(forum: Id, input: Entity<InputState>) {
    SEARCH.with(|s| *s.borrow_mut() = Some((forum, input)));
}

pub fn list_scroll() -> gpui::ScrollHandle {
    LIST_SCROLL.with(|h| h.clone())
}

pub trait ForumViewHost: ForumHost {
    fn forums(&self) -> &HashMap<Id, ForumView>;
    fn forums_mut(&mut self) -> &mut HashMap<Id, ForumView>;
    fn forum_compose_slot(&mut self) -> &mut Option<Id>;
    fn forum_open_thread_slot(&mut self) -> &mut Option<phoenix_model::ThreadRef>;
    fn session_pending(&self) -> bool;
    fn thread_parent(&self, thread: Id) -> Option<Id>;
    fn thread_parent_known(&self, thread: Id) -> bool;
    fn cache_channel(&mut self, id: Id, channel: phoenix_model::Channel);
    fn forum_select_channel(&mut self, id: Id, cx: &mut Context<Self>);
    fn forum_select_thread(&mut self, id: Id, cx: &mut Context<Self>);
    fn markdown_body_sm(&self, text: &str) -> AnyElement;
    fn slowmode_label(&self, forum: Id) -> Option<SharedString>;
    fn slowmode_secs(&self, forum: Id) -> Option<u32>;
    fn cooldown_left(&self, forum: Id) -> u64;
    fn emoji_picker_open(&self, forum: Id, cx: &App) -> bool;
    fn composer_button(id: &'static str, icon: Icon, glyph: f32, hover_bg: bool, active: bool) -> gpui::Stateful<gpui::Div>;
    fn edit_post_file(&mut self, forum: Id, ix: usize, cx: &mut Context<Self>);
    fn edit_forum_guidelines(&mut self, forum: Id, cx: &mut Context<Self>);
    fn toggle_emoji_picker(&mut self, forum: Id, window: &mut Window, cx: &mut Context<Self>);

    fn request_forum_compose(&mut self, forum: Id) {
        *self.forum_compose_slot() = Some(forum);
    }
    fn load_forum(&mut self, forum: Id, fresh: bool, cx: &mut Context<Self>) {
        crate::loader::load_forum(self, forum, fresh, cx)
    }
    fn load_archived(&mut self, forum: Id, cx: &mut Context<Self>) {
        crate::loader::load_archived(self, forum, cx)
    }
    fn toggle_forum_tag(&mut self, forum: Id, tag: Id, cx: &mut Context<Self>) {
        crate::loader::toggle_forum_tag(self, forum, tag, cx)
    }
    fn set_forum_sort(&mut self, forum: Id, sort: ForumSort, cx: &mut Context<Self>) {
        crate::loader::set_forum_sort(self, forum, sort, cx)
    }
    fn set_forum_layout(&mut self, forum: Id, gallery: bool, cx: &mut Context<Self>) {
        crate::loader::set_forum_layout(self, forum, gallery, cx)
    }
    fn set_forum_match(&mut self, forum: Id, all: bool, cx: &mut Context<Self>) {
        crate::loader::set_forum_match(self, forum, all, cx)
    }
    fn reset_forum_view(&mut self, forum: Id, cx: &mut Context<Self>) {
        crate::loader::reset_forum_view(self, forum, cx)
    }
    fn clear_forum_tags(&mut self, forum: Id, cx: &mut Context<Self>) {
        crate::loader::clear_forum_tags(self, forum, cx)
    }
    fn pick_compose_files(&mut self, forum: Id, cx: &mut Context<Self>) {
        crate::loader::pick_compose_files(self, forum, cx)
    }
    fn toggle_compose_tag_menu(&mut self, forum: Id, window: &mut Window, cx: &mut Context<Self>) {
        crate::loader::toggle_compose_tag_menu(self, forum, window, cx)
    }
    fn toggle_post_spoiler(&mut self, forum: Id, ix: usize, cx: &mut Context<Self>) {
        crate::loader::toggle_post_spoiler(self, forum, ix, cx)
    }
    fn submit_post(&mut self, forum: Id, cx: &mut Context<Self>) {
        crate::loader::submit_post(self, forum, cx)
    }
}

fn guide_button<H: ForumViewHost>(forum: Id, id: &'static str, cx: &mut Context<H>) -> gpui::Stateful<gpui::Div> {
    use phoenix_ui_kit::tooltip::Tipped as _;
    phoenix_ui_kit::a11y::named(icon_button(id, "forum/book-check"), gpui::Role::Button, || phoenix_i18n::t!("forum.guide"))
        .on_click(cx.listener(move |a, _, _, cx| {
            let v = a.forums_mut().entry(forum).or_default();
            v.guidelines_open = !v.guidelines_open;
            v.guidelines_seen = true;
            cx.notify();
        }))
        .tip(phoenix_i18n::t!("forum.guide"))
}

fn preview_button<H: ForumViewHost>(forum: Id, on: bool, cx: &mut Context<H>) -> gpui::Stateful<gpui::Div> {
    use phoenix_ui_kit::tooltip::Tipped as _;
    phoenix_ui_kit::a11y::named(icon_button("compose-preview", if on { "chat/eye-slash" } else { "chat/eye" }), gpui::Role::Button, || phoenix_i18n::t!("a11y.preview"))
        .on_click(cx.listener(move |a, _, _, cx| {
            if let Some(cmp) = a.forums_mut().get_mut(&forum).and_then(|v| v.compose.as_mut()) {
                cmp.previewing = !cmp.previewing;
            }
            cx.notify();
        }))
        .tip(if on { phoenix_i18n::t!("forum.preview_exit") } else { phoenix_i18n::t!("forum.preview") })
}

fn compose_counter<H: ForumViewHost>(app: &H, comp: &ForumCompose, cx: &gpui::App) -> Option<AnyElement> {
    use phoenix_ui_kit::tooltip::Tipped as _;
    let len = comp.body.read(cx).value().chars().count() as i64;
    let (remaining, show) = phoenix_chat_ui::composer::char_count(app.backend().has_premium(), len);
    show.then(|| {
        div()
            .id("compose-count")
            .flex()
            .items_center()
            .text_size(z(14.))
            .line_height(z(18.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(c(tok(if remaining < 0 { idx::TEXT_FEEDBACK_CRITICAL } else { idx::TEXT_DEFAULT })))
            .child(SharedString::from(remaining.to_string()))
            .tip(counter_tip(remaining))
            .into_any_element()
    })
}

fn compose_slowmode<H: ForumViewHost>(app: &H, forum: Id) -> Option<AnyElement> {
    use phoenix_ui_kit::tooltip::Tipped as _;
    let text = app.slowmode_label(forum)?;
    let secs = app.slowmode_secs(forum)?;
    let muted = c(tok(idx::TEXT_MUTED));
    Some(
        div()
            .id("compose-slowmode")
            .flex()
            .items_center()
            .overflow_hidden()
            .whitespace_nowrap()
            .child(gpui::svg().path(phoenix_theme::icons::path("chat/timer")).size(z(12.)).flex_none().mr(z(4.)).text_color(muted))
            .child(div().text_size(z(14.)).line_height(z(18.)).text_color(muted).child(text))
            .tip(phoenix_chat_ui::composer::slowmode_tip_in(secs, true))
            .into_any_element(),
    )
}

fn compose_tag_menu<H: ForumViewHost>(app: &H, cx: &mut Context<H>) -> Option<AnyElement> {
    let forum = open_forum(app)?;
    let v = app.forums().get(&forum)?;
    let comp = v.compose.as_ref()?;
    let (input, _) = comp.tag_menu.as_ref()?;
    let query = input.read(cx).value().to_lowercase();
    let full = comp.tags.len() >= 5;
    let moderator = app.selected_guild().is_some_and(|g| has_perm(app.backend().guild_permissions(g), 1 << 34));
    let tags = app.backend().forum_tags(forum);
    let rows: Vec<AnyElement> = tags
        .iter()
        .filter(|t| moderator || !t.moderated)
        .filter(|t| fuzzy_match(&query, &t.name.to_lowercase()))
        .map(|t| {
            let id = t.id;
            let on = comp.tags.contains(&id);
            let disabled = full && !on;
            div()
                .id(("compose-tag-option", id.0))
                .h(z(40.))
                .mb(z(4.))
                .px(z(8.))
                .rounded(z(4.))
                .flex()
                .items_center()
                .flex_none()
                .cursor_pointer()
                .when(on, |d| d.bg(c(tok(idx::INTERACTIVE_BACKGROUND_SELECTED))))
                .when(!disabled, |d| d.hover(|s| s.bg(c(tok(idx::INTERACTIVE_BACKGROUND_HOVER)))))
                .when(disabled, |d| d.opacity(0.3).cursor_not_allowed())
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(z(8.))
                        .child(match t.emoji.clone() {
                            Some(e) => phoenix_media::emoji::emoji_element(&e, 24.).into_any_element(),
                            None => gpui::svg().path(phoenix_theme::icons::path("forum/tag")).size(z(24.)).flex_none().text_color(c(tok(idx::INTERACTIVE_TEXT_DEFAULT))).into_any_element(),
                        })
                        .child(
                            div()
                                .text_size(z(16.))
                                .line_height(z(20.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(c(tok(idx::TEXT_DEFAULT)))
                                .whitespace_nowrap()
                                .child(t.name.clone()),
                        ),
                )
                .when(!disabled, |d| {
                    d.on_click(cx.listener(move |a, _, _, cx| {
                        if let Some(cmp) = a.forums_mut().get_mut(&forum).and_then(|v| v.compose.as_mut()) {
                            cmp.tags = toggle_tag(&cmp.tags, id);
                            cmp.tag_menu = None;
                        }
                        cx.notify();
                    }))
                })
                .into_any_element()
        })
        .collect();
    let at = MORE_TAGS_ANCHOR.with(|a| a.get());
    let card = div()
        .id("compose-tag-menu")
        .occlude()
        .w(z(250.))
        .rounded(z(8.))
        .overflow_hidden()
        .bg(c(tok(idx::MODAL_BACKGROUND)))
        .border_1()
        .border_color(c(tok(idx::BORDER_SUBTLE)))
        .shadow(phoenix_ui_kit::shadow::shadow_medium())
        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(
            div()
                .p(z(8.))
                .child(div().pb(z(8.)).child(phoenix_modals_ui::server_settings::kit::search_box(Some(input)).h(z(32.))))
                .child(div().id("compose-tag-list").max_h(z(230.)).overflow_y_scroll().py(z(8.)).flex().flex_col().children(rows)),
        );
    Some(
        gpui::deferred(
            div()
                .id("compose-tag-backdrop")
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .occlude()
                .on_mouse_down(
                    gpui::MouseButton::Left,
                    cx.listener(move |a, _, _, cx| {
                        if let Some(cmp) = a.forums_mut().get_mut(&forum).and_then(|v| v.compose.as_mut()) {
                            cmp.tag_menu = None;
                        }
                        cx.notify();
                    }),
                )
                .child(gpui::anchored().anchor(gpui::Anchor::TopCenter).position(gpui::point(at.x, at.y + z(8.))).snap_to_window_with_margin(z(8.)).child(card)),
        )
        .with_priority(10)
        .into_any_element(),
    )
}

fn guidelines<H: ForumViewHost>(app: &H, forum: Id, text: &str, cx: &mut Context<H>) -> gpui::Div {
    let manage = app.selected_guild().is_some_and(|g| has_perm(app.backend().guild_permissions(g), 1 << 4));
    let small_icon = |id: &'static str, path: &'static str| {
        div().id(id).group(id).flex().cursor_pointer().child(
            gpui::svg()
                .path(phoenix_theme::icons::path(path))
                .size(z(16.))
                .flex_none()
                .text_color(c(tok(idx::INTERACTIVE_TEXT_DEFAULT)))
                .group_hover(id, |s| s.text_color(c(tok(idx::INTERACTIVE_TEXT_HOVER))))
                .id("i")
                .group_active(id, |s| s.text_color(c(tok(idx::INTERACTIVE_TEXT_ACTIVE)))),
        )
    };
    let tall = GUIDE_HEIGHT.with(|h| h.get()) >= f32::from(z(220.)) - 0.5;
    let probe = gpui::canvas(
        |b, w, _| {
            let h = f32::from(b.size.height);
            if GUIDE_HEIGHT.with(|g| g.replace(h)) != h {
                w.refresh();
            }
        },
        |_, _, _, _| {},
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full();
    let header = div()
        .flex()
        .items_center()
        .justify_between()
        .child(
            div()
                .flex()
                .items_center()
                .gap(z(8.))
                .text_size(z(20.))
                .line_height(z(24.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(c(tok(idx::TEXT_STRONG)))
                .child(gpui::svg().path(phoenix_theme::icons::path("forum/book-check")).size(z(20.)).flex_none().text_color(c(tok(idx::TEXT_STRONG))))
                .child(phoenix_i18n::t!("forum.guide"))
                .when(manage, |d| {
                    d.child(phoenix_ui_kit::a11y::named(small_icon("forum-guide-edit", "pen"), gpui::Role::Button, || phoenix_i18n::t!("common.edit")).on_click(cx.listener(move |a, _, _, cx| a.edit_forum_guidelines(forum, cx))))
                }),
        )
        .child(phoenix_ui_kit::a11y::named(small_icon("forum-guide-close", "close-small"), gpui::Role::Button, || phoenix_i18n::t!("common.close")).on_click(cx.listener(move |a, _, _, cx| {
            if let Some(v) = a.forums_mut().get_mut(&forum) {
                v.guidelines_open = false;
            }
            cx.notify();
        })));
    let body = div()
        .relative()
        .flex_none()
        .text_size(z(14.))
        .line_height(z(18.))
        .text_color(c(tok(idx::TEXT_DEFAULT)))
        .child(app.markdown_body_sm(text))
        .child(probe);
    let more = tall.then(|| {
        div()
            .absolute()
            .bottom_0()
            .right_0()
            .w_full()
            .child(div().h(z(28.)).bg(gpui::linear_gradient(
                0.,
                gpui::linear_color_stop(c(tok(idx::BACKGROUND_BASE_LOWER)), 0.),
                gpui::linear_color_stop(c(tok(idx::BACKGROUND_BASE_LOWER)).opacity(0.), 1.),
            )))
            .child(
                div().w_full().flex().justify_end().bg(c(tok(idx::BACKGROUND_BASE_LOWER))).child(
                    phoenix_ui_kit::a11y::named(div().id("forum-guide-more"), gpui::Role::Button, || phoenix_i18n::t!("forum.guidelines_all"))
                        .cursor_pointer()
                        .pt(z(4.))
                        .pb(z(16.))
                        .pr(z(16.))
                        .flex()
                        .items_center()
                        .text_size(z(14.))
                        .line_height(z(18.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(c(tok(idx::TEXT_BRAND)))
                        .on_click(cx.listener(move |a, _, _, cx| {
                            if let Some(v) = a.forums_mut().get_mut(&forum) {
                                v.guidelines_modal = true;
                            }
                            cx.notify();
                        }))
                        .child(phoenix_i18n::t!("forum.guidelines_all"))
                        .child(gpui::svg().path(phoenix_theme::icons::path("maximize")).size(z(16.)).ml(z(8.)).flex_none().text_color(c(tok(idx::TEXT_BRAND)))),
                ),
            )
    });
    div()
        .mt(z(16.))
        .p(z(12.))
        .rounded(z(12.))
        .bg(c(tok(idx::BACKGROUND_BASE_LOW)))
        .border_1()
        .border_color(c(tok(idx::BORDER_SUBTLE)))
        .child(header)
        .child(
            div()
                .relative()
                .mt(z(12.))
                .p(z(16.))
                .rounded(z(8.))
                .overflow_hidden()
                .bg(c(tok(idx::BACKGROUND_MOD_SUBTLE)))
                .child(div().max_h(z(220.)).overflow_hidden().child(body))
                .children(more),
        )
}

fn compose_ready<H: ForumViewHost>(app: &H, forum: Id, comp: &ForumCompose, cx: &gpui::App) -> (bool, bool) {
    let title = !comp.title.read(cx).value().trim().is_empty();
    let content = !comp.body.read(cx).value().trim().is_empty() || !comp.files.is_empty();
    let needs_tag = !app.backend().forum_settings(forum).unwrap_or_default().can_post(&comp.tags);
    (title && content && !needs_tag, needs_tag && title && content)
}

fn upload_tile<H: ForumViewHost>(forum: Id, comp: &ForumCompose, cx: &mut Context<H>) -> gpui::Stateful<gpui::Div> {
    let add = |id: &'static str, cx: &mut Context<H>| {
        phoenix_ui_kit::a11y::named(div().id(id), gpui::Role::Button, || phoenix_i18n::t!("forum.add_media"))
            .group(id)
            .size(z(78.))
            .flex_none()
            .rounded(z(12.))
            .bg(c(tok(idx::BACKGROUND_MOD_NORMAL)))
            .border_1()
            .border_color(c(tok(idx::BORDER_SUBTLE)))
            .hover(|s| s.bg(c(tok(idx::BACKGROUND_MOD_STRONG))))
            .cursor_pointer()
            .flex()
            .items_center()
            .justify_center()
            .on_click(cx.listener(move |a, _, _, cx| a.pick_compose_files(forum, cx)))
            .child(
                gpui::svg()
                    .path(phoenix_theme::icons::path("image-plus"))
                    .size(z(28.))
                    .flex_none()
                    .text_color(c(tok(idx::INTERACTIVE_TEXT_DEFAULT)))
                    .group_hover(id, |s| s.text_color(c(tok(idx::INTERACTIVE_TEXT_HOVER))))
                    .id("i")
                    .group_active(id, |s| s.text_color(c(tok(idx::INTERACTIVE_TEXT_ACTIVE)))),
            )
            .tip(phoenix_i18n::t!("forum.add_media"))
    };
    use phoenix_ui_kit::tooltip::Tipped as _;
    let frame = div().id("compose-media").relative().size(z(78.)).flex_none();
    if comp.files.is_empty() {
        return frame.child(add("compose-media-add", cx));
    }
    let thumb = |f: &PostFile| {
        let p = f.path.as_path();
        let image = phoenix_backend::file_types::accepts(p, &phoenix_backend::file_types::IMAGES);
        let blurred = f.spoiler.then(|| comp.blurred.get(p).cloned()).flatten();
        div()
            .size(z(78.))
            .flex_none()
            .rounded(z(12.))
            .overflow_hidden()
            .bg(c(tok(idx::BACKGROUND_MOD_NORMAL)))
            .flex()
            .items_center()
            .justify_center()
            .map(|d| match blurred {
                Some(b) => d.child(img(b).size_full().object_fit(gpui::ObjectFit::Cover)),
                None if image => d.child(img(p.to_path_buf()).size_full().object_fit(gpui::ObjectFit::Cover)).when(f.spoiler, |d| d.opacity(0.15)),
                None => d.child(gpui::svg().path(phoenix_theme::icons::path("file")).size(z(28.)).flex_none().text_color(c(tok(idx::INTERACTIVE_TEXT_DEFAULT)))),
            })
    };
    let collapsed = div()
        .relative()
        .size_full()
        .cursor_pointer()
        .child(thumb(&comp.files[0]))
        .child(
            div()
                .absolute()
                .top(z(-4.))
                .right(z(-4.))
                .h(z(16.))
                .min_w(z(8.))
                .px(z(4.))
                .rounded(z(16.))
                .border_2()
                .border_color(c(tok(idx::BACKGROUND_BASE_LOW)))
                .bg(c(tok(idx::BRAND_500)))
                .flex()
                .items_center()
                .justify_center()
                .text_size(z(12.))
                .line_height(z(16.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(c(tok(idx::TEXT_OVERLAY_LIGHT)))
                .child(comp.files.len().to_string()),
        );
    let popout = comp.media_hover.then(|| {
        let mut row = div().flex().gap(z(8.));
        for (i, f) in comp.files.iter().enumerate() {
            let group: SharedString = format!("compose-upload-{i}").into();
            let action = |id: &'static str, icon: &'static str, color: usize| {
                div()
                    .id((id, i))
                    .size(z(24.))
                    .flex_none()
                    .rounded(z(4.))
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .justify_center()
                    .hover(|s| s.bg(c(tok(idx::INTERACTIVE_BACKGROUND_HOVER))))
                    .child(gpui::svg().path(phoenix_theme::icons::path(icon)).size(z(16.)).flex_none().text_color(c(tok(color))))
            };
            let bar = div()
                .absolute()
                .top(z(-6.5))
                .right(z(-18.5))
                .invisible()
                .group_hover(group.clone(), |s| s.visible())
                .flex()
                .items_center()
                .h(z(26.))
                .rounded(z(8.))
                .overflow_hidden()
                .bg(c(tok(idx::BACKGROUND_SURFACE_HIGH)))
                .border_1()
                .border_color(c(tok(idx::BORDER_MUTED)))
                .shadow(phoenix_ui_kit::shadow::low_shadow())
                .child(
                    phoenix_ui_kit::a11y::named(action("compose-media-spoiler", if f.spoiler { "chat/eye-slash" } else { "chat/eye" }, if f.spoiler { idx::TEXT_BRAND } else { idx::INTERACTIVE_TEXT_DEFAULT }), gpui::Role::Button, || phoenix_i18n::t!("upload.mark_spoiler"))
                        .on_click(cx.listener(move |a, _, _, cx| {
                            cx.stop_propagation();
                            a.toggle_post_spoiler(forum, i, cx);
                        })),
                )
                .child(phoenix_ui_kit::a11y::named(action("compose-media-edit", "chat/edit", idx::INTERACTIVE_TEXT_DEFAULT), gpui::Role::Button, || phoenix_i18n::t!("upload.modify")).on_click(cx.listener(move |a, _, _, cx| {
                    cx.stop_propagation();
                    a.edit_post_file(forum, i, cx);
                })))
                .child(phoenix_ui_kit::a11y::named(action("compose-media-remove", "chat/trash", idx::TEXT_FEEDBACK_CRITICAL), gpui::Role::Button, || phoenix_i18n::t!("cs.remove")).on_click(cx.listener(move |a, _, _, cx| {
                    cx.stop_propagation();
                    if let Some(cmp) = a.forums_mut().get_mut(&forum).and_then(|v| v.compose.as_mut())
                        && i < cmp.files.len()
                    {
                        let f = cmp.files.remove(i);
                        cmp.blurred.remove(&f.path);
                        cmp.media_hover = !cmp.files.is_empty();
                    }
                    cx.notify();
                })));
            row = row.child(
                div()
                    .id(("compose-upload", i))
                    .group(group)
                    .relative()
                    .flex_none()
                    .size(z(78.))
                    .rounded(z(8.))
                    .border_1()
                    .border_color(c(tok(idx::BORDER_NORMAL)))
                    .shadow(phoenix_ui_kit::shadow::low_shadow())
                    .child(thumb(f).size_full())
                    .child(bar),
            );
        }
        if comp.files.len() < 10 {
            row = row.child(add("compose-media-more", cx));
        }
        div().absolute().top(z(-24.)).right(z(-24.)).p(z(16.)).child(
            div()
                .p(z(8.))
                .rounded(z(16.))
                .bg(c(tok(idx::BACKGROUND_SURFACE_HIGH)))
                .border_1()
                .border_color(c(tok(idx::BORDER_SUBTLE)))
                .shadow(phoenix_ui_kit::shadow::shadow_medium())
                .child(row),
        )
    });
    frame
        .on_hover(cx.listener(move |a, h: &bool, _, cx| {
            if let Some(cmp) = a.forums_mut().get_mut(&forum).and_then(|v| v.compose.as_mut())
                && cmp.media_hover != *h
            {
                cmp.media_hover = *h && !cmp.files.is_empty();
                cx.notify();
            }
        }))
        .child(collapsed)
        .children(popout)
}

fn compose_card<H: ForumViewHost>(app: &H, forum: Id, comp: &ForumCompose, tags: &[ForumTag], has_guide: bool, cx: &mut Context<H>) -> gpui::Div {
    let close = cx.listener(move |a: &mut H, _: &gpui::ClickEvent, _, cx| {
        if let Some(v) = a.forums_mut().get_mut(&forum) {
            v.compose = None;
        }
        cx.notify();
    });
    let (ready, tag_missing) = compose_ready(app, forum, comp, cx);
    let media = app.backend().is_media_channel(forum);
    let title_text = comp.title.read(cx).value().to_string();
    let body_text = comp.body.read(cx).value().to_string();
    let can_preview = !title_text.trim().is_empty() && !body_text.trim().is_empty();
    let previewing = comp.previewing && can_preview;
    let held = app.cooldown_left(forum) > 0;
    if held {
        phoenix_backend::voice_start_time::mark_shown();
    }
    let (more_tags, more_left) = TAG_ROW.with(|r| r.get());
    let postable = ready && !comp.sending && !held;
    let full = comp.tags.len() >= 5;
    let moderator = app.selected_guild().is_some_and(|g| has_perm(app.backend().guild_permissions(g), 1 << 34));
    let usable: Vec<&ForumTag> = tags.iter().filter(|t| moderator || !t.moderated).collect();
    let mut tag_list = div().flex().flex_wrap().gap(z(4.));
    for t in usable.iter().copied() {
        let on = comp.tags.contains(&t.id);
        let id = t.id;
        let disabled = full && !on;
        let pill = tag_pill_sized(t, on, true).relative().child(
            probe(|b, _| {
                TAG_PROBE.with(|p| p.set(tag_row_step(p.get(), f32::from(b.top()), f32::from(b.right()), f32::from(b.size.height))));
            })
            .absolute()
            .top_0()
            .left_0()
            .size_full(),
        );
        let pill = phoenix_ui_kit::a11y::check(pill.id(("compose-tag", id.0)), gpui::Role::Button, t.name.clone(), on);
        tag_list = tag_list.child(if disabled {
            pill.opacity(0.5).cursor_not_allowed()
        } else {
            pill_states(pill, on).cursor_pointer().on_click(cx.listener(move |a, _, _, cx| {
                if let Some(cmp) = a.forums_mut().get_mut(&forum).and_then(|v| v.compose.as_mut()) {
                    cmp.tags = toggle_tag(&cmp.tags, id);
                }
                cx.notify();
            }))
        });
    }
    let emoji_open = app.emoji_picker_open(forum, cx);
    div()
        .mt(z(24.))
        .rounded(z(12.))
        .bg(c(tok(idx::INPUT_BACKGROUND_DEFAULT)))
        .border_1()
        .border_color(c(tok(idx::BORDER_SUBTLE)))
        .py(z(8.))
        .flex()
        .flex_col()
        .child(
            div()
                .pl(z(12.))
                .pr(z(8.))
                .flex()
                .items_start()
                .child(
                    phoenix_ui_kit::a11y::named(div().id("compose-close"), gpui::Role::Button, || phoenix_i18n::t!("common.close"))
                        .group("compose-close")
                        .w(z(26.))
                        .h(z(32.))
                        .mr(z(8.))
                        .flex_none()
                        .flex()
                        .items_center()
                        .cursor_pointer()
                        .on_click(close)
                        .child(
                            gpui::svg()
                                .path(phoenix_theme::icons::path("close"))
                                .size(z(26.))
                                .flex_none()
                                .text_color(c(tok(idx::INTERACTIVE_TEXT_DEFAULT)))
                                .group_hover("compose-close", |s| s.text_color(c(tok(idx::INTERACTIVE_TEXT_ACTIVE)))),
                        ),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .when(previewing, |d| {
                            d.relative()
                                .bg(c(tok(idx::BACKGROUND_BASE_LOW)))
                                .border_1()
                                .border_color(c(tok(idx::INTERACTIVE_BACKGROUND_SELECTED)))
                                .rounded(z(8.))
                                .mr(z(12.))
                                .mb(z(12.))
                                .py(z(4.))
                                .px(z(8.))
                        })
                        .child(
                            div()
                                .min_h(z(32.))
                                .pt(z(4.))
                                .pr(z(12.))
                                .text_size(z(20.))
                                .line_height(z(24.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(c(tok(idx::TEXT_STRONG)))
                                .map(|d| {
                                    if previewing {
                                        d.child(SharedString::from(title_text.clone()))
                                    } else {
                                        d.h(z(32.)).child(Input::new(&comp.title).appearance(false).bordered(false).text_size(z(20.)).line_height(z(24.)))
                                    }
                                }),
                        )
                        .child(div().min_h(z(80.)).text_size(z(16.)).line_height(z(22.)).map(|d| {
                            if previewing {
                                d.child(app.markdown(&body_text))
                            } else {
                                d.child(Textarea::new(&comp.body).appearance(false).bordered(false))
                            }
                        }))
                        .when(previewing, |d| {
                            d.child(
                                div()
                                    .pt(z(4.))
                                    .flex()
                                    .justify_end()
                                    .text_size(z(14.))
                                    .line_height(z(18.))
                                    .text_color(c(tok(idx::INTERACTIVE_TEXT_DEFAULT)))
                                    .child(phoenix_i18n::t!("forum.preview_mode")),
                            )
                        }),
                )
                .when(!media, |d| d.child(upload_tile(forum, comp, cx))),
        )
        .when_some(comp.error.clone(), |d, er| {
            d.child(div().px(z(46.)).pt(z(4.)).text_size(z(14.)).text_color(c(tok(idx::TEXT_FEEDBACK_CRITICAL))).child(er))
        })
        .when(media, |d| {
            d.child(
                div()
                    .id("compose-media-section")
                    .mt(z(8.))
                    .bg(c(tok(idx::BACKGROUND_BASE_LOWER)))
                    .pt(z(24.))
                    .px(z(48.))
                    .pb(z(16.))
                    .child(
                        div()
                            .text_size(z(16.))
                            .line_height(z(20.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(c(tok(idx::TEXT_MUTED)))
                            .child(phoenix_i18n::t!("forum.media_upload_title")),
                    )
                    .child(div().text_size(z(14.)).line_height(z(18.)).text_color(c(tok(idx::TEXT_MUTED))).child(phoenix_i18n::t!("forum.media_upload_sub")))
                    .child(div().pt(z(16.)).flex().flex_row().gap(z(8.)).child(upload_tile(forum, comp, cx))),
            )
        })
        .child(
            div().px(z(8.)).when(!usable.is_empty(), |d| {
                d.child(
                    div()
                        .relative()
                        .mt(z(16.))
                        .mb(z(12.))
                        .flex()
                        .items_center()
                        .gap(z(8.))
                        .child(
                            probe(|b, _| TAG_PROBE.with(|p| p.set((f32::from(b.left()), f32::from(b.top()), 0., false))))
                                .absolute()
                                .top_0()
                                .left_0()
                                .size_full(),
                        )
                        .child(gpui::svg().path(phoenix_theme::icons::path("forum/tag")).size(z(16.)).flex_none().text_color(c(tok(idx::INTERACTIVE_TEXT_DEFAULT))))
                        .child(div().flex_shrink(1.).min_w_0().h(z(24.)).overflow_hidden().child(tag_list))
                        .when(more_tags, |d| {
                            d.child(more_tags_button("compose-more-tags-ph").ml(z(8.)).invisible()).child(
                                more_tags_button("compose-more-tags").absolute().left(px(more_left)).ml(z(8.)).on_click(cx.listener(move |a, _, w, cx| {
                                    a.toggle_compose_tag_menu(forum, w, cx);
                                })),
                            )
                        })
                        .child(
                            probe(|_, w| {
                                let (_, _, right, overflow) = TAG_PROBE.with(|p| p.get());
                                if TAG_ROW.with(|r| r.replace((overflow, right))) != (overflow, right) {
                                    w.refresh();
                                }
                            })
                            .absolute()
                            .size_0(),
                        ),
                )
            }),
        )
        .child(div().h(px(1.)).bg(c(tok(idx::BORDER_SUBTLE))))
        .child(
            div()
                .px(z(8.))
                .mt(z(12.))
                .h(z(40.))
                .flex()
                .items_center()
                .gap(z(8.))
                .child(
                    H::composer_button("forum-compose-emoji", Icon::Emoji, 18., true, emoji_open)
                        .when(emoji_open, |d| d.bg(c(tok(idx::INTERACTIVE_BACKGROUND_SELECTED))))
                        .on_click(cx.listener(move |a, _, w, cx| a.toggle_emoji_picker(forum, w, cx))),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_wrap()
                        .justify_end()
                        .items_center()
                        .gap_x(z(8.))
                        .children(compose_counter(app, comp, cx))
                        .children(compose_slowmode(app, forum)),
                )
                .when(has_guide, |d| d.child(guide_button(forum, "compose-guide", cx)))
                .when(can_preview, |d| d.child(preview_button(forum, previewing, cx)))
                .child(
                    primary_sm("compose-post", if comp.sending { phoenix_i18n::t!("forum.posting") } else { phoenix_i18n::t!("forum.post") }, postable)
                        .when(postable, |d| d.on_click(cx.listener(move |a, _, _, cx| a.submit_post(forum, cx)))),
                ),
        )
        .when(tag_missing, |d| {
            d.child(
                div()
                    .px(z(8.))
                    .pt(z(8.))
                    .flex()
                    .justify_end()
                    .text_size(z(14.))
                    .line_height(z(18.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(c(tok(idx::TEXT_FEEDBACK_CRITICAL)))
                    .child(phoenix_i18n::t!("forum.needs_tag")),
            )
        })
}


pub fn render<H: ForumViewHost>(app: &H, cx: &mut Context<H>) -> Option<AnyElement> {
    let forum = open_forum(app)?;
    let tags = app.backend().forum_tags(forum);
    let empty = Default::default();
    let v = app.forums().get(&forum).unwrap_or(&empty);
    let now = chrono::Utc::now().timestamp();
    let guide_text = app.backend().forum_settings(forum).and_then(|s| s.guidelines).filter(|t| !t.is_empty());
    let has_guide = guide_text.is_some();

    let search_bar = div()
        .mt(z(24.))
        .h(z(48.))
        .rounded(z(12.))
        .bg(c(tok(idx::INPUT_BACKGROUND_DEFAULT)))
        .border_1()
        .border_color(c(tok(idx::BORDER_SUBTLE)))
        .border_b_1()
        .flex()
        .items_center()
        .child(div().w(z(46.)).flex_none().flex().justify_center().child(icon(Icon::Search, 24., c(Palette::INTERACTIVE))))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_size(z(20.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(c(Palette::TEXT_HEADER))
                .when_some(search_input(forum), |d, i| d.child(Input::new(&i).appearance(false).bordered(false).text_size(z(20.)).line_height(z(24.)))),
        )
        .when(has_guide, |d| d.child(guide_button(forum, "forum-guide", cx)))
        .child(div().ml(z(9.)).mr(z(8.)).child(primary_sm("forum-new-post", phoenix_i18n::t!("forum.new_post"), true).on_click(cx.listener(move |a, _, _, cx| {
            a.request_forum_compose(forum);
            cx.notify();
        }))));

    let sort_open = app.forums().get(&forum).is_some_and(|v| v.sort_menu);
    let tags_open = v.tags_popout;
    let mut filters = div().pt(z(16.)).pb(z(4.)).flex().items_center().overflow_hidden().child(
        secondary_pill(phoenix_ui_kit::a11y::named(div().id("forum-sort"), gpui::Role::Button, || phoenix_i18n::t!("forum.sort_view")))
            .pl(z(12.))
            .pr(z(8.))
            .rounded(z(24.))
            .on_click(cx.listener(move |a, ev: &gpui::ClickEvent, _, cx| {
                let p = ev.position();
                SORT_ANCHOR.with(|a| a.set(gpui::point(p.x - gpui::px(40.), p.y + gpui::px(20.))));
                let v = a.forums_mut().entry(forum).or_default();
                v.sort_menu = !v.sort_menu;
                v.tags_popout = false;
                cx.notify();
            }))
            .child(gpui::svg().path(phoenix_theme::icons::path("sort")).size(z(16.)).flex_none().text_color(c(tok(idx::INTERACTIVE_TEXT_DEFAULT))))
            .child(div().ml(z(8.)).mr(z(4.)).child(phoenix_i18n::t!("forum.sort_view")))
            .child(
                gpui::svg()
                    .path(phoenix_theme::icons::path(if sort_open { "chevron-up" } else { "chevron" }))
                    .w(z(20.))
                    .h(z(20.))
                    .flex_none()
                    .text_color(c(tok(idx::INTERACTIVE_TEXT_DEFAULT))),
            ),
    );
    if !tags.is_empty() {
        filters = filters.child(div().w(z(2.)).h(z(24.)).mx(z(16.)).flex_none().rounded(z(4.)).bg(c(tok(idx::BORDER_SUBTLE))));
        let mut list = div().flex().flex_wrap().gap(z(8.));
        for t in &tags {
            let on = v.tags.contains(&t.id);
            let id = t.id;
            list = list.child(
                phoenix_ui_kit::a11y::check(pill_states(tag_pill(t, on).id(("forum-tag", id.0)), on), gpui::Role::Button, t.name.clone(), on)
                    .cursor_pointer()
                    .on_click(cx.listener(move |a, _, _, cx| a.toggle_forum_tag(forum, id, cx))),
            );
        }
        let selected = v.tags.len();
        let probe = gpui::canvas(
            |b, _, _| TAGS_ANCHOR.with(|a| a.set(gpui::point(b.right(), b.bottom()))),
            |_, _, _, _| {},
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full();
        filters = filters.child(div().min_w_0().h(z(32.)).overflow_hidden().child(list)).child(
            secondary_pill(phoenix_ui_kit::a11y::named(div().id("forum-tags-all"), gpui::Role::Button, || phoenix_i18n::t!("forum.tags")))
                .relative()
                .ml(z(8.))
                .px(z(4.))
                .rounded(z(20.))
                .on_click(cx.listener(move |a, _, _, cx| {
                    let v = a.forums_mut().entry(forum).or_default();
                    v.tags_popout = !v.tags_popout;
                    v.sort_menu = false;
                    cx.notify();
                }))
                .child(probe)
                .child(
                    div()
                        .min_w(z(52.))
                        .when(selected == 0, |d| d.pl(z(8.)))
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(z(4.))
                        .map(|d| if selected > 0 { d.child(div().ml(z(4.)).mr(z(2.)).child(count_badge(selected))) } else { d.child(phoenix_i18n::t!("forum.all_tags")) })
                        .child(
                            gpui::svg()
                                .path(phoenix_theme::icons::path(if tags_open { "chevron-up" } else { "chevron" }))
                                .size(z(20.))
                                .flex_none()
                                .text_color(c(tok(idx::INTERACTIVE_TEXT_DEFAULT))),
                        ),
                ),
        );
    }

    let media = app.backend().is_media_channel(forum);
    let grid_view = v.gallery || media;
    let mut col = div()
        .id("forum-list")
        .track_scroll(&list_scroll())
        .size_full()
        .overflow_y_scroll()
        .when(grid_view, |d| d.px(z(24.)))
        .when(!grid_view, |d| d.pl(z(16.)).pr(z(32.)))
        .flex()
        .flex_col()
        .when(grid_view, |d| {
            d.child(
                gpui::canvas(
                    |b, w, _| {
                        let width = f32::from(b.size.width) / f32::from(z(1.));
                        if (GRID_WIDTH.with(|g| g.replace(width)) - width).abs() > 0.5 {
                            w.refresh();
                        }
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .top_0()
                .left_0()
                .size_full(),
            )
        })
        .child(
            div()
                .pb(z(16.))
                .child(match v.compose.as_ref() {
                    Some(comp) => compose_card(app, forum, comp, &tags, has_guide, cx).into_any_element(),
                    None => search_bar.into_any_element(),
                })
                .when_some(guide_text.filter(|_| v.guidelines_open), |d, t| d.child(guidelines(app, forum, &t, cx)))
                .child(filters),
        );
    if let (Some(err), true) = (v.error.clone(), v.posts.is_empty() && !v.loading) {
        col = col.child(
            div()
                .p(z(48.))
                .flex()
                .flex_col()
                .items_center()
                .gap(z(8.))
                .child(icon(Icon::Forum, 64., c(Palette::INTERACTIVE_MUTED)))
                .child(div().text_size(z(14.)).text_color(c(Palette::TEXT_MUTED)).child(err))
                .child(
                    phoenix_ui_kit::a11y::named(div().id("forum-retry"), gpui::Role::Button, || phoenix_i18n::t!("common.retry"))
                        .mt(z(8.))
                        .h(z(32.))
                        .px(z(16.))
                        .rounded(z(8.))
                        .flex()
                        .items_center()
                        .bg(c(Palette::BLURPLE))
                        .text_color(gpui::white())
                        .text_size(z(14.))
                        .font_weight(FontWeight::MEDIUM)
                        .cursor_pointer()
                        .on_click(cx.listener(move |a, _, _, cx| {
                            if let Some(v) = a.forums_mut().get_mut(&forum) {
                                v.failures = 0;
                            }
                            a.load_forum(forum, true, cx);
                        }))
                        .child(phoenix_i18n::t!("common.retry")),
                ),
        );
    } else if v.loaded && v.posts.is_empty() && v.archived.is_empty() && !v.loading && !v.archived_loading {
        let filtered = v.tags.len();
        let name = app.channel(forum).map(|ch| ch.name.to_string()).unwrap_or_default();
        let (title, sub) = match filtered {
            0 => (phoenix_i18n::t!("forum.empty_title"), phoenix_i18n::t!("forum.empty_prompt", channel = name)),
            1 => (phoenix_i18n::t!("forum.empty_tag_one"), phoenix_i18n::t!("forum.empty_tag_sub_one")),
            _ => (phoenix_i18n::t!("forum.empty_tag_other"), phoenix_i18n::t!("forum.empty_tag_sub_other")),
        };
        col = col.child(
            div()
                .id("forum-empty")
                .mt(z(16.))
                .p(z(16.))
                .rounded(z(8.))
                .bg(c(tok(idx::BACKGROUND_BASE_LOW)))
                .flex()
                .flex_col()
                .items_center()
                .text_center()
                .child(div().mt(z(8.)).mb(z(4.)).text_size(z(16.)).line_height(z(20.)).font_weight(FontWeight::SEMIBOLD).text_color(c(tok(idx::TEXT_STRONG))).child(title))
                .child(div().text_size(z(14.)).line_height(z(18.)).text_color(c(tok(idx::TEXT_DEFAULT))).child(sub))
                .child(div().h(z(16.)))
                .child(phoenix_ui_kit::controls::button("forum-empty-create", phoenix_i18n::t!("forum.create_post"), phoenix_ui_kit::controls::BtnKind::Secondary).on_click(cx.listener(
                    move |a, _, _, cx| {
                        a.request_forum_compose(forum);
                        cx.notify();
                    },
                ))),
        );
    }
    let query = search_input(forum).map(|i| i.read(cx).value().trim().to_lowercase()).unwrap_or_default();
    let mut active: Vec<&ForumPost> = v.posts.iter().filter(|p| post_matches(p, &tags, &query)).collect();
    active.sort_by_key(|p| !p.pinned);
    let older: Vec<&ForumPost> = v.archived.iter().filter(|p| post_matches(p, &tags, &query)).collect();
    if !query.is_empty() && active.is_empty() && older.is_empty() && !(v.posts.is_empty() && v.archived.is_empty()) {
        col = col.child(
            div()
                .p(z(32.))
                .flex()
                .justify_center()
                .text_size(z(14.))
                .text_color(c(Palette::TEXT_MUTED))
                .child(phoenix_i18n::t!("forum.no_match")),
        );
    }
    let older_header = || {
        div()
            .pt(z(16.))
            .pb(z(8.))
            .text_size(z(14.))
            .line_height(z(16.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(c(Palette::TEXT_MUTED))
            .child(phoenix_i18n::t!("forum.older"))
    };
    if grid_view {
        let measured = GRID_WIDTH.with(|g| g.get());
        let (_, cw) = grid_columns(if measured > 0. { measured } else { 939. });
        let cw = (cw - 0.05).max(0.);
        let mut grid = |posts: &[&ForumPost]| div().flex().flex_wrap().gap(z(16.)).children(posts.iter().map(|p| grid_card(app, p, &tags, now, cw, media, cx)));
        col = col.child(grid(&active));
        if !older.is_empty() {
            col = col.child(older_header()).child(grid(&older));
        }
    } else {
        for p in active {
            col = col.child(post_card(app, p, &tags, now, cx));
        }
        if !older.is_empty() {
            col = col.child(older_header());
            for p in older {
                col = col.child(post_card(app, p, &tags, now, cx));
            }
        }
    }
    if v.loading || v.archived_loading {
        for row in 0..loading_rows(phoenix_shell_ui::title_bar::viewport_h_css()) {
            col = col.child(loading_card(row));
        }
    } else if v.archived_more {
        col = col.child(
            phoenix_ui_kit::a11y::named(div().id("forum-more"), gpui::Role::Button, || phoenix_i18n::t!("forum.load_more"))
                .p(z(12.))
                .flex()
                .justify_center()
                .cursor_pointer()
                .text_color(c(Palette::TEXT_LINK))
                .on_click(cx.listener(move |a, _, _, cx| a.load_archived(forum, cx)))
                .child(phoenix_i18n::t!("forum.load_more")),
        );
    }

    let sort_menu = v.sort_menu.then(|| {
        let e = cx.entity();
        let radio = |key: &'static str, on: bool, f: fn(&mut H, Id, &mut Context<H>)| {
            let e = e.clone();
            MenuItem::radio(phoenix_i18n::t!(key), on, move |_, _, cx: &mut gpui::App| e.update(cx, |a, cx| f(a, forum, cx)))
        };
        let mut items = vec![
            MenuItem::Custom(menu_group_label(phoenix_i18n::t!("forum.sort_by"))),
            radio("forum.recent", v.sort == ForumSort::Recent, |a, f, cx| a.set_forum_sort(f, ForumSort::Recent, cx)),
            radio("forum.created", v.sort == ForumSort::Created, |a, f, cx| a.set_forum_sort(f, ForumSort::Created, cx)),
        ];
        if !app.backend().is_media_channel(forum) {
            items.push(MenuItem::Separator);
            items.push(MenuItem::Custom(menu_group_label(phoenix_i18n::t!("forum.view_as"))));
            items.push(radio("forum.view_list", !v.gallery, |a, f, cx| a.set_forum_layout(f, false, cx)));
            items.push(radio("forum.view_gallery", v.gallery, |a, f, cx| a.set_forum_layout(f, true, cx)));
        }
        if !tags.is_empty() {
            items.push(MenuItem::Separator);
            items.push(MenuItem::Custom(menu_group_label(phoenix_i18n::t!("forum.tag_matching"))));
            items.push(radio("forum.match_some", !v.match_all, |a, f, cx| a.set_forum_match(f, false, cx)));
            items.push(radio("forum.match_all", v.match_all, |a, f, cx| a.set_forum_match(f, true, cx)));
        }
        items.push(MenuItem::Separator);
        let reset = e.clone();
        items.push(MenuItem::action(phoenix_i18n::t!("forum.reset_view"), None, move |_, _, cx: &mut gpui::App| reset.update(cx, |a, cx| a.reset_forum_view(forum, cx))));
        let dismiss: phoenix_ui_kit::context_menu::Dismiss = std::rc::Rc::new(move |w, cx| {
            e.update(cx, |a, _| {
                if let Some(v) = a.forums_mut().get_mut(&forum) {
                    v.sort_menu = false;
                }
            });
            w.refresh();
        });
        let at = SORT_ANCHOR.with(|p| p.get());
        phoenix_ui_kit::context_menu::render(at, items, dismiss)
    });

    Some(
        div()
            .id("forum-view")
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .occlude()
            .bg(c(Palette::BG_PRIMARY))
            .child(col)
            .children(phoenix_ui_kit::scrollbar::auto_scrollbar_div(&list_scroll()))
            .children(sort_menu)
            .children(tags_open.then(|| tags_popout(forum, &tags, &v.tags, cx)))
            .children(compose_tag_menu(app, cx))
            .into_any_element(),
    )
}

fn tags_popout<H: ForumViewHost>(forum: Id, tags: &[ForumTag], selected: &[Id], cx: &mut Context<H>) -> AnyElement {
    let at = TAGS_ANCHOR.with(|a| a.get());
    let mut list = div().flex().flex_wrap().items_center().gap(z(8.)).pb(z(16.));
    for t in tags {
        let on = selected.contains(&t.id);
        let id = t.id;
        list = list.child(
            phoenix_ui_kit::a11y::check(pill_states(tag_pill(t, on).id(("forum-tags-popout", id.0)), on), gpui::Role::Button, t.name.clone(), on)
                .cursor_pointer()
                .on_click(cx.listener(move |a, _, _, cx| a.toggle_forum_tag(forum, id, cx))),
        );
    }
    let card = div()
        .id("forum-tags-popout")
        .occlude()
        .w(z(336.))
        .p(z(16.))
        .rounded(z(12.))
        .bg(c(tok(idx::BACKGROUND_SURFACE_HIGHER)))
        .border_1()
        .border_color(c(tok(idx::BORDER_SUBTLE)))
        .shadow(phoenix_ui_kit::shadow::shadow_medium())
        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(
            div()
                .mb(z(8.))
                .py(z(4.))
                .px(z(8.))
                .flex()
                .items_center()
                .text_size(z(16.))
                .line_height(z(20.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(c(tok(idx::INTERACTIVE_TEXT_DEFAULT)))
                .child(phoenix_i18n::t!("forum.select_tags"))
                .child(div().ml(z(8.)).child(count_badge(selected.len()))),
        )
        .child(list)
        .child(div().mx(z(4.)).mb(z(8.)).h(px(1.)).bg(c(tok(idx::BORDER_SUBTLE))))
        .child(
            phoenix_ui_kit::a11y::named(div().id("forum-tags-clear"), gpui::Role::Button, || phoenix_i18n::t!("forum.clear_all"))
                .group("forum-tags-clear")
                .cursor_pointer()
                .text_size(z(16.))
                .line_height(z(20.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(c(tok(idx::TEXT_BRAND)))
                .on_click(cx.listener(move |a, _, _, cx| a.clear_forum_tags(forum, cx)))
                .child(div().group_hover("forum-tags-clear", |s| s.underline()).child(phoenix_i18n::t!("forum.clear_all"))),
        );
    gpui::deferred(
        div()
            .id("forum-tags-backdrop")
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .occlude()
            .on_mouse_down(
                gpui::MouseButton::Left,
                cx.listener(move |a, _, _, cx| {
                    if let Some(v) = a.forums_mut().get_mut(&forum) {
                        v.tags_popout = false;
                    }
                    cx.notify();
                }),
            )
            .child(gpui::anchored().anchor(gpui::Anchor::TopRight).position(gpui::point(at.x, at.y + z(8.))).snap_to_window_with_margin(z(8.)).child(card)),
    )
    .with_priority(10)
    .into_any_element()
}

pub fn guidelines_modal<H: ForumViewHost>(app: &H, cx: &mut Context<H>) -> Option<AnyElement> {
    let forum = open_forum(app)?;
    if !app.forums().get(&forum)?.guidelines_modal {
        return None;
    }
    let text = app.backend().forum_settings(forum).and_then(|s| s.guidelines).filter(|t| !t.is_empty())?;
    let e = cx.entity();
    let close: phoenix_ui_kit::modal::Action = std::rc::Rc::new(move |_, cx| {
        e.update(cx, |a, cx| {
            if let Some(v) = a.forums_mut().get_mut(&forum) {
                v.guidelines_modal = false;
            }
            cx.notify();
        })
    });
    let ok = close.clone();
    let body = div()
        .id("forum-guide-modal-body")
        .min_h_0()
        .overflow_y_scroll()
        .pb(z(16.))
        .text_size(z(14.))
        .line_height(z(18.))
        .font_weight(FontWeight::NORMAL)
        .text_color(c(tok(idx::TEXT_DEFAULT)))
        .child(app.markdown_body_sm(&text));
    let footer = phoenix_ui_kit::controls::button("forum-guide-ok", phoenix_i18n::t!("forum.got_it"), phoenix_ui_kit::controls::BtnKind::Primary)
        .flex_1()
        .on_click(move |_, w, cx| ok(w, cx));
    Some(phoenix_modals_ui::card::card_with(480., phoenix_i18n::t!("forum.guide"), None, body.into_any_element(), Some(footer.into_any_element()), close))
}

