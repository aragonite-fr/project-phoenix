use std::cell::{Cell, RefCell};

use gpui::{
    Animation, AnimationExt, AnyElement, ClipboardItem, Context, Entity, FontWeight, IntoElement,
    ParentElement, Pixels, Point, SharedString, Styled, Window, div, img, prelude::*,
};
use gpui_component::{
    Sizable as _,
    input::{InputEvent, InputState},
};
use phoenix_backend::backend::Backend as _;
use phoenix_host::AppHost;
use phoenix_model::{ChannelKind, Id};
use phoenix_theme::{c, fz, generated::idx, space, tok, z};
use phoenix_ui_kit::icon::Icon;

use crate::announce::*;
use crate::app_launcher::LauncherHost;
use crate::autocomplete_state::AutocompleteHost;
use crate::slash_state::SlashHost;
use crate::state::{ChatState, PendingFile};
use crate::welcome::WelcomeHost;

pub trait AnnounceHost:
    WelcomeHost + LauncherHost + SlashHost + AutocompleteHost + AppHost<Chat = ChatState>
{
    fn uploads_mut(&mut self) -> &mut Vec<PendingFile>;
    fn push_upload(&mut self, name: String, bytes: Vec<u8>) -> bool;
    fn paste_clipboard(&mut self, item: &ClipboardItem, cx: &mut Context<Self>) -> bool;
    fn prompt_attach(&mut self, cx: &mut Context<Self>);
    fn submit_composer(&mut self, window: &mut Window, cx: &mut Context<Self>);
    fn can_thread(&self, channel: Id) -> bool;
    fn send_blocked(&self, channel: Id) -> bool;
    fn composer_placeholder(&self) -> SharedString;
    fn typing_bar(&self, window: &Window) -> AnyElement;
    fn upload_tray(&self, cx: &mut Context<Self>) -> Option<AnyElement>;
    fn toggle_gif_picker(&mut self, window: &mut Window, cx: &mut Context<Self>);
    fn open_composer_emoji(&mut self, cx: &mut Context<Self>);
    fn create_thread_from(&mut self, channel: Id, message: Id, name: &str, cx: &mut Context<Self>);
    fn crosspost(&mut self, channel: Id, message: Id, cx: &mut Context<Self>);
    fn announce_flags(channel: Id) -> (bool, bool);
    fn send_menu_open() -> bool;
    fn any_menu_open() -> bool;
    fn open_send_menu(channel: Id, can_thread: bool, pos: Point<Pixels>, window: &mut Window);
    fn close_menu();
}

thread_local! {
    static TITLE: RefCell<Option<(Entity<InputState>, gpui::Subscription)>> = const { RefCell::new(None) };
    static SHOWN_FOR: Cell<Option<Id>> = const { Cell::new(None) };
    static ACTIVE: RefCell<std::collections::HashSet<Id>> = RefCell::new(std::collections::HashSet::new());
    static HERO_HOVER: Cell<bool> = const { Cell::new(false) };
    static ORIGINAL: RefCell<Option<String>> = const { RefCell::new(None) };
    static SEND_BOX: Cell<Option<gpui::Bounds<gpui::Pixels>>> = const { Cell::new(None) };
}

fn ensure<H: AnnounceHost>(app: &H, cx: &mut Context<H>) {
    if !begin_fetch() {
        return;
    }
    let fut = app.backend().user_experiments();
    cx.spawn(async move |this, cx| {
        let res = fut.await;
        let _ = this.update(cx, |_, cx| {
            match res {
                Ok(list) => set_assignments(&list),
                Err(_) => fetch_failed(),
            }
            cx.notify();
        });
    })
    .detach();
}

pub fn channel<H: AnnounceHost>(app: &H) -> Option<Id> {
    let id = app.selected_channel()?;
    let ch = phoenix_backend::state::Slices::channel(app, id)?;
    (ch.kind == ChannelKind::Announcement && !app.is_thread(id)).then_some(id)
}

pub fn active<H: AnnounceHost>(app: &H, cx: &mut Context<H>) -> Option<Id> {
    let id = channel(app)?;
    ensure(app, cx);
    enabled().then_some(id)
}

