pub mod access;
pub mod audit;
mod engagement;
mod expression;
pub mod kit;
pub mod people;
mod profile;
pub mod hooks;
pub use crate::role_links;
pub mod roles;

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use gpui::{AnyElement, Context, Entity, IntoElement, ParentElement, SharedString, Styled, Window, div, prelude::*};
use gpui_component::input::{InputState, TextareaState};
use phoenix_api::rest::guild_manage::AdminCall;
use serde_json::Value;

use crate::settings_layout::{self, SideItem};
use phoenix_model::Id;
use crate::host::sf;
use crate::host::ModalsHost;
use phoenix_backend::backend::Backend as _;
pub use phoenix_backend::types::server_settings::{ExprOp};

pub const SECTIONS: [&str; 22] = [
    "menu.gs.profile",
    "menu.gs.tag",
    "menu.gs.engagement",
    "menu.gs.boost_perks",
    "menu.gs.emoji",
    "menu.gs.stickers",
    "menu.gs.soundboard",
    "menu.gs.members",
    "menu.gs.roles",
    "menu.gs.invites",
    "menu.gs.access",
    "menu.gs.integrations",
    "menu.gs.app_directory",
    "menu.gs.safety",
    "menu.gs.audit_log",
    "menu.gs.bans",
    "menu.gs.community",
    "menu.gs.onboarding",
    "menu.gs.analytics",
    "menu.gs.discovery",
    "menu.gs.templates",
    "menu.gs.delete",
];

const GROUPS: [(Option<&str>, &[&str]); 7] = [
    (None, &["menu.gs.profile", "menu.gs.tag", "menu.gs.engagement", "menu.gs.boost_perks"]),
    (Some("gs.group.expression"), &["menu.gs.emoji", "menu.gs.stickers", "menu.gs.soundboard"]),
    (Some("gs.group.people"), &["menu.gs.members", "menu.gs.roles", "menu.gs.invites", "menu.gs.access"]),
    (Some("gs.group.apps"), &["menu.gs.integrations", "menu.gs.app_directory"]),
    (Some("gs.group.moderation"), &["menu.gs.safety", "menu.gs.audit_log", "menu.gs.bans"]),
    (Some(""), &["menu.gs.community", "menu.gs.onboarding", "menu.gs.analytics", "menu.gs.discovery"]),
    (Some(""), &["menu.gs.templates"]),
];

pub const KICK_MEMBERS: u64 = 1 << 1;
pub const BAN_MEMBERS: u64 = 1 << 2;
pub const VIEW_AUDIT_LOG: u64 = 1 << 7;
pub const MANAGE_GUILD_EXPRESSIONS: u64 = 1 << 30;
pub const CREATE_GUILD_EXPRESSIONS: u64 = 1 << 43;

pub fn section_index(key: &str) -> usize {
    SECTIONS.iter().position(|k| *k == key).unwrap_or(0)
}

pub fn section_icon(key: &str) -> Option<&'static str> {
    Some(match key {
        "menu.gs.profile" => "user",
        "menu.gs.tag" => "tag",
        "menu.gs.engagement" => "friends",
        "menu.gs.boost_perks" => "boost",
        "menu.gs.emoji" => "emoji",
        "menu.gs.stickers" => "sticker",
        "menu.gs.soundboard" => "voice/soundboard",
        "menu.gs.members" => "members",
        "menu.gs.roles" => "server/badge",
        "menu.gs.invites" => "invite",
        "menu.gs.access" => "server/envelope",
        "menu.gs.integrations" => "settings/puzzle",
        "menu.gs.app_directory" => "apps",
        "menu.gs.safety" => "shield-lock",
        "menu.gs.audit_log" => "server/clipboard",
        "menu.gs.bans" => "deny",
        "menu.gs.community" => "server/server",
        "menu.gs.onboarding" => "server/list-numbered",
        "menu.gs.analytics" => "picker/trending",
        "menu.gs.discovery" => "server/grid-horizontal",
        "menu.gs.templates" => "server/server-grid",
        "menu.gs.delete" => "chat/trash",
        _ => return None,
    })
}

pub fn section_label(key: &str) -> SharedString {
    match key {
        "menu.gs.roles" => phoenix_i18n::t!("gs.roles_short"),
        k => phoenix_i18n::t!(k),
    }
}

pub fn visible_for(perms: u64, owner: bool, community: bool, key: &str) -> bool {
    use phoenix_backend::perms::{ADMINISTRATOR, MANAGE_GUILD, MANAGE_ROLES, MODERATE_MEMBERS};
    if !SECTIONS.contains(&key) { return false; }
    if key == "menu.gs.delete" { return owner; }
    if owner || perms & ADMINISTRATOR != 0 {
        return community || !matches!(key, "menu.gs.onboarding" | "menu.gs.analytics" | "menu.gs.discovery");
    }
    let has = |b: u64| perms & b != 0;
    match key {
        "menu.gs.emoji" | "menu.gs.stickers" | "menu.gs.soundboard" => has(MANAGE_GUILD_EXPRESSIONS | CREATE_GUILD_EXPRESSIONS),
        "menu.gs.members" => has(MANAGE_GUILD | KICK_MEMBERS | BAN_MEMBERS | MODERATE_MEMBERS | MANAGE_ROLES),
        "menu.gs.roles" => has(MANAGE_ROLES),
        "menu.gs.audit_log" => has(VIEW_AUDIT_LOG),
        "menu.gs.bans" => has(BAN_MEMBERS),
        "menu.gs.onboarding" | "menu.gs.analytics" | "menu.gs.discovery" => community && has(MANAGE_GUILD),
        _ => has(MANAGE_GUILD),
    }
}

pub fn visible<H: ModalsHost>(app: &H, guild: Id, key: &str) -> bool {
    let Some(g) = app.guilds().iter().find(|g| g.id == guild) else { return false };
    visible_for(app.backend().guild_permissions(guild), g.owner == Some(app.me().id), g.community, key)
}

