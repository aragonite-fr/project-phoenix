use phoenix_ui_kit::a11y::A11yExt as _;
use gpui::{AnyElement, Entity, FontWeight, Hsla, IntoElement, ParentElement, SharedString, Styled, div, prelude::*};
use gpui_component::input::InputState;
use phoenix_api::{
    models::Snowflake,
    rest::guild_manage::{AdminCall, HOLOGRAPHIC, RoleColors, RoleEdit},
};
use serde_json::Value;

use super::{
    State,
    kit::{self, Cx, labels, text},
    with_state,
};
use phoenix_theme::{c, generated::idx, tok, z};
use phoenix_ui_kit::controls::BtnKind;
use crate::host::sf;
use crate::host::ModalsHost;
use phoenix_backend::backend::Backend as _;
use phoenix_backend::types::actions::ActionRequest;

pub const PERMS: [(&str, &[u32]); 8] = [
    ("gs.perm.s0", &[10, 4, 28, 43, 30, 7, 19, 29, 5]),
    ("gs.perm.s1", &[0, 26, 27, 1, 2, 40]),
    ("gs.perm.s2", &[11, 38, 35, 36, 14, 15, 6, 18, 37, 17, 13, 51, 52, 34, 16, 12, 46, 49]),
    ("gs.perm.s3", &[20, 21, 9, 42, 45, 25, 8, 22, 23, 24, 48]),
    ("gs.perm.s4", &[31, 39, 50]),
    ("gs.perm.s5", &[32]),
    ("gs.perm.s6", &[44, 33]),
    ("gs.perm.s7", &[3]),
];

pub const SOLID: [u32; 20] = [
    0x1ABC9C, 0x2ECC71, 0x3498DB, 0x9B59B6, 0xE91E63, 0xF1C40F, 0xE67E22, 0xE74C3C, 0x95A5A6, 0x607D8B, 0x11806A, 0x1F8B4C, 0x206694, 0x71368A, 0xAD1457, 0xC27C0E, 0xA84300, 0x992D22,
    0x979C9F, 0x546E7A,
];

