use std::cell::{Cell, RefCell};

use std::collections::HashSet;
use std::ops::Range;

use phoenix_text::markdown::{Block, NoResolve};
use phoenix_text::richtext::{ClickTarget, RBlock, RichText};

use gpui::{
    AnyElement, App, Bounds, Element, ElementId, GlobalElementId, InspectorElementId, InteractiveElement, Interactivity,
    IntoElement, LayoutId, ParentElement, Pixels, Role, SharedString, Styled, Window, accesskit, div, prelude::*, px,
};

use phoenix_model::ChannelKind;

thread_local! {
    static ACTIVE: Cell<bool> = const { Cell::new(false) };
    static ANNOUNCE: RefCell<Announcements> = RefCell::default();
    static SPOKEN: RefCell<std::collections::HashMap<&'static str, String>> = RefCell::default();
}

pub fn sync(window: &Window) {
    ACTIVE.with(|a| a.set(window.is_a11y_active()));
}

pub fn on() -> bool {
    ACTIVE.with(Cell::get)
}

fn reachable<E: StatefulInteractiveElement>(el: E, role: Role) -> E {
    let control = matches!(
        role,
        Role::Button
            | Role::Link
            | Role::CheckBox
            | Role::RadioButton
            | Role::Switch
            | Role::Tab
            | Role::MenuItem
            | Role::ListBoxOption
            | Role::ComboBox
            | Role::TreeItem
    );
    if control && crate::focus_ring::layer_open() { el.tab_index(0) } else { el }
}

pub fn named<E: StatefulInteractiveElement>(el: E, role: Role, label: impl FnOnce() -> SharedString) -> E {
    if on() { reachable(el.role(role).aria_label(label()), role) } else { el }
}

pub fn role<E: StatefulInteractiveElement>(el: E, role: Role) -> E {
    if on() { el.role(role) } else { el }
}

pub fn switch<E: StatefulInteractiveElement>(el: E, label: SharedString, on: bool) -> E {
    if self::on() { reachable(el.role(Role::Switch).aria_label(label).aria_toggled(if on { gpui::Toggled::True } else { gpui::Toggled::False }), Role::Switch) } else { el }
}

pub fn check<E: StatefulInteractiveElement>(el: E, role: Role, label: SharedString, on: bool) -> E {
    if self::on() { reachable(el.role(role).aria_label(label).aria_toggled(if on { gpui::Toggled::True } else { gpui::Toggled::False }), role) } else { el }
}

pub fn option<E: StatefulInteractiveElement>(el: E, selected: bool, label: impl FnOnce() -> SharedString) -> E {
    if on() { reachable(el.role(Role::ListBoxOption).aria_label(label()).aria_selected(selected), Role::ListBoxOption) } else { el }
}

pub fn expander<E: StatefulInteractiveElement>(el: E, expanded: bool, label: impl FnOnce() -> SharedString) -> E {
    if on() { reachable(el.role(Role::Button).aria_label(label()).aria_expanded(expanded), Role::Button) } else { el }
}

pub fn static_text<E: StatefulInteractiveElement>(el: E, text: impl FnOnce() -> SharedString) -> E {
    if on() { el.role(Role::Label).aria_value(text()) } else { el }
}

pub fn pressed<E: StatefulInteractiveElement>(el: E) -> E {
    if on() { el.on_click(|_, _, _| {}) } else { el }
}

pub trait A11yExt: StatefulInteractiveElement {
    fn a11y_button(self, label: impl FnOnce() -> SharedString) -> Self {
        named(self, Role::Button, label)
    }

    fn a11y_named(self, role: Role, label: impl FnOnce() -> SharedString) -> Self {
        named(self, role, label)
    }

    fn a11y_selected(self, role: Role, selected: bool, label: impl FnOnce() -> SharedString) -> Self {
        if on() { reachable(self.role(role).aria_label(label()).aria_selected(selected), role) } else { self }
    }

    fn a11y_toggle(self, role: Role, toggled: bool, label: impl FnOnce() -> SharedString) -> Self {
        if on() { check(self, role, label(), toggled) } else { self }
    }

    fn a11y_combo(self, label: impl FnOnce() -> SharedString, value: impl FnOnce() -> SharedString) -> Self {
        if on() { reachable(self.role(Role::ComboBox).aria_label(label()).aria_value(value()), Role::ComboBox) } else { self }
    }
}

