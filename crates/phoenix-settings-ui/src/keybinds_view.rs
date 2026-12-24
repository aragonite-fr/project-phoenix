use phoenix_ui_kit::a11y::A11yExt as _;
use gpui::{AnyElement, Context, Div, FontWeight, IntoElement, ParentElement, SharedString, Styled, div, prelude::*};
use phoenix_backend::types::keybind::{ACTIONS, Action, Keybind};
use phoenix_model::Id;
use phoenix_theme::{c, generated::idx, tok, z};
use phoenix_ui_kit::controls::{self, BtnKind};
use phoenix_ui_kit::tooltip::Tipped;

use crate::blocks::{desc_text, eid, tr, update_local};
use crate::dropdown::dropdown_with;
use crate::host::SettingsHost;

pub trait KeybindsHost: SettingsHost + phoenix_host::SharedHost {
    fn keybind_recording() -> Option<u64>;
    fn set_keybind_recording(id: Option<u64>);
    fn shortcut_label(shortcut: &str) -> String;
    fn add_keybind(list: &mut Vec<Keybind>);
    fn edit_keybind(&mut self, id: u64, f: impl FnOnce(&mut Keybind), cx: &mut Context<Self>);
    fn keybind_portal_active() -> bool;
    fn keybind_portal_trigger(id: u64) -> Option<Option<String>>;
    fn configure_keybind_portal();
    fn strong_text(text: &str) -> gpui::StyledText;
    fn voice_channel_row(&self, id: Id, name: SharedString, guild: SharedString) -> AnyElement;
    fn open_voice_pick(&mut self, keybind: u64);
}

pub fn info_notice(text: SharedString, action: Option<gpui::Stateful<Div>>) -> Div {
    div()
        .flex()
        .items_start()
        .gap(z(16.))
        .p(z(12.))
        .rounded(z(8.))
        .border_1()
        .border_color(c(tok(idx::INLINENOTICE_BORDER_INFO)))
        .bg(c(tok(idx::BACKGROUND_FEEDBACK_MOD_INFO)))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .gap(z(8.))
                .child(gpui::svg().path(phoenix_theme::icons::path("info")).flex_none().size(z(16.)).mt(z(1.)).text_color(c(tok(idx::ICON_FEEDBACK_INFO))))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .items_start()
                        .justify_between()
                        .gap(z(12.))
                        .child(div().flex_1().min_w_0().max_w(z(410.)).text_size(z(14.)).line_height(z(18.)).text_color(c(tok(idx::TEXT_STRONG))).child(text))
                        .children(action),
                ),
        )
}

pub fn static_id(s: String) -> &'static str {
    thread_local! {
        static IDS: std::cell::RefCell<std::collections::HashMap<String, &'static str>> = Default::default();
    }
    IDS.with(|m| *m.borrow_mut().entry(s.clone()).or_insert_with(|| Box::leak(s.into_boxed_str())))
}

pub fn kb_label(t: SharedString) -> Div {
    div().pb(z(8.)).text_size(z(16.)).line_height(z(20.)).font_weight(FontWeight::MEDIUM).text_color(c(tok(idx::TEXT_STRONG))).child(t)
}

pub fn kb_field(id: &'static str, text: SharedString, strong: bool) -> gpui::Stateful<Div> {
    div()
        .id(eid(id))
        .h(z(40.))
        .pl(z(12.))
        .flex()
        .items_center()
        .rounded(z(8.))
        .border_1()
        .border_color(c(tok(idx::INPUT_BORDER_DEFAULT)))
        .hover(|s| s.border_color(c(tok(idx::INPUT_BORDER_HOVER))))
        .bg(c(tok(idx::INPUT_BACKGROUND_DEFAULT)))
        .cursor_pointer()
        .child(div().flex_1().min_w_0().truncate().text_size(z(16.)).line_height(z(20.)).text_color(c(tok(if strong { idx::TEXT_STRONG } else { idx::TEXT_MUTED }))).child(text))
        .child(div().w(z(36.)).h_full().flex().items_center().justify_center().pr(z(4.)).child(gpui::svg().path("icons/chevron.svg").size(z(20.)).text_color(c(tok(idx::TEXT_STRONG)))))
}

