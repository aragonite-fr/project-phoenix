use phoenix_ui_kit::a11y::A11yExt as _;
use gpui::{AnyElement, App, FontWeight, HighlightStyle, IntoElement, InteractiveText, ParentElement, Pixels, SharedString, Size, Styled, StyledText, div, prelude::*};
use phoenix_api::rest::reporting::{ReportElement, ReportMenu, ReportNode, ReportStep, ReportTarget};
use phoenix_backend::types::actions::ActionRequest;
use phoenix_theme::{c, generated::idx, tok, z};
use phoenix_ui_kit::controls::BtnKind;
use phoenix_ui_kit::tag::Tag as _;

pub const SUCCESS_ART: &str = "https://cdn.discordapp.com/assets/content/9d1441338ce9090a7c1e9fab8fe34e58daa2ab7df4ac84fa280c308869d8f27b.svg";

pub const MORE_ELEMENTS: [&str; 7] = ["ignore_users", "block_users", "mute_users", "delete_message", "leave_guild", "deauthorize_app", "share_with_parents"];

thread_local! {
    pub static CONTENT_SCROLL: gpui::ScrollHandle = gpui::ScrollHandle::new();
}

pub struct Report {
    pub target: ReportTarget,
    pub menu: Option<Box<ReportMenu>>,
    pub current: u64,
    pub history: Vec<ReportStep>,
    pub picks: Vec<(String, String)>,
    pub error: Option<SharedString>,
    pub load_error: Option<SharedString>,
    pub sending: bool,
    pub auto_sent: Option<u64>,
    pub viewport: Option<Size<Pixels>>,
    pub done: Vec<&'static str>,
}

impl Report {
    pub fn new(target: ReportTarget) -> Self {
        Self { target, menu: None, current: 0, history: Vec::new(), picks: Vec::new(), error: None, load_error: None, sending: false, auto_sent: None, viewport: None, done: Vec::new() }
    }

    pub fn current(&self) -> Option<&ReportNode> {
        self.menu.as_ref()?.node(self.current)
    }

    pub fn set_menu(&mut self, menu: Box<ReportMenu>) {
        self.current = menu.root_node_id;
        self.menu = Some(menu);
        self.history.clear();
        self.picks = self.preselected();
    }

    pub fn preselected(&self) -> Vec<(String, String)> {
        let Some(cb) = self.current().and_then(|n| n.element("checkbox")) else { return Vec::new() };
        cb.checkbox_options().into_iter().filter(|o| o.preselected).map(|o| (o.key, o.label)).collect()
    }

    pub fn go(&mut self, label: String, target: u64) -> Option<ActionRequest> {
        let menu = self.menu.as_ref()?;
        let target = menu.resolve(target);
        menu.node(target)?;
        let picks = std::mem::take(&mut self.picks);
        self.history.push(ReportStep { node: self.current, label, target, picks });
        self.current = target;
        self.picks = self.preselected();
        self.error = None;
        self.auto_submit()
    }

    pub fn back(&mut self) {
        if let Some(s) = self.history.pop() {
            self.current = s.node;
            self.picks = s.picks;
            self.error = None;
        }
    }

    pub fn toggle(&mut self, key: &str, label: &str) {
        if let Some(i) = self.picks.iter().position(|(k, _)| k == key) {
            self.picks.remove(i);
        } else {
            self.picks.push((key.to_owned(), label.to_owned()));
        }
    }

    pub fn steps(&self, target: u64) -> Vec<ReportStep> {
        let mut s = self.history.clone();
        s.push(ReportStep { node: self.current, label: String::new(), target, picks: self.picks.clone() });
        s
    }

    pub fn submit(&mut self) -> Option<ActionRequest> {
        if self.sending {
            return None;
        }
        let menu = self.menu.clone()?;
        let steps = self.steps(menu.success_node_id);
        self.sending = true;
        self.error = None;
        Some(ActionRequest::SubmitReport { menu, target: self.target, steps })
    }

    pub fn auto_submit(&mut self) -> Option<ActionRequest> {
        let node = self.current()?;
        if !node.is_auto_submit || self.auto_sent == Some(node.id) {
            return None;
        }
        let id = node.id;
        self.auto_sent = Some(id);
        let menu = self.menu.clone()?;
        Some(ActionRequest::SubmitReport { menu, target: self.target, steps: self.steps(id) })
    }

