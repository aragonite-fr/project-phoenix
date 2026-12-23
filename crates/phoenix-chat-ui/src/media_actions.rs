use std::cell::RefCell;
use std::rc::Rc;

use gpui::{AnyElement, Context, InteractiveElement, IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled, div, prelude::FluentBuilder, svg};
use phoenix_backend::backend::AttachmentPatch;
use phoenix_i18n::t;
use phoenix_model::{Attachment, AttachmentKind, Id, Message};
use phoenix_theme::generated::idx;
use phoenix_theme::z;

use crate::history::HistoryHost;
use crate::icons::ChatIcon;
use crate::tk;

pub trait MediaActionsHost: HistoryHost {
    fn open_attachment_edit(o: Owner, a: Attachment);
    fn open_attachment_remove(o: Owner, id: Id);
    fn replace_with(&mut self, m: Message, cx: &mut Context<Self>);
    fn set_chat_error(&mut self, e: SharedString);
}

pub const BUTTON: f32 = 32.;

#[derive(Clone, Debug, Default)]
pub struct Owner {
    pub channel: Id,
    pub message: Id,
    pub attachments: Vec<Attachment>,
    pub has_content: bool,
}

thread_local! {
    static OWNER: RefCell<Option<Rc<Owner>>> = const { RefCell::new(None) };
}

pub fn set_owner(o: Option<Owner>) {
    OWNER.with(|c| *c.borrow_mut() = o.map(Rc::new));
}

fn owner_of(a: &Attachment) -> Option<Rc<Owner>> {
    OWNER.with(|c| c.borrow().clone()).filter(|o| a.id != Id::default() && o.attachments.iter().any(|x| x.id == a.id))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Edit,
    Remove,
    Download,
}

pub fn actions(a: &Attachment, own: bool, removable: bool, hide_media_options: bool, single: bool) -> Vec<Action> {
    let solo_clip = a.clip && single;
    let mut out = Vec::new();
    if own && !solo_clip {
        out.push(Action::Edit);
    }
    if own && removable {
        out.push(Action::Remove);
    }
    let download = !solo_clip
        && match a.kind {
            AttachmentKind::Video | AttachmentKind::Audio => !hide_media_options,
            AttachmentKind::File => true,
            _ => false,
        };
    if download {
        out.push(Action::Download);
    }
    out
}

pub fn fit(n: usize, width: f32) -> usize {
    let slots = ((width - 8.) / BUTTON).floor().max(0.) as usize;
    n.min(slots)
}

fn removable(o: &Owner) -> bool {
    o.attachments.iter().filter(|a| !a.thumbnail).count() > 1 || o.has_content
}

pub fn bar<H: MediaActionsHost>(a: &Attachment, group: SharedString, width: f32, visual: bool, single: bool) -> Option<AnyElement> {
    let owner = owner_of(a);
    let list = actions(a, owner.is_some(), owner.as_deref().is_some_and(removable), false, single);
    let keep = fit(list.len(), width);
    if keep == 0 {
        return None;
    }
    let skip = list.len() - keep;
    let url: SharedString = if a.original.is_empty() { a.url.clone() } else { a.original.clone() };
    let buttons = list.into_iter().skip(skip).map(|act| button::<H>(act, a, owner.clone(), url.clone()));
    Some(
        div()
            .absolute()
            .when(visual, |d| d.top(z(4.)).right(z(4.)))
            .when(!visual, |d| d.top(z(-8.)).right(z(-8.)).border_1().border_color(tk(idx::BACKGROUND_BASE_LOWER)))
            .rounded(z(5.))
            .overflow_hidden()
            .flex()
            .bg(tk(idx::BACKGROUND_BASE_LOW))
            .opacity(0.)
            .group_hover(group, |s| s.opacity(1.))
            .children(buttons)
            .into_any_element(),
    )
}

