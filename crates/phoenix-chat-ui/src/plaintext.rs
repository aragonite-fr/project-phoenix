use std::{cell::RefCell, collections::HashMap};

use futures::AsyncReadExt;
use gpui::{
    AnyElement, App, Entity, FontWeight, IntoElement, ParentElement, SharedString, StyledText, Styled, div,
    http_client::{AsyncBody, Request},
    prelude::*,
};
use gpui_component::input::{Input, InputState};
use phoenix_host::AppHost;
use phoenix_model::Attachment;
use phoenix_theme::{generated::idx, z};
use phoenix_ui_kit::context_menu::MenuItem;

pub use phoenix_text::plaintext::*;

use crate::tk;

pub type OpenFull = fn(SharedString, SharedString, u64, &mut gpui::Window);

struct LangPicker {
    url: SharedString,
    pos: gpui::Point<gpui::Pixels>,
    above: bool,
    search: Entity<InputState>,
}

thread_local! {
    static ENTRIES: RefCell<HashMap<SharedString, Entry>> = RefCell::new(HashMap::new());
    static MENU: RefCell<Option<(SharedString, gpui::Point<gpui::Pixels>)>> = const { RefCell::new(None) };
    static LANG: RefCell<Option<LangPicker>> = const { RefCell::new(None) };
}


fn entry(url: &SharedString) -> Option<Entry> {
    ENTRIES.with(|e| e.borrow().get(url).cloned())
}

fn update(url: &SharedString, f: impl FnOnce(&mut Entry)) {
    ENTRIES.with(|e| f(e.borrow_mut().entry(url.clone()).or_insert_with(|| Entry { wrap: true, markdown: true, ..Default::default() })));
}


fn fetch(url: SharedString, cx: &App) {
    update(&url, |_| {});
    let http = cx.http_client();
    cx.spawn(async move |cx| {
        let req = Request::builder().uri(url.as_ref()).header("Range", RANGE).header("Accept", "text/plain").body(AsyncBody::default());
        let result = match req {
            Ok(req) => http.send(req).await.ok(),
            Err(_) => None,
        };
        let mut done = None;
        if let Some(resp) = result.filter(|r| r.status().is_success()) {
            let range = resp.headers().get("content-range").and_then(|v| v.to_str().ok()).map(str::to_owned);
            let mut body = resp.into_body();
            let mut bytes = Vec::new();
            if body.read_to_end(&mut bytes).await.is_ok() {
                let left = remaining(range.as_deref(), bytes.len() as u64);
                let mut text = String::from_utf8_lossy(&bytes).into_owned();
                if left > 0 {
                    text.pop();
                }
                done = Some((sanitize(&text), left));
            }
        }
        update(&url, |e| match done {
            Some((text, left)) => {
                e.text = Some(text);
                e.bytes_left = left;
            }
            None => e.failed = true,
        });
        cx.update(|cx| cx.refresh_windows());
    })
    .detach();
}

fn icon_button(id: impl Into<gpui::ElementId>, icon: &str) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .flex()
        .flex_none()
        .cursor_pointer()
        .text_color(tk(idx::INTERACTIVE_TEXT_DEFAULT))
        .hover(|s| s.text_color(tk(idx::INTERACTIVE_TEXT_HOVER)))
        .child(gpui::svg().path(phoenix_theme::icons::path(icon)).size(z(20.)).text_color(tk(idx::INTERACTIVE_TEXT_DEFAULT)))
}

fn lang_button(id: &'static str, url: SharedString, above: bool) -> gpui::Stateful<gpui::Div> {
    phoenix_ui_kit::a11y::named(icon_button(id, "angle-brackets"), gpui::Role::Button, || phoenix_i18n::t!("plaintext.language")).tooltip(phoenix_ui_kit::tooltip::tip(phoenix_i18n::t!("plaintext.language"))).on_click(move |ev, w, cx: &mut App| open_language_picker(url.clone(), ev.position(), above, w, cx))
}

pub fn open_language_picker(url: SharedString, pos: gpui::Point<gpui::Pixels>, above: bool, w: &mut gpui::Window, cx: &mut App) {
    let search = cx.new(|cx| InputState::new(w, cx).placeholder(phoenix_i18n::t!("plaintext.language_search")));
    search.update(cx, |s, cx| s.focus(w, cx));
    LANG.with(|l| *l.borrow_mut() = Some(LangPicker { url, pos, above, search }));
    w.refresh();
}