pub fn kb_recorder<H: KeybindsHost>(k: &Keybind, cx: &mut Context<H>) -> Div {
    let recording = H::keybind_recording() == Some(k.id);
    let id = k.id;
    let has = !k.shortcut.is_empty();
    let label: SharedString = if recording {
        phoenix_i18n::t!("voice.press_key")
    } else if has {
        H::shortcut_label(&k.shortcut).into()
    } else {
        phoenix_i18n::t!("kb.none")
    };
    div()
        .h(z(40.))
        .pl(z(12.))
        .pr(z(4.))
        .rounded(z(8.))
        .bg(c(tok(idx::INPUT_BACKGROUND_DEFAULT)))
        .border_1()
        .border_color(c(tok(if recording { idx::BORDER_FEEDBACK_CRITICAL } else { idx::INPUT_BORDER_DEFAULT })))
        .flex()
        .items_center()
        .gap(z(8.))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_size(z(14.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(c(tok(if recording { idx::TEXT_FEEDBACK_CRITICAL } else if has { idx::TEXT_STRONG } else { idx::TEXT_MUTED })))
                .child(label),
        )
        .child(
            controls::button_sm(
                eid(format!("kb-rec-{id}")),
                if recording { phoenix_i18n::t!("voice.stop_recording") } else if has { phoenix_i18n::t!("voice.edit_keybind") } else { phoenix_i18n::t!("voice.record_keybind") },
                if recording { BtnKind::CriticalSecondary } else { BtnKind::Secondary },
            )
            .max_w(z(120.))
            .on_click(cx.listener(move |_, _, _, cx| {
                H::set_ptt_recording(false);
                H::set_keybind_recording(if recording { None } else { Some(id) });
                cx.notify();
            })),
        )
}

pub fn kb_entry<H: KeybindsHost>(app: &H, k: &Keybind, cx: &mut Context<H>) -> Div {
    let id = k.id;
    let cur = ACTIONS.iter().position(|a| *a == k.action).unwrap_or(0);
    let action = dropdown_with(
        app,
        static_id(format!("kb-act-{id}")),
        phoenix_i18n::t!("kb.action"),
        kb_field(static_id(format!("kb-act-field-{id}")), k.action.label(), true),
        ACTIONS.iter().map(|a| a.label()).collect(),
        cur,
        z(280.).into(),
        false,
        move |a, i, cx| {
            if let Some(s) = a.settings_mut() {
                s.open_select = None;
            }
            a.edit_keybind(id, |b| b.action = ACTIONS[i], cx)
        },
        cx,
    );
    let enabled = k.enabled;
    let controls_col = div()
        .flex()
        .items_center()
        .justify_end()
        .gap(z(8.))
        .ml(z(24.))
        .pt(z(28.))
        .child(
            div()
                .id(eid(format!("kb-rm-{id}")))
                .a11y_button(|| phoenix_i18n::t!("common.delete"))
                .size(z(32.))
                .rounded(z(8.))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|s| s.bg(c(tok(idx::CONTROL_ICON_ONLY_BACKGROUND_HOVER))))
                .child(gpui::svg().path(phoenix_theme::icons::path("chat/trash")).size(z(20.)).text_color(c(tok(idx::CONTROL_ICON_ONLY_ICON_DEFAULT))))
                .on_click(cx.listener(move |a, _, _, cx| {
                    if H::keybind_recording() == Some(id) {
                        H::set_keybind_recording(None);
                    }
                    update_local(a, |p| p.keybinds.retain(|k| k.id != id), cx)
                })),
        )
        .child(
            div()
                .relative()
                .tip(if enabled { phoenix_i18n::t!("kb.disable") } else { phoenix_i18n::t!("kb.enable") })
                .child(controls::switch(eid(format!("kb-on-{id}")), enabled).a11y_toggle(gpui::Role::Switch, enabled, || if enabled { phoenix_i18n::t!("kb.disable") } else { phoenix_i18n::t!("kb.enable") }).on_click(cx.listener(move |a, _, _, cx| a.edit_keybind(id, |b| b.enabled = !enabled, cx)))),
        );
    let channel = (k.action == Action::SwitchToVoiceChannel).then(|| {
        let sel = k.channel.map(Id).and_then(|cid| app.channel(cid).map(|ch| (cid, ch)));
        let shown: AnyElement = match sel {
            Some((cid, ch)) => {
                let guild = ch.guild.and_then(|g| app.guilds().iter().find(|x| x.id == g)).map(|g| g.name.clone()).unwrap_or_default();
                app.voice_channel_row(cid, ch.name.clone(), guild)
            }
            None => div().px(z(16.)).text_size(z(16.)).line_height(z(20.)).font_weight(FontWeight::MEDIUM).text_color(c(tok(idx::TEXT_MUTED))).child(phoenix_i18n::t!("kb.no_voice_selected")).into_any_element(),
        };
        div().mt(z(12.)).flex().flex_col().child(kb_label(phoenix_i18n::t!("kb.channel"))).child(
            div()
                .flex()
                .items_stretch()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .mr(z(8.))
                        .min_h(z(40.))
                        .flex()
                        .flex_col()
                        .justify_center()
                        .rounded(z(4.))
                        .border_1()
                        .border_color(c(tok(idx::BORDER_SUBTLE)))
                        .child(shown),
                )
                .child(controls::button(eid(format!("kb-pick-{id}")), phoenix_i18n::t!("kb.pick_channel"), BtnKind::Primary).on_click(cx.listener(move |a, _, _, cx| {
                    a.open_voice_pick(id);
                    cx.notify();
                }))),
        )
    });
    let portal = (!k.shortcut.is_empty() && k.enabled).then(|| H::keybind_portal_trigger(id)).flatten().map(|t| {
        if !shortcut_eligible(&k.shortcut) {
            row_notice::<H>(phoenix_i18n::t!("kb.portal_ineligible"), true)
        } else {
            match t {
                Some(d) if !d.is_empty() => row_notice::<H>(phoenix_i18n::t!("kb.portal_bound", trigger = d), false),
                Some(_) => div(),
                None => row_notice::<H>(phoenix_i18n::t!("kb.portal_pending"), true),
            }
        }
    });
    div()
        .flex()
        .flex_col()
        .children(portal)
        .child(
            div()
                .flex()
                .gap(z(16.))
                .child(div().w(z(280.)).flex_none().flex().flex_col().child(kb_label(phoenix_i18n::t!("kb.action"))).child(action))
                .child(div().w(z(280.)).flex_none().flex().flex_col().child(kb_label(phoenix_i18n::t!("sp.sy.kb_keybind"))).child(kb_recorder(k, cx)))
                .child(controls_col),
        )
        .children(k.action.description().map(|d| div().w(z(280.)).mt(z(2.)).text_size(z(12.)).line_height(z(16.)).text_color(c(tok(idx::TEXT_SUBTLE))).child(d)))
        .children(channel)
}