pub fn available_section<H: ModalsHost>(app: &H, guild: Id, preferred: usize) -> Option<usize> {
    if SECTIONS.get(preferred).is_some_and(|key| visible(app, guild, key)) {
        Some(preferred)
    } else {
        SECTIONS.iter().position(|key| visible(app, guild, key))
    }
}

pub fn side_items<H: ModalsHost>(app: &H, guild: Id) -> Vec<SideItem> {
    let name = app.guilds().iter().find(|g| g.id == guild).map(|g| g.name.clone()).unwrap_or_default();
    let mut out = Vec::new();
    for (header, keys) in GROUPS {
        let shown: Vec<&str> = keys.iter().copied().filter(|k| visible(app, guild, k)).collect();
        if shown.is_empty() {
            continue;
        }
        if !out.is_empty() {
            out.push(SideItem::Separator);
        }
        match header {
            None => out.push(SideItem::Header(name.clone())),
            Some("") => {}
            Some(h) => out.push(SideItem::Header(phoenix_i18n::t!(h))),
        }
        for k in shown {
            out.push(SideItem::Item {
                label: section_label(k),
                index: section_index(k),
                danger: false,
                icon: section_icon(k),
                external: matches!(k, "menu.gs.members" | "menu.gs.app_directory"),
            });
        }
    }
    if visible(app, guild, "menu.gs.delete") {
        out.push(SideItem::Separator);
        out.push(SideItem::Item { label: phoenix_i18n::t!("menu.gs.delete"), index: section_index("menu.gs.delete"), danger: true, icon: section_icon("menu.gs.delete"), external: false });
    }
    out
}

#[derive(Default)]
pub struct Edits {
    pub flags: Option<u64>,
    pub notify: Option<u8>,
    pub afk_channel: Option<Option<u64>>,
    pub afk_timeout: Option<u32>,
    pub system_channel: Option<Option<u64>>,
    pub widget_enabled: Option<bool>,
    pub widget_channel: Option<Option<u64>>,
    pub banner_preset: Option<usize>,
}

pub struct State {
    pub guild: Id,
    pub section: usize,
    pub data: HashMap<&'static str, Value>,
    pub pending: HashSet<&'static str>,
    pub inputs: HashMap<&'static str, Entity<InputState>>,
    pub areas: HashMap<&'static str, Entity<TextareaState>>,
    pub open_select: Option<&'static str>,
    pub expanded: HashSet<String>,
    pub edits: Edits,
    pub role: Option<roles::Editor>,
    pub role_drafts: Vec<roles::Editor>,
    pub drag: Option<roles::Drag>,
    pub role_order: Option<Vec<u64>>,
    pub member_sort: people::Sort,
    pub audit_user: Option<u64>,
    pub audit_action: Option<u32>,
    pub menu: Option<String>,
    pub uploads: HashMap<&'static str, std::path::PathBuf>,
    pub ban_page: usize,
    pub access: access::Pending,
    pub prune: Option<people::Prune>,
    pub role_add: Option<crate::channel_perms::AddMembers>,
    pub role_remove: Option<u64>,
    pub ban_open: Option<u64>,
    pub security: Option<crate::privacy::Security>,
    pub confirm: Option<Confirm>,
    pub pending_role: Option<u64>,
    pub msearch_q: String,
    pub audit_loading: bool,
    pub mfilters: people::Filters,
    pub msearch_tries: u8,
    pub msearch_wait: bool,
    pub emoji_names: HashMap<u64, (String, Entity<InputState>)>,
    pub subs: Vec<gpui::Subscription>,
    pub saving: usize,
    pub save_error: Option<SharedString>,
    pub save_replies: Vec<SaveReply>,
}

pub enum SaveReply {
    Role(Value),
    Order(Value),
}

#[derive(Clone, Debug)]
pub struct Confirm {
    pub title: SharedString,
    pub body: SharedString,
    pub bold: Option<std::ops::Range<usize>>,
    pub confirm: SharedString,
    pub danger: bool,
    pub write: phoenix_backend::guard::GuardedWrite,
}

pub fn ask(c: Confirm) {
    with_state(|s| s.confirm = Some(c));
}

fn confirm_modal<H: ModalsHost>(c: &Confirm, cx: &mut Context<H>) -> AnyElement {
    let styled = gpui::StyledText::new(c.body.clone()).with_highlights(
        c.bold.clone().map(|r| (r, gpui::HighlightStyle { font_weight: Some(gpui::FontWeight::SEMIBOLD), ..Default::default() })),
    );
    let close: phoenix_ui_kit::modal::Action = Rc::new(|w, _| {
        with_state(|s| s.confirm = None);
        w.refresh();
    });
    let e = cx.entity();
    let write = c.write.clone();
    let ok: phoenix_ui_kit::modal::Action = Rc::new(move |w, cx| {
        with_state(|s| s.confirm = None);
        let w2 = write.clone();
        e.update(cx, |a, cx| a.blocked_write(w2, cx));
        w.refresh();
    });
    phoenix_ui_kit::modal::confirm(phoenix_ui_kit::modal::Confirm {
        title: c.title.clone(),
        body: vec![styled.into_any_element()],
        confirm_label: c.confirm.clone(),
        danger: c.danger,
        on_confirm: ok,
        on_cancel: close,
    })
}