    pub fn submitted(&mut self, ok: Result<(), String>) {
        self.sending = false;
        match ok {
            Ok(()) => {
                if let Some(success) = self.menu.as_ref().map(|m| m.success_node_id)
                    && self.menu.as_ref().and_then(|m| m.node(success)).is_some()
                {
                    let picks = std::mem::take(&mut self.picks);
                    self.history.push(ReportStep { node: self.current, label: String::new(), target: success, picks });
                    self.current = success;
                }
            }
            Err(e) => self.error = Some(if e.contains("50035") { phoenix_i18n::t!("report.error_form") } else { phoenix_i18n::t!("report.error") }),
        }
    }

    pub fn breadcrumbs(&self) -> Vec<String> {
        let mut out = Vec::new();
        for s in &self.history {
            if !s.picks.is_empty() {
                out.push(s.picks.iter().map(|(_, l)| l.as_str()).collect::<Vec<_>>().join(", "));
            }
            if !s.label.is_empty() {
                out.push(s.label.clone());
            }
        }
        out
    }
}
pub fn text_width(cx: &App, size: Pixels, s: &str) -> f32 {
    let mut font = phoenix_text::richtext::ui_font();
    font.weight = FontWeight::MEDIUM;
    let ts = cx.text_system();
    let id = ts.resolve_font(&font);
    s.chars().map(|ch| ts.advance(id, size, ch).map(|a| f32::from(a.width)).unwrap_or(0.)).sum()
}

pub fn section_title(t: SharedString) -> gpui::Div {
    div().mb(z(8.)).text_size(z(14.)).line_height(z(18.)).font_weight(FontWeight::MEDIUM).text_color(c(tok(idx::TEXT_DEFAULT))).child(t)
}
pub fn list_row(id: impl Into<gpui::ElementId>, first: bool, last: bool, min_h: f32, label: SharedString, icon: &'static str, icon_size: f32) -> gpui::Stateful<gpui::Div> {
    let id: gpui::ElementId = id.into();
    let nid = phoenix_ui_kit::tag::id_for(|| format!("report-row-{}", phoenix_ui_kit::tag::slug(&id.to_string())));
    let spoken = label.clone();
    div()
        .id(id)
        .a11y_button(|| spoken)
        .w_full()
        .min_h(z(min_h))
        .flex()
        .items_center()
        .bg(c(tok(idx::BACKGROUND_MOD_SUBTLE)))
        .hover(|s| s.bg(c(tok(idx::BACKGROUND_MOD_NORMAL))))
        .active(|s| s.bg(c(tok(idx::BACKGROUND_MOD_STRONG))))
        .when(!last, |d| d.border_b_1().border_color(c(tok(idx::BORDER_MUTED))))
        .when(first, |d| d.rounded_t(z(12.)))
        .when(last, |d| d.rounded_b(z(12.)))
        .node_opt("menuitem", nid)
        .cursor_pointer()
        .child(
            div()
                .flex_1()
                .min_w_0()
                .my(z(8.))
                .ml(z(16.))
                .py(z(12.))
                .text_size(z(16.))
                .line_height(z(20.))
                .text_color(c(tok(idx::TEXT_DEFAULT)))
                .child(label),
        )
        .child(
            div()
                .flex_none()
                .size(z(24.))
                .ml(z(8.))
                .mr(z(16.))
                .flex()
                .items_center()
                .justify_center()
                .child(gpui::svg().path(phoenix_theme::icons::path(icon)).size(z(icon_size)).text_color(c(tok(idx::INTERACTIVE_TEXT_DEFAULT)))),
        )
}

