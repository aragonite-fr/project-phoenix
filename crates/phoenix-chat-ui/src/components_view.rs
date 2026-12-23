use std::collections::HashSet;

use gpui::{AnyElement, App, Context, Entity, FontWeight, IntoElement, ParentElement, SharedString, div, img, prelude::*};
use phoenix_api::models as api;
use phoenix_backend::types::poll::PollView;
use phoenix_model::{Attachment, Id, Message};
use phoenix_theme::{c, generated::idx, tok, z};
use phoenix_ui_kit::a11y::{scoped, veiled};
use phoenix_ui_kit::message_controls::{checkbox, icon_svg};

use crate::components_state::ComponentsUi;
use crate::host::ChatHost;
use crate::message_components::{ButtonAction, as_attachment, button_action, button_tokens, hash, spoiler_cover, spoiler_overlay, unknown};

pub type ComponentsFn<'a> = dyn FnMut(Id, u64, &[api::Component]) -> Option<AnyElement> + 'a;

pub trait ComponentsHost: ChatHost {
    fn with_components(msg: Id, f: &mut ComponentsFn<'_>) -> Option<AnyElement>;
    fn component_markdown(&self, text: &str, reduced: bool, entity: &Entity<Self>, msg: Id) -> AnyElement;
    fn comp(&self) -> &ComponentsUi;
    fn comp_mut(&mut self) -> &mut ComponentsUi;
    fn refresh_component(&mut self, channel: Id, msg: Id);
    fn select_auto_options(&self, kind: api::SelectKind, guild: Option<Id>) -> Vec<api::SelectOption>;
    fn mosaic_grid(items: &[&Attachment], max_w: f32, cx: &App) -> gpui::Div;
    fn chat_attachment(a: &Attachment, cx: &App) -> AnyElement;
    fn send_component(&mut self, k: &CompCtx<Self>, custom_id: String, kind: u8, values: Option<Vec<String>>, cx: &mut Context<Self>);
    fn poll_of(msg: Id) -> Option<PollView>;
    fn vote_poll(&mut self, channel: Id, msg: Id, answers: Vec<u32>, cx: &mut Context<Self>);
    fn submit_interaction_modal(&mut self, cx: &mut Context<Self>);

    fn component_pending(&self, msg: Id, custom_id: &str) -> bool {
        self.comp().pending.contains(&(msg, custom_id.to_string()))
    }

    fn select_open(&self, key: &(Id, String)) -> bool {
        self.comp().open_select.as_ref() == Some(key)
    }

    fn select_values(&self, key: &(Id, String)) -> Option<Vec<String>> {
        self.comp().select_values.get(key).cloned()
    }

    fn poll_results_shown(&self, msg: Id) -> bool {
        self.comp().poll_show_results.contains(&msg)
    }

    fn poll_choice(&self, msg: Id) -> HashSet<u32> {
        self.comp().poll_choice.get(&msg).cloned().unwrap_or_default()
    }

    fn interaction_modal(&self) -> Option<&crate::interaction_modal::ModalView> {
        self.comp().modal.as_ref()
    }

    fn close_interaction_modal(&mut self) {
        self.comp_mut().modal = None;
    }

    fn toggle_select(&mut self, k: &CompCtx<Self>, key: (Id, String), kind: u8, max: u32, cx: &mut Context<Self>) {
        let custom_id = key.1.clone();
        let c = self.comp_mut();
        if let Some(v) = crate::components_state::toggle_select(&mut c.open_select, &c.select_values, key, max) {
            self.send_component(k, custom_id, kind, Some(v), cx);
        }
        self.refresh_component(k.channel, k.message);
        cx.notify();
    }

    fn pick_option(&mut self, k: &CompCtx<Self>, key: (Id, String), kind: u8, value: String, max: u32, cx: &mut Context<Self>) {
        let custom_id = key.1.clone();
        let c = self.comp_mut();
        if let Some(v) = crate::components_state::pick_option(&mut c.open_select, &mut c.select_values, key, value, max) {
            self.send_component(k, custom_id, kind, Some(v), cx);
        }
        self.refresh_component(k.channel, k.message);
        cx.notify();
    }

    fn poll_show_results(&mut self, channel: Id, msg: Id, on: bool, cx: &mut Context<Self>) {
        crate::components_state::set_shown(&mut self.comp_mut().poll_show_results, msg, on);
        self.refresh_component(channel, msg);
        cx.notify();
    }

    fn tick_poll_answer(&mut self, msg: Id, answer: u32, multi: bool, cx: &mut Context<Self>) {
        crate::components_state::tick_answer(self.comp_mut().poll_choice.entry(msg).or_default(), answer, multi);
        if let Some(ch) = self.selected_channel() {
            self.refresh_component(ch, msg);
        }
        cx.notify();
    }
}

pub struct CompCtx<H: 'static> {
    pub entity: Entity<H>,
    pub guild: Option<Id>,
    pub channel: Id,
    pub message: Id,
    pub app: Id,
    pub flags: u64,
    pub reduced: bool,
    pub interactive: bool,
}

