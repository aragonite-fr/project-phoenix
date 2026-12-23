use gpui::{AnyElement, ClickEvent, Context, FontWeight, IntoElement, ParentElement, SharedString, Styled, Window, div, prelude::*};
use gpui_component::input::Input;
use phoenix_chat_ui::state::CreateThread;
use phoenix_host::AppHost;
use phoenix_model::Id;
use phoenix_theme::{c, generated::idx, tok, z};
use phoenix_ui_kit::tag::Tag as _;

pub trait ThreadCreateHost: AppHost {
    fn active_thread_form(&self) -> Option<&CreateThread>;
    fn toggle_thread_private(&mut self);
    fn close_create_thread(&mut self, window: &mut Window, cx: &mut Context<Self>);
    fn thread_source_preview(&self, channel: Id, msg: Id, cx: &mut Context<Self>) -> Option<AnyElement>;
}

pub fn default_thread_name(content: &str, embed_title: Option<&str>, poll_question: Option<&str>) -> String {
    fn cut(s: &str, n: usize) -> String {
        if s.encode_utf16().count() > n { String::from_utf16_lossy(&s.encode_utf16().take(n).collect::<Vec<_>>()) + "..." } else { s.to_string() }
    }
    let len = |s: &str| s.encode_utf16().count();
    if let Some(t) = embed_title.filter(|t| !t.is_empty()) {
        return cut(t, 40);
    }
    if let Some(q) = poll_question.filter(|q| !q.is_empty()) {
        return cut(q, 80);
    }
    let first = content.split('\n').next().unwrap_or("");
    let line = first.trim_start_matches([' ', '#', '-']);
    let sep = |c: char| c.is_whitespace() || "!@#$%^&*()_-+={}[]:\";'<>?,./".contains(c);
    let mut parts: Vec<&str> = Vec::new();
    let mut start = 0;
    let mut in_sep = None;
    for (i, ch) in line.char_indices() {
        let s = sep(ch);
        if in_sep.is_some_and(|w| w != s) {
            parts.push(&line[start..i]);
            start = i;
        }
        in_sep = Some(s);
    }
    parts.push(&line[start..]);
    if line.chars().next().is_some_and(sep) {
        parts.insert(0, "");
    }
    let mut out = parts[0].to_string();
    for p in &parts[1..] {
        if len(&out) + len(p) > 40 {
            break;
        }
        out.push_str(p);
    }
    cut(&out, 40)
}

fn t(i: usize) -> gpui::Hsla {
    c(tok(i))
}

fn icon(name: &str, size: f32, color: gpui::Hsla) -> gpui::Svg {
    gpui::svg().path(phoenix_theme::icons::path(name)).size(z(size)).flex_none().text_color(color)
}

