use phoenix_ui_kit::a11y::A11yExt as _;
use gpui::{AnyElement, Context, Div, ElementId, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled, div, prelude::FluentBuilder};
use phoenix_backend::types::{local_prefs::LocalPrefs, synced::{SettingsPatch, SyncedSettings}};
use phoenix_theme::{c, generated::idx, tok, z};
use phoenix_ui_kit::controls::{self, BtnKind};
use phoenix_ui_kit::tag::Tag as _;

use crate::{host::SettingsHost, state::Page};

pub const HWACCEL_PREF: &str = "hwaccel";

pub type Render<H> = fn(&H, &mut Context<'_, H>) -> AnyElement;

pub fn query<H: SettingsHost>(app: &H, cx: &Context<H>) -> String {
    app.settings().and_then(|s| s.search.as_ref()).map(|i| i.read(cx).value().trim().to_lowercase()).unwrap_or_default()
}

pub fn update_local<H: SettingsHost>(app: &mut H, f: impl FnOnce(&mut LocalPrefs), cx: &mut Context<H>) {
    f(&mut app.prefs_mut().local);
    app.local_prefs_changed(cx);
}

pub fn save<H: SettingsHost>(app: &mut H, patch: SettingsPatch, cx: &mut Context<H>) {
    let before = app.prefs().synced.clone();
    app.prefs_mut().synced.apply(&patch);
    let fut = phoenix_backend::backend::Backend::save_settings(&**app.backend(), patch);
    cx.notify();
    cx.spawn(async move |this, cx| {
        let res = fut.await;
        let _ = this.update(cx, |this, cx| {
            match res {
                Ok(mut s) => {
                    for (k, v) in &this.prefs().synced.proto {
                        s.proto.entry(*k).or_insert(*v);
                    }
                    for (k, v) in &this.prefs().synced.rest {
                        s.rest.entry(*k).or_insert(*v);
                    }
                    phoenix_i18n::set_locale(&s.locale);
                    this.prefs_mut().synced = s
                }
                Err(e) => {
                    phoenix_i18n::set_locale(&before.locale);
                    this.prefs_mut().synced = before;
                    if let Some(st) = this.settings_mut() {
                        st.error = Some(e.0.into());
                    }
                }
            }
            cx.notify();
        });
    })
    .detach();
}

#[derive(Clone, Copy)]
pub enum Bind {
    Ui(bool),
    Local(fn(&LocalPrefs) -> bool, fn(&mut LocalPrefs, bool)),
    Synced(fn(&SyncedSettings) -> bool, fn(bool) -> SettingsPatch),
    Proto,
    Pref(bool),
    Os(fn() -> bool, fn(bool)),
}

#[derive(Clone, Copy)]
pub enum Pick {
    Ui(usize),
    Synced(fn(&SyncedSettings) -> usize, fn(usize) -> SettingsPatch),
    Proto,
    Pref(usize),
}

pub enum B<H: 'static> {
    Title(&'static str),
    Lead(&'static str),
    Legend(&'static str),
    Switch(&'static str, &'static str, &'static str, Bind),
    Sound(&'static str, &'static str),
    Radios(&'static str, &'static str, &'static str, &'static [(&'static str, &'static str)], Pick),
    Select(&'static str, &'static str, &'static str, &'static [&'static str], Pick),
    Action(&'static str, &'static str, &'static str, bool),
    Related(&'static str, &'static str, &'static str, Page),
    Expand(&'static str, &'static str, &'static str, &'static [B<H>]),
    Collapse(&'static str, usize, &'static [B<H>]),
    KeyGroup(&'static str, &'static str, &'static [(&'static str, &'static [&'static str])]),

    Divider,
    Custom(&'static str, Render<H>),
}

pub fn sound_for(id: &str) -> String {
    match id {
        "snd-msg" => "message1".into(),
        "snd-msg-cur" => "message3".into(),
        "snd-ring" => "call_ringing".into(),
        i => i.strip_prefix("snd-").unwrap_or(i).into(),
    }
}

pub fn eid(s: impl Into<String>) -> ElementId {
    ElementId::Name(SharedString::from(s.into()))
}

pub fn tr(k: &str) -> SharedString {
    phoenix_i18n::t!(k)
}

pub fn title_text(t: SharedString) -> Div {
    div().text_size(z(16.)).line_height(z(20.)).font_weight(FontWeight::MEDIUM).text_color(c(tok(idx::TEXT_STRONG))).child(t)
}

pub fn desc_text(t: SharedString) -> Div {
    let nid = phoenix_ui_kit::tag::id_for(|| {
        let n = format!("setting-desc-{}", phoenix_ui_kit::tag::slug(&t.chars().take(48).collect::<String>()));
        phoenix_ui_kit::tag::note_text(&n, &t);
        n
    });
    phoenix_ui_kit::bidi::sentence(t).text_size(z(14.)).line_height(z(18.)).text_color(c(tok(idx::TEXT_SUBTLE))).node_opt("description", nid)
}

pub fn item(title: SharedString, desc: Option<AnyElement>, trailing: Option<AnyElement>, top: bool) -> Div {
    item_ex(title, desc, trailing, top, false)
}

pub fn item_ex(title: SharedString, desc: Option<AnyElement>, trailing: Option<AnyElement>, top: bool, dim: bool) -> Div {
    item_full(title, desc, trailing, top, dim, None)
}

pub fn item_full(title: SharedString, desc: Option<AnyElement>, trailing: Option<AnyElement>, top: bool, dim: bool, below: Option<AnyElement>) -> Div {
    let nid = phoenix_ui_kit::tag::id_for(|| format!("setting-row-{}", phoenix_ui_kit::tag::slug(&title)));
    let tid = nid.as_ref().map(|n| format!("{n}-title"));
    let did = nid.as_ref().map(|n| format!("{n}-desc"));
    if let (Some(n), Some(t)) = (&nid, &tid) {
        phoenix_ui_kit::tag::note_text(n, &title);
        phoenix_ui_kit::tag::note_text(t, &title);
    }
    let top_no_desc = top && desc.is_none();
    let row = div()
        .flex()
        .when(top_no_desc, |d| d.justify_between())
        .gap(z(if top { 24. } else { 12. }))
        .child(
            div()
                .when(!top_no_desc, |d| if top { d.flex_grow(1.).flex_shrink(1.) } else { d.flex_1() })
                .min_w_0()
                .flex()
                .flex_col()
                .when(top_no_desc, |d| d.pt(z(2.)))
                .when(!top_no_desc, |d| d.justify_center())
                .gap(z(4.))
                .child(title_text(title).when(dim, |d| d.opacity(0.5)).node_opt("title", tid))
                .children(desc.map(|d| div().when(top, |d| d.max_w(z(572.))).node_opt("description", did).child(d))),
        )
        .children(trailing.map(|t| {
            let d = div().flex_none().flex();
            if top {
                d.when(!top_no_desc, |d| d.flex_grow(1.)).justify_end().items_start().child(t)
            } else {
                d.items_center().child(t)
            }
        }));
    let Some(below) = below else {
        return row
            .node_opt("setting-row", nid)
            .py(z(phoenix_theme::space::xs()))
            .min_h(z(48.))
            .rounded(z(16.));
    };
    div().node_opt("setting-row", nid).flex().flex_col().gap(z(8.)).py(z(phoenix_theme::space::xs())).rounded(z(16.)).child(row).child(below)
}

pub fn select_width(opts: &[SharedString], cx: &gpui::App) -> f32 {
    let ts = cx.text_system();
    let font = ts.resolve_font(&phoenix_text::richtext::ui_font());
    let longest = opts
        .iter()
        .map(|o| o.chars().map(|ch| ts.advance(font, gpui::px(16.), ch).map(|a| f32::from(a.width)).unwrap_or(0.)).sum::<f32>())
        .fold(0., f32::max);
    (longest + 16. + 24. + 8.).max(200.) + 48.
}

pub fn get_bool<H: SettingsHost>(app: &H, id: &str, b: Bind) -> bool {
    match b {
        Bind::Ui(d) => app.settings().and_then(|s| s.toggles.get(id).copied()).unwrap_or(d),
        Bind::Local(g, _) => g(&app.prefs().local),
        Bind::Synced(g, _) => g(&app.prefs().synced),
        Bind::Proto => app.prefs().synced.flag(id),
        Bind::Pref(d) => app.prefs().local.flag(id, d),
        Bind::Os(g, _) => g(),
    }
}

pub fn set_proto_bool<H: SettingsHost>(app: &mut H, id: &'static str, v: bool, cx: &mut Context<H>) {
    set_bool(app, id, Bind::Proto, v, cx);
}

pub fn set_bool<H: SettingsHost>(app: &mut H, id: &'static str, b: Bind, v: bool, cx: &mut Context<H>) {
    match b {
        Bind::Ui(_) => {
            if let Some(s) = app.settings_mut() {
                s.toggles.insert(id, v);
            }
            cx.notify();
        }
        Bind::Local(_, s) => update_local(app, |p| s(p, v), cx),
        Bind::Synced(_, p) => app.save_settings(p(v), cx),
        Bind::Proto if phoenix_backend::types::synced_map::rest(id).is_some() => app.save_settings(SettingsPatch::Rest(id, v), cx),
        Bind::Proto => {
            let w = phoenix_backend::types::synced_map::bool_wire(&app.prefs().synced.proto, id, v);
            app.save_settings(SettingsPatch::Proto(id, w), cx)
        }
        Bind::Pref(_) if id == HWACCEL_PREF => {
            if let Some(s) = app.settings_mut() {
                s.confirm_hwaccel = Some(v);
            }
            cx.notify();
        }
        Bind::Pref(_) => update_local(app, |p| {
            p.ui.insert(id.to_owned(), v as u64);
        }, cx),
        Bind::Os(_, s) => {
            s(v);
            cx.notify();
        }
    }
}

pub fn get_pick<H: SettingsHost>(app: &H, id: &str, p: Pick) -> usize {
    match p {
        Pick::Ui(d) => app.settings().and_then(|s| s.picks.get(id).copied()).unwrap_or(d),
        Pick::Synced(g, _) => g(&app.prefs().synced),
        Pick::Proto => app.prefs().synced.pick(id),
        Pick::Pref(d) => app.prefs().local.pick(id, d),
    }
}

pub fn set_pick<H: SettingsHost>(app: &mut H, id: &'static str, p: Pick, v: usize, cx: &mut Context<H>) {
    if let Some(s) = app.settings_mut() {
        s.open_select = None;
    }
    match p {
        Pick::Ui(_) => {
            if let Some(s) = app.settings_mut() {
                s.picks.insert(id, v);
            }
            cx.notify();
        }
        Pick::Synced(_, f) => app.save_settings(f(v), cx),
        Pick::Proto => app.save_settings(SettingsPatch::Proto(id, phoenix_backend::types::synced_map::pick_wire(id, v)), cx),
        Pick::Pref(_) => update_local(app, |p| {
            p.ui.insert(id.to_owned(), v as u64);
        }, cx),
    }
}

pub fn switch_row<H: SettingsHost>(app: &H, id: &'static str, title: SharedString, desc: Option<AnyElement>, b: Bind, cx: &mut Context<H>) -> AnyElement {
    let synced = &app.prefs().synced;
    let disabled = (matches!(b, Bind::Proto) && phoenix_backend::types::synced_map::disabled(&synced.proto, synced.compact, id))
        || (id == "theme-devices" && get_bool(app, "theme-sync", Bind::Pref(false)));
    let on = get_bool(app, id, b) || (id == "avatars" && !synced.compact);
    let spoken = title.clone();
    let a11y = move |d: gpui::Stateful<gpui::Div>| phoenix_ui_kit::a11y::switch(d, spoken, on);
    if disabled {
        let row = item_ex(
            title,
            desc.map(|d| div().opacity(0.5).child(d).into_any_element()),
            Some(div().opacity(0.5).child(controls::switch(eid(format!("sw-knob-{id}")), on)).into_any_element()),
            true,
            true,
        );
        return a11y(row.id(eid(format!("sw-{id}")))).cursor(gpui::CursorStyle::OperationNotAllowed).into_any_element();
    }
    let below = (id == HWACCEL_PREF && !on).then(|| crate::system_view::hwaccel_banner(app, cx));
    a11y(item_full(title, desc, Some(controls::switch(eid(format!("sw-knob-{id}")), on).into_any_element()), true, false, below).id(eid(format!("sw-{id}"))))
        .group(controls::SWITCH_ROW)
        .cursor_pointer()
        .on_click(cx.listener(move |a, _, _, cx| set_bool(a, id, b, !on, cx)))
        .into_any_element()
}

pub fn radio_group<H: SettingsHost>(app: &H, id: &'static str, opts: &'static [(&'static str, &'static str)], p: Pick, cx: &mut Context<H>) -> Div {
    let cur = get_pick(app, id, p);
    div().flex().flex_col().pt(z(8.)).pb(z(4.)).gap(z(16.)).children(opts.iter().enumerate().map(|(i, (label, desc))| {
        div()
            .id(eid(format!("rg-{id}-{i}")))
            .a11y_toggle(gpui::Role::RadioButton, i == cur, || tr(label))
            .flex()
            .gap(z(12.))
            .cursor_pointer()
            .on_click(cx.listener(move |a, _, _, cx| set_pick(a, id, p, i, cx)))
            .child(controls::radio_indicator(i == cur))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(z(4.))
                    .child(div().text_size(z(16.)).line_height(z(20.)).text_color(c(tok(idx::TEXT_DEFAULT))).child(tr(label)))
                    .when(!desc.is_empty(), |d| d.child(desc_text(tr(desc)))),
            )
    }))
}

pub fn key_cap(k: &'static str) -> Div {
    div()
        .h(z(23.))
        .min_w(z(14.))
        .pt(z(3.))
        .pb(z(4.))
        .px(z(6.))
        .rounded(z(4.))
        .border_1()
        .border_color(c(tok(idx::BORDER_STRONG)))
        .bg(c(tok(idx::BACKGROUND_MOD_MUTED)))
        .flex()
        .items_center()
        .justify_center()
        .text_size(z(12.))
        .line_height(z(12.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(c(tok(idx::TEXT_STRONG)))
        .child(k)
}

pub fn key_group(legend: &'static str, lead: &'static str, rows: &'static [(&'static str, &'static [&'static str])]) -> Div {
    let n = rows.len();
    div()
        .flex()
        .flex_col()
        .when(!legend.is_empty(), |d| {
            d.child(
                div()
                    .pt(z(16.))
                    .text_size(z(20.))
                    .line_height(z(24.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(c(tok(idx::TEXT_STRONG)))
                    .child(tr(legend)),
            )
        })
        .when(!lead.is_empty(), |d| d.child(div().pt(z(4.)).child(desc_text(tr(lead)))))
        .child(div().mt(z(16.)).rounded(z(8.)).border_1().border_color(c(tok(idx::BORDER_SUBTLE))).children(rows.iter().enumerate().map(
            |(i, (action, keys))| {
                div()
                    .px(z(16.))
                    .min_h(z(56.))
                    .flex()
                    .items_center()
                    .gap(z(6.))
                    .when(i + 1 < n, |d| d.border_b_1().border_color(c(tok(idx::BORDER_SUBTLE))))
                    .child(div().flex_1().text_size(z(16.)).line_height(z(20.)).text_color(c(tok(idx::TEXT_DEFAULT))).child(tr(action)))
                    .child(div().flex().gap(z(3.)).children(keys.iter().map(|k| key_cap(k))))
            },
        )))
}

pub fn related_desc<H: SettingsHost>(app: &H, title: &str, desc: &'static str) -> AnyElement {
    if title != "settings.page.activity" {
        return desc_text(tr(desc)).into_any_element();
    }
    let restricted = phoenix_backend::types::account::activity_restricted();
    let shared: Vec<&phoenix_model::Guild> = app.guilds().iter().filter(|g| !restricted.contains(&g.id.0)).collect();
    let tail = match shared.as_slice() {
        [] => phoenix_i18n::t!("sp.activity_shared_none"),
        [g] => phoenix_i18n::t!("sp.activity_shared_one", guild = g.name),
        [g, _] => phoenix_i18n::t!("sp.activity_shared_two", guild = g.name),
        [g, rest @ ..] => phoenix_i18n::t!("sp.activity_shared_many", guild = g.name, n = rest.len()),
    };
    crate::widgets::bold_desc(format!("{} {tail}", tr("sp.activity_related_d")).into())
}

pub fn related<H: SettingsHost>(app: &H, icon: &'static str, title: &'static str, desc: &'static str, page: Page, cx: &mut Context<H>) -> AnyElement {
    let lead = div()
        .w(z(48.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .child(
            div()
                .size(z(48.))
                .rounded(z(8.))
                .bg(c(tok(idx::BACKGROUND_MOD_MUTED)))
                .flex()
                .items_center()
                .justify_center()
                .child(gpui::svg().path(phoenix_theme::icons::path(icon)).size(z(24.)).text_color(c(tok(idx::ICON_DEFAULT)))),
        );
    div()
        .id(eid(format!("rel-{title}-{desc}")))
        .a11y_button({ let t = title.to_string(); move || t.into() })
        .flex()
        .gap(z(12.))
        .mx(z(-12.))
        .p(z(12.))
        .min_h(z(48.))
        .rounded(z(16.))
        .cursor_pointer()
        .hover(|s| s.bg(c(tok(idx::INTERACTIVE_BACKGROUND_HOVER))))
        .on_click(cx.listener(move |a, _, _, cx| {
            if let Some(s) = a.settings_mut() {
                s.page = page;
                s.open_select = None;
            }
            if page == Page::RegisteredGames {
                crate::games::refresh(a, cx);
            }
            cx.notify();
        }))
        .child(lead)
        .child(div().flex_1().min_w_0().flex().flex_col().gap(z(4.)).child(title_text(tr(title))).child(related_desc(app, title, desc)))
        .child(
            div().flex_none().flex().items_center().child(
                gpui::svg().path(phoenix_theme::icons::path("chevron-right")).size(z(24.)).text_color(c(tok(idx::ICON_DEFAULT))),
            ),
        )
        .into_any_element()
}

pub fn render_block<H: SettingsHost>(app: &H, b: &'static B<H>, out: &mut Vec<AnyElement>, cx: &mut Context<H>) {
    match b {
        B::Title(t) => out.push(title_block(tr(t), None)),
        B::Lead(t) => out.push(div().mt(z(-21.)).pb(z(15.)).child(desc_text(tr(t))).into_any_element()),
        B::Legend(t) => out.push(
            div()
                .pt(z(10.))
                .pb(z(6.))
                .text_size(z(16.))
                .line_height(z(20.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(c(tok(idx::TEXT_STRONG)))
                .child(tr(t))
                .into_any_element(),
        ),
        B::Switch(id, t, d, bind) => {
            let desc = (!d.is_empty()).then(|| {
                let d = tr(d);
                if d.contains('[') { crate::widgets::linked_desc(d) } else { desc_text(d).into_any_element() }
            });
            out.push(switch_row(app, id, tr(t), desc, *bind, cx));
        }
        B::Sound(id, t) => {
            let name = sound_for(id);
            let link = div()
                .id(eid(format!("snd-preview-{id}")))
                .a11y_button(|| tr("sp.sound_preview"))
                .text_size(z(14.))
                .line_height(z(18.))
                .text_color(c(tok(idx::TEXT_LINK)))
                .cursor_pointer()
                .hover(|s| s.underline())
                .on_click(cx.listener(move |a: &mut H, _, _, cx| {
                    cx.stop_propagation();
                    a.preview_sound(&name);
                }))
                .child(tr("sp.sound_preview"));
            let bind = Bind::Pref(*id != "snd-msg-cur");
            if app.prefs().local.notification_sounds {
                out.push(switch_row(app, id, tr(t), Some(link.into_any_element()), bind, cx));
            } else {
                let row = item_ex(
                    tr(t),
                    Some(div().opacity(0.5).child(link).into_any_element()),
                    Some(div().opacity(0.5).child(controls::switch(eid(format!("sw-knob-{id}")), false)).into_any_element()),
                    true,
                    true,
                );
                out.push(row.id(eid(format!("sw-{id}"))).cursor(gpui::CursorStyle::OperationNotAllowed).into_any_element());
            }
        }
        B::Collapse(id, n, inner) => {
            let open = app.settings().is_some_and(|s| s.expanded.contains(id));
            for b in inner.iter().take(*n) {
                render_block(app, b, out, cx);
            }
            let rest = inner.len().saturating_sub(*n);
            if open {
                for b in inner.iter().skip(*n) {
                    render_block(app, b, out, cx);
                }
            }
            let id = *id;
            let label = if open { phoenix_i18n::t!("sp.snd.hide", n = rest) } else { phoenix_i18n::t!("sp.snd.show", n = rest) };
            let spoken = label.clone();
            out.push(
                item(
                    label,
                    None,
                    Some(
                        gpui::svg()
                            .path(phoenix_theme::icons::path("chevron"))
                            .size(z(24.))
                            .text_color(c(tok(idx::ICON_STRONG)))
                            .when(open, |s| s.with_transformation(gpui::Transformation::rotate(gpui::radians(std::f32::consts::PI))))
                            .into_any_element(),
                    ),
                    true,
                )
                .id(eid(format!("col-{id}")))
                .a11y_button(|| spoken)
                .cursor_pointer()
                .on_click(cx.listener(move |a, _, _, cx| {
                    if let Some(s) = a.settings_mut()
                        && !s.expanded.remove(id)
                    {
                        s.expanded.insert(id);
                    }
                    cx.notify();
                }))
                .into_any_element(),
            );
        }
        B::Radios(id, t, d, opts, p) => {
            let mut col = div().flex().flex_col().py(z(12.));
            if !t.is_empty() {
                col = col.child(title_text(tr(t)).pb(z(if d.is_empty() { 8. } else { 4. })));
            }
            if !d.is_empty() {
                col = col.child(desc_text(tr(d)).pb(z(8.)));
            }
            out.push(col.child(radio_group(app, id, opts, *p, cx)).into_any_element());
        }
        B::Select(id, t, d, opts, p) => {
            let cur = get_pick(app, id, *p);
            let (id, p) = (*id, *p);
            let opts: Vec<SharedString> = opts.iter().map(|o| tr(o)).collect();
            let width = select_width(&opts, cx);
            let dd = crate::dropdown::dropdown(app, id, tr(t), opts, cur, width, move |a, i, cx| set_pick(a, id, p, i, cx), cx);
            let desc = (!d.is_empty()).then(|| desc_text(tr(d)).into_any_element());
            out.push(item(tr(t), desc, Some(dd), false).gap(z(24.)).into_any_element());
        }
        B::Action(t, d, label, danger) => {
            let kind = BtnKind::Secondary;
            let btn = controls::button(eid(format!("act-{t}")), tr(label), kind)
                .when(*danger, |b| b.text_color(c(tok(idx::TEXT_FEEDBACK_CRITICAL))))
                .into_any_element();
            let desc = (!d.is_empty()).then(|| desc_text(tr(d)).into_any_element());
            out.push(item(tr(t), desc, Some(btn), false).into_any_element());
        }
        B::Related(icon, t, d, page) => {
            {
                out.push(
                    div()
                        .pt(z(12.))
                        .pb(z(2.))
                        .text_size(z(16.))
                        .line_height(z(20.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(c(tok(idx::TEXT_MUTED)))
                        .child(tr("sp.related"))
                        .into_any_element(),
                );
            }
            out.push(related(app, icon, t, d, *page, cx));
        }
        B::Expand(id, t, d, inner) => {
            let open = app.settings().is_some_and(|s| s.expanded.contains(id));
            let id = *id;
            out.push(
                item(
                    tr(t),
                    Some(desc_text(tr(d)).into_any_element()),
                    Some(
                        div()
                            .size(z(48.))
                            .rounded(z(8.))
                            .bg(c(tok(idx::BACKGROUND_MOD_SUBTLE)))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                gpui::svg()
                                    .path(phoenix_theme::icons::path("chevron"))
                                    .size(z(24.))
                                    .text_color(c(tok(idx::ICON_STRONG)))
                                    .when(open, |s| s.with_transformation(gpui::Transformation::rotate(gpui::radians(std::f32::consts::PI)))),
                            )
                            .into_any_element(),
                    ),
                    false,
                )
                .id(eid(format!("exp-{id}")))
                .a11y_button(|| phoenix_i18n::t!("a11y.expand"))
                .cursor_pointer()
                .hover(|s| s.bg(c(tok(idx::INTERACTIVE_BACKGROUND_HOVER))))
                .on_click(cx.listener(move |a, _, _, cx| {
                    if let Some(s) = a.settings_mut()
                        && !s.expanded.remove(id)
                    {
                        s.expanded.insert(id);
                    }
                    cx.notify();
                }))
                .into_any_element(),
            );
            if open {
                for b in inner.iter() {
                    render_block(app, b, out, cx);
                }
            }
        }
        B::KeyGroup(l, d, rows) => out.push(key_group(l, d, rows).into_any_element()),
        B::Divider => out.push(div().mt(z(crate::view::divider_gap())).mb(z(crate::view::divider_gap() - phoenix_theme::space::xs())).h(z(1.)).bg(c(tok(idx::BORDER_SUBTLE))).into_any_element()),
        B::Custom(_, f) => out.push(f(app, cx)),
    }
}

pub fn render<H: SettingsHost>(app: &H, blocks: &'static [B<H>], cx: &mut Context<H>) -> Div {
    let q = query(app, cx);
    let mut out = Vec::new();
    let kept: Vec<&'static B<H>> = filter(blocks, &q).into_iter().filter(|b| shown(app, b, cx)).collect();
    let mut it = kept.into_iter().peekable();
    while let Some(b) = it.next() {
        if let (B::Title(t), Some(B::Lead(l))) = (b, it.peek()) {
            let lead = desc_text(tr(l)).into_any_element();
            out.push(title_block(tr(t), Some(lead)));
            it.next();
            continue;
        }
        render_block(app, b, &mut out, cx);
    }
    div().flex().flex_col().gap(z(phoenix_theme::space::xs())).children(out)
}

const GATED: &[(&str, &str)] = &[("act-status", phoenix_api::rest::experiments::NOTIFY_FRIENDS_ON_CUSTOM_STATUS)];

thread_local! {
    static EXPERIMENTS: std::cell::RefCell<Option<Vec<(u32, i64)>>> = const { std::cell::RefCell::new(None) };
    static FETCHING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn shown<H: SettingsHost>(app: &H, b: &B<H>, cx: &mut Context<H>) -> bool {
    let B::Switch(id, ..) = b else { return true };
    let Some(&(_, name)) = GATED.iter().find(|(g, _)| g == id) else { return true };
    let on = EXPERIMENTS.with(|e| e.borrow().as_ref().map(|l| phoenix_api::rest::experiments::bucket(l, name) == 1));
    if on.is_none() && !FETCHING.with(|f| f.replace(true)) {
        let fut = phoenix_backend::backend::Backend::user_experiments(app.backend().as_ref());
        cx.spawn(async move |this, cx| {
            let list = fut.await.unwrap_or_default();
            EXPERIMENTS.with(|e| *e.borrow_mut() = Some(list));
            let _ = this.update(cx, |_, cx| cx.notify());
        })
        .detach();
    }
    on.unwrap_or(false)
}

fn title_block(t: SharedString, lead: Option<AnyElement>) -> AnyElement {
    let xs = phoenix_theme::space::xs();
    controls::section_heading(t, lead).pb(z(phoenix_theme::space::lg())).mb(z(1. - xs)).into_any_element()
}

pub fn block_matches<H: SettingsHost>(b: &'static B<H>, q: &str) -> bool {
    let mut keys = Vec::new();
    push_texts(std::slice::from_ref(b), &mut keys);
    keys.iter().filter(|k| !k.is_empty()).any(|k| tr(k).to_lowercase().contains(q))
}

pub fn filter<H: SettingsHost>(blocks: &'static [B<H>], q: &str) -> Vec<&'static B<H>> {
    if q.is_empty() {
        return blocks.iter().collect();
    }
    let mut out: Vec<&'static B<H>> = Vec::new();
    for section in blocks.split(|b| matches!(b, B::Divider)) {
        let whole = section.iter().any(|b| matches!(b, B::Title(_)) && block_matches(b, q));
        let kept: Vec<&'static B<H>> = section
            .iter()
            .filter(|b| whole || matches!(b, B::Title(_)) || (!matches!(b, B::Lead(_)) && block_matches(b, q)))
            .collect();
        if kept.iter().all(|b| matches!(b, B::Title(_))) {
            continue;
        }
        if !out.is_empty() {
            out.push(&B::Divider);
        }
        out.extend(kept);
    }
    out
}

pub fn push_texts<H: SettingsHost>(blocks: &'static [B<H>], out: &mut Vec<&'static str>) {
    for b in blocks {
        match b {
            B::Title(t) | B::Legend(t) | B::Sound(_, t) | B::Custom(t, _) => out.push(t),
            B::Switch(_, t, _, _) | B::Action(t, _, _, _) | B::Related(_, t, _, _) | B::Radios(_, t, _, _, _) | B::Select(_, t, _, _, _) => out.push(t),
            B::Expand(_, t, _, inner) => {
                out.push(t);
                push_texts(inner, out);
            }
            B::Collapse(_, _, inner) => push_texts(inner, out),
            B::KeyGroup(l, _, rows) => {
                out.push(l);
                out.extend(rows.iter().map(|r| r.0));
            }
            B::Lead(_) | B::Divider => {}
        }
    }
}