pub fn checkbox_row(id: usize, label: SharedString, description: Option<String>, on: bool) -> gpui::Stateful<gpui::Div> {
    let (bg, border, hbg, hborder) = if on {
        (idx::CHECKBOX_BACKGROUND_SELECTED_DEFAULT, idx::CHECKBOX_BORDER_SELECTED_DEFAULT, idx::CHECKBOX_BACKGROUND_SELECTED_HOVER, idx::CHECKBOX_BORDER_SELECTED_HOVER)
    } else {
        (idx::CHECKBOX_BACKGROUND_DEFAULT, idx::CHECKBOX_BORDER_DEFAULT, idx::CHECKBOX_BACKGROUND_HOVER, idx::CHECKBOX_BORDER_HOVER)
    };
    let spoken = label.clone();
    div()
        .id(("report-check", id))
        .a11y_toggle(gpui::Role::CheckBox, on, || spoken)
        .node(if on { "checkbox-on" } else { "checkbox" }, || format!("report-check-{id}"))
        .group("report-check")
        .w_full()
        .flex()
        .items_start()
        .gap(z(12.))
        .rounded(z(8.))
        .cursor_pointer()
        .child(
            div()
                .flex_none()
                .size(z(20.))
                .rounded(z(4.))
                .border_1()
                .border_color(c(tok(border)))
                .bg(c(tok(bg)))
                .group_hover("report-check", |s| s.bg(c(tok(hbg))).border_color(c(tok(hborder))))
                .flex()
                .items_center()
                .justify_center()
                .when(on, |d| d.child(gpui::svg().path(phoenix_theme::icons::path("check-small-bold")).size(z(18.)).text_color(c(tok(idx::CHECKBOX_ICON_ACTIVE))))),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(div().text_size(z(16.)).line_height(z(20.)).text_color(c(tok(idx::TEXT_STRONG))).child(label))
                .children(description.map(|d| div().text_size(z(14.)).line_height(z(18.)).text_color(c(tok(idx::TEXT_MUTED))).child(d))),
        )
}

pub fn notice(text: SharedString, critical: bool) -> gpui::Div {
    let (border, bg, icon, glyph) = if critical {
        (idx::INLINENOTICE_BORDER_CRITICAL, idx::BACKGROUND_FEEDBACK_MOD_CRITICAL, idx::ICON_FEEDBACK_CRITICAL, "warning")
    } else {
        (idx::INLINENOTICE_BORDER_INFO, idx::BACKGROUND_FEEDBACK_MOD_INFO, idx::ICON_FEEDBACK_INFO, "info")
    };
    div()
        .w_full()
        .flex()
        .items_start()
        .gap(z(8.))
        .p(z(12.))
        .rounded(z(8.))
        .border_1()
        .border_color(c(tok(border)))
        .bg(c(tok(bg)))
        .child(gpui::svg().path(phoenix_theme::icons::path(glyph)).flex_none().size(z(16.)).mt(z(1.)).text_color(c(tok(icon))))
        .child(div().flex_1().min_w_0().text_size(z(14.)).line_height(z(18.)).text_color(c(tok(idx::TEXT_STRONG))).child(text))
}

pub fn legal() -> AnyElement {
    let (a, l, b) = (phoenix_i18n::t!("report.legal_before"), phoenix_i18n::t!("report.legal_link"), phoenix_i18n::t!("report.legal_after"));
    let start = a.len();
    let end = start + l.len();
    let text: SharedString = format!("{a}{l}{b}").into();
    let styled = StyledText::new(text).with_highlights([(start..end, HighlightStyle { color: Some(c(tok(idx::TEXT_LINK))), ..Default::default() })]);
    div()
        .w_full()
        .text_size(z(14.))
        .line_height(z(18.))
        .text_color(c(tok(idx::TEXT_DEFAULT)))
        .child(InteractiveText::new("report-legal", styled).on_click(std::iter::once(start..end).collect(), |_, _, cx| cx.open_url("https://discord.com/guidelines")))
        .into_any_element()
}

pub fn links(node: &ReportNode, first: bool) -> Vec<AnyElement> {
    let ls: Vec<&ReportElement> = node.links().collect();
    if !ls.iter().any(|e| e.link_localized()) {
        return Vec::new();
    }
    let shown: Vec<_> = ls.iter().filter(|e| e.link_localized()).filter_map(|e| e.link()).collect();
    let mut out = Vec::new();
    if !ls.iter().any(|e| e.link_header_hidden()) {
        out.push(section_title(phoenix_i18n::t!("report.learn_more")).into_any_element());
    }
    let n = shown.len();
    for (i, l) in shown.into_iter().enumerate() {
        let url = l.url.clone();
        let label: SharedString = match &l.description {
            Some(d) => format!("{}\n{d}", l.text).into(),
            None => l.text.clone().into(),
        };
        out.push(list_row(("report-link", i), first && i == 0, i + 1 == n, 64., label, "link-external", 18.).on_click(move |_, _, cx| cx.open_url(&url)).into_any_element());
    }
    out
}