pub fn panel<H: ThreadCreateHost>(app: &H, width: gpui::Pixels, cx: &mut Context<H>) -> Option<AnyElement> {
    let s = app.active_thread_form()?;
    let private = s.private;
    let (name, starter) = (s.name.clone(), s.starter.clone());
    let source = s.source.as_ref().map(|(m, _)| *m);
    let preview = source.and_then(|mid| app.thread_source_preview(s.channel, mid, cx)).map(|m| div().pb(z(24.)).child(m));
    let header = div()
        .flex_none()
        .h(z(phoenix_theme::m::HEADER_H))
        .pt(z(8.))
        .pr(z(8.))
        .pb(z(8.))
        .pl(z(20.))
        .border_b_1()
        .border_color(t(idx::BORDER_SUBTLE))
        .flex()
        .items_center()
        .child(div().size(z(32.)).flex().items_center().justify_center().child(icon("chat/thread", 20., t(idx::ICON_MUTED))))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_size(z(16.))
                .line_height(z(20.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(t(idx::TEXT_STRONG))
                .child(phoenix_i18n::t!("thread.name_placeholder")),
        )
        .child(
            phoenix_ui_kit::a11y::named(div().id("create-thread-close"), gpui::Role::Button, || phoenix_i18n::t!("common.close"))
                .relative()
                .flex_none()
                .ml(z(10.))
                .size(z(32.))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .node("button", || "create-thread-close".into())
                .child(icon("close", 20., t(idx::INTERACTIVE_ICON_DEFAULT)))
                .on_click(cx.listener(|a, _: &ClickEvent, window, cx| a.close_create_thread(window, cx))),
        );
    let label = |text: SharedString| {
        div()
            .mb(z(8.))
            .text_size(z(16.))
            .line_height(z(20.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(t(idx::TEXT_STRONG))
            .child(text)
    };
    let checkbox = div()
        .size(z(20.))
        .flex_none()
        .rounded(z(4.))
        .border_1()
        .border_color(t(if private { idx::CHECKBOX_BORDER_SELECTED_DEFAULT } else { idx::CHECKBOX_BORDER_DEFAULT }))
        .bg(t(if private { idx::CHECKBOX_BACKGROUND_SELECTED_DEFAULT } else { idx::CHECKBOX_BACKGROUND_DEFAULT }))
        .flex()
        .items_center()
        .justify_center()
        .when(private, |d| d.child(icon("check", 14., t(idx::CHECKBOX_ICON_ACTIVE))));
    let form = div()
        .mx(z(20.))
        .mb(z(20.))
        .flex()
        .flex_col()
        .child(
            div()
                .my(z(16.))
                .size(z(64.))
                .rounded_full()
                .bg(t(idx::BACKGROUND_MOD_STRONG))
                .flex()
                .items_center()
                .justify_center()
                .child(icon("chat/thread", 32., t(idx::ICON_SUBTLE))),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(z(24.))
                .child(
                    div().flex().flex_col().child(label(if source.is_some() { phoenix_i18n::t!("thread.name_optional") } else { phoenix_i18n::t!("thread.name") })).child(
                        div()
                            .id("create-thread-name")
                            .relative()
                            .h(z(40.))
                            .rounded(z(8.))
                            .border_1()
                            .border_color(t(idx::INPUT_BORDER_DEFAULT))
                            .bg(t(idx::INPUT_BACKGROUND_DEFAULT))
                            .px(z(12.))
                            .flex()
                            .items_center()
                            .text_size(z(16.))
                            .node("textbox", || "create-thread-name".into())
                            .child(Input::new(&name).appearance(false).bordered(false)),
                    ),
                )
                .when(source.is_none(), |d| d.child(
                    div().flex().flex_col().child(label(phoenix_i18n::t!("thread.private"))).child(
                        phoenix_ui_kit::a11y::check(div().id("create-thread-private"), gpui::Role::CheckBox, phoenix_i18n::t!("thread.private"), private)
                            .relative()
                            .flex()
                            .gap(z(12.))
                            .cursor_pointer()
                            .node("checkbox", || "create-thread-private".into())
                            .child(checkbox)
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_size(z(16.))
                                    .line_height(z(20.))
                                    .text_color(t(idx::TEXT_STRONG))
                                    .child(phoenix_i18n::t!("thread.private_hint")),
                            )
                            .on_click(cx.listener(|app, _: &ClickEvent, _, cx| {
                                app.toggle_thread_private();
                                cx.notify();
                            })),
                    ),
                )),
        );
    let composer = div()
        .id("create-thread-composer")
        .relative()
        .flex_none()
        .mx(z(10.))
        .mb(z(10.))
        .min_h(z(58.))
        .rounded(z(8.))
        .border_1()
        .border_color(t(idx::BORDER_SUBTLE))
        .bg(t(idx::CHAT_BACKGROUND_DEFAULT))
        .pl(z(10.))
        .pr(z(12.))
        .flex()
        .items_center()
        .text_size(z(16.))
        .line_height(z(22.))
        .node("textbox", || "create-thread-composer".into())
        .child(div().flex_1().child(Input::new(&starter).appearance(false).bordered(false)));
    Some(
        div()
            .id("create-thread")
            .relative()
            .w(width)
            .flex_none()
            .h_full()
            .border_l_1()
            .border_t_1()
            .border_r_1()
            .rounded_tl(z(12.))
            .overflow_hidden()
            .border_color(t(idx::BORDER_SUBTLE))
            .bg(t(idx::BACKGROUND_BASE_LOWER))
            .flex()
            .flex_col()
            .node("region", || "create-thread".into())
            .child(header)
            .child(
                phoenix_ui_kit::scrollbar::host(phoenix_ui_kit::scrollbar::Bar::ThinFade)
                    .flex_1()
                    .min_h_0()
                    .child(
                        div()
                            .id("create-thread-scroll")
                            .size_full()
                            .overflow_y_scroll()
                            .track_scroll(&phoenix_ui_kit::scrollbar::handle("create-thread-scroll"))
                            .flex()
                            .flex_col()
                            .justify_end()
                            .child(form)
                            .children(preview),
                    )
                    .children(phoenix_ui_kit::scrollbar::bar_for("create-thread-scroll", phoenix_ui_kit::scrollbar::Bar::ThinFade)),
            )
            .child(composer)
            .into_any_element(),
    )
}

#[cfg(test)]
mod tests {
    use super::default_thread_name;

    #[test]
    fn default_name_matches_the_live_client() {
        let c = "[Test Phoenix] envoyé depuis le client officiel — message source pour tester les fils";
        assert_eq!(default_thread_name(c, None, None), "[Test Phoenix] envoyé depuis le client ");
        assert_eq!(default_thread_name("## Titre\nsuite", None, None), "Titre");
        assert_eq!(default_thread_name("x", Some("Embed"), None), "Embed");
        assert_eq!(default_thread_name("", None, Some("Question ?")), "Question ?");
        let long = "a".repeat(50);
        assert_eq!(default_thread_name(&long, None, None), format!("{}...", "a".repeat(40)));
    }
}