pub const GRADIENTS: [(&str, u32, u32); 12] = [
    ("fire", 0xAA3B3B, 0xFF4848),
    ("golddust", 0xD4843D, 0xFFDE90),
    ("emerald", 0x369876, 0x71FF9E),
    ("diamond", 0x4CADD0, 0xB2F9FF),
    ("blurple", 0x9E6BFF, 0x9FC1FF),
    ("cupid", 0xFF5DD6, 0xFF9CBF),
    ("rosegold", 0x907575, 0xFFCEC6),
    ("desert", 0x9B8666, 0xFFE1B4),
    ("moss", 0x749472, 0xB3E1B9),
    ("platinum", 0x8799AE, 0xF1F7FF),
    ("plum", 0x826BC2, 0xB7A7F1),
    ("rose", 0x965F7F, 0xFFAADC),
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tab {
    Display,
    Permissions,
    Links,
    Members,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Style {
    Solid,
    Gradient,
    Holographic,
}

pub fn style_of(c: &RoleColors) -> Style {
    if *c == HOLOGRAPHIC {
        Style::Holographic
    } else if c.secondary.is_some() {
        Style::Gradient
    } else {
        Style::Solid
    }
}

pub fn colors_of(r: &Value) -> RoleColors {
    let col = r.get("colors");
    let pick = |k: &str| col.and_then(|c| c.get(k)).and_then(Value::as_u64).map(|v| v as u32);
    RoleColors { primary: pick("primary_color").unwrap_or(kit::n(r, "color") as u32), secondary: pick("secondary_color"), tertiary: pick("tertiary_color") }
}

pub struct Drag {
    pub id: u64,
    pub over: usize,
}

pub struct Editor {
    pub id: u64,
    pub everyone: bool,
    pub tab: Tab,
    pub name0: String,
    pub name: Option<Entity<InputState>>,
    pub perm_search: Option<Entity<InputState>>,
    pub colors0: RoleColors,
    pub colors: RoleColors,
    pub perms0: u64,
    pub perms: u64,
    pub hoist0: bool,
    pub hoist: bool,
    pub mention0: bool,
    pub mention: bool,
    pub members: Option<Vec<u64>>,
    pub icon: Option<IconDraft>,
    pub icon_modal: Option<IconTab>,
    pub icon_too_big: bool,
    pub links: Option<Value>,
    pub links_modal: bool,
    pub link_inputs: std::collections::HashMap<String, Entity<InputState>>,
}

impl Editor {
    pub fn new(r: &Value, everyone: bool) -> Self {
        crate::color_popout::close();
        let colors = colors_of(r);
        let perms = kit::n(r, "permissions");
        let hoist = r.get("hoist").and_then(Value::as_bool).unwrap_or(false);
        let mention = r.get("mentionable").and_then(Value::as_bool).unwrap_or(false);
        Self {
            id: kit::n(r, "id"),
            everyone,
            tab: if everyone { Tab::Permissions } else { Tab::Display },
            name0: kit::s(r, "name"),
            name: None,
            perm_search: None,
            colors0: colors,
            colors,
            perms0: perms,
            perms,
            hoist0: hoist,
            hoist,
            mention0: mention,
            mention,
            members: None,
            icon: None,
            icon_modal: None,
            icon_too_big: false,
            links: None,
            links_modal: false,
            link_inputs: std::collections::HashMap::new(),
        }
    }

    pub fn dirty(&self) -> bool {
        self.colors != self.colors0 || self.perms != self.perms0 || self.hoist != self.hoist0 || self.mention != self.mention0 || self.icon.is_some() || self.links.is_some()
    }

    pub fn reset(&mut self) {
        self.colors = self.colors0;
        self.perms = self.perms0;
        self.hoist = self.hoist0;
        self.mention = self.mention0;
        self.name = None;
        self.icon = None;
        self.links = None;
        self.link_inputs.clear();
    }

    fn typed_name(&self, cx: &gpui::App) -> Option<String> {
        self.name.as_ref().map(|i| i.read(cx).value().trim().to_owned()).filter(|n| !n.is_empty() && !self.everyone)
    }

    pub fn commit(&mut self, cx: &gpui::App) {
        if let Some(n) = self.typed_name(cx) {
            self.name0 = n;
        }
        self.colors0 = self.colors;
        self.perms0 = self.perms;
        self.hoist0 = self.hoist;
        self.mention0 = self.mention;
        self.icon = None;
        self.links = None;
        self.link_inputs.clear();
    }

    pub fn edit(&self, cx: &gpui::App) -> Option<RoleEdit> {
        let name = self.typed_name(cx).filter(|n| *n != self.name0);
        let e = RoleEdit {
            name,
            colors: (self.colors != self.colors0).then_some(self.colors),
            hoist: (self.hoist != self.hoist0).then_some(self.hoist),
            mentionable: (self.mention != self.mention0).then_some(self.mention),
            permissions: (self.perms != self.perms0).then_some(self.perms),
            icon: self.icon.as_ref().map(IconDraft::icon),
            unicode_emoji: self.icon.as_ref().map(IconDraft::unicode),
            ..Default::default()
        };
        (e != RoleEdit::default()).then_some(e)
    }

    pub fn apply_to(&self, r: &mut Value, cx: &gpui::App) {
        let Some(o) = r.as_object_mut() else { return };
        if let Some(n) = self.typed_name(cx) {
            o.insert("name".into(), Value::from(n));
        }
        o.insert("color".into(), Value::from(self.colors.primary));
        o.insert(
            "colors".into(),
            serde_json::json!({ "primary_color": self.colors.primary, "secondary_color": self.colors.secondary, "tertiary_color": self.colors.tertiary }),
        );
        o.insert("permissions".into(), Value::from(self.perms.to_string()));
        o.insert("hoist".into(), Value::from(self.hoist));
        o.insert("mentionable".into(), Value::from(self.mention));
        match &self.icon {
            Some(IconDraft::Unicode(u)) => {
                o.insert("unicode_emoji".into(), Value::from(u.clone()));
                o.insert("icon".into(), Value::Null);
            }
            Some(IconDraft::Clear) => {
                o.insert("unicode_emoji".into(), Value::Null);
                o.insert("icon".into(), Value::Null);
            }
            _ => {}
        }
    }
}

pub fn merge_role(roles: &mut Value, reply: &Value) {
    let id = kit::n(reply, "id");
    let (Some(list), Some(fresh)) = (roles.as_array_mut(), reply.as_object()) else { return };
    if let Some(o) = list.iter_mut().find(|r| kit::n(r, "id") == id).and_then(Value::as_object_mut) {
        for (k, v) in fresh {
            o.insert(k.clone(), v.clone());
        }
    }
}

pub fn set_positions(roles: &mut Value, order: &[u64]) {
    let Some(list) = roles.as_array_mut() else { return };
    for (id, pos) in positions(order) {
        if let Some(o) = list.iter_mut().find(|r| kit::n(r, "id") == id.0).and_then(Value::as_object_mut) {
            o.insert("position".into(), Value::from(pos));
        }
    }
}

pub fn gateway_roles(s: &mut State, fresh: Value, cx: &gpui::App) {
    if !fresh.is_array() {
        return;
    }
    s.data.insert("roles", fresh);
    let kept: Vec<u64> = s.list("roles").iter().map(|r| kit::n(r, "id")).collect();
    s.role_drafts.retain(|d| kept.contains(&d.id));
    if s.role.as_ref().is_some_and(|e| !kept.contains(&e.id)) {
        s.role = None;
        s.role_add = None;
        s.role_remove = None;
    }
    let Some(e) = s.role.as_ref() else { return };
    if has_changes(e, cx) {
        return;
    }
    if let Some(r) = s.list("roles").iter().find(|r| kit::n(r, "id") == e.id).cloned() {
        let mut next = Editor::new(&r, e.everyone);
        let old = s.role.take();
        if let Some(old) = old {
            next.tab = old.tab;
            next.members = old.members;
            next.perm_search = old.perm_search;
        }
        s.role = Some(next);
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum IconDraft {
    File(std::path::PathBuf),
    Data(String),
    Unicode(String),
    Clear,
}

impl IconDraft {
    pub fn icon(&self) -> Option<String> {
        match self {
            Self::File(p) => crate::file_pick::data_uri(p),
            Self::Data(d) => Some(d.clone()),
            Self::Unicode(_) | Self::Clear => None,
        }
    }

    pub fn unicode(&self) -> Option<String> {
        match self {
            Self::Unicode(e) => Some(e.clone()),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IconTab {
    Upload,
    Emoji,
}

pub enum IconPick {
    Unicode(String),
    Custom(u64),
}

pub const LINK_TYPES: [&str; 22] = [
    "riotgames", "battlenet", "bluesky", "letterboxd", "paypal", "reddit", "steam", "twitter", "ebay", "crunchyroll", "playstation", "spotify", "xbox", "amazon-music", "bungie", "domain",
    "epicgames", "facebook", "github", "roblox", "twitch", "youtube",
];

pub const LINKS_MAX: usize = 10;

fn link_key(v: &Value) -> String {
    format!("{}:{}", kit::s(v, "connection_type"), v.get("application_id").and_then(Value::as_str).unwrap_or(""))
}

pub fn link_items(groups: &Value) -> Vec<Value> {
    groups.as_array().into_iter().flatten().filter_map(Value::as_array).flatten().cloned().collect()
}

pub fn links_or(groups: &Value) -> bool {
    groups.as_array().is_some_and(|g| g.len() > 1)
}

pub fn regroup(items: &[Value], or: bool) -> Value {
    if !or {
        return if items.is_empty() { serde_json::json!([]) } else { serde_json::json!([items]) };
    }
    let mut keys: Vec<String> = Vec::new();
    let mut groups: Vec<Vec<Value>> = Vec::new();
    for it in items {
        let k = link_key(it);
        match keys.iter().position(|x| *x == k) {
            Some(i) => groups[i].push(it.clone()),
            None => {
                keys.push(k);
                groups.push(vec![it.clone()]);
            }
        }
    }
    serde_json::json!(groups)
}

pub fn add_link(groups: &Value, kind: &str) -> Value {
    let mut items = link_items(groups);
    items.push(serde_json::json!({ "connection_type": kind }));
    regroup(&items, links_or(groups))
}

pub fn add_app_link(groups: &Value, app: &str) -> Value {
    let mut items = link_items(groups);
    items.push(serde_json::json!({ "connection_type": super::role_links::APPLICATION, "application_id": app }));
    regroup(&items, links_or(groups))
}

pub fn set_rule(groups: &Value, key: &str, field: &str, rule: Option<(i64, String)>) -> Value {
    regroup(&super::role_links::set_rule(&link_items(groups), key, field, rule), links_or(groups))
}

pub fn remove_link(groups: &Value, key: &str) -> Value {
    let items: Vec<Value> = link_items(groups).into_iter().filter(|v| link_key(v) != key).collect();
    regroup(&items, links_or(groups))
}

pub fn link_kinds(groups: &Value) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for it in link_items(groups) {
        let k = link_key(&it);
        if !out.contains(&k) {
            out.push(k);
        }
    }
    out
}

fn links_call(guild: u64, role: u64) -> phoenix_api::rest::guild_server::ServerCall {
    phoenix_api::rest::guild_server::ServerCall::RoleConnections { guild: Snowflake(guild), role: Snowflake(role) }
}

pub fn links_write(guild: u64, e: &Editor) -> Option<AdminCall> {
    let config = e.links.clone()?;
    Some(AdminCall::Server(phoenix_api::rest::guild_server::ServerCall::SetRoleConnections { guild: Snowflake(guild), role: Snowflake(e.id), config }))
}

fn set_links(f: impl FnOnce(&Value) -> Value, base: Value) {
    with_state(|s| {
        if let Some(e) = s.role.as_mut() {
            let cur = e.links.clone().unwrap_or(base);
            e.links = Some(f(&cur));
        }
    });
}

pub const ROLE_ICON_MAX_BYTES: u64 = 256_000;

pub fn icon_picker_closed() {
    with_state(|s| {
        if let Some(e) = s.role.as_mut()
            && e.icon_modal == Some(IconTab::Emoji)
        {
            e.icon_modal = Some(IconTab::Upload);
        }
    });
}

fn set_icon(d: IconDraft) {
    with_state(|s| {
        if let Some(e) = s.role.as_mut() {
            e.icon = Some(d);
            e.icon_modal = None;
            e.icon_too_big = false;
        }
    });
}

fn download_png(url: String) -> Option<Vec<u8>> {
    phoenix_base::net::get(&url, Some(std::time::Duration::from_secs(20)))
}

pub fn custom_emoji_png(id: u64) -> String {
    format!("https://cdn.discordapp.com/emojis/{id}.png?size=48")
}

pub fn pick_icon_emoji<H: ModalsHost>(pick: IconPick, cx: &mut Cx<H>) {
    with_state(|s| {
        if let Some(e) = s.role.as_mut() {
            e.icon_modal = None;
        }
    });
    match pick {
        IconPick::Unicode(e) => set_icon(IconDraft::Unicode(e)),
        IconPick::Custom(id) => {
            let task = cx.background_spawn(async move { download_png(custom_emoji_png(id)) });
            cx.spawn(async move |this, cx| {
                if let Some(bytes) = task.await {
                    let _ = this.update(cx, |_, cx| {
                        set_icon(IconDraft::Data(crate::file_pick::encode(&bytes, "image/png")));
                        cx.notify();
                    });
                }
            })
            .detach();
        }
    }
    cx.notify();
}

pub fn sorted_roles(s: &State) -> Vec<Value> {
    let mut v: Vec<Value> = s.list("roles").iter().filter(|r| kit::n(r, "id") != s.guild.0).cloned().collect();
    v.sort_by_key(|r| std::cmp::Reverse(role_rank(r)));
    if let Some(order) = &s.role_order {
        v.sort_by_key(|r| order.iter().position(|id| *id == kit::n(r, "id")).unwrap_or(usize::MAX));
    }
    v
}

pub fn positions(order: &[u64]) -> Vec<(Snowflake, i32)> {
    let n = order.len() as i32;
    order.iter().enumerate().map(|(i, id)| (Snowflake(*id), n - i as i32)).collect()
}

pub fn move_role(order: &[u64], id: u64, to: usize) -> Vec<u64> {
    let mut v: Vec<u64> = order.iter().copied().filter(|x| *x != id).collect();
    v.insert(to.min(v.len()), id);
    v
}

fn my_role_ids<H: ModalsHost>(app: &H, s: &State) -> Vec<u64> {
    app.members(s.guild).and_then(|m| m.iter().find(|m| m.user == app.me().id)).map(|m| m.roles.iter().map(|r| r.0).collect()).unwrap_or_default()
}

fn role_rank(role: &Value) -> (i64, std::cmp::Reverse<u64>) {
    (role.get("position").and_then(Value::as_i64).unwrap_or(0), std::cmp::Reverse(kit::n(role, "id")))
}

fn my_top_role<'a, H: ModalsHost>(app: &H, s: &'a State) -> Option<&'a Value> {
    let mine = my_role_ids(app, s);
    s.list("roles").iter().filter(|r| mine.contains(&kit::n(r, "id"))).max_by_key(|r| role_rank(r))
}

pub fn locked<H: ModalsHost>(app: &H, s: &State, r: &Value) -> bool {
    !is_owner(app, s) && my_top_role(app, s).is_none_or(|top| role_rank(r) >= role_rank(top))
}

fn is_owner<H: ModalsHost>(app: &H, s: &State) -> bool {
    app.guilds().iter().find(|g| g.id == s.guild).and_then(|g| g.owner) == Some(app.me().id)
}

pub fn lock_reason<H: ModalsHost>(app: &H, s: &State, r: &Value) -> Option<SharedString> {
    if kit::n(r, "id") == s.guild.0 || !locked(app, s, r) {
        return None;
    }
    Some(if my_top_role(app, s).is_some_and(|top| kit::n(top, "id") == kit::n(r, "id")) {
        phoenix_i18n::t!("gs.role.lock_top")
    } else {
        phoenix_i18n::t!("gs.role.lock_higher")
    })
}

pub fn can_view_as<H: ModalsHost>(app: &H, s: &State, r: &Value) -> bool {
    if is_owner(app, s) {
        return true;
    }
    let perms = phoenix_backend::perms::has_perm(app.backend().guild_permissions(s.guild), phoenix_backend::perms::MANAGE_GUILD) && phoenix_backend::perms::has_perm(app.backend().guild_permissions(s.guild), phoenix_backend::perms::MANAGE_ROLES);
    perms && my_top_role(app, s).is_some_and(|top| role_rank(r) <= role_rank(top))
}

pub fn has_menu<H: ModalsHost>(app: &H, s: &State, r: &Value) -> bool {
    let id = kit::n(r, "id");
    let editable = !locked(app, s, r) && !managed_role(r) && id != s.guild.0;
    editable || can_view_as(app, s, r) || app.developer_mode()
}

pub fn can_drop_on<H: ModalsHost>(app: &H, s: &State, r: &Value) -> bool {
    kit::n(r, "id") != s.guild.0 && !locked(app, s, r)
}

pub fn drop_edge(src: Option<usize>, over: usize, row: usize) -> Option<bool> {
    let src = src?;
    (over == row && row != src).then_some(row < src)
}

fn drop_bar(before: bool, inset: (f32, f32)) -> gpui::Div {
    let d = div()
        .absolute()
        .left(z(inset.0))
        .right(z(inset.1))
        .h(z(4.))
        .rounded(z(2.))
        .bg(c(tok(idx::GREEN_360)))
        .shadow(vec![gpui::BoxShadow { color: c(tok(idx::OPACITY_BLACK_40)), offset: gpui::point(z(0.), z(0.)), blur_radius: z(3.), spread_radius: z(0.), inset: false }]);
    if before { d.top(z(-2.)) } else { d.bottom(z(-2.)) }
}

pub fn managed_role(r: &Value) -> bool {
    let linked = r.get("tags").and_then(|t| t.get("guild_connections")).is_some_and(Value::is_null);
    r.get("managed").and_then(Value::as_bool).unwrap_or(false) && !linked
}

pub fn menu_items<H: ModalsHost>(app: &H, e: &Entity<H>, guild: phoenix_model::Id, role: u64) -> Vec<phoenix_ui_kit::context_menu::MenuItem> {
    use phoenix_ui_kit::context_menu::MenuItem;
    let Some((r, names, lock, view)) = with_state(|s| {
        let r = s.list("roles").iter().find(|r| kit::n(r, "id") == role)?.clone();
        let names: Vec<String> = s.list("roles").iter().map(|r| kit::s(r, "name")).collect();
        let lock = locked(app, s, &r);
        let view = can_view_as(app, s, &r);
        Some((r, names, lock, view))
    })
    .flatten() else {
        return Vec::new();
    };
    let editable = !lock && !managed_role(&r) && role != guild.0;
    let mut groups: Vec<Vec<MenuItem>> = Vec::new();
    if editable {
        let mut name = kit::s(&r, "name");
        loop {
            name = phoenix_i18n::t!("gs.role.copy_of", name = name).to_string();
            if !names.contains(&name) {
                break;
            }
        }
        let (ee, body) = (e.clone(), r.clone());
        groups.push(vec![MenuItem::action(phoenix_i18n::t!("gs.role.duplicate"), Some(phoenix_theme::icons::path("chat/copy")), move |_, _, cx: &mut gpui::App| {
            let w = phoenix_backend::guard::GuardedWrite::duplicate_role(guild.0, &name, &body);
            ee.update(cx, |a, cx| a.blocked_write(w, cx))
        })]);
    }
    if view {
        let ee = e.clone();
        groups.push(vec![MenuItem::action(phoenix_i18n::t!("gs.role.view_as"), Some(phoenix_theme::icons::path("chat/arrow-right")), move |_, _, cx: &mut gpui::App| {
            ee.update(cx, |a, cx| a.view_as(guild, phoenix_model::Id(role), cx))
        })]);
    }
    if app.developer_mode() {
        groups.push(vec![MenuItem::action(phoenix_i18n::t!("gs.role.copy_id"), Some(phoenix_theme::icons::path("id")), move |_, _, cx: &mut gpui::App| {
            cx.write_to_clipboard(gpui::ClipboardItem::new_string(role.to_string()))
        })]);
    }
    if editable {
        let ee = e.clone();
        let name = kit::s(&r, "name");
        groups.push(vec![MenuItem::danger(phoenix_i18n::t!("common.delete"), Some(phoenix_theme::icons::path("chat/trash")), move |_, w, cx: &mut gpui::App| {
            super::ask(delete_confirm(guild.0, role, &name));
            ee.update(cx, |_, cx| cx.notify());
            w.refresh();
        })]);
    }
    let mut out = Vec::new();
    for g in groups {
        if !out.is_empty() {
            out.push(MenuItem::Separator);
        }
        out.extend(g);
    }
    out
}

pub fn delete_confirm(guild: u64, role: u64, name: &str) -> super::Confirm {
    let body = phoenix_i18n::t!("gs.role.delete_body", name = name).to_string();
    let bold = body.find(name).map(|i| i..i + name.len());
    super::Confirm {
        title: phoenix_i18n::t!("gs.role.delete_title"),
        body: body.into(),
        bold,
        confirm: phoenix_i18n::t!("common.delete"),
        danger: true,
        write: phoenix_backend::guard::GuardedWrite::delete_role(guild, role),
    }
}

fn open_role_menu(guild: phoenix_model::Id, role: u64, pos: gpui::Point<gpui::Pixels>, w: &mut gpui::Window) {
    (super::hooks::get().role_menu)(guild, role, pos, w);
}

fn hsla(v: u32) -> Hsla {
    c(v)
}

fn luminance(v: u32) -> f32 {
    let ch = |x: u32| {
        let c = x as f32 / 255.;
        if c <= 0.039_28 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * ch((v >> 16) & 255) + 0.7152 * ch((v >> 8) & 255) + 0.0722 * ch(v & 255)
}

pub fn white_on(bg: u32, dark: u32) -> bool {
    let l = luminance(bg);
    let contrast = |o: f32| (l.max(o) + 0.05) / (l.min(o) + 0.05);
    contrast(1.) >= contrast(luminance(dark))
}

pub fn is_linked_role(r: &Value) -> bool {
    r.get("tags").and_then(|t| t.get("guild_connections")).is_some_and(Value::is_null)
}

pub fn linked_badge(color: u32, size: f32) -> AnyElement {
    let bg = if color == 0 { phoenix_theme::resolve(tok(idx::PRIMARY_300)) >> 8 } else { color };
    let dark = phoenix_theme::resolve(tok(idx::PRIMARY_630)) >> 8;
    let fg = if white_on(bg, dark) { 0xFF_FFFF } else { dark };
    let m = size / 8.;
    div()
        .size(z(size))
        .flex_none()
        .rounded_full()
        .bg(c(bg))
        .child(gpui::svg().path(phoenix_theme::icons::path("chat/link")).m(z(m)).size(z(size - 2. * m)).text_color(c(fg)))
        .into_any_element()
}

pub fn circle(colors: &RoleColors, size: f32) -> AnyElement {
    let d = div().size(z(size)).flex_none().rounded_full();
    if colors.primary == 0 && colors.secondary.is_none() {
        return d.bg(c(0x99AAB5)).into_any_element();
    }
    match colors.secondary {
        Some(sec) => d.bg(gpui::linear_gradient(90., gpui::linear_color_stop(hsla(colors.primary), 0.), gpui::linear_color_stop(hsla(colors.tertiary.unwrap_or(sec)), 1.))).into_any_element(),
        None => d.bg(hsla(colors.primary)).into_any_element(),
    }
}

fn role_icon(guild: u64, r: &Value, size: f32) -> AnyElement {
    let _ = guild;
    if let Some(h) = r.get("icon").and_then(Value::as_str) {
        return gpui::img(SharedString::from(format!("https://cdn.discordapp.com/role-icons/{}/{h}.webp?size=48", kit::s(r, "id")))).size(z(size)).flex_none().into_any_element();
    }
    if let Some(e) = r.get("unicode_emoji").and_then(Value::as_str) {
        return phoenix_media::emoji::emoji_element(e, size);
    }
    let col = colors_of(r);
    let fill = if col.primary == 0 { c(tok(idx::TEXT_SUBTLE)) } else { hsla(col.primary) };
    gpui::svg().path(phoenix_theme::icons::path("settings/shield-user")).size(z(size)).flex_none().text_color(fill).into_any_element()
}

pub fn has_icon(r: &Value, e: &Editor) -> bool {
    match &e.icon {
        Some(d) => *d != IconDraft::Clear,
        None => r.get("icon").and_then(Value::as_str).is_some() || r.get("unicode_emoji").and_then(Value::as_str).is_some(),
    }
}

fn draft_icon(guild: u64, r: &Value, e: &Editor, size: f32) -> AnyElement {
    let mut bare = r.clone();
    let Some(d) = &e.icon else { return role_icon(guild, r, size) };
    if let Some(o) = bare.as_object_mut() {
        o.remove("icon");
        o.remove("unicode_emoji");
        if let IconDraft::Unicode(u) = d {
            o.insert("unicode_emoji".into(), Value::String(u.clone()));
        }
    }
    match d {
        IconDraft::File(p) => gpui::img(p.clone()).size(z(size)).flex_none().into_any_element(),
        IconDraft::Data(uri) => match crate::file_pick::decode(uri) {
            Some(img) => gpui::img(img).size(z(size)).flex_none().into_any_element(),
            None => role_icon(guild, &bare, size),
        },
        IconDraft::Unicode(_) | IconDraft::Clear => role_icon(guild, &bare, size),
    }
}

fn pick_role_icon<H: ModalsHost>(a: &mut H, cx: &mut Cx<H>) {
    let Some(guild) = with_state(|s| s.guild) else { return };
    if !a.backend().guild_features(guild).iter().any(|f| f == "ROLE_ICONS") {
        (super::hooks::get().boost_layer)(guild);
        cx.notify();
        return;
    }
    with_state(|s| {
        if let Some(e) = s.role.as_mut() {
            e.icon_modal = Some(IconTab::Upload);
            e.icon_too_big = false;
        }
    });
    cx.notify();
}

fn browse_role_icon<H: ModalsHost>(cx: &mut Cx<H>) {
    crate::file_pick::pick(&["png", "jpg", "jpeg"], cx, |_, path, cx| {
        let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        if size > ROLE_ICON_MAX_BYTES {
            with_state(|s| {
                if let Some(e) = s.role.as_mut() {
                    e.icon_too_big = true;
                }
            });
        } else {
            set_icon(IconDraft::File(path));
        }
        cx.notify();
    });
}

const EMPTY_ROLES_ART: &str = "https://cdn.discordapp.com/assets/content/b79820f6ba221c996b84565cae31b15b94dc23c5449e50f978369d2d82ac6355.svg";

const SPARKLES_ART: &str = "https://discord.com/assets/4c12db677c616b52.svg";

pub fn icon_modal<H: ModalsHost>(e: &Editor, tab: IconTab, cx: &mut Cx<H>) -> AnyElement {
    let ent = cx.entity();
    let close: phoenix_ui_kit::modal::Action = std::rc::Rc::new(move |_, cx| {
        with_state(|s| {
            if let Some(e) = s.role.as_mut() {
                e.icon_modal = None;
            }
        });
        ent.update(cx, |_, cx| cx.notify());
    });
    let item = |ix: usize, label: SharedString, this: IconTab| {
        let on = tab == this;
        let group = if ix == 0 { "ss-role-icon-tab0" } else { "ss-role-icon-tab1" };
        div()
            .id(("ss-role-icon-tab", ix))
            .a11y_selected(gpui::Role::Tab, on, || label.clone())
            .group(group)
            .relative()
            .flex_none()
            .when(ix > 0, |d| d.ml(z(24.)))
            .pb(z(16.))
            .text_size(z(16.))
            .line_height(z(14.))
            .font_weight(FontWeight::MEDIUM)
            .whitespace_nowrap()
            .text_color(c(tok(if on { idx::TEXT_STRONG } else { idx::TEXT_SUBTLE })))
            .child(label)
            .child(div().absolute().left_0().right_0().bottom(z(-1.)).h(z(2.)).rounded_t(z(2.)).when(on, |d| d.bg(c(tok(idx::INTERACTIVE_TEXT_ACTIVE)))).group_hover(group, |s| s.bg(c(tok(idx::INTERACTIVE_TEXT_ACTIVE)))))
            .when(!on, |d| d.cursor_pointer().hover(|s| s.text_color(c(tok(idx::TEXT_STRONG)))))
    };
    let upload_tab = item(0, phoenix_i18n::t!("gs.role.icon_tab_upload"), IconTab::Upload).on_click(cx.listener(|_, _, _, cx| {
        with_state(|s| {
            if let Some(e) = s.role.as_mut() {
                e.icon_modal = Some(IconTab::Upload);
            }
        });
        cx.notify();
    }));
    let emoji_tab = item(1, phoenix_i18n::t!("gs.role.icon_tab_emoji"), IconTab::Emoji).on_click(cx.listener(|a, _, w, cx| {
        with_state(|s| {
            if let Some(e) = s.role.as_mut() {
                e.icon_modal = Some(IconTab::Emoji);
            }
        });
        a.open_role_icon_picker(w, cx);
    }));
    let nav = div().flex_none().pt(z(16.)).pl(z(16.)).child(div().flex().border_b_1().border_color(c(tok(idx::BORDER_SUBTLE))).child(upload_tab).child(emoji_tab));
    let body = match tab {
        IconTab::Upload => div()
            .flex_1()
            .min_h_0()
            .px(z(16.))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .text_color(c(tok(idx::TEXT_DEFAULT)))
            .child(
                div()
                    .relative()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(gpui::img(SPARKLES_ART).w(z(88.)).h(z(80.)))
                    .child(
                        div()
                            .absolute()
                            .p(z(8.))
                            .rounded(z(8.))
                            .bg(c(tok(idx::BACKGROUND_BASE_LOWEST)))
                            .child(gpui::svg().path(phoenix_theme::icons::path("image-plus")).size(z(40.)).text_color(c(tok(idx::TEXT_DEFAULT)))),
                    ),
            )
            .child(div().pt(z(24.)).pb(z(10.)).text_size(z(16.)).line_height(z(20.)).child(phoenix_i18n::t!("gs.role.icon_upload_info")))
            .child(phoenix_ui_kit::controls::button("ss-role-icon-browse", phoenix_i18n::t!("gs.role.icon_browse"), BtnKind::Primary).on_click(cx.listener(|_, _, _, cx| browse_role_icon(cx))))
            .when(e.icon_too_big, |d| {
                d.child(
                    div()
                        .px(z(32.))
                        .py(z(8.))
                        .text_center()
                        .text_size(z(14.))
                        .line_height(z(20.))
                        .text_color(c(tok(idx::TEXT_FEEDBACK_CRITICAL)))
                        .child(phoenix_i18n::t!("gs.role.icon_too_big")),
                )
            })
            .into_any_element(),
        IconTab::Emoji => div().relative().w(gpui::px(super::hooks::get().picker_w)).h(gpui::px(super::hooks::get().picker_h_no_tabs)).child((super::hooks::get().embed_anchor_probe)()).into_any_element(),
    };
    let width = if tab == IconTab::Emoji { None } else { Some(z(424.)) };
    let card = div()
        .id("ss-role-icon-modal")
        .occlude()
        .when_some(width, |d, w| d.w(w).h(z(47.) + gpui::px(super::hooks::get().picker_h_no_tabs)))
        .rounded(z(8.))
        .overflow_hidden()
        .bg(c(tok(idx::BACKGROUND_BASE_LOWER)))
        .border_1()
        .border_color(c(tok(idx::BORDER_SUBTLE)))
        .shadow(vec![gpui::BoxShadow { color: gpui::hsla(0., 0., 0., 0.24), offset: gpui::point(z(0.), z(12.)), blur_radius: z(24.), spread_radius: z(0.), inset: false }])
        .flex()
        .flex_col()
        .child(nav)
        .child(body);
    phoenix_ui_kit::modal::frame("ss-role-icon-backdrop", close, card)
}

pub fn open_role<H: ModalsHost>(id: u64, a: &mut H, cx: &mut Cx<H>) {
    open_editor(id, false, false, a, cx);
}

fn open_editor<H: ModalsHost>(id: u64, everyone: bool, members_tab: bool, a: &mut H, cx: &mut Cx<H>) {
    let need = with_state(|s| {
        let r = s.list("roles").iter().find(|r| kit::n(r, "id") == id).cloned()?;
        let fresh = Editor::new(&r, everyone);
        let mut e = park_draft(s, cx).unwrap_or(fresh);
        if let Some(i) = s.role_drafts.iter().position(|d| d.id == id) {
            e = s.role_drafts.remove(i);
        } else if e.id != id {
            e = Editor::new(&r, everyone);
        }
        e.icon_modal = None;
        e.links_modal = false;
        if members_tab {
            e.tab = Tab::Members;
        }
        s.role = Some(e);
        Some(s.guild)
    })
    .flatten();
    if let Some(g) = need
        && !everyone
    {
        a.admin(AdminCall::RoleMemberIds { guild: sf(g), role: Snowflake(id) }, cx, move |_, r, cx| {
            let ids: Vec<u64> = r.ok().and_then(|v| v.as_array().cloned()).unwrap_or_default().iter().filter_map(|x| x.as_str().and_then(|s| s.parse().ok())).collect();
            with_state(|s| {
                if let Some(e) = s.role.as_mut().filter(|e| e.id == id) {
                    e.members = Some(ids);
                }
            });
            cx.notify();
        });
    }
    cx.notify();
}

pub fn list<H: ModalsHost>(app: &H, s: &State, cx: &mut Cx<H>) -> AnyElement {
    let q = kit::input_value(s.inputs.get("role_search"), cx).to_lowercase();
    let roles = sorted_roles(s);
    let counts = s.get("counts").cloned().unwrap_or(Value::Null);
    let everyone = s.guild.0;
    let guild = s.guild.0;
    let default_card = div()
        .id("ss-role-everyone")
        .h(z(73.6))
        .pt(z(16.))
        .pb(z(16.))
        .pl(z(16.))
        .pr(z(24.))
        .rounded(z(8.))
        .border_1()
        .border_color(c(tok(idx::BORDER_SUBTLE)))
        .bg(c(tok(idx::BACKGROUND_BASE_LOWER)))
        .hover(|s| s.bg(c(tok(idx::BACKGROUND_MOD_SUBTLE))))
        .cursor_pointer()
        .flex()
        .items_center()
        .child(div().size(z(32.)).flex_none().rounded_full().bg(c(tok(idx::BACKGROUND_BASE_LOWEST))).flex().items_center().justify_center().child(gpui::svg().path(phoenix_theme::icons::path("members")).size(z(20.)).text_color(c(tok(idx::TEXT_SUBTLE)))))
        .child(
            div()
                .ml(z(16.))
                .flex_1()
                .flex()
                .flex_col()
                .child(text(phoenix_i18n::t!("gs.roles.default"), 16., 20., FontWeight::SEMIBOLD, idx::TEXT_SUBTLE).mb(z(4.)))
                .child(text(phoenix_i18n::t!("gs.roles.default_desc"), 12., 16., FontWeight::NORMAL, idx::TEXT_SUBTLE)),
        )
        .child(gpui::svg().path(phoenix_theme::icons::path("chevron-right")).size(z(24.)).text_color(c(tok(idx::ICON_SUBTLE))))
        .a11y_button(|| phoenix_i18n::t!("gs.roles.default"))
        .on_click(cx.listener(move |a, _, _, cx| open_editor(everyone, true, false, a, cx)));
    if roles.is_empty() {
        return div()
            .flex()
            .flex_col()
            .pb(z(80.))
            .child(kit::h2(phoenix_i18n::t!("modview.roles")))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .text_center()
                    .child(gpui::img(EMPTY_ROLES_ART).mt(z(12.)).mb(z(32.)).w(z(288.)).h(z(192.)))
                    .child(text(phoenix_i18n::t!("gs.roles.empty_title"), 24., 32., FontWeight::SEMIBOLD, idx::TEXT_STRONG))
                    .child(text(phoenix_i18n::t!("gs.roles.desc"), 16., 20., FontWeight::NORMAL, idx::TEXT_DEFAULT).mt(z(8.)))
                    .child(phoenix_ui_kit::controls::button("ss-role-create-empty", phoenix_i18n::t!("gs.roles.create"), BtnKind::Primary).mt(z(16.)).on_click(cx.listener(move |a, _, _, cx| {
                        let w = phoenix_backend::guard::GuardedWrite::create_role(guild, &phoenix_i18n::t!("gs.roles.new_name"));
                        a.blocked_write(w, cx);
                    }))),
            )
            .child(div().my(z(32.)).h(z(1.)).bg(c(tok(idx::BORDER_SUBTLE))))
            .child(default_card)
            .into_any_element();
    }
    let search = div()
        .mt(z(32.))
        .flex()
        .items_center()
        .gap(z(16.))
        .child(kit::search_box(s.inputs.get("role_search")).flex_1())
        .child(kit::btn_sm("ss-role-create", phoenix_i18n::t!("gs.roles.create"), BtnKind::Primary).on_click(cx.listener(move |a, _, _, cx| {
            let w = phoenix_backend::guard::GuardedWrite::create_role(guild, &phoenix_i18n::t!("gs.roles.new_name"));
            a.blocked_write(w, cx);
        })));
    let help = div()
        .mt(z(8.))
        .flex()
        .flex_col()
        .text_size(z(14.))
        .line_height(z(18.))
        .text_color(c(tok(idx::TEXT_DEFAULT)))
        .child(phoenix_i18n::t!("gs.roles.help"))
        .child(div().text_color(c(tok(idx::TEXT_LINK))).child(phoenix_i18n::t!("gs.roles.help_link")));
    let shown: Vec<&Value> = roles.iter().filter(|r| q.is_empty() || kit::s(r, "name").to_lowercase().contains(&q)).collect();
    let header = div()
        .ml(z(-32.))
        .mr(z(-8.))
        .pr(z(8.))
        .mb(z(8.))
        .flex()
        .child(div().w(z(32.)).flex_none())
        .child(text(phoenix_i18n::t!("gs.roles.count", n = roles.len()), 14., 18., FontWeight::SEMIBOLD, idx::TEXT_DEFAULT).w(z(273.)))
        .child(div().ml(z(16.)).w(z(112.)).flex().justify_end().child(text(phoenix_i18n::t!("gs.roles.members"), 14., 18., FontWeight::SEMIBOLD, idx::TEXT_DEFAULT)));
    let drag = s.drag.as_ref().map(|d| (d.id, d.over));
    let order: Vec<u64> = roles.iter().map(|r| kit::n(r, "id")).collect();
    let searching = !q.is_empty();
    let src = drag.and_then(|(id, _)| order.iter().position(|x| *x == id));
    let over_ix = drag.map_or(usize::MAX, |d| d.1);
    let mut table = div().mt(z(32.)).flex().flex_col().child(header);
    let last = shown.len().saturating_sub(1);
    for (i, r) in shown.iter().enumerate() {
        let id = kit::n(r, "id");
        let lock = locked(app, s, r);
        let droppable = can_drop_on(app, s, r);
        let is_src = drag.is_some_and(|(d, _)| d == id);
        let reason = lock_reason(app, s, r);
        let menu = has_menu(app, s, r);
        let count = counts.get(id.to_string()).and_then(Value::as_u64).unwrap_or(0);
        let group: SharedString = format!("ss-role-{id}").into();
        let order2 = order.clone();
        let row = div()
            .id(("ss-role", id as usize))
            .group(group.clone())
            .relative()
            .h(z(61.))
            .pt(z(1.))
            .ml(z(-32.))
            .mr(z(-8.))
            .pr(z(8.))
            .rounded(z(4.))
            .flex()
            .items_center()
            .cursor_pointer()
            .when(drag.is_none(), |d| d.hover(|s| s.bg(c(tok(idx::INTERACTIVE_BACKGROUND_HOVER)))))
            .child(div().absolute().top_0().left(z(32.)).right(z(8.)).h(z(1.)).bg(c(tok(idx::BORDER_SUBTLE))).group_hover(group.clone(), |s| s.bg(gpui::transparent_black())))
            .when(i == last, |d| d.child(div().absolute().bottom(z(-1.)).left(z(32.)).right(z(8.)).h(z(1.)).bg(c(tok(idx::BORDER_SUBTLE)))))
            .when_some(drop_edge(src, over_ix, i), |d, before| d.child(drop_bar(before, (32., 8.))))
            .child(
                div()
                    .id(("ss-role-drag", id as usize))
                    .w(z(32.))
                    .flex_none()
                    .p(z(8.))
                    .invisible()
                    .when(!lock && !searching && drag.is_none(), |d| d.group_hover(group.clone(), |s| s.visible()))
                    .child(gpui::svg().path(phoenix_theme::icons::path("server/drag")).size(z(16.)).text_color(c(tok(idx::INTERACTIVE_TEXT_DEFAULT))))
                    .when(!lock && !searching, |d| {
                        d.on_mouse_down(gpui::MouseButton::Left, cx.listener(move |_, _, _, cx| {
                            with_state(|s| s.drag = Some(Drag { id, over: i }));
                            cx.notify();
                        }))
                    }),
            )
            .child(
                div()
                    .w(z(273.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .min_w_0()
                    .child(if is_linked_role(r) { div().mr(z(10.)).child(linked_badge(colors_of(r).primary, 24.)) } else { div().mr(z(8.)).child(role_icon(s.guild.0, r, 24.)) })
                    .child(text(kit::s(r, "name"), 16., 20., FontWeight::MEDIUM, idx::TEXT_STRONG).truncate().min_w_0())
                    .when_some(reason, |d, tip| {
                        d.child(div().id(("ss-role-lock", id as usize)).ml(z(4.)).flex_none().tooltip(phoenix_ui_kit::tooltip::tip(tip)).child(gpui::svg().path(phoenix_theme::icons::path("lock")).size(z(16.)).text_color(c(tok(idx::TEXT_MUTED)))))
                    }),
            )
            .child(
                div()
                    .id(("ss-role-count", id as usize))
                    .ml(z(16.))
                    .w(z(112.))
                    .h_full()
                    .flex()
                    .items_center()
                    .justify_end()
                    .gap(z(4.))
                    .text_color(c(tok(idx::INTERACTIVE_TEXT_DEFAULT)))
                    .hover(|s| s.text_color(c(tok(idx::INTERACTIVE_TEXT_HOVER))))
                    .child(text(count.to_string(), 16., 20., FontWeight::NORMAL, idx::INTERACTIVE_TEXT_DEFAULT))
                    .child(gpui::svg().path(phoenix_theme::icons::path("user")).size(z(20.)).text_color(c(tok(idx::INTERACTIVE_TEXT_DEFAULT))))
                    .tooltip(phoenix_ui_kit::tooltip::tip(phoenix_i18n::t!("gs.roles.view_members")))
                    .a11y_button(|| format!("{}, {count}", phoenix_i18n::t!("gs.roles.view_members")).into())
                    .on_click(cx.listener(move |a, _, _, cx| {
                        cx.stop_propagation();
                        open_editor(id, false, true, a, cx)
                    })),
            )
            .child(
                div()
                    .ml(z(16.))
                    .flex_1()
                    .flex()
                    .justify_end()
                    .gap(z(8.))
                    .child(kit::icon_btn(("ss-role-edit", id as usize), if lock { "chat/eye" } else { "pen" }, 40., 20., false).tooltip(phoenix_ui_kit::tooltip::tip(if lock { phoenix_i18n::t!("gs.roles.view") } else { phoenix_i18n::t!("gs.roles.edit") })).a11y_button(|| phoenix_i18n::t!(if lock { "gs.roles.view" } else { "gs.roles.edit" })))
                    .child(if menu {
                        kit::icon_btn(("ss-role-more", id as usize), "more-horizontal", 40., 20., false).tooltip(phoenix_ui_kit::tooltip::tip(phoenix_i18n::t!("gs.roles.more"))).a11y_button(|| phoenix_i18n::t!("gs.roles.more")).on_click(move |ev, w, cx| {
                            cx.stop_propagation();
                            open_role_menu(phoenix_model::Id(guild), id, ev.position(), w)
                        })
                    } else {
                        kit::icon_btn(("ss-role-more", id as usize), "more-horizontal", 40., 20., false).opacity(0.5).cursor_not_allowed()
                    }),
            )
            .when(menu, |d| {
                d.on_mouse_down(gpui::MouseButton::Right, move |ev, w, cx| {
                    cx.stop_propagation();
                    open_role_menu(phoenix_model::Id(guild), id, ev.position, w)
                })
            })
            .when(is_src, |d| d.child(div().absolute().inset_0().rounded(z(4.)).bg(c(tok(idx::BACKGROUND_BASE_LOW))).child(div().size_full().rounded(z(4.)).bg(c(tok(idx::INTERACTIVE_BACKGROUND_HOVER))))))
            .on_mouse_move(cx.listener(move |_, _, _, cx| {
                if !droppable {
                    return;
                }
                let changed = with_state(|s| match s.drag.as_mut() {
                    Some(d) if d.over != i => {
                        d.over = i;
                        true
                    }
                    _ => false,
                })
                .unwrap_or(false);
                if changed {
                    cx.notify();
                }
            }))
            .on_mouse_up(gpui::MouseButton::Left, cx.listener(move |_, _, _, cx| {
                with_state(|s| {
                    if droppable {
                        drop_role(s, &order2)
                    } else {
                        s.drag = None
                    }
                });
                cx.notify();
            }))
            .a11y_button(|| kit::s(r, "name").into())
            .on_click(cx.listener(move |a, _, _, cx| open_editor(id, false, false, a, cx)));
        table = table.child(row);
    }
    if shown.is_empty() {
        table = table.child(
            div()
                .h(z(61.))
                .pt(z(1.))
                .ml(z(-32.))
                .mr(z(-8.))
                .pr(z(8.))
                .flex()
                .items_center()
                .text_color(c(tok(idx::TEXT_MUTED)))
                .child(div().w(z(32.)).flex_none())
                .child(gpui::svg().path(phoenix_theme::icons::path("members")).size(z(24.)).text_color(c(tok(idx::TEXT_MUTED))))
                .child(text(phoenix_i18n::t!("gs.roles.none"), 16., 20., FontWeight::SEMIBOLD, idx::TEXT_MUTED).ml(z(8.))),
        );
    }
    div()
        .flex()
        .flex_col()
        .child(kit::h2(phoenix_i18n::t!("menu.gs.roles")))
        .child(text(phoenix_i18n::t!("gs.roles.desc"), 14., 18., FontWeight::NORMAL, idx::TEXT_DEFAULT).mb(z(16.)))
        .child(default_card)
        .child(search)
        .child(help)
        .child(table)
        .into_any_element()
}

pub fn has_changes(e: &Editor, cx: &gpui::App) -> bool {
    e.edit(cx).is_some() || e.links.is_some()
}

fn park_draft(s: &mut State, cx: &gpui::App) -> Option<Editor> {
    let e = s.role.take()?;
    if has_changes(&e, cx) {
        s.role_drafts.retain(|d| d.id != e.id);
        s.role_drafts.push(e);
        None
    } else {
        Some(e)
    }
}

fn drop_role(s: &mut State, order: &[u64]) {
    let Some(d) = s.drag.take() else { return };
    let next = move_role(order, d.id, d.over);
    if next == order {
        return;
    }
    let mut v: Vec<&Value> = s.list("roles").iter().filter(|r| kit::n(r, "id") != s.guild.0).collect();
    v.sort_by_key(|r| std::cmp::Reverse(role_rank(r)));
    let base: Vec<u64> = v.iter().map(|r| kit::n(r, "id")).collect();
    s.role_order = (next != base).then_some(next);
}

fn side<H: ModalsHost>(app: &H, s: &State, cur: u64, cx: &mut Cx<H>) -> AnyElement {
    let roles = sorted_roles(s);
    let mut list = div().flex().flex_col();
    let mut all: Vec<Value> = roles;
    if let Some(e) = s.list("roles").iter().find(|r| kit::n(r, "id") == s.guild.0) {
        all.push(e.clone());
    }
    let guild = s.guild;
    let drag = s.drag.as_ref().map(|d| (d.id, d.over));
    let order: Vec<u64> = all.iter().map(|r| kit::n(r, "id")).filter(|id| *id != s.guild.0).collect();
    let src = drag.and_then(|(id, _)| order.iter().position(|x| *x == id));
    let over_ix = drag.map_or(usize::MAX, |d| d.1);
    for (i, r) in all.into_iter().enumerate() {
        let id = kit::n(&r, "id");
        let on = id == cur;
        let reason = lock_reason(app, s, &r);
        let droppable = can_drop_on(app, s, &r);
        let everyone = id == s.guild.0;
        let movable = droppable;
        let menu = has_menu(app, s, &r);
        let order2 = order.clone();
        list = list.child(
            div()
                .id(("ss-role-side", id as usize))
                .relative()
                .h(z(34.))
                .mb(z(4.))
                .ml(z(-6.))
                .px(z(10.))
                .rounded(z(8.))
                .flex()
                .items_center()
                .gap(z(4.))
                .cursor_pointer()
                .when(on, |d| d.bg(c(tok(idx::BACKGROUND_MOD_STRONG))))
                .when(!on, |d| d.hover(|s| s.bg(c(tok(idx::BACKGROUND_MOD_SUBTLE)))))
                .child(div().mx(z(4.)).child(if is_linked_role(&r) { linked_badge(colors_of(&r).primary, 12.) } else { circle(&colors_of(&r), 12.) }))
                .when_some(reason, |d, tip| {
                    d.child(div().id(("ss-role-side-lock", id as usize)).ml(z(4.)).flex_none().tooltip(phoenix_ui_kit::tooltip::tip(tip)).child(gpui::svg().path(phoenix_theme::icons::path("lock")).size(z(16.)).text_color(c(tok(idx::INTERACTIVE_TEXT_DEFAULT)))))
                })
                .child(text(kit::s(&r, "name"), 14., 18., FontWeight::MEDIUM, if everyone { idx::TEXT_STRONG } else { idx::INTERACTIVE_TEXT_ACTIVE }).truncate().min_w_0())
                .when_some(drop_edge(src, over_ix, i), |d, before| d.child(drop_bar(before, (0., 0.))))
                .when(movable, |d| {
                    d.on_mouse_down(gpui::MouseButton::Left, cx.listener(move |_, _, _, cx| {
                        with_state(|s| s.drag = Some(Drag { id, over: i }));
                        cx.notify();
                    }))
                })
                .when(droppable, |d| {
                    d.on_mouse_move(cx.listener(move |_, _, _, cx| {
                        let changed = with_state(|s| match s.drag.as_mut() {
                            Some(d) if d.over != i => {
                                d.over = i;
                                true
                            }
                            _ => false,
                        })
                        .unwrap_or(false);
                        if changed {
                            cx.notify();
                        }
                    }))
                })
                .on_mouse_up(gpui::MouseButton::Left, cx.listener(move |_, _, _, cx| {
                    with_state(|s| {
                        if droppable {
                            drop_role(s, &order2)
                        } else {
                            s.drag = None
                        }
                    });
                    cx.notify();
                }))
                .when(menu, |d| {
                    d.on_mouse_down(gpui::MouseButton::Right, move |ev, w, cx| {
                        cx.stop_propagation();
                        open_role_menu(guild, id, ev.position, w)
                    })
                })
                .a11y_selected(gpui::Role::Tab, on, || kit::s(&r, "name").into())
                .on_click(cx.listener(move |a, _, _, cx| {
                    if !on {
                        open_editor(id, everyone, false, a, cx)
                    }
                })),
        );
    }
    div()
        .w(z(232.))
        .flex_none()
        .border_r_1()
        .border_color(c(tok(idx::BORDER_SUBTLE)))
        .flex()
        .flex_col()
        .child(
            div()
                .ml(z(16.))
                .mr(z(8.))
                .mb(z(8.))
                .pt(z(60.))
                .px(z(8.))
                .pb(z(16.))
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .id("ss-role-back")
                        .flex()
                        .items_center()
                        .cursor_pointer()
                        .child(gpui::svg().path(phoenix_theme::icons::path("nav/back")).size(z(24.)).text_color(c(tok(idx::TEXT_DEFAULT))))
                        .child(text(phoenix_i18n::t!("gs.role.back"), 16., 20., FontWeight::SEMIBOLD, idx::TEXT_DEFAULT).ml(z(8.)))
                        .a11y_button(|| phoenix_i18n::t!("gs.role.back"))
                        .on_click(cx.listener(|_, _, _, cx| {
                            with_state(|s| {
                                park_draft(s, cx);
                            });
                            cx.notify();
                        })),
                )
                .child(
                    div()
                        .id("ss-role-side-create")
                        .cursor_pointer()
                        .tooltip(phoenix_ui_kit::tooltip::tip(phoenix_i18n::t!("gs.roles.create")))
                        .child(gpui::svg().path(phoenix_theme::icons::path("plus")).size(z(20.)).text_color(c(tok(idx::TEXT_STRONG))))
                        .a11y_button(|| phoenix_i18n::t!("gs.roles.create"))
                        .on_click(cx.listener(move |a, _, _, cx| {
                            with_state(|s| {
                                if let Some(e) = s.role.as_mut()
                                    && !e.everyone
                                {
                                    e.tab = Tab::Display;
                                }
                            });
                            let w = phoenix_backend::guard::GuardedWrite::create_role(guild.0, &phoenix_i18n::t!("gs.roles.new_name"));
                            a.blocked_write(w, cx);
                        })),
                ),
        )
        .child(div().pl(z(40.)).pr(z(16.)).pb(z(96.)).child(list))
        .into_any_element()
}

fn tabs<H: ModalsHost>(e: &Editor, cx: &mut Cx<H>) -> AnyElement {
    let count = e.members.as_ref().map_or(0, Vec::len);
    let items: Vec<(Tab, SharedString)> = if e.everyone {
        vec![(Tab::Permissions, phoenix_i18n::t!("gs.role.tab_perms"))]
    } else {
        vec![
            (Tab::Display, phoenix_i18n::t!("gs.role.tab_display")),
            (Tab::Permissions, phoenix_i18n::t!("gs.role.tab_perms")),
            (Tab::Links, phoenix_i18n::t!("gs.role.tab_links")),
            (Tab::Members, phoenix_i18n::t!("gs.role.tab_members", n = count)),
        ]
    };
    let mut bar = div().mt(z(16.)).mb(z(-2.)).flex().border_b_1().border_color(c(tok(idx::BORDER_SUBTLE)));
    for (i, (t, label)) in items.into_iter().enumerate() {
        let on = e.tab == t;
        bar = bar.child(
            div()
                .id(("ss-role-tab", i))
                .a11y_selected(gpui::Role::Tab, on, || label.clone())
                .relative()
                .when(i > 0, |d| d.ml(z(30.)))
                .mr(z(32.))
                .pb(z(16.))
                .mb(z(-1.))
                .cursor_pointer()
                .text_size(z(16.))
                .line_height(z(14.8))
                .font_weight(FontWeight::MEDIUM)
                .text_color(c(tok(if on { idx::TEXT_BRAND } else { idx::TEXT_SUBTLE })))
                .hover(|s| s.text_color(c(tok(idx::TEXT_STRONG))))
                .child(label)
                .when(on, |d| d.child(div().absolute().bottom(z(-1.)).left_0().right_0().h(z(2.)).rounded_t(z(2.)).bg(c(tok(idx::TEXT_BRAND)))))
                .on_click(cx.listener(move |_, _, _, cx| {
                    with_state(|s| {
                        if let Some(e) = s.role.as_mut() {
                            e.tab = t;
                        }
                    });
                    cx.notify();
                })),
        );
    }
    bar.into_any_element()
}

pub const ADMINISTRATOR_BIT: u32 = 3;

pub fn effective_perms(owner: bool, guild: u64, roles: &[Value], mine: &[u64], over: Option<(u64, u64)>) -> u64 {
    if owner {
        return u64::MAX;
    }
    let p = roles
        .iter()
        .filter(|r| {
            let id = kit::n(r, "id");
            id == guild || mine.contains(&id)
        })
        .fold(0u64, |acc, r| {
            let id = kit::n(r, "id");
            acc | over.filter(|(o, _)| *o == id).map_or_else(|| kit::n(r, "permissions"), |(_, p)| p)
        });
    if p & (1u64 << ADMINISTRATOR_BIT) != 0 { u64::MAX } else { p }
}

pub struct PermCtx {
    pub owner: bool,
    pub guild: u64,
    pub role: u64,
    pub roles: Vec<Value>,
    pub mine: Vec<u64>,
    pub locked: bool,
}

impl PermCtx {
    fn eff(&self, over: Option<(u64, u64)>) -> u64 {
        effective_perms(self.owner, self.guild, &self.roles, &self.mine, over)
    }

    pub fn perm_block(&self, bit: u32, role_perms: u64) -> Option<&'static str> {
        let b = 1u64 << bit;
        if self.eff(None) & b == 0 {
            Some("gs.role.perm_not_yours")
        } else if self.eff(Some((self.role, role_perms & !b))) & b == 0 {
            Some("gs.role.perm_self_remove")
        } else {
            None
        }
    }

    pub fn clear_block(&self) -> Option<&'static str> {
        (self.eff(None) != self.eff(Some((self.role, 0)))).then_some("gs.role.clear_self")
    }

    pub fn clear_disabled(&self, role_perms: u64) -> bool {
        role_perms == 0 || self.locked || self.clear_block().is_some()
    }
}

fn perm_ctx<H: ModalsHost>(app: &H, s: &State, e: &Editor) -> PermCtx {
    let roles = s.list("roles").to_vec();
    let lock = roles.iter().find(|r| kit::n(r, "id") == e.id).is_some_and(|r| !e.everyone && locked(app, s, r));
    PermCtx { owner: is_owner(app, s), guild: s.guild.0, role: e.id, roles, mine: my_role_ids(app, s), locked: lock }
}

fn perm_row<H: ModalsHost>(bit: u32, on: bool, block: Option<&'static str>, locked: bool, cx: &mut Cx<H>) -> AnyElement {
    let off = locked || block.is_some();
    let row = div()
        .id(("ss-perm", bit as usize))
        .a11y_toggle(gpui::Role::Switch, on, || phoenix_i18n::t!(&format!("gs.perm.p{bit}")))
        .flex()
        .gap(z(24.))
        .when(!off, |d| d.cursor_pointer().group(phoenix_ui_kit::controls::SWITCH_ROW))
        .child(labels(phoenix_i18n::t!(&format!("gs.perm.p{bit}")), Some(phoenix_i18n::t!(&format!("gs.perm.p{bit}_desc")))).flex_1());
    let sw = div().id(("ss-perm-swrap", bit as usize)).flex_none().child(phoenix_ui_kit::controls::switch(("ss-perm-sw", bit as usize), on));
    let sw = match block.filter(|_| !locked) {
        Some(k) => sw.opacity(0.5).cursor_not_allowed().tooltip(phoenix_ui_kit::tooltip::tip(phoenix_i18n::t!(k))),
        None if locked => sw.opacity(0.5).cursor_not_allowed(),
        None => sw,
    };
    row.child(sw)
        .on_click(cx.listener(move |_, _, _, cx| {
            if off {
                return;
            }
            with_state(|s| {
                if let Some(e) = s.role.as_mut() {
                    e.perms ^= 1u64 << bit;
                }
            });
            cx.notify();
        }))
        .into_any_element()
}

pub fn perm_matches(bit: u32, q: &str) -> bool {
    q.is_empty() || phoenix_i18n::t!(&format!("gs.perm.p{bit}")).to_lowercase().contains(q) || phoenix_i18n::t!(&format!("gs.perm.p{bit}_desc")).to_lowercase().contains(q)
}

fn permissions<H: ModalsHost>(app: &H, s: &State, e: &Editor, cx: &mut Cx<H>) -> AnyElement {
    let q = kit::input_value(e.perm_search.as_ref(), cx).trim_start().to_lowercase();
    let pc = perm_ctx(app, s, e);
    let clear_off = pc.clear_disabled(e.perms);
    let clear_tip = pc.clear_block();
    let clear = disabled_when(
        div().id("ss-perm-clear").cursor_pointer().child(text(phoenix_i18n::t!("gs.role.clear_perms"), 14., 18., FontWeight::SEMIBOLD, idx::TEXT_LINK)),
        clear_off,
    )
    .when_some(clear_tip, |d, k| d.tooltip(phoenix_ui_kit::tooltip::tip(phoenix_i18n::t!(k))))
    .a11y_button(|| phoenix_i18n::t!("gs.role.clear_perms"))
    .on_click(cx.listener(move |_, _, _, cx| {
        if clear_off {
            return;
        }
        with_state(|s| {
            if let Some(e) = s.role.as_mut() {
                e.perms = 0;
            }
        });
        cx.notify();
    }));
    let mut col = div().flex().flex_col().child(kit::search_box(e.perm_search.as_ref()));
    let sections: Vec<(&str, Vec<u32>)> = PERMS.iter().map(|(t, bits)| (*t, bits.iter().copied().filter(|b| perm_matches(*b, &q)).collect::<Vec<u32>>())).filter(|(_, b)| !b.is_empty()).collect();
    if sections.is_empty() {
        return col
            .child(div().mt(z(32.)).flex().justify_center().child(text(phoenix_i18n::t!("gs.role.perm_none_found"), 14., 18., FontWeight::NORMAL, idx::TEXT_MUTED)))
            .into_any_element();
    }
    col = col.child(div().mt(z(32.)).flex().justify_end().child(clear));
    for (si, (title, shown)) in sections.iter().enumerate() {
        let mut fs = div().flex().flex_col().when(si > 0, |d| d.mt(z(56.))).when(si == 0, |d| d.mt(z(-18.))).child(text(phoenix_i18n::t!(title), 20., 24., FontWeight::MEDIUM, idx::TEXT_STRONG).mb(z(12.)));
        for (j, b) in shown.iter().enumerate() {
            if j > 0 {
                fs = fs.child(div().my(z(24.)).h(z(1.)).bg(c(tok(idx::BORDER_SUBTLE))));
            }
            fs = fs.child(perm_row(*b, e.perms & (1u64 << b) != 0, pc.perm_block(*b, e.perms), pc.locked, cx));
        }
        col = col.child(fs);
    }
    col.into_any_element()
}

const WUMPUS_AVATAR: &str = "https://cdn.discordapp.com/assets/content/2532e8cd0600ccfbc61ff81c21959bde90a6645d0e71644a92f6cde5bfc48439.png";
const DEFAULT_ROLE_ICON_DARK: &str = "https://discord.com/assets/6263c90899ad6dae.svg";
const DEFAULT_ROLE_ICON_LIGHT: &str = "https://discord.com/assets/36799e0a695f945e.svg";

pub fn style_preset(style: Style) -> RoleColors {
    match style {
        Style::Solid => RoleColors { primary: 0x99_AAB5, secondary: None, tertiary: None },
        Style::Gradient => RoleColors { primary: 0x9E_6BFF, secondary: Some(0x9F_C1FF), tertiary: None },
        Style::Holographic => HOLOGRAPHIC,
    }
}

fn preview_icon(guild: u64, role: &Value, e: &Editor, size: f32) -> AnyElement {
    if has_icon(role, e) {
        return draft_icon(guild, role, e, size);
    }
    let src = if phoenix_theme::is_light() { DEFAULT_ROLE_ICON_LIGHT } else { DEFAULT_ROLE_ICON_DARK };
    gpui::img(SharedString::new_static(src)).size(z(size)).flex_none().into_any_element()
}

fn style_card<H: ModalsHost>(i: usize, style: Style, label: SharedString, guild: u64, role: &Value, e: &Editor, cx: &mut Cx<H>) -> AnyElement {
    let on = style_of(&e.colors) == style;
    let preset = style_preset(style);
    let name: AnyElement = match preview_stops(&preset) {
        Some(st) => (super::hooks::get().name_text)("Wumpus".into(), 16., Some(st)),
        None => text("Wumpus", 16., 22., FontWeight::MEDIUM, idx::TEXT_STRONG).text_color(c(preset.primary)).into_any_element(),
    };
    let now = chrono::Local::now().format("%H:%M").to_string();
    let spoken = label.clone();
    let message = div()
        .relative()
        .h(z(86.8))
        .rounded_t(z(6.))
        .bg(c(tok(idx::BACKGROUND_BASE_LOWEST)))
        .overflow_hidden()
        .child(
            div()
                .absolute()
                .left(z(20.))
                .top(z(10.))
                .w(z(209.))
                .flex()
                .flex_col()
                .child(
                    div()
                        .h(z(22.))
                        .flex()
                        .justify_center()
                        .items_center()
                        .whitespace_nowrap()
                        .child(name)
                        .child(div().ml(z(4.)).child(preview_icon(guild, role, e, 20.)))
                        .child(div().ml(z(4.)).text_size(z(12.)).line_height(z(22.)).font_weight(FontWeight::MEDIUM).text_color(c(tok(idx::TEXT_MUTED))).child(now)),
                )
                .child(div().mt(z(0.8)).w_full().text_center().text_size(z(16.)).line_height(z(22.)).font_weight(FontWeight::MEDIUM).text_color(c(tok(idx::TEXT_DEFAULT))).child(phoenix_i18n::t!("gs.role.preview_msg"))),
        )
        .child(gpui::img(SharedString::new_static(WUMPUS_AVATAR)).absolute().left(z(12.)).top(z(14.)).size(z(40.)).rounded_full())
        .child(
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .right_0()
                .w(z(40.))
                .bg(gpui::linear_gradient(90., gpui::linear_color_stop(c(tok(idx::BACKGROUND_BASE_LOWEST)).opacity(0.), 0.), gpui::linear_color_stop(c(tok(idx::BACKGROUND_BASE_LOWEST)), 1.))),
        );
    div()
        .id(("ss-role-style", i))
        .w(z(142.))
        .flex_none()
        .bg(c(tok(idx::BACKGROUND_BASE_LOW)))
        .rounded(z(8.))
        .border_2()
        .border_color(if on { c(tok(idx::CONTROL_BRAND_FOREGROUND_NEW)) } else { gpui::transparent_black() })
        .when(on, |d| d.bg(c(tok(idx::BACKGROUND_MOD_SUBTLE))))
        .overflow_hidden()
        .cursor_pointer()
        .flex()
        .flex_col()
        .child(message)
        .child(
            div()
                .h(z(29.6))
                .flex()
                .items_center()
                .justify_center()
                .bg(c(tok(if on { idx::BACKGROUND_MOD_SUBTLE } else { idx::BACKGROUND_SURFACE_HIGHER })))
                .rounded_b(z(6.))
                .child(text(label, 13.3, 16., FontWeight::MEDIUM, if on { idx::INTERACTIVE_TEXT_ACTIVE } else { idx::TEXT_SUBTLE })),
        )
        .a11y_toggle(gpui::Role::RadioButton, on, || spoken.clone())
        .on_click(cx.listener(move |_, _, _, cx| {
            with_state(|s| {
                if let Some(e) = s.role.as_mut() {
                    e.colors = match style {
                        Style::Solid => RoleColors { primary: e.colors.primary, secondary: None, tertiary: None },
                        Style::Gradient => RoleColors { primary: e.colors.primary, secondary: Some(e.colors.secondary.filter(|_| e.colors != HOLOGRAPHIC).unwrap_or(0xFF4FB6)), tertiary: None },
                        Style::Holographic => HOLOGRAPHIC,
                    };
                }
            });
            cx.notify();
        }))
        .into_any_element()
}

fn swatch<H: ModalsHost>(id: (&'static str, usize), bg: gpui::Background, on: bool, set: RoleColors, cx: &mut Cx<H>) -> AnyElement {
    let spoken_color: SharedString = format!("#{:06x}", set.primary).into();
    div()
        .id(id)
        .w(z(40.))
        .h(z(20.))
        .rounded(z(8.))
        .bg(bg)
        .cursor_pointer()
        .when(on, |d| d.border_2().border_color(gpui::white()))
        .a11y_toggle(gpui::Role::RadioButton, on, || spoken_color.clone())
        .on_click(cx.listener(move |_, _, _, cx| {
            with_state(|s| {
                if let Some(e) = s.role.as_mut() {
                    e.colors = set;
                }
            });
            cx.notify();
        }))
        .into_any_element()
}

fn color_picker<H: ModalsHost>(e: &Editor, cx: &mut Cx<H>) -> AnyElement {
    let style = style_of(&e.colors);
    let custom_bg: gpui::Background = match style {
        Style::Gradient => gpui::linear_gradient(90., gpui::linear_color_stop(c(e.colors.primary), 0.), gpui::linear_color_stop(c(e.colors.secondary.unwrap_or(e.colors.primary)), 1.)),
        _ => c(if e.colors.primary == 0 { 0x99AAB5 } else { e.colors.primary }).into(),
    };
    let gradient = style == Style::Gradient;
    let colors = e.colors;
    let open = move |i: usize, window: &mut gpui::Window, cx: &mut gpui::App| {
        let key = if i == 0 { "role-0" } else { "role-1" };
        let cur = if i == 0 { colors.primary } else { colors.secondary.unwrap_or(colors.primary) };
        crate::color_popout::toggle(
            key,
            cur,
            false,
            move |v, cx| {
                with_state(|s| {
                    if let Some(e) = s.role.as_mut() {
                        e.colors = match (gradient, i) {
                            (false, _) => RoleColors { primary: v, secondary: None, tertiary: None },
                            (true, 0) => RoleColors { primary: v, ..e.colors },
                            (true, _) => RoleColors { secondary: Some(v), ..e.colors },
                        };
                    }
                });
                cx.refresh_windows();
            },
            window,
            cx,
        );
    };
    let dropper = |i: usize, col: u32, cx: &mut Cx<H>| {
        let key = if i == 0 { "role-0" } else { "role-1" };
        div()
            .id(("ss-role-dropper", i))
            .relative()
            .size(z(34.))
            .rounded_full()
            .bg(gpui::white())
            .flex()
            .items_center()
            .justify_center()
            .when(gradient, |d| {
                d.cursor_pointer().a11y_button(|| phoenix_i18n::t!(if i == 0 { "a11y.color_primary" } else { "a11y.color_secondary" })).on_click(cx.listener(move |_, _, window, cx| {
                    cx.stop_propagation();
                    open(i, window, cx);
                    cx.notify();
                }))
            })
            .child(div().size(z(32.)).rounded_full().bg(c(col)).flex().items_center().justify_center().child(gpui::svg().path(phoenix_theme::icons::path("server/dropper")).size(z(14.)).text_color(gpui::white())))
            .when(gradient, |d| d.children(crate::color_popout::render(key, (34., 34.))))
    };
    let custom = div()
        .id("ss-role-custom")
        .relative()
        .w(z(154.))
        .h(z(50.))
        .flex_none()
        .rounded(z(4.))
        .bg(custom_bg)
        .px(z(8.))
        .flex()
        .items_center()
        .justify_between()
        .child(dropper(0, e.colors.primary, cx))
        .when(gradient, |d| d.child(dropper(1, e.colors.secondary.unwrap_or(e.colors.primary), cx)))
        .when(!gradient, |d| {
            d.cursor_pointer()
                .a11y_button(|| phoenix_i18n::t!("a11y.color_custom"))
                .on_click(cx.listener(move |_, _, window, cx| {
                    open(0, window, cx);
                    cx.notify();
                }))
                .children(crate::color_popout::render("role-0", (154., 50.)))
        });
    let mut rows = div().flex().flex_col().gap(z(10.));
    match style {
        Style::Gradient => {
            for chunk in GRADIENTS.chunks(6).enumerate() {
                let (ri, list) = chunk;
                let mut row = div().flex().gap(z(8.));
                for (j, (_, a, b)) in list.iter().enumerate() {
                    let set = RoleColors { primary: *a, secondary: Some(*b), tertiary: None };
                    row = row.child(swatch(("ss-grad", ri * 6 + j), gpui::linear_gradient(180., gpui::linear_color_stop(c(*a), 0.), gpui::linear_color_stop(c(*b), 1.)), e.colors == set, set, cx));
                }
                rows = rows.child(row);
            }
        }
        _ => {
            for (ri, list) in SOLID.chunks(10).enumerate() {
                let mut row = div().flex().gap(z(8.));
                for (j, col) in list.iter().take(6).enumerate() {
                    let set = RoleColors { primary: *col, secondary: None, tertiary: None };
                    row = row.child(swatch(("ss-solid", ri * 10 + j), c(*col).into(), e.colors == set, set, cx));
                }
                rows = rows.child(row);
            }
        }
    }
    div().flex().gap(z(10.)).when(style != Style::Holographic, |d| d.child(custom).child(rows)).into_any_element()
}

fn required(label: SharedString) -> gpui::Div {
    div().flex().gap(z(4.)).child(text(label, 16., 20., FontWeight::MEDIUM, idx::TEXT_STRONG)).child(text("*", 16., 20., FontWeight::NORMAL, idx::TEXT_FEEDBACK_CRITICAL))
}

fn display<H: ModalsHost>(app: &H, s: &State, e: &Editor, cx: &mut Cx<H>) -> AnyElement {
    let _ = app;
    let role = s.list("roles").iter().find(|r| kit::n(r, "id") == e.id).cloned().unwrap_or(Value::Null);
    let hoist = div()
        .id("ss-role-hoist")
        .flex()
        .gap(z(24.))
        .group(phoenix_ui_kit::controls::SWITCH_ROW)
        .cursor_pointer()
        .child(labels(phoenix_i18n::t!("gs.role.hoist"), None).flex_1())
        .child(phoenix_ui_kit::controls::switch("ss-role-hoist-sw", e.hoist))
        .a11y_toggle(gpui::Role::Switch, e.hoist, || phoenix_i18n::t!("gs.role.hoist"))
        .on_click(cx.listener(|_, _, _, cx| {
            with_state(|s| {
                if let Some(e) = s.role.as_mut() {
                    e.hoist = !e.hoist;
                }
            });
            cx.notify();
        }));
    let mention = div()
        .id("ss-role-mention")
        .flex()
        .gap(z(24.))
        .group(phoenix_ui_kit::controls::SWITCH_ROW)
        .cursor_pointer()
        .child(labels(phoenix_i18n::t!("gs.role.mention"), Some(phoenix_i18n::t!("gs.role.mention_desc"))).flex_1())
        .child(phoenix_ui_kit::controls::switch("ss-role-mention-sw", e.mention))
        .a11y_toggle(gpui::Role::Switch, e.mention, || phoenix_i18n::t!("gs.role.mention"))
        .on_click(cx.listener(|_, _, _, cx| {
            with_state(|s| {
                if let Some(e) = s.role.as_mut() {
                    e.mention = !e.mention;
                }
            });
            cx.notify();
        }));
    let line = || div().my(z(24.)).h(z(1.)).bg(c(tok(idx::BORDER_SUBTLE)));
    div()
        .flex()
        .flex_col()
        .child(div().mt(z(16.)).flex().flex_col().child(required(phoenix_i18n::t!("gs.role.name")).mb(z(8.))).children(e.name.as_ref().map(|i| crate::card::input_box_named(i, Some(phoenix_i18n::t!("gs.role.name"))))))
        .child(line())
        .child(text(phoenix_i18n::t!("gs.role.style"), 16., 20., FontWeight::MEDIUM, idx::TEXT_STRONG).mb(z(8.)))
        .child(
            div()
                .pb(z(8.))
                .flex()
                .gap(z(8.))
                .child(style_card(0, Style::Solid, phoenix_i18n::t!("gs.role.style_solid"), s.guild.0, &role, e, cx))
                .child(style_card(1, Style::Gradient, phoenix_i18n::t!("gs.role.style_gradient"), s.guild.0, &role, e, cx))
                .child(style_card(2, Style::Holographic, phoenix_i18n::t!("gs.role.style_holo"), s.guild.0, &role, e, cx)),
        )
        .child(div().mt(z(24.)).flex().flex_col().child(required(phoenix_i18n::t!("gs.role.color")).mb(z(4.))).child(text(phoenix_i18n::t!("gs.role.color_desc"), 14., 18., FontWeight::NORMAL, idx::TEXT_SUBTLE).mb(z(8.))).child(color_picker(e, cx)))
        .child(
            div()
                .mt(z(16.))
                .flex()
                .flex_col()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(z(8.))
                        .child(text(phoenix_i18n::t!("gs.role.icon"), 16., 20., FontWeight::MEDIUM, idx::TEXT_STRONG))
                        .child(
                            div()
                                .px(z(6.))
                                .rounded(z(8.))
                                .bg(c(tok(idx::BACKGROUND_MOD_SUBTLE)))
                                .flex()
                                .items_center()
                                .gap(z(4.))
                                .child(gpui::svg().path(phoenix_theme::icons::path("boost")).size(z(14.)).text_color(c(0xFF73FA)))
                                .child(text(phoenix_i18n::t!("gs.role.unlocked"), 14., 18., FontWeight::MEDIUM, idx::TEXT_DEFAULT)),
                        ),
                )
                .child(text(phoenix_i18n::t!("gs.role.icon_desc"), 14., 18., FontWeight::NORMAL, idx::TEXT_DEFAULT).mt(z(8.)))
                .child(
                    div()
                        .mt(z(16.))
                        .flex()
                        .items_center()
                        .gap(z(16.))
                        .child(div().size(z(80.)).flex_none().rounded(z(8.)).bg(c(tok(idx::BACKGROUND_BASE_LOWEST))).flex().items_center().justify_center().child(draft_icon(s.guild.0, &role, e, 40.)))
                        .child(phoenix_ui_kit::controls::button("ss-role-icon-pick", phoenix_i18n::t!("gs.role.icon_pick"), BtnKind::Primary).on_click(cx.listener(|a, _, _, cx| pick_role_icon(a, cx))))
                        .when(has_icon(&role, e), |d| {
                            d.child(kit::critical_secondary("ss-role-icon-remove", phoenix_i18n::t!("gs.role.icon_remove")).h(z(40.)).px(z(16.)).on_click(cx.listener(|_, _, _, cx| {
                                with_state(|s| {
                                    if let Some(e) = s.role.as_mut() {
                                        e.icon = Some(IconDraft::Clear);
                                    }
                                });
                                cx.notify();
                            })))
                        }),
                ),
        )
        .child(theme_preview(s.guild.0, &role, e))
        .child(line())
        .child(hoist)
        .child(line())
        .child(mention)
        .child(line())
        .child(
            div()
                .flex()
                .flex_col()
                .child(labels(phoenix_i18n::t!("gs.role.view_as"), Some(phoenix_i18n::t!("gs.role.view_as_desc"))))
                .child(div().mt(z(8.)).flex().child(kit::btn_sm("ss-role-view-as", phoenix_i18n::t!("gs.role.view_as"), BtnKind::Secondary).on_click({
                    let (guild, role) = (s.guild, e.id);
                    cx.listener(move |a, _, _, cx| a.view_as(guild, phoenix_model::Id(role), cx))
                }))),
        )
        .into_any_element()
}

pub static PREVIEW_THEMES: [(&[u32; phoenix_theme::generated::COLOR_COUNT], bool); 4] =
    [(&phoenix_theme::generated::ASH, false), (&phoenix_theme::generated::DARK, false), (&phoenix_theme::generated::ONYX, false), (&phoenix_theme::generated::LIGHT, true)];

fn rgba(v: u32) -> Hsla {
    gpui::Hsla::from(gpui::rgba(v))
}

pub fn preview_stops(colors: &RoleColors) -> Option<[u32; 3]> {
    colors.secondary.map(|s| [colors.primary, s, colors.tertiary.unwrap_or(colors.primary)])
}

fn theme_preview(guild: u64, role: &Value, e: &Editor) -> AnyElement {
    let stops = preview_stops(&e.colors);
    let now = chrono::Local::now().format("%H:%M").to_string();
    let mut out = div().mt(z(16.)).rounded(z(8.)).border_1().border_color(c(tok(idx::BORDER_SUBTLE))).overflow_hidden().flex().flex_col();
    for (n, (table, light)) in PREVIEW_THEMES.iter().enumerate() {
        let col = |i: usize| rgba(table[i]);
        let name: AnyElement = match stops {
            Some(st) => div().child((super::hooks::get().name_text)("Wumpus".into(), 16., Some(st))).into_any_element(),
            None => div()
                .text_size(z(16.))
                .line_height(z(22.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(if e.colors.primary == 0 { col(idx::TEXT_STRONG) } else { c(e.colors.primary) })
                .child("Wumpus")
                .into_any_element(),
        };
        let row = div()
            .py(z(16.))
            .child(
                div()
                    .relative()
                    .pl(z(80.))
                    .pr(z(30.))
                    .py(z(2.))
                    .min_h(z(48.))
                    .child(div().absolute().left(z(20.)).top(z(4.)).size(z(40.)).rounded_full().overflow_hidden().child(gpui::img(SharedString::new_static(WUMPUS_AVATAR)).size(z(40.)).rounded_full()))
                    .child(
                        div()
                            .h(z(22.))
                            .flex()
                            .items_center()
                            .child(name)
                            .child(div().ml(z(4.)).child(role_icon(guild, role, 20.)))
                            .child(div().ml(z(4.)).text_size(z(12.)).line_height(z(22.)).font_weight(FontWeight::MEDIUM).text_color(col(idx::TEXT_MUTED)).child(now.clone())),
                    )
                    .child(div().text_size(z(16.)).line_height(z(22.)).text_color(col(idx::TEXT_DEFAULT)).child(phoenix_i18n::t!("gs.role.preview_message"))),
            );
        let mut wrap = div().id(("ss-role-preview", n)).bg(col(idx::BACKGROUND_BASE_LOW)).flex().flex_col().child(row);
        if *light {
            wrap = wrap.child(
                div()
                    .px(z(16.))
                    .py(z(8.))
                    .bg(col(idx::BACKGROUND_MOD_SUBTLE))
                    .text_size(z(12.))
                    .line_height(z(16.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(col(idx::TEXT_SUBTLE))
                    .child(phoenix_i18n::t!("gs.role.light_notice")),
            );
        }
        out = out.child(wrap);
    }
    out.into_any_element()
}

fn platform_icon(kind: &str, size: f32) -> AnyElement {
    match phoenix_settings_ui::art::connection_icon(kind) {
        Some((url, app_icon)) => gpui::img(SharedString::from(url)).flex_none().size(z(size)).when(app_icon, |i| i.rounded(z(size))).object_fit(gpui::ObjectFit::Contain).into_any_element(),
        None => gpui::svg().path(phoenix_theme::icons::path("chat/link")).flex_none().size(z(size)).text_color(c(tok(idx::ICON_DEFAULT))).into_any_element(),
    }
}

fn disabled_when(d: gpui::Stateful<gpui::Div>, off: bool) -> gpui::Stateful<gpui::Div> {
    if off { d.opacity(0.5).cursor_not_allowed() } else { d }
}

fn open_grid<H: ModalsHost>(off: bool, cx: &mut Cx<H>) -> impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static {
    cx.listener(move |_, _, _, cx| {
        if off {
            return;
        }
        with_state(|s| {
            if let Some(e) = s.role.as_mut() {
                e.links_modal = true;
            }
        });
        cx.notify();
    })
}

fn integrations_call(guild: phoenix_model::Id) -> phoenix_api::rest::guild_server::ServerCall {
    phoenix_api::rest::guild_server::ServerCall::Integrations { guild: sf(guild) }
}

fn link_base(guild: phoenix_model::Id, role: u64) -> Value {
    (super::hooks::get().cached)(guild, &links_call(guild.0, role)).filter(Value::is_array).unwrap_or_else(|| serde_json::json!([]))
}

fn split_link_key(key: &str) -> (&str, &str) {
    key.split_once(':').unwrap_or((key, ""))
}

struct RuleView {
    field: String,
    title: SharedString,
    text: SharedString,
    hook: bool,
    flag: bool,
    op: i64,
}

fn rule_views(key: &str, ints: &Value) -> Vec<RuleView> {
    use super::role_links as rl;
    let (kind, app) = split_link_key(key);
    if kind == rl::APPLICATION {
        return rl::integration_for(ints, app)
            .map(rl::app_rules)
            .unwrap_or_default()
            .into_iter()
            .map(|r| RuleView { field: r.field, title: r.name.into(), text: r.description.into(), hook: false, flag: r.flag, op: r.op })
            .collect();
    }
    rl::rules(kind)
        .iter()
        .map(|r| RuleView {
            field: r.field.to_owned(),
            title: match r.game {
                Some(g) => phoenix_i18n::t!(r.title, gameName = phoenix_i18n::t!(g)),
                None => phoenix_i18n::t!(r.title),
            },
            text: if r.flag { phoenix_i18n::t!(r.text) } else { SharedString::new_static(r.text) },
            hook: !r.flag,
            flag: r.flag,
            op: r.op,
        })
        .collect()
}

pub fn prepare_links<H: ModalsHost>(s: &mut State, window: &mut gpui::Window, cx: &mut Cx<H>) {
    use super::role_links as rl;
    use gpui_component::input::InputEvent;
    let guild = s.guild;
    let Some(role) = s.role.as_ref().map(|e| e.id) else { return };
    let ints = (super::hooks::get().cached)(guild, &integrations_call(guild)).unwrap_or(Value::Null);
    let Some(e) = s.role.as_ref() else { return };
    let groups = e.links.clone().unwrap_or_else(|| link_base(guild, role));
    let items = link_items(&groups);
    let mut want = Vec::new();
    for key in link_kinds(&groups) {
        for r in rule_views(&key, &ints).into_iter().filter(|r| !r.flag) {
            let k = rl::input_key(&key, &r.field);
            if !e.link_inputs.contains_key(&k) {
                let init = rl::shown(rl::value_of(&items, &key, &r.field).as_deref(), r.op);
                want.push((k, key.clone(), r.field, r.op, init));
            }
        }
    }
    for (k, key, field, op, init) in want {
        let i = cx.new(|cx| InputState::new(window, cx));
        i.update(cx, |st, cx| st.set_value(init.to_string(), window, cx));
        let sub = cx.subscribe_in(&i, window, move |_, st, ev: &InputEvent, _, cx| {
            if !matches!(ev, InputEvent::Change) {
                return;
            }
            let Ok(n) = st.read(cx).value().trim().parse::<i64>() else { return };
            let n = n.max(rl::min_for(op));
            with_state(|s| {
                let base = link_base(s.guild, s.role.as_ref().map_or(0, |e| e.id));
                if let Some(e) = s.role.as_mut() {
                    let cur = e.links.clone().unwrap_or(base);
                    if rl::rule_of(&link_items(&cur), &key, &field).is_some() {
                        e.links = Some(set_rule(&cur, &key, &field, Some((op, rl::stored(n, op)))));
                    }
                }
            });
            cx.notify();
        });
        s.subs.push(sub);
        if let Some(e) = s.role.as_mut() {
            e.link_inputs.insert(k, i);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn rule_row<H: ModalsHost>(ix: usize, last: bool, key: &str, r: &RuleView, items: &[Value], input: Option<&Entity<InputState>>, lock: bool, base: Value, cx: &mut Cx<H>) -> AnyElement {
    use super::role_links as rl;
    let on = rl::rule_of(items, key, &r.field).is_some();
    let typed = input.and_then(|i| i.read(cx).value().trim().parse::<i64>().ok()).map(|n| n.max(rl::min_for(r.op)));
    let shown = typed.unwrap_or_else(|| rl::shown(rl::value_of(items, key, &r.field).as_deref(), r.op));
    let body: AnyElement = if r.hook {
        let raw = phoenix_i18n::t(&r.text, &[("n", &shown.to_string())]);
        let (plain, ranges) = crate::card::strong_ranges(&raw);
        div()
            .child(gpui::StyledText::new(plain).with_highlights(ranges.into_iter().map(|g| (g, gpui::HighlightStyle { font_weight: Some(FontWeight::SEMIBOLD), ..Default::default() }))))
            .into_any_element()
    } else {
        div().pl(z(4.)).child(r.text.clone()).into_any_element()
    };
    let label = div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .text_color(c(tok(idx::TEXT_DEFAULT)))
        .child(text(r.title.clone(), 16., 20., FontWeight::SEMIBOLD, idx::TEXT_DEFAULT))
        .child(div().w_full().min_w_0().whitespace_normal().text_size(z(16.)).line_height(z(20.)).child(body));
    let field = r.field.clone();
    let key_s = key.to_owned();
    let (op, flag) = (r.op, r.flag);
    let toggle = phoenix_ui_kit::controls::switch(SharedString::from(format!("ss-role-rule-{ix}-{}", r.field)), on).a11y_toggle(gpui::Role::Switch, on, || r.title.clone()).when(lock, |d| d.opacity(0.5)).on_click(cx.listener(move |_, _, _, cx| {
        if lock {
            return;
        }
        let rule = (!on).then(|| if flag { (rl::EQUAL, "1".to_owned()) } else { (op, rl::stored(shown, op)) });
        let (key, field) = (key_s.clone(), field.clone());
        set_links(move |g| set_rule(g, &key, &field, rule), base.clone());
        cx.notify();
    }));
    div()
        .w_full()
        .pt(z(16.))
        .when(!last, |d| d.pb(z(16.)))
        .border_t_1()
        .border_color(c(tok(idx::BORDER_SUBTLE)))
        .flex()
        .items_center()
        .child(label)
        .when(!r.flag, |d| {
            d.child(
                div()
                    .mx(z(16.))
                    .w(z(50.))
                    .flex_none()
                    .relative()
                    .children(input.map(|i| crate::card::input_box_named(i, Some(r.title.clone())).px(z(8.))))
                    .when(lock || !on, |d| d.opacity(0.5).child(div().absolute().inset_0().cursor(gpui::CursorStyle::OperationNotAllowed).on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation()))),
            )
        })
        .child(toggle)
        .into_any_element()
}

fn links<H: ModalsHost>(app: &H, s: &State, e: &Editor, cx: &mut Cx<H>) -> AnyElement {
    let role = s.list("roles").iter().find(|r| kit::n(r, "id") == e.id).cloned().unwrap_or(Value::Null);
    let lock = locked(app, s, &role);
    let has_members = e.members.as_ref().is_some_and(|m| !m.is_empty());
    let fetched = app.server_fetch(s.guild, links_call(s.guild.0, e.id), cx).filter(Value::is_array).unwrap_or_else(|| serde_json::json!([]));
    let groups = e.links.clone().unwrap_or_else(|| fetched.clone());
    let kinds = link_kinds(&groups);
    let mut out = div().mt(z(24.)).flex().flex_col();
    if has_members {
        out = out.child(
            div()
                .mb(z(16.))
                .p(z(8.))
                .flex()
                .items_center()
                .rounded(z(4.))
                .border_1()
                .border_color(c(tok(idx::STATUS_WARNING_BACKGROUND)))
                .bg(gpui::rgba(0xFAA61A1A))
                .child(gpui::svg().path(phoenix_theme::icons::path("settings/circle-error")).flex_none().size(z(40.)).mr(z(8.)).text_color(c(tok(idx::STATUS_WARNING_BACKGROUND))))
                .child(text(phoenix_i18n::t!("gs.role.links_notice"), 14., 18., FontWeight::NORMAL, idx::TEXT_DEFAULT).flex_1().whitespace_normal()),
        );
    }
    if kinds.is_empty() {
        let off = lock || has_members;
        let btn = disabled_when(phoenix_ui_kit::controls::button("ss-role-link-add", phoenix_i18n::t!("gs.role.links_add"), BtnKind::Primary).w_full(), off).on_click(open_grid(off, cx));
        return out
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(z(8.))
                    .child(text(phoenix_i18n::t!("gs.role.links_title"), 14., 18., FontWeight::MEDIUM, idx::TEXT_STRONG))
                    .child(text(phoenix_i18n::t!("gs.role.links_desc"), 14., 18., FontWeight::NORMAL, idx::TEXT_DEFAULT).mb(z(8.)).whitespace_normal())
                    .child(btn),
            )
            .into_any_element();
    }
    let base = fetched.clone();
    let clear = disabled_when(
        div()
            .id("ss-role-link-clear")
            .flex_none()
            .cursor_pointer()
            .text_size(z(14.))
            .line_height(z(18.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(c(tok(idx::TEXT_FEEDBACK_CRITICAL)))
            .hover(|s| s.underline())
            .child(phoenix_i18n::t!("gs.role.links_clear")),
        lock,
    )
    .on_click(cx.listener(move |_, _, _, cx| {
        if lock {
            return;
        }
        with_state(|s| {
            if let Some(e) = s.role.as_mut() {
                e.links = Some(serde_json::json!([]));
            }
        });
        cx.notify();
    }));
    let or = links_or(&groups);
    let can_or = regroup(&link_items(&groups), true).as_array().map_or(0, Vec::len) >= 2;
    let opts = vec![phoenix_i18n::t!("gs.role.links_any"), phoenix_i18n::t!("gs.role.links_all")];
    let b2 = base.clone();
    let on_pick: kit::OnPick<H> = std::rc::Rc::new(move |_, i, cx| {
        set_links(|g| regroup(&link_items(g), i == 0), b2.clone());
        cx.notify();
    });
    let cur = usize::from(!or);
    let mut select = div().w_full().child(kit::dropdown(s, "role-links-op", phoenix_i18n::t!("a11y.role_links_rule"), opts[cur].clone().into_any_element(), opts, Some(cur), on_pick, cx));
    if lock || !can_or {
        select = select.opacity(0.5);
    }
    let ints = app.server_fetch(s.guild, integrations_call(s.guild), cx).unwrap_or(Value::Null);
    let items = link_items(&groups);
    let mut rows: Vec<AnyElement> = Vec::new();
    for (i, key) in kinds.iter().enumerate() {
        let (kind, app_id) = split_link_key(key);
        let integration = (kind == super::role_links::APPLICATION).then(|| super::role_links::integration_for(&ints, app_id)).flatten();
        if kind == super::role_links::APPLICATION && integration.is_none() && !ints.is_null() {
            continue;
        }
        let (label, icon): (SharedString, AnyElement) = match integration.and_then(|i| i.get("application")) {
            Some(a) => (kit::s(a, "name").into(), a.get("bot").map_or_else(|| div().size(z(24.)).into_any_element(), |b| kit::avatar(kit::user_avatar(b, 48), 24.))),
            None => (phoenix_settings_ui::platforms::platform_label(kind).into(), platform_icon(kind, 24.)),
        };
        let views = rule_views(key, &ints);
        let rm_key = key.clone();
        let b3 = base.clone();
        let mut card = div().mb(z(8.)).p(z(16.)).rounded(z(8.)).bg(c(tok(idx::BACKGROUND_MOD_SUBTLE))).flex().flex_col().child(
            div()
                .w_full()
                .flex()
                .items_center()
                .when(!views.is_empty(), |d| d.mb(z(16.)))
                .child(div().mr(z(4.)).child(icon))
                .child(text(phoenix_i18n::t!("gs.role.links_must", platformName = label), 16., 20., FontWeight::MEDIUM, idx::TEXT_DEFAULT).flex_1())
                .child(disabled_when(kit::icon_btn(("ss-role-link-rm", i), "close-small", 32., 16., false), lock).tooltip(phoenix_ui_kit::tooltip::tip(phoenix_i18n::t!("gs.link.remove"))).a11y_button(|| phoenix_i18n::t!("common.delete")).on_click(cx.listener(move |_, _, _, cx| {
                    if lock {
                        return;
                    }
                    set_links(|g| remove_link(g, &rm_key), b3.clone());
                    cx.notify();
                }))),
        );
        let last = views.len().saturating_sub(1);
        for (j, r) in views.iter().enumerate() {
            let input = e.link_inputs.get(&super::role_links::input_key(key, &r.field));
            card = card.child(rule_row(i * 16 + j, j == last, key, r, &items, input, lock, base.clone(), cx));
        }
        rows.push(card.into_any_element());
    }
    out = out
        .child(div().mb(z(8.)).flex().items_center().child(div().flex_1().child(text(phoenix_i18n::t!("gs.role.links_title"), 14., 18., FontWeight::MEDIUM, idx::TEXT_STRONG))).child(clear))
        .child(text(phoenix_i18n::t!("gs.role.links_desc"), 14., 18., FontWeight::NORMAL, idx::TEXT_DEFAULT).whitespace_normal())
        .child(div().mt(z(16.)).flex().flex_col().gap(z(8.)).child(text(phoenix_i18n::t!("gs.role.links_requirements"), 14., 18., FontWeight::MEDIUM, idx::TEXT_STRONG)).child(select))
        .child(div().mt(z(16.)).flex().flex_col().children(rows));
    if items.len() < LINKS_MAX {
        out = out.child(disabled_when(phoenix_ui_kit::controls::button_icon("ss-role-link-more", "plus-circle", phoenix_i18n::t!("gs.role.links_add"), BtnKind::Secondary).w_full(), lock).on_click(open_grid(lock, cx)));
    }
    out.into_any_element()
}

pub fn links_modal<H: ModalsHost>(app: &H, s: &State, e: &Editor, cx: &mut Cx<H>) -> AnyElement {
    let ent = cx.entity();
    let close: phoenix_ui_kit::modal::Action = std::rc::Rc::new(move |_, cx| {
        with_state(|s| {
            if let Some(e) = s.role.as_mut() {
                e.links_modal = false;
            }
        });
        ent.update(cx, |_, cx| cx.notify());
    });
    let fetched = app.server_fetch(s.guild, links_call(s.guild.0, e.id), cx).filter(Value::is_array).unwrap_or_else(|| serde_json::json!([]));
    let groups = e.links.clone().unwrap_or_else(|| fetched.clone());
    let used: Vec<String> = link_items(&groups).iter().map(|v| kit::s(v, "connection_type")).collect();
    let ints = app.server_fetch(s.guild, integrations_call(s.guild), cx).unwrap_or(Value::Null);
    let tiles = LINK_TYPES.iter().enumerate().filter(|(_, k)| !used.iter().any(|u| u == *k)).map(|(i, k)| {
        let kind = (*k).to_owned();
        let base = fetched.clone();
        div()
            .id(("ss-role-link-tile", i))
            .mr(z(8.))
            .mb(z(8.))
            .size(z(44.))
            .rounded(z(8.))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .bg(c(tok(idx::BACKGROUND_BASE_LOWER)))
            .hover(|s| s.bg(c(tok(idx::BACKGROUND_MOD_NORMAL))))
            .tooltip(phoenix_ui_kit::tooltip::tip(phoenix_settings_ui::platforms::platform_label(&kind)))
            .child(platform_icon(&kind, 28.))
            .a11y_button(|| phoenix_settings_ui::platforms::platform_label(&kind).to_string().into())
            .on_click(cx.listener(move |_, _, _, cx| {
                let kind = kind.clone();
                set_links(|g| add_link(g, &kind), base.clone());
                with_state(|s| {
                    if let Some(e) = s.role.as_mut() {
                        e.links_modal = false;
                    }
                });
                cx.notify();
            }))
            .into_any_element()
    });
    let apps: Vec<AnyElement> = super::role_links::linkable_apps(&ints)
        .iter()
        .enumerate()
        .filter_map(|(i, int)| {
            let a = int.get("application")?;
            let id = kit::s(a, "id");
            let base = fetched.clone();
            let desc = kit::s(a, "description");
            Some(
                div()
                    .id(("ss-role-link-app", i))
                    .w(z(184.))
                    .p(z(16.))
                    .gap(z(12.))
                    .rounded(z(8.))
                    .flex()
                    .items_center()
                    .cursor_pointer()
                    .bg(c(tok(idx::BACKGROUND_BASE_LOWER)))
                    .hover(|s| s.bg(c(tok(idx::BACKGROUND_MOD_NORMAL))))
                    .children(a.get("bot").map(|b| kit::avatar(kit::user_avatar(b, 64), 32.)))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_shrink(1.)
                            .min_w_0()
                            .overflow_hidden()
                            .child(text(kit::s(a, "name"), 12., 16., FontWeight::SEMIBOLD, idx::TEXT_STRONG).truncate())
                            .when(!desc.is_empty(), |d| d.child(text(desc, 12., 16., FontWeight::NORMAL, idx::TEXT_DEFAULT).truncate())),
                    )
                    .a11y_button(|| kit::s(a, "name").into())
                    .on_click(cx.listener(move |_, _, _, cx| {
                        let id = id.clone();
                        set_links(|g| add_app_link(g, &id), base.clone());
                        with_state(|s| {
                            if let Some(e) = s.role.as_mut() {
                                e.links_modal = false;
                            }
                        });
                        cx.notify();
                    }))
                    .into_any_element(),
            )
        })
        .collect();
    let has_apps = !apps.is_empty();
    let body = div()
        .flex()
        .flex_col()
        .child(div().mt(z(16.)).mb(z(8.)).mr(z(-8.)).flex().flex_wrap().justify_center().children(tiles))
        .when(has_apps, |d| {
            d.child(text(phoenix_i18n::t!("gs.link.apps"), 14., 18., FontWeight::MEDIUM, idx::INTERACTIVE_TEXT_DEFAULT).mt(z(16.)))
                .child(div().mt(z(12.)).mb(z(16.)).mr(z(-8.)).flex().flex_wrap().gap(z(8.)).children(apps))
        });
    crate::card::card_with(440., phoenix_i18n::t!("gs.role.links_modal_title"), None, body.into_any_element(), None, close)
}

pub fn member_matches(q: &str, name: &str, tag: &str) -> bool {
    let q = q.trim().to_lowercase();
    q.is_empty() || name.to_lowercase().contains(&q) || tag.to_lowercase().contains(&q)
}

fn members<H: ModalsHost>(app: &H, s: &State, e: &Editor, cx: &mut Cx<H>) -> AnyElement {
    let search = s.inputs.get("role_member_search");
    let q = kit::input_value(search, cx);
    let rows: Vec<AnyElement> = e
        .members
        .iter()
        .flatten()
        .filter(|id| {
            let u = app.user(phoenix_model::Id(**id));
            member_matches(&q, u.map(|u| u.display_name.as_ref()).unwrap_or_default(), u.map(|u| u.name.as_ref()).unwrap_or_default())
        })
        .enumerate()
        .map(|(i, id)| {
            let user = *id;
            let u = app.user(phoenix_model::Id(*id));
            let name: SharedString = u.map(|u| u.display_name.clone()).unwrap_or_else(|| id.to_string().into());
            let tag: SharedString = u.map(|u| u.name.clone()).unwrap_or_default();
            div()
                .id(("ss-role-member", i))
                .h(z(40.))
                .py(z(4.))
                .pl(z(8.))
                .rounded(z(4.))
                .flex()
                .items_center()
                .hover(|s| s.bg(c(tok(idx::INTERACTIVE_BACKGROUND_HOVER))))
                .child(phoenix_ui_kit::avatar::avatar(u, 24.))
                .child(text(name, 14., 18., FontWeight::SEMIBOLD, idx::TEXT_STRONG).ml(z(8.)))
                .child(text(tag, 14., 18., FontWeight::NORMAL, idx::TEXT_SUBTLE).ml(z(4.)))
                .child(div().flex_1())
                .child(
                    div()
                        .id(("ss-role-member-rm", i))
                        .mx(z(8.))
                        .cursor_pointer()
                        .group("ss-role-rm")
                        .child(gpui::svg().path(phoenix_theme::icons::path("settings/circle-x")).size(z(16.)).text_color(c(tok(idx::INTERACTIVE_TEXT_DEFAULT))).group_hover("ss-role-rm", |s| s.text_color(c(tok(idx::INTERACTIVE_TEXT_HOVER)))))
                        .a11y_button(|| phoenix_i18n::t!("common.delete"))
                        .on_click(cx.listener(move |a, ev: &gpui::ClickEvent, _, cx| {
                            cx.stop_propagation();
                            if ev.modifiers().shift {
                                remove_member(a, user, cx);
                            } else {
                                with_state(|s| s.role_remove = Some(user));
                            }
                            cx.notify();
                        })),
                )
                .into_any_element()
        })
        .collect();
    let locked = e.everyone;
    div()
        .mt(z(16.))
        .flex()
        .flex_col()
        .child(div().flex().items_center().gap(z(16.)).child(kit::search_box(search).flex_1()).child(kit::btn_sm("ss-role-add-members", phoenix_i18n::t!("gs.role.add_members"), BtnKind::Primary).when(locked, |b| b.opacity(0.5)).on_click(cx.listener(move |_, _, _, cx| {
            if !locked {
                with_state(|s| s.role_add = Some(crate::channel_perms::AddMembers { search: None, picked: Vec::new() }));
            }
            cx.notify();
        }))))
        .when(members_hidden(s, e), |d| d.child(div().mt(z(16.)).child(crate::settings_form::info_notice(phoenix_i18n::t!("gs.role.members_not_all_shown")))))
        .child(div().mt(z(24.)).flex().flex_col().children(rows))
        .into_any_element()
}

fn members_hidden(s: &State, e: &Editor) -> bool {
    let total = s.get("counts").and_then(|v| v.get(e.id.to_string())).and_then(Value::as_u64).unwrap_or(0);
    total > e.members.as_ref().map_or(0, Vec::len) as u64
}

pub const MAX_ADD_MEMBERS: usize = 30;

pub fn remove_member<H: ModalsHost>(a: &mut H, user: u64, cx: &mut Cx<H>) {
    with_state(|s| s.role_remove = None);
    cx.notify();
    let Some((guild, role)) = with_state(|s| s.role.as_ref().map(|e| (s.guild, e.id))).flatten() else { return };
    let req = ActionRequest::SetRole { guild, user: phoenix_model::Id(user), role: phoenix_model::Id(role), add: false };
    a.action(req, cx, move |a, r, cx| {
        match r {
            Ok(_) => {
                phoenix_actions::user::set_local_role(a, guild, phoenix_model::Id(user), phoenix_model::Id(role), false);
                with_state(|s| {
                    if s.guild == guild {
                        super::drop_role_member(s, role, user);
                    }
                });
            }
            Err(e) if e.0.starts_with("write blocked: ") => a.parity_toast(phoenix_i18n::t!("acct.blocked"), cx),
            Err(e) => a.parity_toast(e.0, cx),
        }
        cx.notify();
    });
}

pub fn submit_add_members<H: ModalsHost>(a: &mut H, guild: u64, role: u64, cx: &mut Cx<H>) {
    let ids: Vec<u64> = with_state(|s| s.role_add.take().map(|a| a.picked.iter().map(|p| p.0.0).collect())).flatten().unwrap_or_default();
    cx.notify();
    a.blocked_write(phoenix_backend::guard::GuardedWrite::add_role_members(guild, role, &ids), cx);
}

pub fn remove_member_modal<H: ModalsHost>(app: &H, s: &State, user: u64, cx: &mut Cx<H>) -> Option<AnyElement> {
    let e = s.role.as_ref()?;
    let name = app.user(phoenix_model::Id(user)).map(|u| u.display_name.to_string()).unwrap_or_else(|| user.to_string());
    let ent = cx.entity();
    let close: phoenix_ui_kit::modal::Action = std::rc::Rc::new(move |_, cx| {
        with_state(|s| s.role_remove = None);
        ent.update(cx, |_, cx| cx.notify());
    });
    let sub = phoenix_i18n::t("gs.role.remove_member_body", &[("username", &name), ("roleName", &e.name0)]);
    let body = text(phoenix_i18n::t!("gs.role.remove_member_hint"), 16., 20., FontWeight::NORMAL, idx::TEXT_MUTED);
    let c2 = close.clone();
    let footer = div()
        .w_full()
        .flex()
        .justify_end()
        .gap(z(8.))
        .child(phoenix_ui_kit::controls::button("ss-role-rm-cancel", phoenix_i18n::t!("common.cancel"), BtnKind::Secondary).on_click(move |_, w, cx| c2(w, cx)))
        .child(phoenix_ui_kit::controls::button("ss-role-rm-ok", phoenix_i18n::t!("gs.role.remove_member_ok"), BtnKind::Critical).debug_selector(|| "ss-role-rm-ok".into()).on_click(cx.listener(move |a, _, _, cx| remove_member(a, user, cx))));
    Some(crate::card::card_with(440., phoenix_i18n::t!("gs.role.remove_member_title"), Some(sub), body.into_any_element(), Some(footer.into_any_element()), close))
}

pub fn add_members_modal<H: ModalsHost>(app: &H, s: &State, am: &crate::channel_perms::AddMembers, cx: &mut Cx<H>) -> AnyElement {
    let ent = cx.entity();
    let close: phoenix_ui_kit::modal::Action = {
        let ent = ent.clone();
        std::rc::Rc::new(move |_, cx| {
            with_state(|s| s.role_add = None);
            ent.update(cx, |_, cx| cx.notify());
        })
    };
    let (role, role_name) = s.role.as_ref().map(|e| (e.id, e.name0.clone())).unwrap_or_default();
    let present: Vec<phoenix_model::Id> = app.members(s.guild).into_iter().flatten().filter(|m| m.roles.iter().any(|r| r.0 == role)).map(|m| m.user).collect();
    let toggle: crate::channel_perms::Toggle = {
        let ent = ent.clone();
        std::rc::Rc::new(move |id, kind, cx| {
            with_state(|s| {
                if let Some(a) = s.role_add.as_mut() {
                    if let Some(i) = a.picked.iter().position(|p| p.0 == id) {
                        a.picked.remove(i);
                    } else {
                        a.picked.push((id, kind));
                    }
                }
            });
            ent.update(cx, |_, cx| cx.notify());
        })
    };
    let header = text(
        phoenix_i18n::t("gs.role.add_members_sub", &[("numMembers", &MAX_ADD_MEMBERS.to_string()), ("roleName", &role_name)]),
        14.,
        18.,
        FontWeight::NORMAL,
        idx::TEXT_DEFAULT,
    )
    .mb(z(8.))
    .into_any_element();
    let body = crate::channel_perms::picker_body(app, Some(s.guild), None, &present, &am.picked, am.search.as_ref(), header, toggle, cx);
    let n = am.picked.len();
    let ok = n > 0 && n <= MAX_ADD_MEMBERS;
    let guild = s.guild.0;
    let c2 = close.clone();
    let footer = div()
        .w_full()
        .flex()
        .gap(z(8.))
        .child(phoenix_ui_kit::controls::button("ss-role-am-cancel", phoenix_i18n::t!("common.cancel"), BtnKind::Secondary).flex_1().on_click(move |_, w, cx| c2(w, cx)))
        .child(phoenix_ui_kit::controls::button("ss-role-am-add", phoenix_i18n::t!("gs.role.add_members_ok"), BtnKind::Primary).flex_1().debug_selector(|| "ss-role-am-add".into()).when(!ok, |b| b.opacity(0.5).cursor_not_allowed()).on_click(cx.listener(move |a, _, _, cx| {
            if ok {
                submit_add_members(a, guild, role, cx);
            }
        })))
        .into_any_element();
    crate::channel_perms::picker_frame("ss-role-add", phoenix_i18n::t!("gs.role.add_members_title"), body, footer, close)
}

pub fn editor<H: ModalsHost>(app: &H, s: &State, cx: &mut Cx<H>) -> AnyElement {
    let Some(e) = s.role.as_ref() else {
        return div().into_any_element();
    };
    let name = if e.everyone { "@everyone".to_owned() } else { e.name0.clone() };
    let (guild, role) = (s.guild, e.id);
    let menu = s.list("roles").iter().find(|r| kit::n(r, "id") == role).is_some_and(|r| has_menu(app, s, r));
    let body = match e.tab {
        Tab::Display => display(app, s, e, cx),
        Tab::Permissions => permissions(app, s, e, cx),
        Tab::Links => links(app, s, e, cx),
        Tab::Members => members(app, s, e, cx),
    };
    let header = div()
        .pt(z(60.))
        .px(z(8.))
        .pb(z(16.))
        .mx(z(-8.))
        .bg(c(tok(idx::BACKGROUND_BASE_LOW)))
        .flex()
        .flex_col()
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(text(phoenix_i18n::t!("gs.role.edit_title", name = name), 16., 20., FontWeight::SEMIBOLD, idx::TEXT_STRONG).truncate().min_w_0())
                .child(
                    kit::icon_btn("ss-role-editor-more", "more-horizontal", 24., 20., false)
                        .when(menu, |b| {
                            b.tooltip(phoenix_ui_kit::tooltip::tip(phoenix_i18n::t!("gs.roles.more")))
                                .a11y_button(|| phoenix_i18n::t!("gs.roles.more"))
                                .on_click(move |ev, w, cx| {
                                    cx.stop_propagation();
                                    open_role_menu(guild, role, ev.position(), w);
                                })
                        })
                        .when(!menu, |b| b.opacity(0.5).cursor_not_allowed()),
                ),
        )
        .child(tabs(e, cx));
    let right = div()
        .flex_1()
        .min_w_0()
        .h_full()
        .ml(z(16.))
        .flex()
        .flex_col()
        .child(div().flex_none().child(header))
        .child(div().id("ss-role-scroll").flex_1().min_h_0().overflow_y_scroll().pb(z(60.)).child(body));
    div()
        .h_full()
        .w(z(740.))
        .max_w_full()
        .pr(z(40.))
        .flex()
        .child(div().id("ss-role-side-scroll").flex_none().h_full().overflow_y_scroll().child(side(app, s, e.id, cx)))
        .child(right)
        .into_any_element()
}

#[cfg(test)]
mod tests {
    #[test]
    fn role_hierarchy_breaks_position_ties_by_snowflake() {
        use super::role_rank;
        use serde_json::json;
        let older = json!({ "id": "110", "position": 4 });
        let newer = json!({ "id": "120", "position": 4 });
        let higher = json!({ "id": "130", "position": 5 });
        assert!(role_rank(&older) > role_rank(&newer));
        assert!(role_rank(&higher) > role_rank(&older));
    }

    #[test]
    fn permission_rows_lock_like_the_client() {
        use super::{PermCtx, effective_perms};
        use serde_json::json;
        let roles = vec![json!({ "id": "1", "permissions": "1024" }), json!({ "id": "5", "permissions": "268435456" }), json!({ "id": "6", "permissions": "268435458" })];
        let ctx = |mine: Vec<u64>, role: u64| PermCtx { owner: false, guild: 1, role, roles: roles.clone(), mine, locked: false };
        assert_eq!(effective_perms(false, 1, &roles, &[5], None), 1024 | (1 << 28));
        assert_eq!(effective_perms(true, 1, &roles, &[], None), u64::MAX);
        let only = ctx(vec![5], 5);
        assert_eq!(only.perm_block(3, 1 << 28), Some("gs.role.perm_not_yours"));
        assert_eq!(only.perm_block(28, 1 << 28), Some("gs.role.perm_self_remove"));
        assert_eq!(only.perm_block(10, 1 << 28), None);
        assert_eq!(only.clear_block(), Some("gs.role.clear_self"));
        assert!(only.clear_disabled(1 << 28));
        let both = ctx(vec![5, 6], 5);
        assert_eq!(both.perm_block(28, 1 << 28), None);
        assert_eq!(both.clear_block(), None);
        assert!(!both.clear_disabled(1 << 28));
        assert!(both.clear_disabled(0));
        let admin = PermCtx { roles: vec![json!({ "id": "1", "permissions": "0" }), json!({ "id": "7", "permissions": "8" })], ..ctx(vec![7], 7) };
        assert_eq!(admin.perm_block(28, 8), None);
        assert_eq!(admin.perm_block(3, 8), Some("gs.role.perm_self_remove"));
    }

    #[test]
    fn role_member_tools_follow_the_client() {
        assert!(super::member_matches(" Fer ", "Ferris", "ferris_rs"));
        assert!(super::member_matches("", "a", "b"));
        assert!(!super::member_matches("zz", "Ferris", "ferris_rs"));
        let w = phoenix_backend::guard::GuardedWrite::add_role_members(1, 2, &[3]);
        assert!(w.refusal().is_write_blocked());
        assert_eq!(super::MAX_ADD_MEMBERS, 30);
    }

    use super::*;

    #[test]
    fn preview_themes_follow_the_client_order() {
        assert_eq!(PREVIEW_THEMES.len(), 4);
        assert!(PREVIEW_THEMES[3].1 && !PREVIEW_THEMES[0].1);
        assert_eq!(phoenix_theme::generated::ASH[idx::BACKGROUND_BASE_LOW], 0x3637_3EFF);
        assert_eq!(phoenix_theme::generated::DARK[idx::BACKGROUND_BASE_LOW], 0x2020_24FF);
        assert_eq!(preview_stops(&RoleColors { primary: 1, secondary: Some(2), tertiary: None }), Some([1, 2, 1]));
        assert_eq!(preview_stops(&RoleColors { primary: 1, secondary: None, tertiary: None }), None);
    }
    use serde_json::json;

    #[test]
    fn reorder_and_positions() {
        let order = vec![1, 2, 3, 4];
        assert_eq!(move_role(&order, 4, 0), vec![4, 1, 2, 3]);
        assert_eq!(move_role(&order, 1, 9), vec![2, 3, 4, 1]);
        assert_eq!(positions(&[7, 8]), vec![(Snowflake(7), 2), (Snowflake(8), 1)]);
    }

    #[test]
    fn dropping_a_role_keeps_earlier_moves_and_ignores_a_click() {
        let mut s = State::new(phoenix_model::Id(1), 0);
        s.data.insert("roles", json!([{ "id": "1", "position": 0 }, { "id": "2", "position": 3 }, { "id": "3", "position": 2 }, { "id": "4", "position": 1 }]));
        s.drag = Some(Drag { id: 4, over: 0 });
        drop_role(&mut s, &[2, 3, 4]);
        assert_eq!(s.role_order, Some(vec![4, 2, 3]));
        s.drag = Some(Drag { id: 2, over: 1 });
        drop_role(&mut s, &[4, 2, 3]);
        assert_eq!(s.role_order, Some(vec![4, 2, 3]));
        assert!(s.drag.is_none());
        s.drag = Some(Drag { id: 4, over: 2 });
        drop_role(&mut s, &[4, 2, 3]);
        assert_eq!(s.role_order, None);
    }

    #[gpui::test]
    fn edits_of_several_roles_are_kept_and_saved_together(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| {
            let mut s = State::new(phoenix_model::Id(1), 0);
            let a = json!({ "id": "2", "name": "a", "permissions": "0" });
            let b = json!({ "id": "3", "name": "b", "permissions": "0" });
            let mut e = Editor::new(&a, false);
            e.perms = 8;
            s.role = Some(e);
            assert!(park_draft(&mut s, cx).is_none());
            assert_eq!(s.role_drafts.len(), 1);
            s.role = Some(Editor::new(&b, false));
            assert!(park_draft(&mut s, cx).is_some_and(|e| e.id == 3));
            let mut e = Editor::new(&b, false);
            e.hoist = true;
            s.role = Some(e);
            let roles: Vec<u64> = super::super::pending_writes(&s, cx)
                .into_iter()
                .filter_map(|w| match w {
                    AdminCall::EditRole { role, .. } => Some(role.0),
                    _ => None,
                })
                .collect();
            assert_eq!(roles, vec![2, 3]);
        });
    }

    fn saving_state() -> State {
        let mut s = State::new(phoenix_model::Id(1), 0);
        s.data.insert("roles", json!([{ "id": "1", "name": "@everyone", "position": 0, "permissions": "0" }, { "id": "2", "name": "a", "position": 2, "permissions": "0", "hoist": false }, { "id": "3", "name": "b", "position": 1, "permissions": "0" }]));
        s
    }

    #[gpui::test]
    fn a_successful_save_closes_the_bar_and_updates_the_list(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| {
            let mut s = saving_state();
            let r = s.list("roles")[1].clone();
            let mut e = Editor::new(&r, false);
            e.perms = 8;
            e.hoist = true;
            e.colors = RoleColors { primary: 0xE91E63, secondary: None, tertiary: None };
            s.role = Some(e);
            s.role_order = Some(vec![3, 2]);
            assert!(s.dirty(cx));
            s.saving = 2;
            assert_eq!(super::super::save_reply(&mut s, Ok(Some(super::super::SaveReply::Role(json!({ "id": "2", "icon": "abc" })))), cx), None);
            assert!(s.dirty(cx));
            assert_eq!(super::super::save_reply(&mut s, Ok(None), cx), Some(true));
            assert!(!s.dirty(cx));
            assert!(s.save_error.is_none());
            let saved = s.list("roles").iter().find(|r| kit::n(r, "id") == 2).cloned().unwrap();
            assert_eq!(saved["permissions"], "8");
            assert_eq!(saved["hoist"], true);
            assert_eq!(saved["color"], 0xE91E63);
            assert_eq!(saved["icon"], "abc");
            assert_eq!(saved["position"], 1);
            assert_eq!(sorted_roles(&s).iter().map(|r| kit::n(r, "id")).collect::<Vec<_>>()[..2], [3, 2]);
            assert_eq!(s.role.as_ref().map(|e| e.perms0), Some(8));
        });
    }

    #[gpui::test]
    fn a_failed_save_keeps_the_changes_and_shows_the_error(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| {
            let mut s = saving_state();
            let r = s.list("roles")[1].clone();
            let mut e = Editor::new(&r, false);
            e.perms = 8;
            s.role = Some(e);
            s.saving = 2;
            assert_eq!(super::super::save_reply(&mut s, Err("Missing Permissions".into()), cx), None);
            assert_eq!(super::super::save_reply(&mut s, Ok(None), cx), Some(false));
            assert!(s.dirty(cx));
            assert_eq!(s.save_error.as_ref().map(|e| e.to_string()), Some("Missing Permissions".into()));
            assert_eq!(s.list("roles")[1]["permissions"], "0");
            assert!(s.save_replies.is_empty());
        });
    }

    #[gpui::test]
    fn a_gateway_role_update_refreshes_the_list_and_a_clean_editor(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| {
            let mut s = saving_state();
            let r = s.list("roles")[1].clone();
            let mut e = Editor::new(&r, false);
            e.tab = Tab::Permissions;
            s.role = Some(e);
            gateway_roles(&mut s, json!([{ "id": "1", "position": 0 }, { "id": "2", "name": "renamed", "position": 2, "permissions": "16", "hoist": true }]), cx);
            assert_eq!(s.list("roles").len(), 2);
            let e = s.role.as_ref().unwrap();
            assert_eq!((e.name0.as_str(), e.perms0, e.hoist0, e.tab), ("renamed", 16, true, Tab::Permissions));
            s.role.as_mut().unwrap().perms = 8;
            gateway_roles(&mut s, json!([{ "id": "2", "name": "again", "permissions": "32" }]), cx);
            let e = s.role.as_ref().unwrap();
            assert_eq!((e.name0.as_str(), e.perms), ("renamed", 8));
            assert_eq!(s.list("roles")[0]["name"], "again");
        });
    }

    #[gpui::test]
    fn a_deleted_role_closes_its_editor_and_drops_its_draft(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| {
            let mut s = saving_state();
            let (a, b) = (s.list("roles")[1].clone(), s.list("roles")[2].clone());
            let mut e = Editor::new(&a, false);
            e.perms = 8;
            s.role = Some(e);
            s.role_drafts.push(Editor::new(&b, false));
            s.role_add = Some(crate::channel_perms::AddMembers { search: None, picked: Vec::new() });
            s.role_remove = Some(9);
            gateway_roles(&mut s, json!([{ "id": "1", "position": 0 }]), cx);
            assert!(s.role.is_none());
            assert!(s.role_drafts.is_empty());
            assert!(s.role_add.is_none() && s.role_remove.is_none());
        });
    }

    #[test]
    fn drop_indicator_sits_on_the_side_the_role_moves_to() {
        assert_eq!(drop_edge(Some(3), 1, 1), Some(true));
        assert_eq!(drop_edge(Some(1), 3, 3), Some(false));
        assert_eq!(drop_edge(Some(2), 2, 2), None);
        assert_eq!(drop_edge(Some(2), 4, 3), None);
        assert_eq!(drop_edge(None, 1, 1), None);
    }

    #[test]
    fn style_previews_use_the_client_presets() {
        assert_eq!(style_preset(Style::Solid), RoleColors { primary: 0x99_AAB5, secondary: None, tertiary: None });
        assert_eq!(style_of(&style_preset(Style::Gradient)), Style::Gradient);
        assert_eq!(style_preset(Style::Holographic), HOLOGRAPHIC);
    }

    #[test]
    fn linked_badge_picks_the_readable_icon_colour() {
        assert!(white_on(0x5865F2, 0x2B2D31));
        assert!(!white_on(0xFFE1B4, 0x2B2D31));
        assert!(is_linked_role(&json!({ "tags": { "guild_connections": null } })));
        assert!(!is_linked_role(&json!({ "tags": {} })));
    }

    #[test]
    fn styles_from_colors() {
        let r = json!({ "id": "4", "color": 1, "colors": { "primary_color": 11_127_295, "secondary_color": 16_759_788, "tertiary_color": 16_761_760 } });
        assert_eq!(style_of(&colors_of(&r)), Style::Holographic);
        let r = json!({ "id": "4", "color": 5, "colors": { "primary_color": 5, "secondary_color": 6, "tertiary_color": null } });
        assert_eq!(style_of(&colors_of(&r)), Style::Gradient);
        assert_eq!(style_of(&colors_of(&json!({ "id": "4", "color": 7 }))), Style::Solid);
    }

    #[test]
    fn editor_only_sends_changes() {
        let r = json!({ "id": "4", "name": "Mods", "permissions": "8", "color": 0, "hoist": false, "mentionable": true });
        let mut e = Editor::new(&r, false);
        assert!(!e.dirty());
        e.perms |= 1 << 4;
        e.hoist = true;
        assert!(e.dirty());
        e.reset();
        assert!(!e.dirty());
        assert_eq!(PERMS.iter().map(|p| p.1.len()).sum::<usize>(), 51);
        e.icon = Some(IconDraft::Unicode("🔥".into()));
        assert!(e.dirty());
        assert!(has_icon(&r, &e));
        e.icon = Some(IconDraft::Clear);
        assert!(!has_icon(&r, &e));
    }

    #[test]
    fn role_links_group_like_the_client() {
        let empty = json!([]);
        let one = add_link(&empty, "steam");
        assert_eq!(one, json!([[{ "connection_type": "steam" }]]));
        let two = add_link(&one, "twitch");
        assert_eq!(two, json!([[{ "connection_type": "steam" }, { "connection_type": "twitch" }]]));
        assert!(!links_or(&two));
        let any = regroup(&link_items(&two), true);
        assert_eq!(any, json!([[{ "connection_type": "steam" }], [{ "connection_type": "twitch" }]]));
        assert!(links_or(&any));
        assert_eq!(link_kinds(&any), ["steam:", "twitch:"]);
        let three = add_link(&any, "github");
        assert_eq!(three.as_array().map(Vec::len), Some(3));
        let metadata = json!([[{ "connection_type": "steam", "connection_metadata_field": "steam_game_count", "operator": 3, "value": "5" }, { "connection_type": "steam" }]]);
        assert_eq!(remove_link(&metadata, "steam:"), json!([]));
        let mut e = Editor::new(&json!({ "id": "6", "name": "Linked" }), false);
        assert!(links_write(5, &e).is_none());
        e.links = Some(two.clone());
        assert!(e.dirty());
        let w = phoenix_api::rest::guild_manage::build(&links_write(5, &e).unwrap());
        assert_eq!((w.method.as_str(), w.path.as_str(), w.body), ("PUT", "/guilds/5/roles/6/connections/configuration", Some(two)));
        assert!(!phoenix_backend::guard::read_only_action(&phoenix_backend::types::actions::ActionRequest::Admin(links_write(5, &e).unwrap())));
    }

    #[test]
    fn role_menu_delete_asks_first_and_managed_roles_stay_locked() {
        let c = super::delete_confirm(5, 6, "Modo");
        assert_eq!(c.write, phoenix_backend::guard::GuardedWrite::delete_role(5, 6));
        assert_eq!(c.bold.map(|r| &c.body[r]), Some("Modo"));
        assert!(c.danger);
        assert!(super::managed_role(&serde_json::json!({ "managed": true })));
        assert!(!super::managed_role(&serde_json::json!({ "managed": true, "tags": { "guild_connections": null } })));
        assert!(!super::managed_role(&serde_json::json!({ "name": "x" })));
    }

    #[test]
    fn role_icon_drafts_map_to_the_client_fields() {
        let unicode = IconDraft::Unicode("🔥".into());
        assert_eq!((unicode.icon(), unicode.unicode()), (None, Some("🔥".to_owned())));
        let data = IconDraft::Data("data:image/png;base64,AA==".into());
        assert_eq!((data.icon().as_deref(), data.unicode()), (Some("data:image/png;base64,AA=="), None));
        assert_eq!((IconDraft::Clear.icon(), IconDraft::Clear.unicode()), (None, None));
        assert_eq!(custom_emoji_png(42), "https://cdn.discordapp.com/emojis/42.png?size=48");
    }
}