impl State {
    pub fn new(guild: Id, section: usize) -> Self {
        Self {
            guild,
            section: section.min(SECTIONS.len() - 1),
            data: HashMap::new(),
            pending: HashSet::new(),
            inputs: HashMap::new(),
            areas: HashMap::new(),
            open_select: None,
            expanded: HashSet::new(),
            edits: Edits::default(),
            role: None,
            role_drafts: Vec::new(),
            drag: None,
            role_order: None,
            member_sort: people::Sort::default(),
            audit_user: None,
            audit_action: None,
            menu: None,
            uploads: HashMap::new(),
            ban_page: 0,
            access: access::Pending::default(),
            prune: None,
            role_add: None,
            role_remove: None,
            ban_open: None,
            security: None,
            confirm: None,
            pending_role: None,
            msearch_q: String::new(),
            audit_loading: false,
            mfilters: people::Filters::default(),
            msearch_tries: 0,
            msearch_wait: false,
            emoji_names: HashMap::new(),
            subs: Vec::new(),
            saving: 0,
            save_error: None,
            save_replies: Vec::new(),
        }
    }

    pub fn key(&self) -> &'static str {
        SECTIONS[self.section]
    }

    pub fn get(&self, k: &str) -> Option<&Value> {
        self.data.get(k)
    }

    pub fn list(&self, k: &str) -> &[Value] {
        self.data.get(k).and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[])
    }

    pub fn guild_json(&self) -> &Value {
        static NULL: Value = Value::Null;
        self.data.get("guild").unwrap_or(&NULL)
    }

    pub fn dirty(&self, cx: &gpui::App) -> bool {
        self.edits.banner_preset.is_some() || self.uploads.contains_key("icon") || self.uploads.contains_key("banner") || !pending_writes(self, cx).is_empty() || access::is_dirty(self)
    }
}

pub fn live_ban(guild: Id, user: Value, add: bool) -> bool {
    with_state(|s| s.guild == guild && apply_ban(&mut s.data, user, add)).unwrap_or(false)
}

fn expr_id(key: &str) -> &'static str {
    if key == "sounds" { "sound_id" } else { "id" }
}

fn fill_missing(into: &mut Value, from: &Value) {
    let (Some(dst), Some(src)) = (into.as_object_mut(), from.as_object()) else { return };
    for (k, v) in src {
        if dst.get(k).is_none_or(Value::is_null) {
            dst.insert(k.clone(), v.clone());
        }
    }
}

pub fn apply_expr(data: &mut HashMap<&'static str, Value>, key: &str, op: ExprOp) -> bool {
    let idk = expr_id(key);
    let Some(slot) = data.get_mut(key) else { return false };
    let Some(list) = (if key == "sounds" { slot.get_mut("items") } else { Some(slot) }).and_then(Value::as_array_mut) else { return false };
    match op {
        ExprOp::Replace(new) => {
            let merged = new
                .into_iter()
                .map(|mut v| {
                    if let Some(old) = list.iter().find(|o| kit::n(o, idk) == kit::n(&v, idk)) {
                        fill_missing(&mut v, old);
                    }
                    v
                })
                .collect();
            *list = merged;
            true
        }
        ExprOp::Upsert(mut v) => {
            let id = kit::n(&v, idk);
            match list.iter_mut().find(|o| kit::n(o, idk) == id) {
                Some(old) => {
                    fill_missing(&mut v, old);
                    *old = v;
                }
                None => list.push(v),
            }
            true
        }
        ExprOp::Remove(id) => {
            let before = list.len();
            list.retain(|o| kit::n(o, idk) != id);
            list.len() != before
        }
    }
}

pub fn live_expr(guild: Id, key: &str, op: ExprOp) -> bool {
    with_state(|s| s.guild == guild && apply_expr(&mut s.data, key, op)).unwrap_or(false)
}

pub fn apply_ban(data: &mut HashMap<&'static str, Value>, user: Value, add: bool) -> bool {
    let Some(Value::Array(list)) = data.get_mut("bans") else { return false };
    let id = kit::n(&user, "id");
    let at = list.iter().position(|b| b.get("user").map(|u| kit::n(u, "id")) == Some(id));
    match (add, at) {
        (true, None) => {
            list.push(serde_json::json!({ "user": user, "reason": null }));
            true
        }
        (false, Some(i)) => {
            list.remove(i);
            true
        }
        _ => false,
    }
}

pub fn with_state<R>(f: impl FnOnce(&mut State) -> R) -> Option<R> {
    crate::slot::with(f)
}

pub fn needs(key: &str) -> &'static [&'static str] {
    match key {
        "menu.gs.profile" => &["guild", "profile", "games"],
        "menu.gs.engagement" => &["guild", "widget"],
        "menu.gs.emoji" => &["guild", "emojis"],
        "menu.gs.stickers" => &["guild", "stickers"],
        "menu.gs.soundboard" => &["guild", "sounds"],
        "menu.gs.members" => &["guild", "roles", "msearch"],
        "menu.gs.roles" => &["guild", "roles", "counts"],
        "menu.gs.invites" => &["invites"],
        "menu.gs.access" => &["guild", "verification", "profile"],
        "menu.gs.bans" => &["bans"],
        "menu.gs.audit_log" => &["audit"],
        _ => &["guild"],
    }
}

pub fn call_for(key: &str, guild: Id, s: &State) -> Option<AdminCall> {
    let g = sf(guild);
    Some(match key {
        "guild" => AdminCall::Guild { guild: g },
        "profile" => AdminCall::GuildProfile { guild: g },
        "games" => {
            let ids: Vec<phoenix_api::models::Snowflake> =
                s.get("profile")?.get("game_application_ids")?.as_array()?.iter().filter_map(|v| v.as_str()?.parse().ok()).map(phoenix_api::models::Snowflake).collect();
            if ids.is_empty() {
                return None;
            }
            AdminCall::Applications { ids }
        }
        "widget" => AdminCall::Widget { guild: g },
        "emojis" => AdminCall::Emojis { guild: g },
        "stickers" => AdminCall::Stickers { guild: g },
        "sounds" => AdminCall::Soundboard { guild: g },
        "roles" => AdminCall::Roles { guild: g },
        "counts" => AdminCall::RoleMemberCounts { guild: g },
        "invites" => AdminCall::GuildInvites { guild: g },
        "verification" => AdminCall::MemberVerification { guild: g },
        "requirements" => AdminCall::DiscoveryRequirements { guild: g },
        "disc_meta" => AdminCall::Server(phoenix_api::rest::guild_server::ServerCall::DiscoveryMetadata { guild: g }),
        "disc_cats" => AdminCall::Server(phoenix_api::rest::guild_server::ServerCall::DiscoveryCategories { locale: phoenix_i18n::locale().to_owned() }),
        "bans" => AdminCall::Bans { guild: g },
        "msearch" => AdminCall::MemberSafetySearch { guild: g, body: people::filtered_body(&s.msearch_q, s.member_sort, &s.mfilters, phoenix_backend::reminders::now_unix() * 1000) },
        "audit" => AdminCall::AuditLogFiltered {
            guild: g,
            user: s.audit_user.map(phoenix_api::models::Snowflake),
            action: s.audit_action,
            before: None,
            limit: 50,
        },
        _ => return None,
    })
}