impl<E: StatefulInteractiveElement> A11yExt for E {}

pub fn titled(title: &str, value: &str) -> SharedString {
    if value.is_empty() || value == title {
        title.to_owned().into()
    } else if title.is_empty() {
        value.to_owned().into()
    } else {
        phoenix_i18n::t!("a11y.field_value", name = title, value = value)
    }
}

pub fn locked(name: SharedString, locked: bool) -> SharedString {
    if locked { phoenix_i18n::t!("a11y.item_locked", name = name) } else { name }
}

pub struct Live<E> {
    inner: E,
    live: accesskit::Live,
}

pub fn live<E: Element>(inner: E, live: accesskit::Live) -> Live<E> {
    Live { inner, live }
}

impl<E: Element> IntoElement for Live<E> {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}

impl<E: InteractiveElement> InteractiveElement for Live<E> {
    fn interactivity(&mut self) -> &mut Interactivity {
        self.inner.interactivity()
    }
}

impl<E: Element> Element for Live<E> {
    type RequestLayoutState = E::RequestLayoutState;
    type PrepaintState = E::PrepaintState;

    fn id(&self) -> Option<ElementId> {
        self.inner.id()
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        self.inner.source_location()
    }

    fn request_layout(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        self.inner.request_layout(id, inspector, window, cx)
    }

    fn prepaint(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        self.inner.prepaint(id, inspector, bounds, layout, window, cx)
    }

    fn paint(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        layout: &mut Self::RequestLayoutState,
        prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.inner.paint(id, inspector, bounds, layout, prepaint, window, cx)
    }

    fn a11y_role(&self) -> Option<Role> {
        self.inner.a11y_role()
    }

    fn write_a11y_info(&self, node: &mut accesskit::Node) {
        self.inner.write_a11y_info(node);
        node.set_live(self.live);
    }

    fn a11y_synthetic_children(&mut self, prepaint: &mut Self::PrepaintState, builder: &mut gpui::A11ySubtreeBuilder) {
        self.inner.a11y_synthetic_children(prepaint, builder);
    }
}

pub struct Pressable<E> {
    inner: E,
    label: Option<SharedString>,
}

pub fn pressable<E: Element>(inner: E, label: impl FnOnce() -> SharedString) -> Pressable<E> {
    Pressable { inner, label: on().then(label) }
}

impl<E: Element> IntoElement for Pressable<E> {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}

impl<E: Element> Element for Pressable<E> {
    type RequestLayoutState = E::RequestLayoutState;
    type PrepaintState = E::PrepaintState;

    fn id(&self) -> Option<ElementId> {
        self.inner.id()
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        self.inner.source_location()
    }

    fn request_layout(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        self.inner.request_layout(id, inspector, window, cx)
    }

    fn prepaint(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        self.inner.prepaint(id, inspector, bounds, layout, window, cx)
    }

    fn paint(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        layout: &mut Self::RequestLayoutState,
        prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.inner.paint(id, inspector, bounds, layout, prepaint, window, cx)
    }

    fn a11y_role(&self) -> Option<Role> {
        self.label.as_ref().map(|_| Role::Button)
    }

    fn write_a11y_info(&self, node: &mut accesskit::Node) {
        if let Some(label) = &self.label {
            node.set_label(label.to_string());
            node.add_action(accesskit::Action::Click);
        }
    }
}

pub struct Scoped {
    id: Option<ElementId>,
    node: Option<Cover>,
    child: AnyElement,
}

enum Cover {
    Hidden,
    Spoken(String),
}

pub fn scoped(id: impl Into<ElementId>, child: impl IntoElement) -> AnyElement {
    Scoped { id: on().then(|| id.into()), node: None, child: child.into_any_element() }.into_any_element()
}

pub fn veiled(id: impl Into<ElementId>, hidden: bool, child: impl IntoElement) -> AnyElement {
    Scoped { id: on().then(|| id.into()), node: hidden.then_some(Cover::Hidden), child: child.into_any_element() }.into_any_element()
}

pub fn masked(id: impl Into<ElementId>, spoken: Option<String>, child: impl IntoElement) -> AnyElement {
    match spoken {
        None => child.into_any_element(),
        Some(s) if s.is_empty() => veiled(id, true, child),
        Some(s) => Scoped { id: on().then(|| id.into()), node: Some(Cover::Spoken(s)), child: veiled("veil", true, child) }.into_any_element(),
    }
}

