use std::{
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

use gpui::{AnyElement, FontWeight, ParentElement, SharedString, Styled, div, prelude::*};
use phoenix_backend::{slash, types::commands::SlashCommand};
use phoenix_theme::{Palette, c, fz, generated::idx, space, tok, z};
use phoenix_ui_kit::tag::Tag as _;

static NONCE_SEQ: AtomicU64 = AtomicU64::new(1);

pub fn next_nonce() -> u64 {
    let ms = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0);
    let seq = NONCE_SEQ.fetch_add(1, Ordering::Relaxed) & 0xfff;
    phoenix_api::models::Snowflake::from_timestamp_ms(ms).0 | seq
}

pub fn type_hint(kind: u64) -> &'static str {
    match kind {
        4 => "integer",
        5 => "true/false",
        6 => "user",
        7 => "channel",
        8 => "role",
        9 => "mentionable",
        10 => "number",
        11 => "attachment",
        _ => "text",
    }
}

pub fn name_query(t: &str) -> Option<&str> {
    let q = t.strip_prefix('/')?;
    (!q.contains(char::is_whitespace)).then_some(q)
}

pub fn nsfw_commands_allowed(adult: Option<bool>, guild_channel_nsfw: Option<bool>, dm_setting: bool) -> bool {
    adult == Some(true) && guild_channel_nsfw.unwrap_or(dm_setting)
}

pub fn app_icon(cmd: &SlashCommand, size: f32) -> AnyElement {
    if let Some(url) = &cmd.app_icon {
        return gpui::img(SharedString::from(url.clone())).size(z(size)).flex_none().rounded_full().into_any_element();
    }
    let initial: SharedString = cmd.app_name.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default().into();
    div()
        .size(z(size))
        .flex_none()
        .rounded_full()
        .bg(c(Palette::BLURPLE))
        .flex()
        .items_center()
        .justify_center()
        .text_size(z(size / 2.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(gpui::white())
        .child(initial)
        .into_any_element()
}

pub fn popup() -> gpui::Div {
    div()
        .tag(|| "autocomplete".into())
        .absolute()
        .occlude()
        .left(z(8. + space::xs()))
        .right(z(16. + space::xs()))
        .bottom(z(8.))
        .rounded(z(5.))
        .bg(crate::tk(idx::BACKGROUND_SURFACE_HIGH))
        .shadow(phoenix_ui_kit::shadow::popout_shadow())
        .overflow_hidden()
        .flex()
        .flex_col()
}

pub fn command_row(i: usize, sel: usize, cmd: &SlashCommand) -> gpui::Stateful<gpui::Div> {
    let usage: String = cmd.options().iter().filter(|o| slash::required(o)).map(|o| format!(" {}", slash::name(o))).collect();
    div()
        .id(("slash-cmd", i))
        .map(|d| phoenix_ui_kit::a11y::option(d, i == sel, || format!("/{}{usage}, {}, {}", cmd.name, cmd.description, cmd.app_name).into()))
        .h(z(56.))
        .flex_none()
        .px(z(8.))
        .py(z(8.))
        .rounded(z(3.))
        .cursor_pointer()
        .when(i == sel, |d| d.bg(crate::tk(idx::INTERACTIVE_BACKGROUND_HOVER)))
        .hover(|s| s.bg(crate::tk(idx::INTERACTIVE_BACKGROUND_HOVER)))
        .flex()
        .items_center()
        .gap(z(12.))
        .child(app_icon(cmd, 32.))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(z(4.))
                        .text_size(fz(16.))
                        .line_height(fz(20.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(c(tok(idx::TEXT_STRONG)))
                        .child(SharedString::from(format!("/{}", cmd.name)))
                        .when(!usage.is_empty(), |d| d.child(div().text_size(fz(14.)).text_color(c(tok(idx::TEXT_MUTED))).child(SharedString::from(usage)))),
                )
                .child(
                    div()
                        .mt(z(4.))
                        .whitespace_nowrap()
                        .overflow_hidden()
                        .text_ellipsis()
                        .text_size(fz(12.))
                        .line_height(fz(16.))
                        .text_color(c(tok(idx::TEXT_MUTED)))
                        .child(SharedString::from(cmd.description.clone())),
                ),
        )
        .child(
            div()
                .flex_none()
                .ml(z(16.))
                .text_size(fz(12.))
                .line_height(fz(16.))
                .text_color(c(tok(idx::TEXT_MUTED)))
                .child(SharedString::from(cmd.app_name.clone())),
        )
}

#[cfg(test)]
mod tests {
    #[test]
    fn nsfw_commands_follow_the_age_gate_and_the_dm_setting() {
        assert!(!nsfw_commands_allowed(None, None, true));
        assert!(!nsfw_commands_allowed(Some(false), Some(true), true));
        assert!(nsfw_commands_allowed(Some(true), None, true));
        assert!(!nsfw_commands_allowed(Some(true), None, false));
        assert!(nsfw_commands_allowed(Some(true), Some(true), false));
        assert!(!nsfw_commands_allowed(Some(true), Some(false), true));
    }

    use super::*;
    #[test]
    fn query_only_while_typing_name() {
        assert_eq!(name_query("/ba"), Some("ba"));
        assert_eq!(name_query("/"), Some(""));
        assert_eq!(name_query("/ban user:1"), None);
        assert_eq!(name_query("hi"), None);
        assert_eq!(type_hint(6), "user");
    }
}