fn button<H: MediaActionsHost>(act: Action, a: &Attachment, owner: Option<Rc<Owner>>, url: SharedString) -> AnyElement {
    let (key, icon, tip) = match act {
        Action::Edit => ("edit", ChatIcon::Edit.path(), t!("upload.modify")),
        Action::Remove => ("remove", ChatIcon::Trash.path(), t!("media_actions.delete")),
        Action::Download => ("download", phoenix_theme::icons::path("download"), t!("media_actions.download")),
    };
    let critical = act == Action::Remove;
    let target = a.clone();
    let group: SharedString = format!("mact-{key}-{}", a.url).into();
    phoenix_ui_kit::a11y::named(div().id(gpui::ElementId::Name(format!("mact-{key}-{}", a.url).into())), gpui::Role::Button, || tip.clone())
        .p(z(6.))
        .flex()
        .cursor_pointer()
        .when(!critical, |d| d.hover(|s| s.bg(tk(idx::INTERACTIVE_BACKGROUND_HOVER))).active(|s| s.bg(tk(idx::INTERACTIVE_BACKGROUND_ACTIVE))))
        .when(critical, |d| d.hover(|s| s.bg(tk(idx::CONTROL_CRITICAL_PRIMARY_BACKGROUND_DEFAULT))).active(|s| s.bg(tk(idx::CONTROL_CRITICAL_PRIMARY_BACKGROUND_ACTIVE))))
        .tooltip(phoenix_ui_kit::tooltip::tip(tip))
        .group(group.clone())
        .child(
            svg()
                .path(icon)
                .flex_none()
                .size(z(20.))
                .text_color(tk(idx::INTERACTIVE_TEXT_DEFAULT))
                .group_hover(group, |s| s.text_color(tk(if critical { idx::CONTROL_CRITICAL_PRIMARY_TEXT_DEFAULT } else { idx::INTERACTIVE_TEXT_HOVER }))),
        )
        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(move |_, _, cx| {
            cx.stop_propagation();
            match (act, owner.as_deref()) {
                (Action::Edit, Some(o)) => H::open_attachment_edit(o.clone(), target.clone()),
                (Action::Remove, Some(o)) => H::open_attachment_remove(o.clone(), target.id),
                (Action::Download, _) => cx.open_url(&url),
                _ => {}
            }
        })
        .into_any_element()
}

pub fn edit_patch(list: &[Attachment], id: Id, description: &str, spoiler: bool) -> Vec<AttachmentPatch> {
    list.iter()
        .map(|x| {
            if x.id == id {
                AttachmentPatch { id, description: Some(description.to_owned()), spoiler: Some(spoiler) }
            } else {
                AttachmentPatch { id: x.id, ..Default::default() }
            }
        })
        .collect()
}

pub fn remove_patch(list: &[Attachment], id: Id) -> Vec<AttachmentPatch> {
    list.iter().filter(|x| x.id != id).map(|x| AttachmentPatch { id: x.id, ..Default::default() }).collect()
}

pub fn patch_attachments<H: MediaActionsHost>(app: &mut H, channel: Id, message: Id, list: Vec<AttachmentPatch>, cx: &mut Context<H>) {
    let fut = app.history_backend().patch_attachments(channel, message, list);
    cx.spawn(async move |this, cx| {
        let res = fut.await;
        let _ = this.update(cx, |this, cx| match res {
            Ok(m) => this.replace_with(m, cx),
            Err(e) => this.set_chat_error(e.0.into()),
        });
    })
    .detach();
    cx.notify();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(id: u64, kind: AttachmentKind) -> Attachment {
        Attachment { id: Id(id), kind, url: format!("https://x/{id}").into(), ..Default::default() }
    }

    #[test]
    fn own_media_gets_edit_and_remove_others_only_download_where_allowed() {
        let img = at(1, AttachmentKind::Image);
        let vid = at(2, AttachmentKind::Video);
        let file = at(3, AttachmentKind::File);
        assert_eq!(actions(&img, true, true, false, true), vec![Action::Edit, Action::Remove]);
        assert_eq!(actions(&img, true, false, false, true), vec![Action::Edit]);
        assert!(actions(&img, false, false, false, true).is_empty());
        assert_eq!(actions(&vid, false, false, false, true), vec![Action::Download]);
        assert!(actions(&vid, false, false, true, true).is_empty());
        assert_eq!(actions(&file, true, true, true, false), vec![Action::Edit, Action::Remove, Action::Download]);
    }

    #[test]
    fn a_clip_alone_keeps_only_remove() {
        let clip = Attachment { clip: true, ..at(4, AttachmentKind::Video) };
        assert_eq!(actions(&clip, true, true, false, true), vec![Action::Remove]);
        assert!(actions(&clip, false, false, false, true).is_empty());
        assert_eq!(actions(&clip, true, true, false, false), vec![Action::Edit, Action::Remove, Action::Download]);
    }

    #[test]
    fn thumbnails_do_not_count_as_a_second_attachment() {
        let thumb = Attachment { thumbnail: true, ..at(6, AttachmentKind::Image) };
        let o = Owner { attachments: vec![at(5, AttachmentKind::Video), thumb], ..Default::default() };
        assert!(!removable(&o));
    }

    #[test]
    fn narrow_items_keep_the_last_buttons_that_fit() {
        assert_eq!(fit(3, 550.), 3);
        assert_eq!(fit(3, 72.), 2);
        assert_eq!(fit(3, 39.), 0);
    }

    #[test]
    fn patches_follow_the_client_bodies() {
        let list = vec![at(1, AttachmentKind::Image), at(2, AttachmentKind::Image)];
        let body = phoenix_backend::backend::attachment_patch_body(&edit_patch(&list, Id(2), "alt", true));
        assert_eq!(body, serde_json::json!([{ "id": "1" }, { "id": "2", "description": "alt", "is_spoiler": true }]));
        let body = phoenix_backend::backend::attachment_patch_body(&remove_patch(&list, Id(1)));
        assert_eq!(body, serde_json::json!([{ "id": "2" }]));
    }
}