impl<H: 'static> Clone for CompCtx<H> {
    fn clone(&self) -> Self {
        Self { entity: self.entity.clone(), ..*self }
    }
}

pub fn render<H: ComponentsHost>(app: &H, entity: &Entity<H>, msg: &Message, cx: &App) -> Option<AnyElement> {
    render_with(app, entity, msg, true, cx)
}

pub fn render_static<H: ComponentsHost>(app: &H, entity: &Entity<H>, msg: &Message, cx: &App) -> Option<AnyElement> {
    render_with(app, entity, msg, false, cx)
}

fn t(i: usize) -> gpui::Hsla {
    c(tok(i))
}

fn render_with<H: ComponentsHost>(app: &H, entity: &Entity<H>, msg: &Message, interactive: bool, cx: &App) -> Option<AnyElement> {
    H::with_components(msg.id, &mut |app_id, flags, components| {
        if components.is_empty() {
            return None;
        }
        let v2 = flags & api::FLAG_IS_COMPONENTS_V2 != 0;
        let k = CompCtx {
            entity: entity.clone(),
            guild: app.channel(msg.channel).and_then(|c| c.guild),
            channel: msg.channel,
            message: msg.id,
            app: app_id,
            flags,
            reduced: false,
            interactive,
        };
        let mut col = div().flex().flex_col().min_w_0().gap(z(if v2 { 8. } else { 6. }));
        for (i, comp) in components.iter().enumerate() {
            col = col.child(scoped(("component", i), comp_el(app, &k, comp, i, cx)));
        }
        Some(if v2 {
            div().mt(z(2.)).flex().child(col.max_w(z(600.))).into_any_element()
        } else {
            col.mt(z(2.)).into_any_element()
        })
    })
}

fn comp_el<H: ComponentsHost>(app: &H, k: &CompCtx<H>, comp: &api::Component, ix: usize, cx: &App) -> AnyElement {
    match comp {
        api::Component::ActionRow(r) => {
            let mut row = div().flex().flex_wrap().gap(z(8.));
            for (j, it) in r.components.iter().enumerate() {
                row = row.child(scoped(("row-item", j), comp_el(app, k, it, ix * 8 + j, cx)));
            }
            div().flex().flex_col().child(row).into_any_element()
        }
        api::Component::Button(b) => button(app, k, b, ix),
        api::Component::Select(s) => select(app, k, s),
        api::Component::TextDisplay(d) => app.component_markdown(&d.content, k.reduced, &k.entity, k.message),
        api::Component::Section(s) => section(app, k, s, ix, cx),
        api::Component::Thumbnail(th) => thumbnail(th, k.message, ix, cx),
        api::Component::MediaGallery(g) => gallery::<H>(&g.items, k.message, ix, cx),
        api::Component::File(f) => file::<H>(f, k.message, ix, cx),
        api::Component::Separator(s) => div()
            .when(s.spacing == api::SeparatorSpacing::Large, |d| d.my(z(8.)))
            .when(s.divider, |d| d.h(z(1.)).bg(t(idx::BACKGROUND_MOD_STRONG)))
            .into_any_element(),
        api::Component::Container(ct) => container(app, k, ct, ix, cx),
        api::Component::TextInput(_) => div().into_any_element(),
        api::Component::Unknown(_) => unknown(),
    }
}