pub struct MoreRow {
    pub key: &'static str,
    pub title: String,
    pub description: SharedString,
    pub label: SharedString,
    pub kind: BtnKind,
    pub disabled: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Upsell {
    DmSpam,
    SexualMedia,
    GraphicMedia,
}

pub const SEXUAL_FILTERS: [&str; 3] = ["cf-servers", "cf-friends", "cf-others"];
pub const GRAPHIC_FILTERS: [&str; 3] = ["cfv-servers", "cfv-friends", "cfv-others"];
pub const SHOW: usize = 0;
pub const BLUR: usize = 1;
pub const SPAM_DISABLED: usize = 2;
pub const SPAM_NON_FRIENDS: usize = 1;

impl Upsell {
    pub fn subtypes(self) -> &'static [&'static str] {
        match self {
            Self::DmSpam => &["sub_spam"],
            Self::SexualMedia => &["sub_csam", "sub_loli", "sub_ncp", "sub_sexually_degrading_content", "sub_unsolicited_porn"],
            Self::GraphicMedia => &["sub_gore", "sub_glorifying_violence"],
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::DmSpam => "upsell-spam",
            Self::SexualMedia => "upsell-sexual",
            Self::GraphicMedia => "upsell-graphic",
        }
    }

    pub fn texts(self) -> (SharedString, SharedString) {
        match self {
            Self::DmSpam => (phoenix_i18n::t!("report.upsell_spam"), phoenix_i18n::t!("report.upsell_spam_desc")),
            Self::SexualMedia => (phoenix_i18n::t!("report.upsell_sexual"), phoenix_i18n::t!("report.upsell_sexual_desc")),
            Self::GraphicMedia => (phoenix_i18n::t!("report.upsell_graphic"), phoenix_i18n::t!("report.upsell_graphic_desc")),
        }
    }

    pub fn patches(self, proto: &std::collections::HashMap<&'static str, u64>) -> Vec<(&'static str, usize)> {
        use phoenix_backend::types::synced_map::get_pick;
        match self {
            Self::DmSpam => vec![("spam", SPAM_NON_FRIENDS)],
            Self::SexualMedia => SEXUAL_FILTERS.iter().filter(|f| get_pick(proto, f) == SHOW).map(|f| (*f, BLUR)).collect(),
            Self::GraphicMedia => GRAPHIC_FILTERS.iter().filter(|f| get_pick(proto, f) == SHOW).map(|f| (*f, BLUR)).collect(),
        }
    }
}

pub fn settings_upsells(subtype: Option<&str>, dm: bool, proto: &std::collections::HashMap<&'static str, u64>) -> Vec<Upsell> {
    use phoenix_backend::types::synced_map::get_pick;
    let Some(sub) = subtype else { return Vec::new() };
    [Upsell::DmSpam, Upsell::SexualMedia, Upsell::GraphicMedia]
        .into_iter()
        .filter(|u| u.subtypes().contains(&sub))
        .filter(|u| match u {
            Upsell::DmSpam => dm && get_pick(proto, "spam") == SPAM_DISABLED,
            _ => !u.patches(proto).is_empty(),
        })
        .collect()
}

pub fn report_subtype(r: &Report) -> Option<String> {
    let menu = r.menu.as_ref()?;
    let step = r.history.last()?;
    menu.node(step.node)?.report_type.clone()
}
#[cfg(test)]
mod tests {
    use super::*;
    use phoenix_api::models::Snowflake;