pub fn is_active<H: AnnounceHost>(app: &H) -> bool {
    channel(app).is_some() && enabled()
}

fn remove_hero<H: AnnounceHost>(app: &mut H, channel: Id) {
    if let Some(key) = take_hero_key(channel) {
        app.uploads_mut().retain(|f| file_key(f) != key);
    }
}

fn prompt_hero<H: AnnounceHost>(channel: Id, cx: &mut Context<H>) {
    let rx = cx.prompt_for_paths(gpui::PathPromptOptions {
        files: true,
        directories: false,
        multiple: false,
        prompt: Some(phoenix_i18n::t!("announce.hero_upload")),
    });
    cx.spawn(async move |this, cx| {
        let Ok(Ok(Some(paths))) = rx.await else {
            return;
        };
        let Some(path) = paths.into_iter().next() else {
            return;
        };
        let ext = path
            .extension()
            .map(|e| e.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        if !["jpg", "jpeg", "png", "webp", "gif"].contains(&ext.as_str()) {
            return;
        }
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "image".into());
        let Ok(bytes) = std::fs::read(&path) else {
            return;
        };
        let _ = this.update(cx, |a, cx| {
            remove_hero(a, channel);
            if AnnounceHost::push_upload(a, name, bytes)
                && let Some(f) = a.chat().uploads.last()
            {
                set_hero_key(channel, file_key(f));
            }
            cx.notify();
        });
    })
    .detach();
}

pub fn enter_inserts_newline<H: AnnounceHost>(app: &H, cx: &gpui::App) -> bool {
    if is_active(app) {
        return true;
    }
    let s = app.composer().read(cx);
    has_open_code_block(&s.value(), s.cursor())
}

pub fn has_open_code_block(text: &str, cursor: usize) -> bool {
    let mut end = cursor.min(text.len());
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text[..end].matches("```").count() % 2 == 1
}

pub fn prepare_submit<H: AnnounceHost>(
    app: &mut H,
    window: &mut Window,
    cx: &mut Context<H>,
) -> bool {
    let Some(ch) = channel(app).filter(|_| enabled()) else {
        return true;
    };
    let body = app.composer().read(cx).value().to_string();
    let title = title(ch);
    if send_disabled(&body, &title) {
        return false;
    }
    let (thread, publish) = H::announce_flags(ch);
    let can_thread = app.can_thread(ch);
    let opts = SendOptions {
        create_thread: can_thread && thread,
        thread_name: thread_name(&title, &body, &phoenix_i18n::t!("announce.thread_fallback")),
        publish,
    };
    if hero(&app.chat().uploads, ch).is_some()
        && let Some(key) = hero_key(ch)
        && let Some(i) = app.chat().uploads.iter().position(|f| file_key(f) == key)
    {
        let uploads = app.uploads_mut();
        let f = uploads.remove(i);
        uploads.insert(0, f);
    }
    let text = compose(&title, &body);
    if text != body {
        app.composer()
            .update(cx, |s, cx| s.set_value(text, window, cx));
        ORIGINAL.with(|o| *o.borrow_mut() = Some(body));
    }
    set_next(opts);
    true
}

pub fn finish_submit<H: AnnounceHost>(
    app: &H,
    sent: bool,
    window: &mut Window,
    cx: &mut Context<H>,
) {
    let Some(ch) = channel(app).filter(|_| enabled()) else {
        return;
    };
    clear_next();
    let original = ORIGINAL.with(|o| o.borrow_mut().take());
    if !sent {
        if let Some(body) = original {
            app.composer()
                .update(cx, |s, cx| s.set_value(body, window, cx));
        }
        return;
    }
    clear_draft(ch);
    TITLE.with(|t| {
        if let Some((e, _)) = t.borrow().as_ref() {
            e.update(cx, |s, cx| s.set_value("", window, cx));
        }
    });
}

pub fn after_sent<H: AnnounceHost>(
    app: &mut H,
    channel: Id,
    nonce: u64,
    message: Id,
    cx: &mut Context<H>,
) {
    let Some(o) = take_pending(nonce) else { return };
    if o.create_thread {
        app.create_thread_from(channel, message, &o.thread_name, cx);
    }
    if o.publish {
        app.crosspost(channel, message, cx);
    }
}