pub fn spoiler_label() -> SharedString {
    phoenix_i18n::t!("tts.spoiler")
}

fn veil_text(text: &str, range: Range<usize>, hidden: &[Range<usize>], label: &str) -> String {
    let mut out = String::new();
    let mut at = range.start;
    for h in hidden {
        if h.end <= at || h.start >= range.end {
            continue;
        }
        if h.start > at {
            out.push_str(&text[at..h.start]);
        }
        if h.start >= range.start {
            out.push_str(label);
        }
        at = h.end.min(range.end);
    }
    out.push_str(&text[at..range.end]);
    out
}

fn merged(ranges: impl Iterator<Item = Range<usize>>) -> Vec<Range<usize>> {
    let mut out: Vec<Range<usize>> = Vec::new();
    for r in ranges {
        match out.last_mut() {
            Some(last) if r.start <= last.end => last.end = last.end.max(r.end),
            _ => out.push(r),
        }
    }
    out
}

pub fn spoken_ranges(text: &str, range: Range<usize>, hidden: impl Iterator<Item = Range<usize>>, label: &str) -> Option<String> {
    let hidden = merged(hidden.filter(|r| r.start < range.end && range.start < r.end));
    (!hidden.is_empty()).then(|| veil_text(text, range, &hidden, label))
}

pub fn spoken_rich(t: &RichText, range: Range<usize>, label: &str) -> Option<String> {
    let hidden = t.click_ranges.iter().zip(&t.click_targets).filter(|(_, target)| matches!(target, ClickTarget::Spoiler(_))).map(|(r, _)| r.clone());
    spoken_ranges(&t.text, range, hidden, label)
}

pub fn hidden_spoilers(blocks: &[RBlock]) -> HashSet<usize> {
    blocks
        .iter()
        .filter_map(RBlock::text)
        .flat_map(|t| &t.click_targets)
        .filter_map(|target| match target {
            ClickTarget::Spoiler(i) => Some(*i),
            _ => None,
        })
        .collect()
}

pub fn spoken_blocks(parsed: &[Block], hidden: &dyn Fn(usize) -> bool, label: &str) -> String {
    let parts: Vec<String> = parsed
        .iter()
        .map(|b| match b {
            Block::Code { code, .. } => code.clone(),
            b => b.inline().map_or_else(String::new, |i| {
                let ranges = merged(i.spans.iter().filter(|s| s.spoiler.is_some_and(hidden)).map(|s| s.range.clone()));
                veil_text(&i.text, 0..i.text.len(), &ranges, label)
            }),
        })
        .collect();
    parts.join(" ").replace('\n', " ")
}

pub fn spoken_source(src: &str, label: &str) -> SharedString {
    if !src.contains("||") || phoenix_base::prefs::spoilers_always() {
        return src.to_owned().into();
    }
    spoken_blocks(&phoenix_text::markdown::parse(src, &NoResolve), &|_| true, label).into()
}

impl IntoElement for Scoped {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}

impl Element for Scoped {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        self.id.clone()
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn a11y_role(&self) -> Option<Role> {
        self.node.as_ref().map(|n| match n {
            Cover::Hidden => Role::Group,
            Cover::Spoken(_) => Role::Label,
        })
    }

    fn write_a11y_info(&self, node: &mut accesskit::Node) {
        match &self.node {
            Some(Cover::Hidden) => node.set_hidden(),
            Some(Cover::Spoken(s)) => node.set_value(s.clone()),
            None => {}
        }
    }

    fn request_layout(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, window: &mut Window, cx: &mut App) -> (LayoutId, ()) {
        (self.child.request_layout(window, cx), ())
    }

    fn prepaint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, _: Bounds<Pixels>, _: &mut (), window: &mut Window, cx: &mut App) {
        self.child.prepaint(window, cx);
    }

    fn paint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, _: Bounds<Pixels>, _: &mut (), _: &mut (), window: &mut Window, cx: &mut App) {
        self.child.paint(window, cx);
    }
}

#[derive(Default)]
struct Announcements {
    seq: u64,
    polite: Option<(u64, SharedString)>,
    assertive: Option<(u64, SharedString)>,
}