fn section<H: ComponentsHost>(app: &H, k: &CompCtx<H>, s: &api::Section, ix: usize, cx: &App) -> AnyElement {
    let button = matches!(s.accessory.as_deref(), Some(api::Component::Button(_)));
    let mut texts = div().flex_1().min_w_0().flex().flex_col().gap(z(4.)).when(button, |d| d.justify_center());
    for (j, c) in s.components.iter().enumerate() {
        texts = texts.child(scoped(("section-text", j), comp_el(app, k, c, ix * 8 + j, cx)));
    }
    div()
        .flex()
        .flex_col()
        .gap(z(4.))
        .child(
            div().flex().gap(z(12.)).justify_between().child(texts).when_some(s.accessory.as_deref(), |d, a| {
                d.child(div().flex().items_start().min_w_0().max_w(gpui::relative(0.5)).flex_none().child(scoped("accessory", comp_el(app, k, a, ix * 8 + 7, cx))))
            }),
        )
        .into_any_element()
}

fn container<H: ComponentsHost>(app: &H, k: &CompCtx<H>, ct: &api::Container, ix: usize, cx: &App) -> AnyElement {
    if ct.components.is_empty() {
        return div().into_any_element();
    }
    let k = &CompCtx { reduced: true, ..k.clone() };
    let mut body = div()
        .flex()
        .flex_col()
        .min_w_0()
        .gap(z(8.))
        .p(z(16.))
        .rounded(z(7.))
        .when_some(ct.accent_color, |d, a| d.pl(z(12.)).border_l(z(4.)).border_color(c(a)));
    for (j, ch) in ct.components.iter().enumerate() {
        body = body.child(scoped(("container-item", j), comp_el(app, k, ch, ix * 16 + j, cx)));
    }
    let mut card = div()
        .relative()
        .flex()
        .flex_col()
        .min_w_0()
        .rounded(z(8.))
        .overflow_hidden()
        .bg(t(idx::BACKGROUND_SURFACE_HIGH))
        .border_1()
        .border_color(t(idx::BORDER_SUBTLE));
    let key: SharedString = format!("component-spoiler-{}-{ix}", k.message.0).into();
    let covered = ct.spoiler && !phoenix_media::is_revealed(&key, cx);
    card = card.child(veiled("container-body", covered, body));
    if covered {
        card = card.child(spoiler_cover(key, true).top(z(-1.)).left(z(-1.)).right(z(-1.)).bottom(z(-1.)));
    }
    card.into_any_element()
}

