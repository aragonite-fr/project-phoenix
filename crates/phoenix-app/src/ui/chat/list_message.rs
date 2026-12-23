use gpui::{AnyElement, App, ElementId, Entity, ParentElement, Styled, div};
use phoenix_ui_kit::a11y::{scoped, veiled};

use crate::app::PhoenixApp;
use crate::model::{Embed, Message};

pub fn system(app: &PhoenixApp, entity: &Entity<PhoenixApp>, m: &Message) -> Option<AnyElement> {
    if !super::system::is_system(m.kind) {
        return None;
    }
    let mut r = app.render_msg(m, None);
    r.day_divider = None;
    r.group_start = false;
    super::system::render(app, entity, m, &r).map(|el| scoped(part_id(m, usize::MAX), el))
}

fn part_id(m: &Message, part: usize) -> ElementId {
    ElementId::Name(format!("list-{}-{part}", m.id.0).into())
}

pub fn shows_embed(app: &PhoenixApp, e: &Embed) -> bool {
    let sy = &app.prefs.synced;
    embed_visible(sy.flag("embeds"), sy.flag("media-links"), e)
}

fn embed_visible(embeds: bool, media_links: bool, e: &Embed) -> bool {
    embeds && (!matches!(e.kind.as_deref(), Some("image" | "gifv" | "video")) || media_links)
}

pub fn hides_text(app: &PhoenixApp, m: &Message) -> bool {
    m.content.is_empty() || (m.embeds.iter().all(|e| shows_embed(app, e)) && crate::model::hides_simple_embed_content(&m.content, &m.embeds))
}

pub fn media(app: &PhoenixApp, entity: &Entity<PhoenixApp>, m: &Message, cx: &App) -> Vec<AnyElement> {
    let covered = m.content.contains("||") && !phoenix_base::prefs::spoilers_always() && phoenix_text::markdown::has_spoiler_link(&m.content);
    m.attachments
        .iter()
        .enumerate()
        .map(|(i, a)| scoped(("list-attachment", i), super::attachment(a, cx)))
        .chain(m.embeds.iter().filter(|e| shows_embed(app, e)).enumerate().map(|(i, e)| veiled(("list-embed", i), covered, super::embed(app, entity, e, cx))))
        .chain(super::invite_embed::render(app, entity, m.author, &m.content, cx).into_iter().enumerate().map(|(i, e)| scoped(("list-invite", i), e)))
        .collect()
}

pub fn body(app: &PhoenixApp, entity: &Entity<PhoenixApp>, m: &Message, text: Option<AnyElement>, cx: &App) -> Vec<AnyElement> {
    let inner: Vec<AnyElement> = text.into_iter().chain(media(app, entity, m, cx)).collect();
    let head: Vec<AnyElement> = match &m.forward {
        Some(f) => vec![super::forward::wrap(app, f, div().flex().flex_col().min_w_0().children(inner))],
        None => inner,
    };
    head.into_iter()
        .chain(crate::ui::components::render_static(app, entity, m, cx))
        .chain(crate::ui::components::render_poll(app, entity, m))
        .enumerate()
        .map(|(i, el)| scoped(part_id(m, i), el))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::MessageKind;

    #[test]
    fn special_messages_take_the_chat_renderer() {
        for kind in [MessageKind::OtherSystem, MessageKind::Pin, MessageKind::Join, MessageKind::Boost(1), MessageKind::ThreadCreated, MessageKind::Call] {
            assert!(super::super::system::is_system(kind), "{kind:?}");
        }
        assert!(!super::super::system::is_system(MessageKind::Default));
        assert!(!super::super::system::is_system(MessageKind::Reply));
    }

    #[test]
    fn media_embeds_follow_link_preview_settings() {
        let gif = Embed { kind: Some("gifv".into()), ..Default::default() };
        let rich = Embed { kind: Some("rich".into()), ..Default::default() };
        assert!(embed_visible(true, true, &gif));
        assert!(!embed_visible(true, false, &gif));
        assert!(embed_visible(true, false, &rich));
        assert!(!embed_visible(false, true, &rich));
    }
}