pub fn set_language(url: &SharedString, language: &str) {
    update(url, |e| e.language = Some(language.to_owned()));
}

fn close_lang(w: &mut gpui::Window) {
    LANG.with(|l| *l.borrow_mut() = None);
    w.refresh();
}

fn lang_popout(url: &SharedString, current: &str, defer: bool, cx: &App) -> Option<AnyElement> {
    let (pos, above, search) = LANG.with(|l| l.borrow().as_ref().filter(|p| p.url == *url).map(|p| (p.pos, p.above, p.search.clone())))?;
    let query = search.read(cx).value().to_string();
    let mut list = div().id("plaintext-lang-list").max_h(z(240.)).overflow_y_scroll().mt(z(4.)).flex().flex_col();
    for (n, l) in filter_languages(&query).into_iter().enumerate() {
        let sel = l == current;
        let u = url.clone();
        list = list.child(
            phoenix_ui_kit::a11y::check(div().id(("plaintext-lang-opt", n)), gpui::Role::ListBoxOption, l.to_string().into(), sel)
                .px(z(8.))
                .py(z(6.))
                .rounded(z(4.))
                .flex()
                .items_center()
                .justify_between()
                .cursor_pointer()
                .text_size(z(14.))
                .line_height(z(18.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(tk(if sel { idx::TEXT_STRONG } else { idx::TEXT_DEFAULT }))
                .when(sel, |d| d.bg(tk(idx::BACKGROUND_MOD_NORMAL)))
                .hover(|d| d.bg(tk(idx::BACKGROUND_MOD_SUBTLE)))
                .on_click(move |_, w, _| {
                    update(&u, |e| e.language = Some(l.to_owned()));
                    close_lang(w);
                })
                .child(l)
                .when(sel, |d| d.child(gpui::svg().path(phoenix_theme::icons::path("check")).size(z(16.)).text_color(tk(idx::BRAND_500)))),
        );
    }
    let card = div()
        .id("plaintext-lang")
        .occlude()
        .w(z(176.))
        .pt(z(8.))
        .px(z(8.))
        .pb(z(4.))
        .rounded(z(4.))
        .bg(tk(idx::BACKGROUND_SURFACE_HIGH))
        .border_1()
        .border_color(tk(idx::BORDER_SUBTLE))
        .shadow_lg()
        .on_mouse_down_out(|_, w, _| close_lang(w))
        .child(
            div()
                .h(z(32.))
                .px(z(8.))
                .rounded(z(4.))
                .bg(tk(idx::INPUT_BACKGROUND_DEFAULT))
                .border_1()
                .border_color(tk(idx::INPUT_BORDER_DEFAULT))
                .flex()
                .items_center()
                .text_size(z(14.))
                .child(Input::new(&search).appearance(false).bordered(false)),
        )
        .child(list);
    let corner = if above { gpui::Anchor::BottomRight } else { gpui::Anchor::TopRight };
    let at = gpui::point(pos.x - z(12.), pos.y);
    let el = gpui::anchored().position(at).anchor(corner).snap_to_window_with_margin(z(8.)).child(card);
    Some(if defer { gpui::deferred(el).with_priority(20).into_any_element() } else { el.into_any_element() })
}

fn markdown_view(id: &'static str, text: &str, notice: Option<&str>) -> AnyElement {
    let style = gpui_component::text::TextViewStyle::default().paragraph_gap(gpui::rems(0.5)).heading_font_size(|level, _| match level {
        1 => z(24.),
        2 => z(20.),
        _ => z(16.),
    });
    div()
        .p(z(8.))
        .text_size(z(16.))
        .line_height(z(22.))
        .text_color(tk(idx::TEXT_DEFAULT))
        .child(gpui_component::text::TextView::markdown(id, text.to_owned()).style(style))
        .children(notice.filter(|n| !n.is_empty()).map(|n| div().mt(z(4.)).text_color(tk(idx::TEXT_MUTED)).child(n.to_owned())))
        .into_any_element()
}

pub fn size_label(bytes: u64) -> SharedString {
    let kb = bytes as f64 / 1000.;
    if kb / 1000. < 1. {
        return phoenix_i18n::t!("size.kb", size = kb.ceil() as u64);
    }
    let mb = (kb / 1000.).ceil();
    if mb < 1000. {
        return phoenix_i18n::t!("size.mb", size = mb as u64);
    }
    let gb = (mb / 100.).round() / 10.;
    let n = if gb.fract() == 0. { format!("{gb:.0}") } else { format!("{gb:.1}").replace('.', phoenix_i18n::t!("size.decimal").as_ref()) };
    phoenix_i18n::t!("size.gb", size = n)
}

pub fn render(a: &Attachment, open_full: OpenFull, cx: &App) -> Option<AnyElement> {
    let url = a.url.clone();
    let Some(e) = entry(&url) else {
        fetch(url, cx);
        return Some(div().mt(z(4.)).min_w(z(302.)).h(z(118.)).rounded_t(z(4.)).border_1().border_color(tk(idx::BORDER_SUBTLE)).bg(tk(idx::BACKGROUND_BASE_LOWER)).into_any_element());
    };
    if e.failed {
        return None;
    }
    let lang = e.language(&a.filename);
    let as_md = e.renders_markdown(&a.filename);
    let text = e.text.clone().unwrap_or_default();
    let lines = text.split('\n').count();
    let (shown, notice) = visible(&text, e.expanded, e.bytes_left);
    let notice = notice.map(|(whole, more)| {
        if whole {
            if more == 1 { phoenix_i18n::t!("plaintext.line_left", n = more) } else { phoenix_i18n::t!("plaintext.lines_left", n = more) }
        } else {
            phoenix_i18n::t!("plaintext.bytes_left", size = size_label(e.bytes_left))
        }
    });
    let suffix = match &notice {
        Some(n) if e.expanded && e.bytes_left == 0 => format!("\n... {n}"),
        Some(n) => format!("... {n}"),
        None => String::new(),
    };
    let card_w = {
        let ts = cx.text_system();
        let id = ts.resolve_font(&gpui::font(phoenix_text::fonts::mono_family()));
        let widest = format!("{shown}{suffix}")
            .lines()
            .map(|l| l.chars().map(|ch| ts.advance(id, gpui::px(14.), ch).map(|a| f32::from(a.width)).unwrap_or(0.)).sum::<f32>())
            .fold(0., f32::max);
        let half = phoenix_ui_kit::viewport::viewport_w_css() * 0.5;
        (widest + 18.).min(half).max(302.)
    };
    let code = if as_md {
        markdown_view("plaintext-md", &shown, Some(suffix.trim()))
    } else {
        let body = format!("{shown}{suffix}");
        let runs = phoenix_text::richtext::code_runs(&body, Some(&lang));
        div()
            .min_h(z(100.))
            .p(z(8.))
            .font_family(phoenix_text::fonts::mono_family())
            .text_size(z(14.))
            .line_height(z(16.))
            .text_color(tk(idx::TEXT_CODE))
            .when(!e.wrap, |d| d.whitespace_nowrap())
            .child(StyledText::new(body).with_runs(runs))
            .into_any_element()
    };
    let max_h = if e.expanded || as_md { 500. } else { (COLLAPSED_LINES as f32 * 16.).max(100.) + 26. };
    let text_box = div()
        .id(("plaintext-body", a.size))
        .min_h(z(118.))
        .max_h(z(max_h))
        .overflow_hidden()
        .when(e.expanded, |d| d.overflow_y_scroll())
        .rounded_t(z(4.))
        .border_1()
        .border_color(tk(idx::BORDER_SUBTLE))
        .bg(tk(idx::BACKGROUND_BASE_LOWER))
        .child(code);
    let can_expand = e.expanded || COLLAPSED_LINES < lines;
    let count = if e.bytes_left == 0 {
        if lines == 1 { phoenix_i18n::t!("plaintext.line", n = lines) } else { phoenix_i18n::t!("plaintext.lines", n = lines) }
    } else {
        phoenix_i18n::t!("plaintext.more_than", n = lines)
    };
    let toggle_label: SharedString = format!("{} ({count})", if e.expanded { phoenix_i18n::t!("plaintext.collapse") } else { phoenix_i18n::t!("plaintext.expand") }).into();
    let u1 = url.clone();
    let u2 = url.clone();
    let expand = can_expand.then(|| {
        div().mr(z(8.)).child(
            div()
                .id("plaintext-expand")
                .map(|d| phoenix_ui_kit::a11y::named(d, gpui::Role::Button, || toggle_label.clone()))
                .size(z(32.))
                .rounded(z(8.))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .border_1()
                .border_color(tk(idx::CONTROL_SECONDARY_BORDER_DEFAULT))
                .bg(tk(idx::CONTROL_SECONDARY_BACKGROUND_DEFAULT))
                .hover(|s| s.bg(tk(idx::CONTROL_SECONDARY_BACKGROUND_HOVER)))
                .tooltip(phoenix_ui_kit::tooltip::tip(toggle_label))
                .on_click(move |_, w, _| {
                    update(&u1, |e| e.expanded = !e.expanded);
                    w.refresh();
                })
                .child(gpui::svg().path(phoenix_theme::icons::path(if e.expanded { "chevron-up" } else { "chevron" })).size(z(20.)).text_color(tk(idx::CONTROL_SECONDARY_TEXT_DEFAULT))),
        )
    });
    let name = div()
        .min_w_0()
        .overflow_hidden()
        .flex()
        .flex_col()
        .child(div().min_w_0().overflow_hidden().text_ellipsis().whitespace_nowrap().text_size(z(14.)).line_height(z(18.)).text_color(tk(idx::TEXT_DEFAULT)).child(a.filename.clone()))
        .child(div().text_size(z(12.)).line_height(z(16.)).text_color(tk(idx::TEXT_SUBTLE)).child(size_label(a.size)));
    let open_url = a.url.clone();
    let footer = div()
        .flex()
        .items_center()
        .justify_end()
        .min_w_0()
        .p(z(12.))
        .rounded_b(z(8.))
        .border_1()
        .border_t_0()
        .border_color(tk(idx::BORDER_SUBTLE))
        .bg(tk(idx::BACKGROUND_SURFACE_HIGH))
        .text_size(z(14.))
        .text_color(tk(idx::TEXT_DEFAULT))
        .children(expand)
        .child(name)
        .child(div().flex_grow(200.).min_w(z(16.)))
        .child(lang_button("plaintext-lang", url.clone(), false))
        .child(phoenix_ui_kit::a11y::named(icon_button("plaintext-full", "maximize"), gpui::Role::Button, || phoenix_i18n::t!("plaintext.whole_file")).ml(z(16.)).tooltip(phoenix_ui_kit::tooltip::tip(phoenix_i18n::t!("plaintext.whole_file"))).on_click({
            let filename = a.filename.clone();
            let size = a.size;
            move |_, w, _| {
                open_full(open_url.clone(), filename.clone(), size, w);
            }
        }))
        .child(phoenix_ui_kit::a11y::named(icon_button("plaintext-more", "more-horizontal"), gpui::Role::Button, || phoenix_i18n::t!("plaintext.more")).ml(z(16.)).mr(z(4.)).tooltip(phoenix_ui_kit::tooltip::tip(phoenix_i18n::t!("plaintext.more"))).on_click(move |ev, w, _| {
            let p = ev.position();
            MENU.with(|m| *m.borrow_mut() = Some((u2.clone(), p)));
            w.refresh();
        }));
    let menu = MENU.with(|m| m.borrow().clone()).filter(|(u, _)| *u == url).map(|(u, pos)| {
        let md = MARKDOWN.contains(&lang.as_str());
        let dl = u.clone();
        let wrap_url = u.clone();
        let md_url = u.clone();
        let mut items = vec![
            MenuItem::action(phoenix_i18n::t!("plaintext.download"), Some(phoenix_theme::icons::path("download")), move |_, _, cx: &mut App| {
                MENU.with(|m| *m.borrow_mut() = None);
                cx.open_url(&dl);
            }),
            MenuItem::check(phoenix_i18n::t!("plaintext.wrap"), e.wrap, move |_, w, _| {
                update(&wrap_url, |e| e.wrap = !e.wrap);
                w.refresh();
            }),
        ];
        if md {
            items.push(MenuItem::check(phoenix_i18n::t!("plaintext.markdown"), e.markdown, move |_, w, _| {
                update(&md_url, |e| e.markdown = !e.markdown);
                w.refresh();
            }));
        }
        let dismiss: phoenix_ui_kit::context_menu::Dismiss = std::rc::Rc::new(|w, _| {
            MENU.with(|m| *m.borrow_mut() = None);
            w.refresh();
        });
        phoenix_ui_kit::context_menu::render_anchored(pos, gpui::Anchor::BottomLeft, items, dismiss)
    });
    let picker = lang_popout(&url, &lang, true, cx);
    Some(div().mt(z(4.)).w(z(card_w)).max_w_full().min_w(z(302.)).flex().flex_col().child(text_box).child(footer).children(menu).children(picker).into_any_element())
}

pub fn render_full<H: AppHost>(url: &SharedString, filename: &SharedString, size: u64, viewport: Option<gpui::Size<gpui::Pixels>>, cx: &mut gpui::Context<H>) -> AnyElement {
    let e = entry(url).unwrap_or_default();
    let lang = e.language(filename);
    let as_md = e.renders_markdown(filename);
    let text = e.text.clone().unwrap_or_default();
    let notice = if e.bytes_left > 0 { format!("... {}", phoenix_i18n::t!("plaintext.bytes_left", size = size_label(e.bytes_left))) } else { String::new() };
    let content = if as_md {
        markdown_view("plaintext-full-md", &text, Some(&notice))
    } else {
        let body = format!("{text}{notice}");
        let runs = phoenix_text::richtext::code_runs(&body, Some(&lang));
        div()
            .p(z(8.))
            .font_family(phoenix_text::fonts::mono_family())
            .text_size(z(14.))
            .line_height(z(16.))
            .text_color(tk(idx::TEXT_CODE))
            .when(!e.wrap, |d| d.whitespace_nowrap())
            .child(StyledText::new(body).with_runs(runs))
            .into_any_element()
    };
    let zoom = phoenix_theme::zoom();
    let (vw, vh) = viewport.map_or((1280., 800.), |v| (f32::from(v.width) / zoom, f32::from(v.height) / zoom));
    let w = (vw * 0.8).min(1280.);
    let h = vh * 0.8;
    let ent = cx.entity();
    let close: phoenix_ui_kit::modal::Action = std::rc::Rc::new(move |_, cx| ent.update(cx, |h, cx| h.close_modal(cx)));
    let card = div()
        .w(z(w))
        .h(z(h))
        .rounded(z(12.))
        .overflow_hidden()
        .bg(tk(idx::BACKGROUND_SURFACE_HIGH))
        .border_1()
        .border_color(tk(idx::BORDER_SUBTLE))
        .flex()
        .flex_col()
        .pb(z(16.))
        .child(
            div()
                .id("plaintext-full-body")
                .flex_1()
                .min_h_0()
                .overflow_scroll()
                .bg(tk(idx::BACKGROUND_BASE_LOWER))
                .child(content),
        )
        .child(
            div()
                .flex()
                .items_center()
                .justify_end()
                .pt(z(16.))
                .px(z(16.))
                .border_t_1()
                .border_color(tk(idx::BORDER_SUBTLE))
                .text_size(z(14.))
                .text_color(tk(idx::TEXT_DEFAULT))
                .child(
                    div()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(div().min_w_0().overflow_hidden().text_ellipsis().whitespace_nowrap().text_size(z(14.)).line_height(z(18.)).child(filename.clone()))
                        .child(div().text_size(z(12.)).line_height(z(16.)).text_color(tk(idx::TEXT_SUBTLE)).child(size_label(size))),
                )
                .child(div().flex_grow(200.).min_w(z(16.)))
                .child(lang_button("plaintext-full-lang", url.clone(), true)),
        )
        .children(lang_popout(url, &lang, false, cx));
    phoenix_ui_kit::modal::frame("plaintext-full", close, card)
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn size_label_follows_the_client_decimal_units() {
        assert_eq!(size_label(512), phoenix_i18n::t!("size.kb", size = 1));
        assert_eq!(size_label(69_999), phoenix_i18n::t!("size.kb", size = 70));
        assert_eq!(size_label(4_213_337), phoenix_i18n::t!("size.mb", size = 5));
        assert_eq!(size_label(2_000_000_000), phoenix_i18n::t!("size.gb", size = 2));
        assert!(size_label(1_500_000_000).starts_with('1'));
    }
}
