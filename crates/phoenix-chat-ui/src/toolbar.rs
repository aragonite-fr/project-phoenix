use gpui::{AnyElement, App, ClickEvent, Div, IntoElement, ParentElement, SharedString, Styled, Window, div, prelude::*};
use phoenix_model::Id;
use phoenix_theme::{generated::idx, z};
use phoenix_ui_kit::icon::Icon;
use phoenix_ui_kit::tag::Tag as _;
use phoenix_ui_kit::tooltip::Tipped as _;

use crate::icons::{ChatIcon, icon};
use crate::tk;

pub fn bar_button(id: impl Into<gpui::ElementId>) -> gpui::Stateful<Div> {
    div()
        .id(id)
        .size(z(28.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(z(6.))
        .cursor_pointer()
        .group("bar-btn")
        .hover(|s| s.bg(tk(idx::INTERACTIVE_BACKGROUND_HOVER)))
        .active(|s| s.bg(tk(idx::INTERACTIVE_BACKGROUND_ACTIVE)))
}

fn published_button(msg: u64) -> gpui::Stateful<Div> {
    tool_button("tb-publish", msg, phoenix_theme::icons::path("megaphone"), 20.).opacity(0.5).cursor(gpui::CursorStyle::Arrow)
}

const ICON_EASE_MS: u64 = 400;

trait NamedTip {
    fn named_tip(self, label: SharedString) -> Self;
}

impl NamedTip for gpui::Stateful<Div> {
    fn named_tip(self, label: SharedString) -> Self {
        phoenix_ui_kit::a11y::named(self.tip(label.clone()), gpui::Role::Button, || label)
    }
}

pub fn tool_button(id: &'static str, msg: u64, i: SharedString, _size: f32) -> gpui::Stateful<Div> {
    use gpui::AnimationExt;
    let k = phoenix_ui_kit::hover::key(("tb-icon", id, msg));
    let glyph = gpui::svg()
        .path(i)
        .flex_none()
        .text_color(tk(idx::INTERACTIVE_TEXT_DEFAULT))
        .group_hover("bar-btn", |s| s.text_color(tk(idx::INTERACTIVE_TEXT_HOVER)))
        .id("glyph")
        .group_active("bar-btn", |s| s.text_color(tk(idx::INTERACTIVE_TEXT_ACTIVE)).size(z(20.)));
    let sized = match phoenix_ui_kit::hover::state(k) {
        Some((on, at)) if at.elapsed() < std::time::Duration::from_millis(ICON_EASE_MS) => glyph
            .with_animation(
                gpui::ElementId::Name(format!("tb-icon-{id}-{on}-{at:?}").into()),
                gpui::Animation::new(std::time::Duration::from_millis(ICON_EASE_MS)).with_easing(phoenix_ui_kit::hover::cubic_bezier(0.16, 1., 0.3, 1.)),
                move |g, t| g.size(z(if on { 20. + 2. * t } else { 22. - 2. * t })),
            )
            .into_any_element(),
        Some((true, _)) => glyph.size(z(22.)).into_any_element(),
        _ => glyph.size(z(20.)).into_any_element(),
    };
    phoenix_ui_kit::hover::track(bar_button(id), k)
        .node("button", move || format!("msg-toolbar-{}", id.strip_prefix("tb-").unwrap_or(id)))
        .child(sized)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolbarButton {
    CopyId,
    CopyLink,
    Configure,
    MarkUnread,
    Bookmark,
    Pin,
    Thread,
    ReplySelf,
    Quick,
    AddReaction,
    Reply,
    Edit,
    Forward,
    ViewThread,
    Publish,
    Delete,
    More,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct ToolbarCaps {
    pub expanded: bool,
    pub dev: bool,
    pub own: bool,
    pub can_edit: bool,
    pub can_pin: bool,
    pub can_start_thread: bool,
    pub can_view_thread: bool,
    pub can_delete: bool,
    pub can_publish: bool,
    pub can_configure_join: bool,
    pub can_reply: bool,
    pub can_forward: bool,
    pub no_reactions: bool,
}

pub fn toolbar_layout(k: ToolbarCaps) -> Vec<ToolbarButton> {
    use ToolbarButton::*;
    let mut v = Vec::new();
    if k.expanded {
        if k.dev {
            v.push(CopyId);
        }
        v.push(CopyLink);
        if k.can_configure_join {
            v.push(Configure);
        }
        v.extend([MarkUnread, Bookmark]);
        if k.can_pin {
            v.push(Pin);
        }
        if k.can_start_thread {
            v.push(Thread);
        }
        if k.own && k.can_reply {
            v.push(ReplySelf);
        }
    } else if !k.no_reactions {
        v.push(Quick);
    }
    if !k.no_reactions {
        v.push(AddReaction);
    }
    if !k.own && k.can_reply {
        v.push(Reply);
    }
    if k.can_edit {
        v.push(Edit);
    }
    if k.can_forward {
        v.push(Forward);
    }
    if !k.can_start_thread && k.can_view_thread {
        v.push(ViewThread);
    }
    if k.can_publish {
        v.push(Publish);
    }
    if k.can_delete && k.expanded {
        v.push(Delete);
    } else {
        v.push(More);
    }
    v
}

pub const CROSSPOSTED: u64 = 1;

pub enum ToolbarEvent {
    Retry,
    Discard,
    React(SharedString, Option<Id>),
    CopyLink,
    Configure,
    MarkUnread,
    Bookmark(bool),
    Pin { skip_confirm: bool },
    Thread,
    Reply,
    AddReaction,
    Edit,
    Forward,
    ViewThread,
    Publish,
    Delete { skip_confirm: bool },
    More(gpui::Point<gpui::Pixels>),
}

pub struct ToolbarProps {
    pub msg: Id,
    pub menu_open: bool,
    pub local: bool,
    pub failed: bool,
    pub caps: ToolbarCaps,
    pub quick: Vec<(SharedString, Option<Id>)>,
    pub bookmarked: bool,
    pub pinned: bool,
    pub crossposted: bool,
}

type OnEvent = std::rc::Rc<dyn Fn(ToolbarEvent, &mut Window, &mut App)>;

pub fn toolbar(p: ToolbarProps, on_event: impl Fn(ToolbarEvent, &mut Window, &mut App) + 'static) -> AnyElement {
    let id = p.msg;
    let on: OnEvent = std::rc::Rc::new(on_event);
    let fire = |ev: fn() -> ToolbarEvent| {
        let on = on.clone();
        move |_: &ClickEvent, w: &mut Window, cx: &mut App| on(ev(), w, cx)
    };
    let mut bar = div()
        .absolute()
        .right(z(14.))
        .top(z(-16.))
        .invisible()
        .group_hover("msg", |s| s.visible())
        .when(p.menu_open, |d| d.visible())
        .flex()
        .items_center()
        .p(z(2.))
        .bg(tk(idx::BACKGROUND_SURFACE_HIGH))
        .border_1()
        .border_color(tk(idx::BORDER_MUTED))
        .rounded(z(8.))
        .node("toolbar", || "msg-toolbar".into())
        .shadow(vec![gpui::BoxShadow {
            color: gpui::hsla(0., 0., 0., 0.14),
            offset: gpui::point(z(0.), z(1.)),
            blur_radius: z(4.),
            spread_radius: z(0.),
            inset: false,
        }]);
    if p.local {
        if !p.failed {
            return div().into_any_element();
        }
        return bar
            .child(tool_button("tb-retry", id.0, ChatIcon::Retry.path(), 20.).named_tip(phoenix_i18n::t!("tb.retry")).on_click(fire(|| ToolbarEvent::Retry)))
            .child(tool_button("tb-discard", id.0, ChatIcon::Trash.path(), 20.).named_tip(phoenix_i18n::t!("tb.delete")).on_click(fire(|| ToolbarEvent::Discard)))
            .into_any_element();
    }
    let bookmarked = p.bookmarked;
    for b in toolbar_layout(p.caps) {
        use ToolbarButton as B;
        let el: AnyElement = match b {
            B::Quick => {
                for (i, (emoji, eid)) in p.quick.iter().cloned().enumerate() {
                    let on = on.clone();
                    let spoken = emoji.clone();
                    bar = bar.child(
                        phoenix_ui_kit::a11y::named(bar_button(("quick", i)), gpui::Role::Button, move || phoenix_ui_kit::a11y::emoji_name(&spoken).into())
                            .node("button", move || format!("msg-toolbar-quick-{i}"))
                            .child(phoenix_media::emoji::emoji_element(&emoji, 20.))
                            .on_click(move |_, w, cx| on(ToolbarEvent::React(emoji.clone(), eid), w, cx)),
                    );
                }
                div().w(z(1.)).h(z(24.)).my(z(2.)).mx(z(4.)).rounded_full().bg(tk(idx::BORDER_SUBTLE)).into_any_element()
            }
            B::CopyId => tool_button("tb-copy-id", id.0, ChatIcon::IdBadge.path(), 20.)
                .named_tip(phoenix_i18n::t!("msg.copy_id"))
                .on_click(move |_, _, cx| cx.write_to_clipboard(gpui::ClipboardItem::new_string(id.0.to_string())))
                .into_any_element(),
            B::CopyLink => tool_button("tb-copy-link", id.0, ChatIcon::Link.path(), 20.).named_tip(phoenix_i18n::t!("tb.copy_link")).on_click(fire(|| ToolbarEvent::CopyLink)).into_any_element(),
            B::Configure => tool_button("tb-configure", id.0, phoenix_theme::icons::path("help"), 20.).named_tip(phoenix_i18n::t!("tb.configure")).on_click(fire(|| ToolbarEvent::Configure)).into_any_element(),
            B::MarkUnread => tool_button("tb-unread", id.0, ChatIcon::Unread.path(), 20.).named_tip(phoenix_i18n::t!("tb.mark_unread")).on_click(fire(|| ToolbarEvent::MarkUnread)).into_any_element(),
            B::Bookmark => {
                let on = on.clone();
                tool_button("tb-bookmark", id.0, phoenix_theme::icons::path(if bookmarked { "inbox/bookmark" } else { "menu/bookmark" }), 20.)
                    .named_tip(if bookmarked { phoenix_i18n::t!("tb.remove_bookmark") } else { phoenix_i18n::t!("msg.bookmark") })
                    .on_click(move |_, w, cx| on(ToolbarEvent::Bookmark(bookmarked), w, cx))
                    .into_any_element()
            }
            B::Pin => {
                let on = on.clone();
                tool_button("tb-pin", id.0, Icon::Pin.path(), 20.)
                    .named_tip(if p.pinned { phoenix_i18n::t!("msg.unpin") } else { phoenix_i18n::t!("msg.pin") })
                    .on_click(move |ev, w, cx| on(ToolbarEvent::Pin { skip_confirm: ev.modifiers().shift }, w, cx))
                    .into_any_element()
            }
            B::Thread => tool_button("tb-thread", id.0, phoenix_theme::icons::path("chat/thread"), 20.).named_tip(phoenix_i18n::t!("msg.create_thread")).on_click(fire(|| ToolbarEvent::Thread)).into_any_element(),
            B::ReplySelf | B::Reply => tool_button(if b == B::Reply { "tb-reply" } else { "tb-reply-self" }, id.0, Icon::Reply.path(), 20.)
                .named_tip(phoenix_i18n::t!("msg.reply"))
                .on_click(fire(|| ToolbarEvent::Reply))
                .into_any_element(),
            B::AddReaction => tool_button("tb-react", id.0, ChatIcon::AddReaction.path(), 20.).named_tip(phoenix_i18n::t!("msg.add_reaction")).on_click(fire(|| ToolbarEvent::AddReaction)).into_any_element(),
            B::Edit => tool_button("tb-edit", id.0, ChatIcon::Edit.path(), 18.).named_tip(phoenix_i18n::t!("tb.edit")).on_click(fire(|| ToolbarEvent::Edit)).into_any_element(),
            B::Forward => tool_button("tb-forward", id.0, phoenix_theme::icons::path("chat/forwarded"), 20.).named_tip(phoenix_i18n::t!("msg.forward")).on_click(fire(|| ToolbarEvent::Forward)).into_any_element(),
            B::ViewThread => tool_button("tb-view-thread", id.0, phoenix_theme::icons::path("chat/thread"), 20.).named_tip(phoenix_i18n::t!("tb.view_thread")).on_click(fire(|| ToolbarEvent::ViewThread)).into_any_element(),
            B::Publish if p.crossposted => published_button(id.0).named_tip(phoenix_i18n::t!("tb.published")).into_any_element(),
            B::Publish => tool_button("tb-publish", id.0, phoenix_theme::icons::path("megaphone"), 20.).named_tip(phoenix_i18n::t!("tb.publish")).on_click(fire(|| ToolbarEvent::Publish)).into_any_element(),
            B::Delete => {
                let on = on.clone();
                bar_button("tb-delete")
                    .child(icon(ChatIcon::Trash, 20., tk(idx::CONTROL_CRITICAL_SECONDARY_TEXT_DEFAULT)))
                    .named_tip(phoenix_i18n::t!("tb.delete"))
                    .on_click(move |ev, w, cx| on(ToolbarEvent::Delete { skip_confirm: ev.modifiers().shift }, w, cx))
                    .into_any_element()
            }
            B::More => {
                let on = on.clone();
                tool_button("tb-more", id.0, ChatIcon::More.path(), 20.).named_tip(phoenix_i18n::t!("tb.more")).on_click(move |ev, w, cx| on(ToolbarEvent::More(ev.position()), w, cx)).into_any_element()
            }
        };
        bar = bar.child(el);
    }
    bar.into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_disabled_bar_button_is_faded_with_the_default_cursor() {
        let mut button = published_button(1);
        assert_eq!(button.style().opacity, Some(0.5));
        assert_eq!(button.style().mouse_cursor, Some(gpui::CursorStyle::Arrow));
    }

    #[test]
    fn toolbar_follows_the_client_hover_bar() {
        use ToolbarButton::*;
        let other = ToolbarCaps { can_pin: true, can_start_thread: true, can_reply: true, can_forward: true, ..Default::default() };
        assert_eq!(toolbar_layout(other), [Quick, AddReaction, Reply, Forward, More]);
        let own = ToolbarCaps { own: true, can_edit: true, can_delete: true, ..other };
        assert_eq!(toolbar_layout(own), [Quick, AddReaction, Edit, Forward, More]);
        let own_poll = ToolbarCaps { can_edit: false, ..own };
        assert_eq!(toolbar_layout(own_poll), [Quick, AddReaction, Forward, More]);
        let shift = ToolbarCaps { expanded: true, dev: true, ..own };
        assert_eq!(toolbar_layout(shift), [CopyId, CopyLink, MarkUnread, Bookmark, Pin, Thread, ReplySelf, AddReaction, Edit, Forward, Delete]);
        let threaded = ToolbarCaps { can_start_thread: false, can_view_thread: true, can_publish: true, ..other };
        assert_eq!(toolbar_layout(threaded), [Quick, AddReaction, Reply, Forward, ViewThread, Publish, More]);
        assert_eq!(toolbar_layout(ToolbarCaps { expanded: true, ..other }).last(), Some(&More));
        let join = ToolbarCaps { expanded: true, can_configure_join: true, ..other };
        assert_eq!(&toolbar_layout(join)[..3], [CopyLink, Configure, MarkUnread]);
        assert!(!toolbar_layout(ToolbarCaps { can_configure_join: true, ..other }).contains(&Configure));
        let welcome = ToolbarCaps { can_reply: true, ..Default::default() };
        assert_eq!(toolbar_layout(welcome), [Quick, AddReaction, Reply, More]);
        assert_eq!(toolbar_layout(ToolbarCaps { no_reactions: true, ..other }), [Reply, Forward, More]);
        assert_eq!(toolbar_layout(ToolbarCaps::default()), [Quick, AddReaction, More]);
    }
}