    fn menu() -> Box<ReportMenu> {
        Box::new(
            serde_json::from_str(
                r#"{"name":"message","variant":"8","version":"1.0","root_node_id":7,"success_node_id":72,"fail_node_id":75,"nodes":{
                "7":{"id":7,"key":"W","header":"Report","button":{"type":"cancel","target":null},"elements":[],"children":[["Dislike",99],["Private",81],["Else",82]]},
                "81":{"id":81,"key":"P","header":"What?","button":{"type":"next","target":17},"elements":[{"name":"pii_select","type":"checkbox","data":[["ip","IP"],["mail","Mail"]],"should_submit_data":true}],"children":[]},
                "82":{"id":82,"key":"E","header":"Else","button":null,"elements":[],"children":[["Self harm",162]]},
                "162":{"id":162,"key":"I","header":"Help","button":{"type":"next","target":95},"elements":[{"name":"skip","type":"skip"}],"children":[]},
                "95":{"id":95,"key":"S","header":"More","button":null,"elements":[],"children":[]},
                "17":{"id":17,"key":"GENERIC_SUBMIT","header":"Summary","button":{"type":"submit","target":null},"elements":[{"name":"breadcrumbs","type":"breadcrumbs"}],"children":[]},
                "99":{"id":99,"key":"D","header":"Thanks","button":{"type":"done","target":null},"elements":[],"children":[],"is_auto_submit":true},
                "72":{"id":72,"key":"OK","header":"Sent","button":{"type":"done","target":null},"elements":[{"name":"success","type":"success"}],"children":[]}}}"#,
            )
            .unwrap(),
        )
    }

    fn report() -> Report {
        let mut r = Report::new(ReportTarget::Message { channel: Snowflake(1), message: Snowflake(2) });
        r.set_menu(menu());
        r
    }

    fn steps(req: Option<ActionRequest>) -> Vec<ReportStep> {
        match req {
            Some(ActionRequest::SubmitReport { steps, .. }) => steps,
            _ => panic!("no submit"),
        }
    }

    #[test]
    fn settings_upsells_follow_subtype_channel_and_filters() {
        let mut proto = std::collections::HashMap::new();
        assert!(settings_upsells(None, true, &proto).is_empty());
        assert!(settings_upsells(Some("sub_spam"), true, &proto).is_empty());
        proto.insert("spam", 1);
        assert_eq!(settings_upsells(Some("sub_spam"), true, &proto), vec![Upsell::DmSpam]);
        assert!(settings_upsells(Some("sub_spam"), false, &proto).is_empty());
        assert_eq!(settings_upsells(Some("sub_csam"), false, &proto), vec![Upsell::SexualMedia]);
        assert_eq!(Upsell::SexualMedia.patches(&proto), vec![("cf-servers", 1), ("cf-friends", 1)]);
        assert_eq!(settings_upsells(Some("sub_gore"), false, &proto), vec![Upsell::GraphicMedia]);
        for f in GRAPHIC_FILTERS {
            proto.insert(f, 2);
        }
        assert!(settings_upsells(Some("sub_glorifying_violence"), false, &proto).is_empty());
    }

    #[test]
    fn checkbox_path_submits_like_the_client() {
        let mut r = report();
        assert!(r.go("Private".into(), 81).is_none());
        assert!(r.current().unwrap().next_blocked(&r.picks));
        r.toggle("mail", "Mail");
        r.toggle("ip", "IP");
        r.toggle("mail", "Mail");
        assert!(r.go(String::new(), 17).is_none());
        assert_eq!(r.breadcrumbs(), vec!["Private".to_owned(), "IP".to_owned()]);
        let s = steps(r.submit());
        assert!(r.submit().is_none());
        assert_eq!(s.iter().map(|s| s.node).collect::<Vec<_>>(), vec![7, 81, 17]);
        let v = phoenix_api::rest::reporting::report_body(r.menu.as_ref().unwrap(), r.target, &s);
        assert_eq!(v["breadcrumbs"], serde_json::json!([7, 81, 17]));
        assert_eq!(v["elements"], serde_json::json!({"pii_select": ["ip"]}));
        assert_eq!(v["message_id"], "2");
        r.submitted(Ok(()));
        assert_eq!(r.current, 72);
        assert!(!r.sending);
    }

    #[test]
    fn back_restores_picks() {
        let mut r = report();
        r.go("Private".into(), 81);
        r.toggle("ip", "IP");
        r.go(String::new(), 17);
        r.back();
        assert_eq!(r.current, 81);
        assert_eq!(r.picks, vec![("ip".to_owned(), "IP".to_owned())]);
        r.back();
        assert_eq!(r.current, 7);
        assert!(r.history.is_empty());
    }

    #[test]
    fn auto_submit_fires_once_on_arrival() {
        let mut r = report();
        let s = steps(r.go("Dislike".into(), 99));
        assert_eq!(s.iter().map(|s| s.node).collect::<Vec<_>>(), vec![7, 99]);
        assert_eq!(r.current, 99);
        r.back();
        assert!(r.go("Dislike".into(), 99).is_none());
    }

    #[test]
    fn skip_nodes_and_errors() {
        let mut r = report();
        r.go("Else".into(), 82);
        r.go("Self harm".into(), 162);
        assert_eq!(r.current, 95);
        let mut r = report();
        r.go("Private".into(), 81);
        r.toggle("ip", "IP");
        r.go(String::new(), 17);
        r.submit();
        r.submitted(Err("HTTP 400: {\"code\": 50035}".into()));
        assert_eq!(r.current, 17);
        assert!(r.error.is_some() && !r.sending);
    }
}