pub fn shortcut_eligible(keystroke: &str) -> bool {
    let mut keys = keystroke.split('-').filter(|p| !p.is_empty() && !matches!(*p, "ctrl" | "alt" | "shift" | "cmd" | "super" | "platform"));
    keys.next().is_some() && keys.next().is_none()
}

pub fn row_notice<H: KeybindsHost>(text: SharedString, warning: bool) -> Div {
    let (border, bg, icon, glyph) = if warning {
        (idx::INLINENOTICE_BORDER_WARNING, idx::BACKGROUND_FEEDBACK_MOD_WARNING, idx::ICON_FEEDBACK_WARNING, "warning")
    } else {
        (idx::INLINENOTICE_BORDER_INFO, idx::BACKGROUND_FEEDBACK_MOD_INFO, idx::ICON_FEEDBACK_INFO, "info")
    };
    div()
        .mb(z(12.))
        .flex()
        .gap(z(8.))
        .p(z(12.))
        .rounded(z(8.))
        .border_1()
        .border_color(c(tok(border)))
        .bg(c(tok(bg)))
        .child(gpui::svg().path(phoenix_theme::icons::path(glyph)).flex_none().size(z(16.)).mt(z(1.)).text_color(c(tok(icon))))
        .child(div().flex_1().min_w_0().text_size(z(14.)).line_height(z(18.)).text_color(c(tok(idx::TEXT_STRONG))).child(H::strong_text(&text)))
}

pub fn custom_keybinds<H: KeybindsHost>(app: &H, cx: &mut Context<H>) -> AnyElement {
    let add = controls::button_icon(eid("kb-add"), "plus", tr("sp.sy.add_kb"), BtnKind::Secondary)
        .on_click(cx.listener(|a, _, _, cx| update_local(a, |p| {
            H::add_keybind(&mut p.keybinds);
        }, cx)));
    let mut col = div()
        .flex()
        .flex_col()
        .gap(z(16.))
        .child(
            div()
                .flex()
                .items_start()
                .gap(z(16.))
                .child(div().flex_1().min_w_0().flex().flex_col().gap(z(4.)).child(controls::section_title(tr("sp.sy.t2"))).child(desc_text(tr("sp.sy.t2_d")).max_w(z(427.))))
                .child(add),
        )
        .child(info_notice(tr("sp.sy.kb_disabled"), None))
        .when(H::keybind_portal_active(), |d| {
            d.child(info_notice(
                tr("sp.sy.kb_saved"),
                Some(controls::button_sm(eid("kb-os"), tr("sp.sy.kb_os"), BtnKind::Secondary).on_click(|_, _, _| {
                    H::configure_keybind_portal();
                })),
            ))
        });
    let mut list: Vec<&Keybind> = app.local_prefs().keybinds.iter().collect();
    list.sort_by_key(|k| k.id);
    if list.is_empty() {
        col = col.child(desc_text(tr("sp.sy.no_kb")));
    }
    let n = list.len();
    for (i, k) in list.into_iter().enumerate() {
        col = col.child(kb_entry(app, k, cx));
        if i + 1 < n {
            col = col.child(div().my(z(8.)).h(z(1.)).bg(c(tok(idx::BORDER_SUBTLE))));
        }
    }
    col.into_any_element()
}