pub fn load<H: ModalsHost>(a: &mut H, cx: &mut Context<H>) {
    let Some((guild, todo)) = with_state(|s| {
        if !visible(a, s.guild, s.key()) {
            return (s.guild, Vec::new());
        }
        let extra: &[&'static str] = if s.key() == "menu.gs.access" { access::extra_needs(s) } else { &[] };
        let keys: Vec<&'static str> = needs(s.key()).iter().chain(extra).copied().filter(|k| !s.data.contains_key(k) && !s.pending.contains(k)).collect();
        let mut out = Vec::new();
        for k in keys {
            if let Some(c) = call_for(k, s.guild, s) {
                s.pending.insert(k);
                out.push((k, c));
            }
        }
        (s.guild, out)
    }) else {
        return;
    };
    for (k, call) in todo {
        a.admin(call, cx, move |a, r, cx| {
            with_state(|s| {
                if s.guild == guild {
                    s.pending.remove(k);
                    s.data.insert(k, r.unwrap_or(Value::Null));
                }
            });
            if k == "roles"
                && let Some(role) = with_state(|s| s.pending_role.take()).flatten()
            {
                roles::open_role(role, a, cx);
            }
            load(a, cx);
            cx.notify();
        });
    }
}

pub fn reload<H: ModalsHost>(a: &mut H, key: &'static str, cx: &mut Context<H>) {
    with_state(|s| {
        s.data.remove(key);
    });
    load(a, cx);
}

pub fn opens_app_directory(i: usize) -> bool {
    SECTIONS.get(i) == Some(&"menu.gs.app_directory")
}

pub fn open_app_directory<H: ModalsHost>(cx: &mut Context<H>) {
    (hooks::get().close_modal)();
    (hooks::get().open_app_directory)();
    cx.notify();
}

pub fn preselect_access(sub: &str) {
    with_state(|s| access::preselect(s, sub));
}

pub fn pick<H: ModalsHost>(i: usize, a: &mut H, cx: &mut Context<H>) {
    if with_state(|s| SECTIONS.get(i).is_some_and(|key| visible(a, s.guild, key))) != Some(true) {
        return;
    }
    if opens_app_directory(i) {
        open_app_directory(cx);
        return;
    }
    with_state(|s| {
        s.section = i.min(SECTIONS.len() - 1);
        s.open_select = None;
        s.role = None;
        s.role_drafts.clear();
        s.menu = None;
        s.access = access::Pending::default();
    });
    load(a, cx);
}

fn mk<H: ModalsHost>(s: &mut State, key: &'static str, ph: SharedString, initial: String, window: &mut Window, cx: &mut Context<H>) {
    if s.inputs.contains_key(key) {
        return;
    }
    let i = cx.new(|cx| InputState::new(window, cx).placeholder(ph));
    if !initial.is_empty() {
        i.update(cx, |st, cx| st.set_value(initial, window, cx));
    }
    s.subs.push(cx.observe(&i, |_, _, cx| cx.notify()));
    s.inputs.insert(key, i);
}

pub fn prepare<H: ModalsHost>(s: &mut State, window: &mut Window, cx: &mut Context<H>) {
    match s.key() {
        "menu.gs.profile" if s.data.contains_key("guild") => {
            let name = kit::s(s.guild_json(), "name");
            mk(s, "name", SharedString::default(), name, window, cx);
            if !s.areas.contains_key("description") {
                let d = kit::s(s.guild_json(), "description");
                let a = cx.new(|cx| TextareaState::new(window, cx).auto_grow(3, 3).placeholder(phoenix_i18n::t!("gs.profile.description_ph")).default_value(d));
                s.areas.insert("description", a);
            }
            let traits = profile::traits(s);
            for (i, key) in profile::TRAIT_KEYS.iter().copied().enumerate() {
                let v = traits.get(i).map(|t| t.1.clone()).unwrap_or_default();
                mk(s, key, phoenix_i18n::t!("gs.profile.trait_ph"), v, window, cx);
            }
        }
        "menu.gs.roles" => mk(s, "role_search", phoenix_i18n::t!("gs.roles.search"), String::new(), window, cx),
        "menu.gs.members" => {
            mk(s, "member_search", phoenix_i18n::t!("gs.members.search"), String::new(), window, cx);
            let q = s.inputs.get("member_search").map(|i| i.read(cx).value().trim().to_string()).unwrap_or_default();
            if q != s.msearch_q {
                s.msearch_q = q;
                s.msearch_tries = 0;
                s.data.remove("msearch");
                let e = cx.entity();
                cx.defer(move |cx| e.update(cx, load));
            }
            if let Some(secs) = s.get("msearch").and_then(people::retry_after)
                && !s.msearch_wait
                && s.msearch_tries < 3
            {
                s.msearch_wait = true;
                s.msearch_tries += 1;
                let guild = s.guild;
                cx.spawn(async move |e, cx| {
                    cx.background_executor().timer(std::time::Duration::from_secs_f64(secs.clamp(0., 120.))).await;
                    let _ = e.update(cx, |a, cx| {
                        with_state(|s| {
                            if s.guild == guild {
                                s.msearch_wait = false;
                                s.data.remove("msearch");
                            }
                        });
                        load(a, cx);
                        cx.notify();
                    });
                })
                .detach();
            }
        }
        "menu.gs.bans" => mk(s, "ban_search", phoenix_i18n::t!("gs.bans.search"), String::new(), window, cx),
        "menu.gs.access" => access::prepare(s, window, cx),
        "menu.gs.emoji" => {
            let todo: Vec<(u64, String)> = s.list("emojis").iter().map(|e| (kit::n(e, "id"), kit::s(e, "name"))).filter(|(id, _)| !s.emoji_names.contains_key(id)).collect();
            for (id, name) in todo {
                let i = cx.new(|cx| InputState::new(window, cx));
                let v = name.clone();
                i.update(cx, |st, cx| st.set_value(v, window, cx));
                let guild = s.guild.0;
                s.subs.push(cx.subscribe_in(&i, window, move |a, inp, ev: &gpui_component::input::InputEvent, window, cx| {
                    use gpui_component::input::InputEvent;
                    if !matches!(ev, InputEvent::Blur | InputEvent::PressEnter { .. }) {
                        return;
                    }
                    let value = inp.read(cx).value().to_string();
                    let Some(old) = with_state(|s| s.emoji_names.get(&id).map(|e| e.0.clone())).flatten() else { return };
                    match expression::rename_for(guild, id, &old, &value) {
                        Some(call) => {
                            let new = value.trim().to_owned();
                            with_state(|s| {
                                if let Some(e) = s.emoji_names.get_mut(&id) {
                                    e.0 = new;
                                }
                            });
                            a.admin_toast(call, None, cx);
                        }
                        None if value.trim() != old => inp.update(cx, |st, cx| st.set_value(old, window, cx)),
                        None => {}
                    }
                }));
                s.emoji_names.insert(id, (name, i));
            }
        }
        _ => {}
    }
    if s.role.as_ref().is_some_and(|r| r.tab == roles::Tab::Members) {
        mk(s, "role_member_search", phoenix_i18n::t!("gs.role.add_search"), String::new(), window, cx);
    }
    if let Some(a) = s.role_add.as_mut()
        && a.search.is_none()
    {
        let q = cx.new(|cx| InputState::new(window, cx).placeholder(phoenix_i18n::t!("gs.role.add_search")));
        q.update(cx, |st, cx| st.focus(window, cx));
        s.subs.push(cx.observe(&q, |_, _, cx| cx.notify()));
        a.search = Some(q);
    }
    if s.role.as_ref().is_some_and(|r| r.tab == roles::Tab::Links) {
        roles::prepare_links(s, window, cx);
    }
    if let Some(r) = s.role.as_mut()
        && r.name.is_none()
    {
        let name = r.name0.clone();
        let i = cx.new(|cx| InputState::new(window, cx));
        i.update(cx, |st, cx| st.set_value(name, window, cx));
        r.name = Some(i);
        let q = cx.new(|cx| InputState::new(window, cx).placeholder(phoenix_i18n::t!("gs.role.perm_search")));
        s.subs.push(cx.observe(&q, |_, _, cx| cx.notify()));
        r.perm_search = Some(q);
    }
}

pub fn profile_upload_patch(icon: Option<String>, banner: Option<String>) -> Option<phoenix_api::rest::guild_server::ProfilePatch> {
    (icon.is_some() || banner.is_some()).then(|| phoenix_api::rest::guild_server::ProfilePatch { icon: icon.map(Some), custom_banner: banner.map(Some), ..Default::default() })
}

pub fn pick_upload<H: ModalsHost>(key: &'static str, exts: &'static [&'static str], cx: &mut Context<H>) {
    crate::file_pick::pick(exts, cx, move |a, path, cx| match key {
        "emoji" => {
            let guild = with_state(|s| s.guild);
            if let (Some(g), Some(image)) = (guild, crate::file_pick::data_uri(&path)) {
                a.admin(AdminCall::CreateEmoji { guild: sf(g), name: emoji_name_from_file(&path), image }, cx, move |a, r, cx| match r {
                    Ok(v) if v.is_object() => {
                        if live_expr(g, "emojis", ExprOp::Upsert(v)) {
                            cx.notify();
                        }
                    }
                    Ok(_) => reload(a, "emojis", cx),
                    Err(e) => a.parity_toast(e, cx),
                });
            }
        }
        _ => {
            with_state(|s| {
                s.uploads.insert(key, path);
            });
        }
    });
}

pub fn emoji_name_from_file(path: &std::path::Path) -> String {
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or_default();
    let mut name: String = stem.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' { c } else { '_' }).collect();
    name.truncate(32);
    while name.len() < 2 {
        name.push('_');
    }
    name
}

fn reset<H: ModalsHost>(a: &mut H, w: &mut Window, cx: &mut Context<H>) {
    with_state(|s| {
        s.uploads.clear();
        s.edits = Edits::default();
        s.role_order = None;
        if let Some(r) = s.role.as_mut() {
            r.reset();
        }
        s.role_drafts.clear();
        s.save_error = None;
        s.areas.clear();
        s.inputs.remove("name");
        if s.key() == "menu.gs.access" {
            access::reset(s);
        }
    });
    let _ = (a, w);
    cx.notify();
}

pub fn save<H: ModalsHost>(a: &mut H, _w: &mut Window, cx: &mut Context<H>) {
    if with_state(|s| visible(a, s.guild, s.key())) != Some(true) {
        return;
    }
    if with_state(|s| s.key() == "menu.gs.access").unwrap_or(false) {
        let writes = with_state(access::submit).flatten();
        for w in writes.into_iter().flatten() {
            a.blocked_write(w, cx);
        }
        cx.notify();
        return;
    }
    if with_state(|s| s.saving > 0).unwrap_or(true) {
        return;
    }
    let calls = with_state(|s| pending_writes(s, cx)).unwrap_or_default();
    if calls.is_empty() {
        with_state(|s| saved(s, cx));
        load(a, cx);
        cx.notify();
        return;
    }
    with_state(|s| {
        s.saving = calls.len();
        s.save_error = None;
        s.save_replies.clear();
    });
    for call in calls {
        let kind = match &call {
            AdminCall::EditRole { .. } => Some(SaveReply::Role as fn(Value) -> SaveReply),
            AdminCall::ReorderRoles { .. } => Some(SaveReply::Order as fn(Value) -> SaveReply),
            _ => None,
        };
        a.admin(call, cx, move |a, r, cx| {
            match with_state(|s| save_reply(s, r.map(|v| kind.map(|k| k(v))), cx)).flatten() {
                Some(true) => load(a, cx),
                Some(false) => {
                    phoenix_ui_kit::unsaved::block();
                }
                None => {}
            }
            cx.notify();
        });
    }
    cx.notify();
}

pub fn save_reply(s: &mut State, r: Result<Option<SaveReply>, String>, cx: &gpui::App) -> Option<bool> {
    s.saving = s.saving.saturating_sub(1);
    match r {
        Ok(Some(reply)) => s.save_replies.push(reply),
        Ok(None) => {}
        Err(e) => s.save_error = Some(e.into()),
    }
    if s.saving > 0 {
        return None;
    }
    if s.save_error.is_some() {
        s.save_replies.clear();
        return Some(false);
    }
    saved(s, cx);
    Some(true)
}

fn saved(s: &mut State, cx: &gpui::App) {
    if let Some(mut list) = s.data.remove("roles") {
        for e in s.role_drafts.iter().chain(s.role.as_ref()) {
            if let Some(r) = list.as_array_mut().and_then(|l| l.iter_mut().find(|r| kit::n(r, "id") == e.id)) {
                e.apply_to(r, cx);
            }
        }
        if let Some(order) = &s.role_order {
            roles::set_positions(&mut list, order);
        }
        for reply in std::mem::take(&mut s.save_replies) {
            match reply {
                SaveReply::Role(v) => roles::merge_role(&mut list, &v),
                SaveReply::Order(v) if v.is_array() => list = v,
                SaveReply::Order(_) => {}
            }
        }
        s.data.insert("roles", list);
    }
    s.save_replies.clear();
    s.save_error = None;
    s.uploads.clear();
    s.edits = Edits::default();
    s.role_order = None;
    if let Some(r) = s.role.as_mut() {
        r.commit(cx);
    }
    s.role_drafts.clear();
    s.data.remove("guild");
    s.data.remove("widget");
}

pub fn roles_changed<H: ModalsHost>(a: &mut H, guild: Id, cx: &mut Context<H>) {
    if with_state(|s| s.guild == guild && s.saving == 0 && s.data.contains_key("roles")) != Some(true) {
        return;
    }
    a.admin(AdminCall::Roles { guild: sf(guild) }, cx, move |_, r, cx| {
        if let Ok(v) = r {
            with_state(|s| {
                if s.guild == guild && s.saving == 0 {
                    roles::gateway_roles(s, v, cx);
                }
            });
        }
        cx.notify();
    });
}

pub fn drop_role_member(s: &mut State, role: u64, user: u64) {
    let Some(ids) = s.role.as_mut().filter(|e| e.id == role).and_then(|e| e.members.as_mut()) else { return };
    let Some(at) = ids.iter().position(|x| *x == user) else { return };
    ids.remove(at);
    shift_role_count(s, role, -1);
}

fn shift_role_count(s: &mut State, role: u64, delta: i64) {
    if delta != 0
        && let Some(counts) = s.data.get_mut("counts").and_then(Value::as_object_mut)
    {
        let total = counts.get(&role.to_string()).and_then(Value::as_i64).unwrap_or(0);
        counts.insert(role.to_string(), Value::from((total + delta).max(0)));
    }
}

pub fn sync_role_members(s: &mut State, before: &[phoenix_model::Member], members: &[phoenix_model::Member]) {
    let total = s.role.as_ref().and_then(|e| s.get("counts")?.get(e.id.to_string())?.as_u64());
    let Some(e) = s.role.as_mut() else { return };
    let role = e.id;
    let Some(ids) = e.members.as_mut() else { return };
    let complete = total.is_none_or(|t| t <= ids.len() as u64);
    let holds = |m: &phoenix_model::Member| m.roles.iter().any(|r| r.0 == role);
    let held: std::collections::HashMap<phoenix_model::Id, bool> = before.iter().map(|m| (m.user, holds(m))).collect();
    let mut delta = 0;
    for m in members {
        let has = holds(m);
        let was = held.get(&m.user).copied();
        match ids.iter().position(|x| *x == m.user.0) {
            Some(i) if !has => {
                ids.remove(i);
                delta -= 1;
            }
            None if has && (complete || was == Some(false)) => {
                ids.push(m.user.0);
                delta += 1;
            }
            None if !has && !complete && was == Some(true) => delta -= 1,
            _ => {}
        }
    }
    shift_role_count(s, role, delta);
}

pub fn members_changed<H: ModalsHost>(a: &H, guild: Id, before: &[phoenix_model::Member]) {
    let Some(members) = a.members(guild) else { return };
    with_state(|s| {
        if s.guild == guild {
            sync_role_members(s, before, members);
        }
    });
}

pub fn pending_writes(s: &State, cx: &gpui::App) -> Vec<AdminCall> {
    let mut out = Vec::new();
    let g = sf(s.guild);
    if let Some(e) = engagement::guild_edit(s, cx) {
        out.push(AdminCall::EditGuild { guild: g, edit: e });
    }
    if s.edits.widget_enabled.is_some() || s.edits.widget_channel.is_some() {
        let w = s.get("widget").cloned().unwrap_or(Value::Null);
        let enabled = s.edits.widget_enabled.unwrap_or_else(|| w.get("enabled").and_then(Value::as_bool).unwrap_or(false));
        let channel = s.edits.widget_channel.unwrap_or_else(|| kit::id_of(&w, "channel_id"));
        out.push(AdminCall::EditWidget { guild: g, enabled, channel: channel.map(phoenix_api::models::Snowflake) });
    }
    if let Some(patch) = profile_upload_patch(s.uploads.get("icon").and_then(|p| crate::file_pick::data_uri(p)), s.uploads.get("banner").and_then(|p| crate::file_pick::data_uri(p))) {
        out.push(AdminCall::Server(phoenix_api::rest::guild_server::ServerCall::SetProfile { guild: g, patch }));
    }
    if let Some(order) = &s.role_order {
        out.push(AdminCall::ReorderRoles { guild: g, order: roles::positions(order) });
    }
    for r in s.role_drafts.iter().chain(s.role.as_ref()) {
        if let Some(edit) = r.edit(cx) {
            out.push(AdminCall::EditRole { guild: g, role: phoenix_api::models::Snowflake(r.id), edit });
        }
        if let Some(w) = roles::links_write(s.guild.0, r) {
            out.push(w);
        }
    }
    out
}

fn page<H: ModalsHost>(app: &H, s: &State, cx: &mut Context<H>) -> (AnyElement, bool) {
    if s.role.is_some() {
        return (roles::editor(app, s, cx), true);
    }
    match s.key() {
        "menu.gs.profile" => (profile::render(app, s, cx), true),
        "menu.gs.engagement" => (engagement::render(app, s, cx), false),
        "menu.gs.emoji" => (expression::emoji(app, s, cx), false),
        "menu.gs.stickers" => (expression::stickers(app, s, cx), false),
        "menu.gs.soundboard" => (expression::soundboard(app, s, cx), false),
        "menu.gs.roles" => (roles::list(app, s, cx), false),
        "menu.gs.members" => (people::members(app, s, cx), false),
        "menu.gs.invites" => (people::invites(app, s, cx), false),
        "menu.gs.access" => (access::render(app, s, cx), false),
        "menu.gs.bans" => (people::bans(app, s, cx), false),
        "menu.gs.audit_log" => (audit::render(app, s, cx), false),
        k => (kit::page_head(section_label(k), None).into_any_element(), false),
    }
}

pub fn render<H: ModalsHost>(app: &H, s: &State, cx: &mut Context<H>) -> AnyElement {
    if !visible(app, s.guild, s.key()) {
        let guild = s.guild;
        let entity = cx.entity();
        cx.defer(move |cx| entity.update(cx, |app, cx| {
            let still_selected = with_state(|state| state.guild == guild && !visible(app, guild, state.key())) == Some(true);
            if still_selected {
                (hooks::get().close_modal)();
                if available_section(app, guild, 0).is_some() {
                    app.open_server_settings(guild, 0, cx);
                }
                cx.notify();
            }
        }));
        return div().into_any_element();
    }
    let pick_fn: settings_layout::Pick<H> = Rc::new(pick);
    let side = side_items(app, s.guild);
    let (content, wide) = match app.server_page(s.guild, s.key(), cx) {
        Some(e) => (e, false),
        None => page(app, s, cx),
    };
    let notice = if s.key() == "menu.gs.access" && s.role.is_none() {
        access::bar(s).map(|(text, can_save)| settings_layout::unsaved_bar_with(text, Rc::new(reset), can_save.then(|| Rc::new(save) as settings_layout::Act<H>), cx))
    } else if s.dirty(cx) {
        let text = settings_layout::BarText { error: s.save_error.clone(), save_disabled: s.saving > 0, ..Default::default() };
        Some(settings_layout::unsaved_bar_with(text, Rc::new(reset), Some(Rc::new(save)), cx))
    } else {
        app.server_page_notice(s.guild, s.key(), cx)
    };
    let shell = if s.role.is_some() {
        settings_layout::overlay_fixed("server-settings", side, s.section, pick_fn, content, notice, cx)
    } else if wide {
        settings_layout::overlay_wide("server-settings", side, s.section, pick_fn, content, notice, cx)
    } else {
        settings_layout::overlay("server-settings", side, s.section, pick_fn, SharedString::default(), content, notice, cx)
    };
    div()
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .child(shell)
        .children(app.server_page_modal(cx).map(|m| gpui::deferred(m).with_priority(25)))
        .children((s.key() == "menu.gs.access").then(|| access::modal(app, s, cx)).flatten().map(|m| gpui::deferred(m).with_priority(25)))
        .children(s.prune.as_ref().map(|p| gpui::deferred(people::prune_modal(app, s, p, cx)).with_priority(25)))
        .children(s.role.as_ref().and_then(|e| e.icon_modal.map(|t| gpui::deferred(roles::icon_modal(e, t, cx)).with_priority(25))))
        .children(s.role.as_ref().filter(|e| e.links_modal).map(|e| gpui::deferred(roles::links_modal(app, s, e, cx)).with_priority(25)))
        .children(s.ban_open.and_then(|u| people::ban_modal(s, u, cx)).map(|m| gpui::deferred(m).with_priority(25)))
        .children(s.role_add.as_ref().map(|a| gpui::deferred(roles::add_members_modal(app, s, a, cx)).with_priority(25)))
        .children(s.role_remove.and_then(|u| roles::remove_member_modal(app, s, u, cx)).map(|m| gpui::deferred(m).with_priority(25)))
        .children(s.confirm.as_ref().map(|c| gpui::deferred(confirm_modal(c, cx)).with_priority(26)))
        .children(s.security.as_ref().map(|sec| {
            let e = cx.entity();
            let close: phoenix_ui_kit::modal::Action = Rc::new(move |_, cx| {
                with_state(|s| s.security = None);
                e.update(cx, |_, cx| cx.notify());
            });
            gpui::deferred(crate::privacy::render_security_with(sec, close, true, cx)).with_priority(25)
        }))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    use phoenix_backend::perms::{ADMINISTRATOR, MANAGE_GUILD, MANAGE_ROLES};

    #[test]
    fn live_bans_follow_gateway_add_and_remove() {
        let mut data = HashMap::new();
        assert!(!apply_ban(&mut data, serde_json::json!({ "id": "7" }), true));
        data.insert("bans", serde_json::json!([{ "user": { "id": "5" }, "reason": "spam" }]));
        assert!(apply_ban(&mut data, serde_json::json!({ "id": "7", "username": "a" }), true));
        assert!(!apply_ban(&mut data, serde_json::json!({ "id": "7" }), true));
        assert_eq!(data["bans"].as_array().map(Vec::len), Some(2));
        assert!(apply_ban(&mut data, serde_json::json!({ "id": "5" }), false));
        assert_eq!(data["bans"][0]["user"]["id"], "7");
    }


    #[test]
    fn app_directory_entry_leaves_the_settings() {
        assert!(opens_app_directory(section_index("menu.gs.app_directory")));
        assert!(!opens_app_directory(section_index("menu.gs.integrations")));
        assert!(!opens_app_directory(SECTIONS.len()));
    }

    #[test]
    fn uploads_follow_the_client_requests() {
        assert_eq!(emoji_name_from_file(std::path::Path::new("/tmp/My Cat-01.png")), "My_Cat_01");
        assert_eq!(emoji_name_from_file(std::path::Path::new("x.gif")), "x_");
        assert!(profile_upload_patch(None, None).is_none());
        let p = profile_upload_patch(Some("data:image/png;base64,AA".into()), None).unwrap();
        assert_eq!((p.icon, p.custom_banner), (Some(Some("data:image/png;base64,AA".into())), None));
    }

    #[test]
    fn sections() {
        assert_eq!(SECTIONS.len(), 22);
        assert_eq!(section_index("menu.gs.roles"), 8);
        for k in SECTIONS {
            assert!(section_icon(k).is_some(), "{k}");
        }
        let grouped: usize = GROUPS.iter().map(|g| g.1.len()).sum();
        assert_eq!(grouped + 1, SECTIONS.len());
    }

    #[test]
    fn sidebar_follows_permissions() {
        assert!(visible_for(ADMINISTRATOR, false, true, "menu.gs.audit_log"));
        assert!(!visible_for(ADMINISTRATOR, false, true, "menu.gs.delete"));
        assert!(visible_for(0, true, true, "menu.gs.delete"));
        assert!(visible_for(0, true, false, "menu.gs.profile"));
        assert!(!visible_for(ADMINISTRATOR, false, false, "menu.gs.onboarding"));
        assert!(visible_for(MANAGE_ROLES, false, true, "menu.gs.roles"));
        assert!(visible_for(MANAGE_ROLES, false, true, "menu.gs.members"));
        assert!(!visible_for(MANAGE_ROLES, false, true, "menu.gs.profile"));
        assert!(visible_for(MANAGE_GUILD, false, true, "menu.gs.profile"));
        assert!(!visible_for(MANAGE_GUILD, false, true, "menu.gs.bans"));
        assert!(visible_for(BAN_MEMBERS, false, true, "menu.gs.bans"));
        assert!(visible_for(CREATE_GUILD_EXPRESSIONS, false, true, "menu.gs.emoji"));
    }

    #[test]
    fn loads_per_section() {
        let s = State::new(Id(1), section_index("menu.gs.audit_log"));
        assert!(matches!(call_for("audit", Id(1), &s), Some(AdminCall::AuditLogFiltered { limit: 50, .. })));
        assert_eq!(needs("menu.gs.roles"), &["guild", "roles", "counts"]);
        for k in SECTIONS {
            for d in needs(k).iter().filter(|d| !matches!(**d, "games" | "msearch")) {
                let c = call_for(d, Id(1), &s).expect(d);
                assert_eq!(phoenix_api::rest::guild_manage::build(&c).method.as_str(), "GET", "{d}");
            }
        }
    }

    #[test]
    fn nothing_to_write_when_clean() {
        let s = State::new(Id(1), 0);
        assert!(s.edits.flags.is_none() && s.role_order.is_none() && s.role.is_none());
    }

    #[test]
    fn expression_lists_follow_responses_and_gateway() {
        let mut data: HashMap<&'static str, Value> = HashMap::new();
        data.insert("emojis", serde_json::json!([{"id":"1","name":"a","user":{"id":"9"}}]));
        assert!(apply_expr(&mut data, "emojis", ExprOp::Upsert(serde_json::json!({"id":"2","name":"b"}))));
        assert_eq!(data["emojis"].as_array().unwrap().len(), 2);
        assert!(apply_expr(&mut data, "emojis", ExprOp::Replace(vec![serde_json::json!({"id":"1","name":"c","user":null})])));
        assert_eq!(data["emojis"], serde_json::json!([{"id":"1","name":"c","user":{"id":"9"}}]));
        assert!(apply_expr(&mut data, "emojis", ExprOp::Remove(1)));
        assert!(!apply_expr(&mut data, "emojis", ExprOp::Remove(1)));
        data.insert("sounds", serde_json::json!({"items":[{"sound_id":"5"}]}));
        assert!(apply_expr(&mut data, "sounds", ExprOp::Upsert(serde_json::json!({"sound_id":"6","name":"x"}))));
        assert!(apply_expr(&mut data, "sounds", ExprOp::Remove(5)));
        assert_eq!(data["sounds"]["items"], serde_json::json!([{"sound_id":"6","name":"x"}]));
        assert!(!apply_expr(&mut data, "stickers", ExprOp::Remove(1)));
    }
}