fn button<H: ComponentsHost>(app: &H, k: &CompCtx<H>, b: &api::Button, ix: usize) -> AnyElement {
    let [bg, hover, active, border, fg] = button_tokens(b.style);
    let action = button_action(b);
    let premium = b.style == api::ButtonStyle::Premium;
    let label: Option<SharedString> = if premium {
        Some(phoenix_i18n::t!("components.product_unavailable"))
    } else {
        b.label.clone().filter(|l| !l.is_empty()).map(SharedString::from)
    };
    let pending = match &action {
        ButtonAction::Interact(id) => app.component_pending(k.message, id),
        _ => false,
    };
    let disabled = b.disabled || premium;
    let has_label = label.is_some();
    let spoken: SharedString = label.clone().or_else(|| b.emoji.as_ref().map(|e| phoenix_ui_kit::a11y::emoji_name(&e.token()).into())).unwrap_or_default();
    let role = if b.style == api::ButtonStyle::Link { gpui::Role::Link } else { gpui::Role::Button };
    let content = div()
        .flex()
        .flex_row()
        .items_center()
        .justify_center()
        .min_w(z(32.))
        .overflow_hidden()
        .when(pending, |d| d.invisible())
        .when(premium, |d| {
            d.child(div().flex().items_center().mr(z(4.)).child(icon_svg("shop", 16., gpui::white())))
        })
        .when_some(b.emoji.as_ref(), |d, e| {
            d.child(div().flex_none().when(has_label, |d| d.mr(z(4.))).child(phoenix_media::emoji::emoji_element(&e.token(), 19.25)))
        })
        .when_some(label, |d, l| d.child(div().min_w_0().overflow_hidden().text_ellipsis().whitespace_nowrap().child(l)))
        .when(b.style == api::ButtonStyle::Link, |d| d.child(div().flex_none().ml(z(8.)).child(icon_svg("viewer/open", 16., t(fg)))));
    let mut el = phoenix_ui_kit::a11y::named(div().id(("component-button", (k.message.0 << 8) ^ ix as u64)), role, || spoken)
        .relative()
        .h(z(32.))
        .min_w(z(60.))
        .px(z(11.))
        .py(z(3.))
        .rounded(z(8.))
        .border_1()
        .border_color(t(border))
        .bg(t(bg))
        .flex()
        .items_center()
        .justify_center()
        .text_size(z(14.))
        .line_height(z(18.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(t(fg))
        .child(content)
        .when(pending, |d| d.child(div().absolute().inset_0().flex().items_center().justify_center().child("•••")));
    if disabled || pending {
        return el.opacity(0.5).cursor_not_allowed().into_any_element();
    }
    el = el.cursor_pointer().hover(move |s| s.bg(t(hover))).active(move |s| s.bg(t(active)));
    if !k.interactive {
        return el.into_any_element();
    }
    let k = k.clone();
    el.on_click(move |_, w, cx: &mut App| match &action {
        ButtonAction::Open(u) => k.entity.clone().update(cx, |a, cx| a.open_link("", u, w, cx)),
        ButtonAction::Interact(id) => {
            let (k, id) = (k.clone(), id.clone());
            k.entity.clone().update(cx, |a, cx| a.send_component(&k, id, 2, None, cx));
        }
        ButtonAction::Store | ButtonAction::None => {}
    })
    .into_any_element()
}

fn select<H: ComponentsHost>(app: &H, k: &CompCtx<H>, s: &api::SelectMenu) -> AnyElement {
    let kind = s.kind;
    let key = (k.message, s.custom_id.clone());
    let open = app.select_open(&key);
    let options: Vec<api::SelectOption> =
        if kind == api::SelectKind::String { s.options.clone() } else { app.select_auto_options(kind, k.guild) };
    let picked: Vec<String> = app.select_values(&key).unwrap_or_else(|| {
        let mut v: Vec<String> = options.iter().filter(|o| o.default).map(|o| o.value.clone()).collect();
        v.extend(s.default_values.iter().map(|d| d.id.0.to_string()));
        v
    });
    let shown: Vec<&api::SelectOption> = options.iter().filter(|o| picked.contains(&o.value)).collect();
    let label: SharedString = if shown.is_empty() {
        s.placeholder.clone().map(SharedString::from).unwrap_or_else(|| phoenix_i18n::t!("select.placeholder"))
    } else {
        shown.iter().map(|o| o.label.as_str()).collect::<Vec<_>>().join(", ").into()
    };
    let (max, disabled) = (s.max_values, s.disabled);
    let header = phoenix_ui_kit::a11y::named(div().id(("select", k.message.0 ^ hash(&s.custom_id))), gpui::Role::ComboBox, || label.clone())
        .h(z(40.))
        .w_full()
        .max_w(z(400.))
        .pl(z(12.))
        .flex()
        .items_center()
        .rounded(z(8.))
        .border_1()
        .border_color(t(if open { idx::INPUT_BORDER_ACTIVE } else { idx::INPUT_BORDER_DEFAULT }))
        .bg(t(idx::INPUT_BACKGROUND_DEFAULT))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .text_size(z(16.))
                .line_height(z(20.))
                .text_color(t(if shown.is_empty() { idx::TEXT_MUTED } else { idx::TEXT_STRONG }))
                .child(label),
        )
        .child(
            div()
                .w(z(36.))
                .h_full()
                .flex()
                .items_center()
                .justify_center()
                .pr(z(4.))
                .child(icon_svg("chevron", 20., t(idx::TEXT_STRONG)).when(open, |s| s.with_transformation(gpui::Transformation::rotate(gpui::radians(std::f32::consts::PI))))),
        );
    let header = if disabled {
        header.opacity(0.5).cursor_not_allowed()
    } else {
        let hover = header.cursor_pointer().hover(|s| s.border_color(t(idx::INPUT_BORDER_HOVER)));
        if k.interactive {
            let (e, key2, kk) = (k.entity.clone(), key.clone(), k.clone());
            hover.on_click(move |_, _, cx: &mut App| {
                let (key, kk) = (key2.clone(), kk.clone());
                e.update(cx, |a, cx| a.toggle_select(&kk, key, kind.type_id(), max, cx));
            })
        } else {
            hover
        }
    };
    let mut col = div().flex().flex_col().w_full().max_w(z(400.)).child(header);
    if open && k.interactive {
        let mut menu = div()
            .id(("select-menu", k.message.0 ^ hash(&s.custom_id)))
            .mt(z(4.))
            .w_full()
            .max_h(z(5. * 40. + 8.))
            .overflow_y_scroll()
            .rounded(z(8.))
            .bg(t(idx::BACKGROUND_SURFACE_HIGHER))
            .border_1()
            .border_color(t(idx::BORDER_SUBTLE))
            .py(z(4.));
        if options.is_empty() {
            menu = menu.child(div().p(z(12.)).text_color(t(idx::TEXT_MUTED)).child(phoenix_i18n::t!("select.none")));
        }
        for (i, o) in options.into_iter().enumerate() {
            let on = picked.contains(&o.value);
            let (e, kk, key, value) = (k.entity.clone(), k.clone(), key.clone(), o.value.clone());
            menu = menu.child(
                phoenix_ui_kit::a11y::check(div().id(("select-opt", i as u64)), gpui::Role::ListBoxOption, o.label.clone().into(), on)
                    .px(z(12.))
                    .py(z(8.))
                    .mx(z(4.))
                    .rounded(z(4.))
                    .cursor_pointer()
                    .hover(|s| s.bg(t(idx::BACKGROUND_MOD_SUBTLE)))
                    .flex()
                    .items_center()
                    .gap(z(8.))
                    .when_some(o.emoji.as_ref(), |d, em| d.child(phoenix_media::emoji::emoji_element(&em.token(), 20.)))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(div().text_size(z(16.)).line_height(z(20.)).text_color(t(idx::TEXT_STRONG)).child(o.label.clone()))
                            .when_some(o.description.clone(), |d, ds| {
                                d.child(div().text_size(z(14.)).line_height(z(18.)).text_color(t(idx::TEXT_MUTED)).child(ds))
                            }),
                    )
                    .when(max > 1, |d| d.child(checkbox(on)))
                    .when(max <= 1 && on, |d| d.child(icon_svg("check", 20., t(idx::CONTROL_PRIMARY_BACKGROUND_DEFAULT))))
                    .on_click(move |_, _, cx: &mut App| {
                        let (kk, key, value) = (kk.clone(), key.clone(), value.clone());
                        e.update(cx, |a, cx| a.pick_option(&kk, key, kind.type_id(), value, max, cx));
                    }),
            );
        }
        col = col.child(menu);
    }
    col.into_any_element()
}