fn title_input<H: AnnounceHost>(
    channel: Id,
    window: &mut Window,
    cx: &mut Context<H>,
) -> Entity<InputState> {
    if let Some(e) = TITLE.with(|t| t.borrow().as_ref().map(|(e, _)| e.clone())) {
        if SHOWN_FOR.with(Cell::get) != Some(channel) {
            SHOWN_FOR.with(|s| s.set(Some(channel)));
            let v = title(channel);
            e.update(cx, |s, cx| s.set_value(v, window, cx));
        }
        return e;
    }
    let e = cx
        .new(|cx| InputState::new(window, cx).placeholder(phoenix_i18n::t!("announce.title_placeholder")));
    let sub = cx.subscribe_in(&e, window, |a, st, ev: &InputEvent, w, cx| match ev {
        InputEvent::Change => {
            let raw = st.read(cx).value().to_string();
            let v = clamp_title(&raw);
            if v != raw {
                st.update(cx, |s, cx| s.set_value(v.clone(), w, cx));
            }
            if let Some(ch) = SHOWN_FOR.with(Cell::get) {
                set_title(ch, v);
            }
            cx.notify();
        }
        InputEvent::PressEnter { .. } => {
            a.focus_composer(w, cx);
        }
        _ => {}
    });
    SHOWN_FOR.with(|s| s.set(Some(channel)));
    let v = title(channel);
    if !v.is_empty() {
        e.update(cx, |s, cx| s.set_value(v, window, cx));
    }
    TITLE.with(|t| *t.borrow_mut() = Some((e.clone(), sub)));
    e
}