pub fn announce(text: impl Into<SharedString>, assertive: bool) {
    let text = text.into();
    if text.is_empty() {
        return;
    }
    ANNOUNCE.with(|a| {
        let mut a = a.borrow_mut();
        a.seq += 1;
        let entry = Some((a.seq, text));
        if assertive {
            a.assertive = entry;
        } else {
            a.polite = entry;
        }
    });
}

pub fn announce_changed(key: &'static str, text: Option<&str>) {
    if !on() {
        return;
    }
    let changed = SPOKEN.with(|s| {
        let mut s = s.borrow_mut();
        match text {
            Some(t) => s.insert(key, t.to_owned()).as_deref() != Some(t),
            None => {
                s.remove(key);
                false
            }
        }
    });
    if changed && let Some(t) = text {
        announce(t.to_owned(), true);
    }
}

pub fn announced() -> (Option<SharedString>, Option<SharedString>) {
    ANNOUNCE.with(|a| {
        let a = a.borrow();
        (a.polite.as_ref().map(|p| p.1.clone()), a.assertive.as_ref().map(|p| p.1.clone()))
    })
}

fn announcement(seq: u64, text: SharedString) -> gpui::Stateful<gpui::Div> {
    div().id(("announcement", seq as usize)).role(Role::Label).aria_value(text)
}

fn region(id: &'static str, entry: Option<(u64, SharedString)>, how: accesskit::Live) -> AnyElement {
    let el = div().id(id).absolute().size(px(0.)).overflow_hidden().role(Role::Log);
    let el = match entry {
        Some((seq, t)) => el.child(announcement(seq, t)),
        None => el,
    };
    live(el, how).into_any_element()
}

pub fn announcer() -> impl IntoElement {
    let (polite, assertive) = ANNOUNCE.with(|a| {
        let a = a.borrow();
        (a.polite.clone(), a.assertive.clone())
    });
    div()
        .absolute()
        .size(px(0.))
        .child(region("a11y-assertive", assertive, accesskit::Live::Assertive))
        .child(region("a11y-polite", polite, accesskit::Live::Polite))
}

fn plural(one: &'static str, other: &'static str, n: u32) -> &'static str {
    if n == 1 { one } else { other }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Text,
    Announcement,
    Forum,
    Voice,
    Stage,
    Thread,
    Dm,
    GroupDm,
}