fn thumbnail(th: &api::Thumbnail, msg: Id, ix: usize, cx: &App) -> AnyElement {
    let a = as_attachment(&th.media, None, 0, th.spoiler);
    let key: SharedString = a.url.clone();
    if (a.harm_obscured() || a.scan_pending())
        && let Some(cover) = crate::row::spoiler_cover(key.clone(), &a.url, a.kind == phoenix_model::AttachmentKind::Video, (85., 85.), crate::row::Obscure::of(a.harm_obscured(), a.scan_pending()), cx)
    {
        return div().id(("thumb-harm", (msg.0 << 8) ^ ix as u64)).size(z(85.)).flex_none().rounded(z(8.)).overflow_hidden().child(cover).into_any_element();
    }
    if th.spoiler && !phoenix_media::is_revealed(&key, cx) {
        return div()
            .id(("thumb-spoiler", (msg.0 << 8) ^ ix as u64))
            .relative()
            .size(z(85.))
            .rounded(z(8.))
            .overflow_hidden()
            .child(spoiler_overlay(key))
            .into_any_element();
    }
    let viewer = phoenix_media::ViewerImage {
        url: { let (vw, vh) = phoenix_media::viewer_size(a.width, a.height); phoenix_media::resized(&a.url, vw, vh) },
        original: a.original.clone(),
        filename: a.filename.clone(),
        width: a.width,
        height: a.height,
        author: phoenix_media::current_author(),
        video: None,
    };
    let image = a.kind == phoenix_model::AttachmentKind::Image;
    div()
        .id(("thumb", (msg.0 << 8) ^ ix as u64))
        .size(z(85.))
        .flex_none()
        .rounded(z(8.))
        .overflow_hidden()
        .bg(t(idx::BACKGROUND_MOD_NORMAL))
        .when(image, |d| {
            phoenix_ui_kit::a11y::named(d, gpui::Role::Button, || phoenix_i18n::t!("a11y.image"))
                .cursor_pointer()
                .child(img(phoenix_media::resized(&a.url, 170, 170)).size_full().rounded(z(8.)).object_fit(gpui::ObjectFit::Cover))
                .on_click(move |_, _, cx| phoenix_media::open_viewer(viewer.clone(), cx))
        })
        .into_any_element()
}