fn hero_slot<H: AnnounceHost>(app: &H, channel: Id, cx: &mut Context<H>) -> AnyElement {
    if let Some(f) = hero(&app.chat().uploads, channel) {
        let hover = HERO_HOVER.with(Cell::get);
        let mut slot = div()
            .id("announce-hero")
            .relative()
            .flex_none()
            .size(z(HERO))
            .rounded(z(8.))
            .overflow_hidden()
            .on_hover(cx.listener(|_, on: &bool, _, cx| {
                HERO_HOVER.with(|h| h.set(*on));
                cx.notify();
            }));
        if let Some(i) = f.thumb.clone() {
            slot = slot.child(img(i).size_full().object_fit(gpui::ObjectFit::Cover));
        }
        return slot
            .when(hover, |d| {
                d.child(
                    div().absolute().top(z(8.)).right(z(8.)).child(
                        div()
                            .id("announce-hero-remove")
                            .map(|d| phoenix_ui_kit::a11y::named(d, gpui::Role::Button, || phoenix_i18n::t!("announce.hero_remove")))
                            .size(z(24.))
                            .rounded(z(4.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .bg(c(tok(idx::BACKGROUND_SURFACE_HIGH)))
                            .cursor_pointer()
                            .tooltip(phoenix_ui_kit::tooltip::tip(phoenix_i18n::t!("announce.hero_remove")))
                            .child(
                                gpui::svg()
                                    .path(phoenix_theme::icons::path("chat/trash"))
                                    .size(z(20.))
                                    .text_color(c(tok(idx::TEXT_FEEDBACK_CRITICAL))),
                            )
                            .on_click(cx.listener(move |a, _, _, cx| {
                                remove_hero(a, channel);
                                HERO_HOVER.with(|h| h.set(false));
                                cx.notify();
                            })),
                    ),
                )
            })
            .into_any_element();
    }
    div()
        .id("announce-hero-add")
        .map(|d| phoenix_ui_kit::a11y::named(d, gpui::Role::Button, || phoenix_i18n::t!("announce.hero_upload")))
        .group("announce-hero-add")
        .flex_none()
        .size(z(HERO))
        .rounded(z(8.))
        .bg(c(tok(idx::BACKGROUND_MOD_NORMAL)))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .tooltip(phoenix_ui_kit::tooltip::tip(phoenix_i18n::t!("announce.hero_upload")))
        .child(
            gpui::svg()
                .path(phoenix_theme::icons::path("image-plus"))
                .size(z(24.))
                .text_color(c(tok(idx::INTERACTIVE_TEXT_DEFAULT)))
                .group_hover("announce-hero-add", |s| {
                    s.text_color(c(tok(idx::INTERACTIVE_TEXT_ACTIVE)))
                }),
        )
        .on_click(cx.listener(move |_, _, _, cx| {
            ACTIVE.with(|s| s.borrow_mut().insert(channel));
            prompt_hero(channel, cx);
        }))
        .into_any_element()
}

fn send_button<H: AnnounceHost>(
    app: &H,
    channel: Id,
    disabled: bool,
    cx: &mut Context<H>,
) -> AnyElement {
    let (thread, _) = H::announce_flags(channel);
    let can_thread = app.can_thread(channel);
    let sub = can_thread && thread;
    let label = phoenix_i18n::t!("announce.send");
    let button = div()
        .id("announce-send")
        .map(|d| phoenix_ui_kit::a11y::named(d, gpui::Role::Button, || label.clone()))
        .group("announce-send")
        .h(z(32.))
        .px(z(8.))
        .rounded(z(8.))
        .flex()
        .items_center()
        .gap(z(4.))
        .bg(c(tok(idx::CONTROL_PRIMARY_BACKGROUND_DEFAULT)))
        .when(disabled, |d| {
            d.opacity(0.5)
                .cursor(gpui::CursorStyle::OperationNotAllowed)
        })
        .when(!disabled, |d| {
            d.cursor_pointer()
                .hover(|s| s.bg(c(tok(idx::CONTROL_PRIMARY_BACKGROUND_HOVER))))
                .active(|s| s.bg(c(tok(idx::CONTROL_PRIMARY_BACKGROUND_ACTIVE))))
                .on_click(cx.listener(|a, _, w, cx| AnnounceHost::submit_composer(a, w, cx)))
        })
        .child(
            div()
                .p(z(4.))
                .flex()
                .items_center()
                .gap(z(4.))
                .child(
                    div()
                        .text_size(z(14.))
                        .line_height(z(18.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(c(tok(idx::TEXT_OVERLAY_LIGHT)))
                        .child(label),
                )
                .child(
                    div()
                        .relative()
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(
                            gpui::svg()
                                .path(Icon::Send.path())
                                .size(z(16.))
                                .flex_none()
                                .text_color(gpui::white()),
                        )
                        .when(sub, |d| {
                            d.child(
                                div()
                                    .absolute()
                                    .bottom(z(-4.))
                                    .right(z(-4.))
                                    .size(z(12.))
                                    .p(z(1.))
                                    .rounded(z(8.))
                                    .bg(c(tok(idx::CONTROL_PRIMARY_BACKGROUND_DEFAULT)))
                                    .group_hover("announce-send-box", |s| {
                                        s.bg(c(tok(idx::CONTROL_PRIMARY_BACKGROUND_HOVER)))
                                    })
                                    .child(
                                        gpui::svg()
                                            .path(phoenix_theme::icons::path("chat/thread"))
                                            .size(z(10.))
                                            .text_color(gpui::white()),
                                    ),
                            )
                        }),
                ),
        );
    div()
        .id("announce-send-box")
        .group("announce-send-box")
        .relative()
        .child(button)
        .child(
            gpui::canvas(|b, _, _| SEND_BOX.with(|s| s.set(Some(b))), |_, _, _, _| ())
                .absolute()
                .top_0()
                .left_0()
                .size_full(),
        )
        .on_hover(move |on, w, _| {
            let mine = H::send_menu_open();
            if *on && !H::any_menu_open() {
                let b = SEND_BOX.with(Cell::get);
                let pos = b.map_or(w.mouse_position(), |b| {
                    gpui::point(b.origin.x + b.size.width, b.origin.y - z(8.))
                });
                H::open_send_menu(channel, can_thread, pos, w);
            } else if !*on && mine {
                let b = SEND_BOX.with(Cell::get);
                let over_menu = b.is_some_and(|b| w.mouse_position().y < b.origin.y);
                if !over_menu {
                    H::close_menu();
                    w.refresh();
                }
            }
        })
        .into_any_element()
}

pub fn render<H: AnnounceHost>(
    app: &H,
    channel: Id,
    window: &mut Window,
    cx: &mut Context<H>,
) -> AnyElement {
    let body = app.composer().read(cx).value().to_string();
    let title_text = title(channel);
    let has_hero = hero(&app.chat().uploads, channel).is_some();
    let started = ACTIVE.with(|s| s.borrow().contains(&channel));
    let open = started || !body.is_empty() || has_hero || !title_text.is_empty();
    let disabled = send_disabled(&body, &title_text);
    let blocked = app.send_blocked(channel);
    let placeholder = if blocked {
        phoenix_i18n::t!("chat.no_permission")
    } else {
        app.composer_placeholder()
    };
    let title_box = title_input(channel, window, cx);
    let header = div()
        .flex_none()
        .overflow_hidden()
        .flex()
        .items_center()
        .gap(z(16.))
        .child(hero_slot(app, channel, cx))
        .child(
            div()
                .mt(z(16.))
                .h(z(28.))
                .flex_1()
                .min_w_0()
                .text_size(z(20.))
                .line_height(z(28.))
                .font_weight(FontWeight::BOLD)
                .text_color(c(tok(idx::TEXT_STRONG)))
                .child(
                    gpui_component::input::Input::new(&title_box)
                        .aria_label(phoenix_i18n::t!("announce.title_placeholder"))
                        .appearance(false)
                        .bordered(false)
                        .text_size(z(20.))
                        .line_height(z(28.)),
                ),
        );
    let header = if open {
        header
            .with_animation(
                SharedString::from(format!("announce-header-{}", channel.0)),
                Animation::new(phoenix_base::prefs::motion(320))
                    .with_easing(gpui::ease_out_quint()),
                |d, t| d.h(z(HEADER_H * t)).pt(z(HEADER_PAD * t)),
            )
            .into_any_element()
    } else {
        header.h(z(0.)).into_any_element()
    };
    let textarea = div()
        .flex_1()
        .min_w_0()
        .pr(z(8.))
        .relative()
        .pt(z(crate::composer::text_pad_y() - crate::composer::TEXT_LIFT))
        .pb(z(crate::composer::text_pad_y() + crate::composer::TEXT_LIFT))
        .text_size(fz(16.))
        .line_height(fz(22.))
        .text_color(c(tok(idx::TEXT_DEFAULT)))
        .child(
            div().mx(z(-4.)).child(
                gpui_component::input::Textarea::new(app.composer())
                    .aria_label(app.composer_placeholder())
                    .token(crate::rich_input::render_token)
                    .on_paste({
                        let this = cx.entity().downgrade();
                        move |item, _, cx| {
                            this.update(cx, |a, cx| AnnounceHost::paste_clipboard(a, item, cx))
                                .unwrap_or(false)
                        }
                    })
                    .appearance(false)
                    .bordered(false)
                    .xsmall()
                    .text_size(fz(16.))
                    .line_height(fz(22.))
                    .disabled(blocked),
            ),
        )
        .when(body.is_empty(), |d| {
            d.child(
                div()
                    .absolute()
                    .top(z(crate::composer::text_pad_y() - crate::composer::TEXT_LIFT))
                    .h(fz(22.))
                    .left_0()
                    .right_0()
                    .flex()
                    .items_center()
                    .text_color(c(tok(idx::CHANNEL_TEXT_AREA_PLACEHOLDER)))
                    .child(
                        div()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .child(phoenix_ui_kit::bidi::label(placeholder)),
                    ),
            )
        });
    let emoji_open = matches!(
        phoenix_pickers_ui::frame::open_tab(cx),
        Some((
            phoenix_pickers_ui::state::Tab::Emoji,
            phoenix_pickers_ui::state::EmojiTarget::Composer
        ))
    );
    let attach = div()
        .id("announce-attach")
        .map(|d| phoenix_ui_kit::a11y::named(d, gpui::Role::Button, || phoenix_i18n::t!("attach.upload")))
        .p(z(6.))
        .rounded(z(8.))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .group("announce-attach")
        .hover(|s| s.bg(c(tok(idx::INTERACTIVE_BACKGROUND_SELECTED))))
        .child(
            gpui::svg()
                .path(phoenix_theme::icons::path("attach/file-up"))
                .size(z(20.))
                .text_color(c(tok(idx::INTERACTIVE_TEXT_DEFAULT)))
                .group_hover("announce-attach", |s| {
                    s.text_color(c(tok(idx::INTERACTIVE_TEXT_ACTIVE)))
                }),
        )
        .on_click(cx.listener(move |a, _, _, cx| {
            ACTIVE.with(|s| s.borrow_mut().insert(channel));
            AnnounceHost::prompt_attach(a, cx);
        }));
    let footer = div()
        .h(z(56.))
        .px(z(16.))
        .flex()
        .items_center()
        .justify_between()
        .when(blocked, |d| d.invisible())
        .child(
            div()
                .ml(z(-8.))
                .flex()
                .items_center()
                .gap(z(8.))
                .child(attach)
                .child(
                    phoenix_ui_kit::hover_buttons::composer_button("gif", Icon::Gif).on_click(cx.listener(
                        |a, _, w, cx| a.toggle_gif_picker(w, cx),
                    )),
                )
                .child(
                    phoenix_ui_kit::hover_buttons::composer_button_ext("emoji", Icon::Emoji, 18., true)
                        .when(emoji_open, |d| {
                            d.bg(c(tok(idx::INTERACTIVE_BACKGROUND_SELECTED)))
                        })
                        .on_click(cx.listener(|a, _, _, cx| {
                            a.open_composer_emoji(cx)
                        })),
                ),
        )
        .child(
            div()
                .ml(z(-8.))
                .flex()
                .items_center()
                .gap(z(8.))
                .child(send_button(app, channel, disabled, cx)),
        );
    div()
        .flex_none()
        .relative()
        .flex()
        .flex_col()
        .gap(z(8.))
        .children(crate::slash_state::render(app, cx))
        .child(
            div()
                .relative()
                .px(z(space::xs()))
                .mb(z(space::xs()))
                .child(
                    div()
                        .absolute()
                        .top(z(-24.))
                        .left_0()
                        .right_0()
                        .child(app.typing_bar(window)),
                )
                .child(
                    div()
                        .id("announce-composer")
                        .flex()
                        .flex_col()
                        .rounded(z(8.))
                        .border_1()
                        .border_color(c(tok(idx::BORDER_MUTED)))
                        .bg(c(tok(idx::CHAT_BACKGROUND_DEFAULT)))
                        .relative()
                        .on_mouse_down(
                            gpui::MouseButton::Left,
                            cx.listener(move |_, _, _, cx| {
                                if ACTIVE.with(|s| s.borrow_mut().insert(channel)) {
                                    cx.notify();
                                }
                            }),
                        )
                        .children(crate::autocomplete_state::render(app, window, cx))
                        .child(
                            div()
                                .px(z(16.))
                                .flex()
                                .flex_col()
                                .child(header)
                                .child(div().flex().child(textarea))
                                .children(
                                    app.upload_tray(cx)
                                        .map(|t| div().ml(z(-16.)).child(t)),
                                ),
                        )
                        .child(div().h(z(1.)).bg(c(tok(idx::BORDER_SUBTLE))))
                        .child(footer),
                ),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::has_open_code_block;

    #[test]
    fn enter_stays_in_an_open_code_block() {
        assert!(has_open_code_block("```rust", 7));
        assert!(has_open_code_block("```rust\nfn a() {}", 18));
        assert!(!has_open_code_block("```rust\nfn a() {}\n```", 22));
        assert!(!has_open_code_block("plain text", 10));
        assert!(!has_open_code_block("```a``` and ```b```", 19));
        assert!(has_open_code_block("```a``` and ```b", 16));
        assert!(!has_open_code_block("```rust", 0));
        assert!(has_open_code_block("```é", 4));
        assert!(has_open_code_block("```é", 99));
    }
}