impl Kind {
    pub fn of(kind: ChannelKind, dm: bool, group: bool) -> Self {
        match kind {
            _ if dm && group => Self::GroupDm,
            _ if dm => Self::Dm,
            ChannelKind::Voice => Self::Voice,
            ChannelKind::Stage => Self::Stage,
            ChannelKind::Announcement => Self::Announcement,
            ChannelKind::Forum => Self::Forum,
            ChannelKind::Text | ChannelKind::Category => Self::Text,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct ChannelInfo {
    pub unread: bool,
    pub mentions: u32,
    pub locked: bool,
    pub nsfw: bool,
    pub voice_users: Vec<SharedString>,
    pub members: u32,
    pub user_limit: Option<u32>,
    pub call_secs: Option<i64>,
    pub activities: Vec<SharedString>,
}

fn triple(base: &str, mentions: u32, unread: bool, name: &str) -> String {
    let key = if mentions > 0 {
        format!("a11y.ch_{base}_mentions_{}", if mentions == 1 { "one" } else { "other" })
    } else if unread {
        format!("a11y.ch_{base}_unread")
    } else {
        format!("a11y.ch_{base}")
    };
    phoenix_i18n::t(&key, &[("name", name), ("n", &mentions.to_string())]).to_string()
}

pub fn channel(kind: Kind, name: &str, info: &ChannelInfo) -> SharedString {
    let (m, u) = (info.mentions, info.unread);
    let head = match kind {
        Kind::Text => triple("text", m, u, name),
        Kind::Announcement => triple("announcement", m, u, name),
        Kind::Forum => triple("forum", m, u, name),
        Kind::Thread => triple("thread", m, u, name),
        Kind::Dm => triple("dm", m, u, name),
        Kind::GroupDm => {
            let n = info.members.max(1);
            let members = phoenix_i18n::t!(plural("a11y.members_one", "a11y.members_other", n), n = n);
            format!("{}, {members}", triple("group", m, u, name))
        }
        Kind::Stage => phoenix_i18n::t!("a11y.ch_stage", name = name).to_string(),
        Kind::Voice => {
            let mut l = vec![phoenix_i18n::t!("a11y.ch_voice", name = name).to_string()];
            if m > 0 {
                l.push(phoenix_i18n::t!(plural("a11y.mentions_one", "a11y.mentions_other", m), n = m).to_string());
            }
            if u {
                l.push(phoenix_i18n::t!("a11y.unread").to_string());
            }
            if !info.voice_users.is_empty() {
                l.push(info.voice_users.iter().take(3).map(|s| &**s).collect::<Vec<&str>>().join(", "));
                let more = info.voice_users.len().saturating_sub(3) as u32;
                if more > 0 {
                    l.push(phoenix_i18n::t!(plural("a11y.voice_overflow_one", "a11y.voice_overflow_other", more), n = more).to_string());
                }
                if let Some(limit) = info.user_limit.filter(|l| *l > 0) {
                    l.push(phoenix_i18n::t!("a11y.voice_limit", n = info.voice_users.len(), limit = limit).to_string());
                }
            }
            if let Some(secs) = info.call_secs {
                l.push(phoenix_i18n::t!("a11y.call_duration", duration = duration(secs)).to_string());
            }
            if !info.activities.is_empty() {
                let names: Vec<&str> = info.activities.iter().map(|s| &**s).collect();
                l.push(phoenix_i18n::t!("a11y.voice_activities", names = names.join(", ")).to_string());
            }
            l.join(", ")
        }
    };
    let mut parts = vec![head];
    if info.nsfw {
        parts.push(phoenix_i18n::t!("a11y.nsfw").to_string());
    }
    if info.locked {
        parts.push(phoenix_i18n::t!("a11y.locked").to_string());
    }
    parts.join(", ").into()
}

pub struct MessageParts<'a> {
    pub author: &'a str,
    pub replied_author: Option<&'a str>,
    pub content: &'a str,
    pub edited: bool,
    pub accessories: &'a [SharedString],
    pub time: &'a str,
}

pub fn message(p: &MessageParts) -> SharedString {
    let head = match p.replied_author {
        Some(r) => phoenix_i18n::t!("a11y.replying", author = p.author, replied = r).to_string(),
        None => p.author.to_string(),
    };
    let mut out = format!("{head} ,");
    let content = p.content.trim();
    if !content.is_empty() || p.edited {
        out.push(' ');
        out.push_str(content);
        if p.edited {
            if !content.is_empty() {
                out.push(' ');
            }
            out.push('(');
            out.push_str(&phoenix_i18n::t!("a11y.edited"));
            out.push(')');
        }
    }
    let acc: Vec<&str> = p.accessories.iter().map(|s| &**s).filter(|s| !s.is_empty()).collect();
    if !acc.is_empty() {
        out.push(' ');
        out.push_str(&acc.join(" "));
    }
    if !p.time.is_empty() {
        out.push_str(" , ");
        out.push_str(p.time);
    }
    out.into()
}

pub fn emoji_name(token: &str) -> String {
    let name = phoenix_text::emoji_table::reaction_name(token);
    let name = match phoenix_text::emoji_table::index_of(&name) {
        Some(ix) => phoenix_text::emoji_table::shortcode(ix).to_string(),
        None => name,
    };
    name.replace('_', " ")
}

pub fn reaction(token: &str, count: u32, me: bool) -> SharedString {
    let name = emoji_name(token);
    let key = match (me, count == 1) {
        (false, true) => "a11y.reaction_one",
        (false, false) => "a11y.reaction_other",
        (true, true) => "a11y.reaction_me_one",
        (true, false) => "a11y.reaction_me_other",
    };
    phoenix_i18n::t!(key, name = name, n = count)
}

pub fn super_reaction(token: &str, count: u32, me: bool) -> SharedString {
    let name = emoji_name(token);
    let key = match (me, count == 1) {
        (false, true) => "a11y.super_reaction_one",
        (false, false) => "a11y.super_reaction_other",
        (true, true) => "a11y.super_reaction_me_one",
        (true, false) => "a11y.super_reaction_me_other",
    };
    phoenix_i18n::t!(key, name = name, n = count)
}

pub fn duration(secs: i64) -> String {
    let s = secs.max(0) as u32;
    let (h, m, sec) = (s / 3600, s / 60 % 60, s % 60);
    let mut parts = Vec::new();
    if h > 0 {
        parts.push(phoenix_i18n::t!(plural("a11y.hours_one", "a11y.hours_other", h), n = h).to_string());
    }
    parts.push(phoenix_i18n::t!(plural("a11y.minutes_one", "a11y.minutes_other", m), n = m).to_string());
    parts.push(phoenix_i18n::t!(plural("a11y.seconds_one", "a11y.seconds_other", sec), n = sec).to_string());
    parts.join(", ")
}

pub fn member(name: &str, status: &str, activity: Option<&str>) -> SharedString {
    match activity.filter(|a| !a.is_empty()) {
        Some(a) => format!("{name}, {status}, {a}").into(),
        None => format!("{name}, {status}").into(),
    }
}

pub fn member_group(name: &str, count: u32) -> SharedString {
    phoenix_i18n::t!(plural("a11y.member_group_one", "a11y.member_group_other", count), name = name, n = count)
}

pub fn attachment(a: &phoenix_model::Attachment) -> SharedString {
    if a.is_image { phoenix_i18n::t!("a11y.image") } else { a.filename.clone() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_announcement_gets_a_new_node_so_repeats_are_read_again() {
        announce("a", false);
        let first = ANNOUNCE.with(|a| a.borrow().polite.clone().unwrap().0);
        announce("a", false);
        let second = ANNOUNCE.with(|a| a.borrow().polite.clone().unwrap().0);
        assert_ne!(first, second);
        announce("b", true);
        announce("", true);
        assert_eq!(announced(), (Some("a".into()), Some("b".into())));
    }

    fn node_of(element: impl IntoElement) -> accesskit::Node {
        let element = element.into_element();
        let mut node = accesskit::Node::new(element.a11y_role().unwrap_or(Role::Unknown));
        element.write_a11y_info(&mut node);
        node
    }

    #[test]
    fn picker_names_are_not_built_while_accessibility_is_off() {
        assert!(!on());
        let _ = named(div().id("a"), Role::Button, || unreachable!());
        let _ = option(div().id("b"), true, || unreachable!());
        let _ = expander(div().id("c"), true, || unreachable!());
        assert_eq!(node_of(pressed(div().id("d"))).role(), Role::Unknown);
    }

    #[test]
    fn live_regions_reach_accesskit() {
        let node = node_of(live(div().id("x").role(Role::Log).aria_label("message deleted"), accesskit::Live::Polite));
        assert_eq!(node.role(), Role::Log);
        assert_eq!(node.live(), Some(accesskit::Live::Polite));
        assert_eq!(node.label(), Some("message deleted"));
    }

    #[test]
    fn announcements_are_named_for_at_spi() {
        let node = node_of(announcement(1, "message deleted".into()));
        assert_eq!(node.role(), Role::Label);
        assert_eq!(node.value(), Some("message deleted"));
        assert_eq!(node.label().unwrap_or_default(), "");
    }

    #[test]
    fn channel_labels_match_the_sidebar_links() {
        let plain = ChannelInfo::default();
        assert_eq!(&*channel(Kind::Text, "general", &plain), "general (text channel)");
        let unread = ChannelInfo { unread: true, ..Default::default() };
        assert_eq!(&*channel(Kind::Text, "general", &unread), "unread, general (text channel)");
        let pinged = ChannelInfo { unread: true, mentions: 2, ..Default::default() };
        assert_eq!(&*channel(Kind::Announcement, "news", &pinged), "2 mentions, news (announcement channel)");
        let locked = ChannelInfo { unread: true, locked: true, nsfw: true, ..Default::default() };
        assert_eq!(&*channel(Kind::Text, "x", &locked), "unread, x (text channel), age-restricted, Private Channel (locked)");
        let call = ChannelInfo {
            voice_users: ["a", "b", "c", "d", "e"].iter().map(|s| SharedString::from(*s)).collect(),
            ..Default::default()
        };
        assert_eq!(&*channel(Kind::Voice, "vc", &call), "vc (voice channel), a, b, c, and 2 others");
        let group = ChannelInfo { members: 3, ..Default::default() };
        assert_eq!(&*channel(Kind::GroupDm, "pals", &group), "pals (group message), 3 Members");
        assert_eq!(&*channel(Kind::Dm, "bob", &ChannelInfo { mentions: 1, ..Default::default() }), "1 mention, bob (direct message)");
                assert_eq!(Kind::of(ChannelKind::Text, true, true), Kind::GroupDm);
        assert_eq!(Kind::of(ChannelKind::Voice, false, false), Kind::Voice);
    }

    #[test]
    fn voice_labels_add_the_limit_duration_and_activities() {
        let info = ChannelInfo {
            voice_users: ["a", "b"].iter().map(|s| SharedString::from(*s)).collect(),
            user_limit: Some(5),
            call_secs: Some(34 * 3600 + 6 * 60 + 40),
            activities: vec!["Chess".into(), "Poker".into()],
            ..Default::default()
        };
        assert_eq!(
            &*channel(Kind::Voice, "vc", &info),
            "vc (voice channel), a, b, 2 of 5 users, call duration 34 hours, 6 minutes, 40 seconds, Active activities in this channel: Chess, Poker"
        );
        assert_eq!(duration(61), "1 minute, 1 second");
    }

    #[test]
    fn members_and_super_reactions_are_named() {
        assert_eq!(&*member("Nelly", "Online", Some("Playing Triforce")), "Nelly, Online, Playing Triforce");
        assert_eq!(&*member("Nelly", "Idle", None), "Nelly, Idle");
        assert_eq!(&*member_group("Admins", 12), "Admins, 12 members");
        assert_eq!(&*super_reaction("🔥", 1, false), "fire, 1 super reaction, press to super react");
        assert_eq!(&*super_reaction("🔥", 2, true), "fire, 2 super reactions, press to remove your super reaction");
    }

    #[test]
    fn message_labels_read_author_content_then_time() {
        let none: [SharedString; 0] = [];
        let p = MessageParts { author: "Yohan", replied_author: None, content: "salut", edited: false, accessories: &none, time: "14:03" };
        assert_eq!(&*message(&p), "Yohan , salut , 14:03");
        let acc = [SharedString::from("Image")];
        let p = MessageParts { author: "Yohan", replied_author: Some("Bob"), content: "", edited: false, accessories: &acc, time: "Today at 14:03" };
        assert_eq!(&*message(&p), "Yohan replying to Bob , Image , Today at 14:03");
        let p = MessageParts { author: "A", replied_author: None, content: "fixed", edited: true, accessories: &none, time: "" };
        assert_eq!(&*message(&p), "A , fixed (edited)");
    }

    #[test]
    fn reaction_buttons_name_the_emoji_and_count() {
        assert_eq!(&*reaction("❤️", 10, false), "heart, 10 reactions, press to react");
        assert_eq!(&*reaction("<:uwu_thumb_up:123>", 1, true), "uwu thumb up, 1 reaction, press to remove your reaction");
    }

    fn parsed(src: &str) -> Vec<Block> {
        phoenix_text::markdown::parse(src, &NoResolve)
    }

    #[test]
    fn hidden_spoilers_are_not_read_out() {
        let blocks = parsed("before ||se**cr**et|| after ||shown||");
        assert_eq!(spoken_blocks(&blocks, &|i| i == 0, "Spoiler"), "before Spoiler after shown");
        assert_eq!(spoken_source("a ||b|| c", "Spoiler").as_ref(), "a Spoiler c");
        assert_eq!(spoken_source("plain **bold**", "Spoiler").as_ref(), "plain **bold**");
    }

    #[test]
    fn a_split_spoiler_is_named_once() {
        let t = RichText {
            text: "x secret words".into(),
            runs: vec![],
            click_ranges: std::iter::once(2..14).collect(),
            click_targets: vec![ClickTarget::Spoiler(0)],
            emoji: vec![],
        };
        assert_eq!(spoken_rich(&t, 0..14, "Spoiler").as_deref(), Some("x Spoiler"));
        assert_eq!(spoken_rich(&t, 2..9, "Spoiler").as_deref(), Some("Spoiler"));
        assert_eq!(spoken_rich(&t, 9..14, "Spoiler").as_deref(), Some(""));
        assert_eq!(spoken_rich(&t, 0..1, "Spoiler"), None);
    }
}