fn gallery<H: ComponentsHost>(items: &[api::GalleryItem], msg: Id, ix: usize, cx: &App) -> AnyElement {
    let atts: Vec<phoenix_model::Attachment> = items.iter().map(|i| as_attachment(&i.media, None, 0, i.spoiler)).collect();
    match atts.as_slice() {
        [] => div().into_any_element(),
        [a] if matches!(a.kind, phoenix_model::AttachmentKind::Image | phoenix_model::AttachmentKind::Video) => {
            let size = phoenix_media::fit(a.width, a.height, 600., 350.);
            if a.obscured()
                && let Some(cover) = crate::row::spoiler_cover(a.url.clone(), &a.url, a.kind == phoenix_model::AttachmentKind::Video, size, crate::row::Obscure::of(a.harm_obscured(), a.scan_pending()), cx)
            {
                return cover;
            }
            if a.kind == phoenix_model::AttachmentKind::Video {
                return crate::attach::video_card::<H>(a, size, cx);
            }
            div()
                .id(("gallery", (msg.0 << 8) ^ ix as u64))
                .pb(z(2.4))
                .child(
                    div()
                        .rounded(z(8.))
                        .overflow_hidden()
                        .child(phoenix_ui_kit::a11y::pressable(crate::row::media_image_with(&a.url, a.original.clone(), a.filename.clone(), (a.width, a.height), size, false), || crate::row::image_label(&a.filename))),
                )
                .into_any_element()
        }
        many => {
            let refs: Vec<&phoenix_model::Attachment> = many.iter().collect();
            if refs.len() >= 2 {
                div().w(z(600.)).max_w_full().child(H::mosaic_grid(&refs, 600., cx)).into_any_element()
            } else {
                H::chat_attachment(refs[0], cx)
            }
        }
    }
}

fn file<H: ComponentsHost>(f: &api::FileComponent, msg: Id, ix: usize, cx: &App) -> AnyElement {
    let a = as_attachment(&f.file, Some(f.file_name().as_str()), f.size.unwrap_or(0), false);
    let key: SharedString = format!("component-file-{}-{ix}", msg.0).into();
    let card = crate::attach::file_card::<H>(&a);
    if f.spoiler && !phoenix_media::is_revealed(&key, cx) {
        return div().relative().max_w_full().child(veiled("file-card", true, card)).child(spoiler_overlay(key)).into_any_element();
    }
    div().max_w_full().child(card).into_any_element()
}
