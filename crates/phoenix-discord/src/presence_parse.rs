use phoenix_model::Id;
use phoenix_model::Member;
use phoenix_model::Presence;
use gpui::SharedString;
use phoenix_api::gateway::MemberListItem;
use phoenix_backend::snowflake_time;
use phoenix_backend::types::presence::Activity;
use phoenix_backend::types::presence::ActivityKind;
use phoenix_backend::types::presence::Badge;
use phoenix_backend::types::presence::BadgeCatalog;
use phoenix_backend::types::presence::Connection;
use phoenix_backend::types::presence::ListEntry;
use phoenix_backend::types::presence::Profile;
use serde_json::Value;


pub fn s(v: &Value, k: &str) -> Option<SharedString> {
    v.get(k).and_then(Value::as_str).filter(|x| !x.trim().is_empty()).map(|x| SharedString::from(x.to_owned()))
}

pub fn asset_url(a: &Value) -> Option<SharedString> {
    let key = a.get("assets")?.get("large_image")?.as_str()?;
    if let Some(id) = key.strip_prefix("spotify:") {
        return Some(format!("https://i.scdn.co/image/{id}").into());
    }
    if let Some(p) = key.strip_prefix("mp:") {
        return Some(format!("https://media.discordapp.net/{p}").into());
    }
    let app = a.get("application_id").and_then(|v| v.as_str().map(str::to_owned).or_else(|| v.as_u64().map(|n| n.to_string())))?;
    Some(format!("https://cdn.discordapp.com/app-assets/{app}/{key}.png").into())
}

pub fn parse_activity(a: &Value) -> Option<Activity> {
    if a.get("type").and_then(Value::as_u64) == Some(6) {
        return None;
    }
    let kind = match a.get("type").and_then(Value::as_u64).unwrap_or(0) {
        1 => ActivityKind::Streaming,
        2 => ActivityKind::Listening,
        3 => ActivityKind::Watching,
        4 => ActivityKind::Custom,
        5 => ActivityKind::Competing,
        _ => ActivityKind::Playing,
    };
    let emoji = a.get("emoji").and_then(|e| match e.get("id").and_then(|i| i.as_str().map(str::to_owned).or_else(|| i.as_u64().map(|n| n.to_string()))) {
        Some(id) => {
            let anim = if e.get("animated").and_then(Value::as_bool).unwrap_or(false) { "a" } else { "" };
            let name = e.get("name").and_then(Value::as_str).filter(|n| !n.is_empty()).unwrap_or("emoji");
            Some(format!("<{anim}:{name}:{id}>").into())
        }
        None => s(e, "name"),
    });
    let act = Activity {
        kind,
        name: s(a, "name").unwrap_or_default(),
        details: s(a, "details"),
        state: s(a, "state"),
        emoji,
        url: s(a, "url"),
        display_type: a.get("status_display_type").and_then(Value::as_u64).map(|n| n as u8),
        image: asset_url(a),
        start: a.get("timestamps").and_then(|t| t.get("start")).and_then(Value::as_i64),
        application_id: a.get("application_id").and_then(|v| v.as_str().map(str::to_owned).or_else(|| v.as_u64().map(|n| n.to_string()))).map(Into::into),
        party: a.get("party").and_then(|p| s(p, "id")),
        platform: s(a, "platform"),
        flags: a.get("flags").and_then(Value::as_u64).unwrap_or(0),
        end: a.get("timestamps").and_then(|t| t.get("end")).and_then(Value::as_i64),
        party_size: a.get("party").and_then(|p| p.get("size")).and_then(Value::as_array).and_then(|v| Some((v.first()?.as_u64()?, v.get(1)?.as_u64()?))),
        buttons: a.get("buttons").and_then(Value::as_array).map(|b| b.iter().filter_map(|x| x.as_str().or_else(|| x.get("label").and_then(Value::as_str))).map(|x| SharedString::from(x.to_owned())).collect()).unwrap_or_default(),
        sync_id: s(a, "sync_id"),
        session_id: s(a, "session_id"),
    };
    let empty = match kind {
        ActivityKind::Custom => act.state.is_none() && act.emoji.is_none(),
        _ => act.name.is_empty(),
    };
    (!empty).then_some(act)
}

pub fn parse_activities(list: &[Value]) -> Vec<Activity> {
    list.iter().filter_map(parse_activity).collect()
}

pub fn summary(acts: &[Activity]) -> Option<SharedString> {
    acts.iter()
        .find(|a| a.kind == ActivityKind::Custom)
        .or_else(|| acts.first())
        .map(Activity::headline)
        .filter(|t| !t.trim().is_empty())
}

pub fn status_str(p: Presence) -> &'static str {
    match p {
        Presence::Online => "online",
        Presence::Idle => "idle",
        Presence::Dnd => "dnd",
        Presence::Offline => "invisible",
    }
}

pub fn list_rows<'a>(items: impl Iterator<Item = &'a Option<MemberListItem>>) -> (Vec<ListEntry>, Vec<(Id, Vec<Activity>)>) {
    let (mut rows, mut acts) = (Vec::new(), Vec::new());
    for it in items {
        let (row, act) = list_row(it.as_ref());
        rows.push(row);
        acts.extend(act);
    }
    (rows, acts)
}

pub fn list_row(item: Option<&MemberListItem>) -> (ListEntry, Option<(Id, Vec<Activity>)>) {
    let m = match item {
        None => return (ListEntry::Loading, None),
        Some(MemberListItem::Group { id, count }) => return (ListEntry::Group { id: id.clone().into(), count: *count }, None),
        Some(MemberListItem::Member(m)) => m,
    };
    let Some(u) = &m.member.user else { return (ListEntry::Loading, None) };
    let p = m.presence.as_ref();
    let a = p.and_then(|p| p.get("activities")).and_then(Value::as_array).map(|a| parse_activities(a)).unwrap_or_default();
    let status = p.and_then(|p| p.get("status")).and_then(Value::as_str).unwrap_or("offline");
    let uid = Id(u.id.0);
    let row = ListEntry::Member(
        Member {
            user: uid,
            roles: m.member.roles.iter().map(|r| Id(r.0)).collect(),
            presence: crate::convert::presence(status),
            activity: summary(&a),
            nick: None,
            avatar: None,
            decoration: None,
            nameplate: crate::convert::member_nameplate(&m.member),
            joined_at: m.member.joined_at.as_deref().and_then(iso_to_unix),
            rejoined: m.member.flags & 1 != 0,
            premium_since: m.member.premium_since.as_deref().and_then(iso_to_unix),
        },
        m.member.nick.clone().filter(|n| !n.is_empty()).map(Into::into),
    );
    (row, Some((uid, a)))
}

pub fn catalog_badge_id(legacy: &str) -> Option<u64> {
    const LEGACY: &[(&str, u64)] = &[
        ("staff", 22),
        ("staff_hidden", 22),
        ("staff_personal", 22),
        ("premium", 1),
        ("partner", 2),
        ("certified_moderator", 3),
        ("hypesquad", 4),
        ("hypesquad_house_1", 5),
        ("hypesquad_house_2", 6),
        ("hypesquad_house_3", 7),
        ("bug_hunter_level_1", 8),
        ("bug_hunter_level_2", 9),
        ("verified_developer", 10),
        ("early_supporter", 11),
        ("legacy_username", 13),
        ("quest_completed", 14),
        ("april_fools_2026", 15),
        ("orb_profile_badge", 16),
    ];
    const ENUM: &[&str] = &[
        "PREMIUM_TENURE",
        "PARTNER",
        "CERTIFIED_MODERATOR",
        "HYPESQUAD",
        "HYPESQUAD_HOUSE_1",
        "HYPESQUAD_HOUSE_2",
        "HYPESQUAD_HOUSE_3",
        "BUG_HUNTER_LEVEL_1",
        "BUG_HUNTER_LEVEL_2",
        "VERIFIED_DEVELOPER",
        "EARLY_SUPPORTER",
        "GUILD_BOOSTER",
        "LEGACY_USERNAME",
        "QUEST_COMPLETED",
        "APRIL_FOOLS_2026",
        "ORB_PROFILE",
        "GIFTING",
        "ACCOUNT_AGE",
        "STREAMING",
        "GAME_TIME",
        "GAME_VARIETY",
        "STAFF",
        "ORB_VOID",
    ];
    if let Some((_, n)) = LEGACY.iter().find(|(k, _)| *k == legacy) {
        return Some(*n);
    }
    if legacy.starts_with("premium_tenure_") && legacy.ends_with("_month_v2") {
        return Some(1);
    }
    if legacy.starts_with("guild_booster_lvl") {
        return Some(12);
    }
    let up = legacy.to_ascii_uppercase();
    ENUM.iter().position(|e| *e == up).map(|i| i as u64 + 1)
}

pub fn apply_badge_catalog(badges: &mut [Badge], catalog: &Value, legacy_username: Option<&str>) {
    let Some(list) = catalog.get("badges").and_then(Value::as_array) else { return };
    let text = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).filter(|s| !s.is_empty()).map(|s| SharedString::from(s.to_owned()));
    for b in badges.iter_mut() {
        let Some(want) = catalog_badge_id(&b.id) else { continue };
        let Some(v) = list.iter().find(|v| v.get("badge_id").and_then(Value::as_u64) == Some(want)) else { continue };
        let tier = v.get("current_tier").and_then(Value::as_str).and_then(|k| {
            v.get("tiers")?.as_array()?.iter().find(|t| t.get("key").and_then(Value::as_str) == Some(k))
        });
        let tier_name = tier.and_then(|t| text(t, "name"));
        let nitro = want == 1;
        let name = if nitro { phoenix_i18n::t!("badge.nitro") } else { text(v, "name").unwrap_or_else(|| b.description.clone()) };
        let (eyebrow, title) = match (nitro, tier_name) {
            (true, Some(t)) => (None, SharedString::from(format!("{name} {t}"))),
            (true, None) => (None, name),
            (false, Some(t)) => (Some(name), t),
            (false, None) => (None, name),
        };
        let obtained = v
            .get("current_tier")
            .and_then(Value::as_str)
            .and_then(|k| v.get("tier_obtained_at")?.get(k)?.as_str())
            .or_else(|| v.get("obtained_at").and_then(Value::as_str))
            .and_then(|t| chrono::DateTime::parse_from_rfc3339(t).ok());
        let body = if want == 13 {
            legacy_username.filter(|s| !s.is_empty()).map(|s| SharedString::from(s.to_owned()))
        } else {
            text(v, "info_label").or_else(|| obtained.map(|d| phoenix_i18n::t!("badge.unlocked_on", date = phoenix_i18n::short_date(d.with_timezone(&chrono::Local)))))
        };
        b.tip = Some(BadgeCatalog {
            eyebrow: if want == 13 { None } else { eyebrow },
            title,
            body,
            static_icon: text(v, "complex_icon_static_url").or_else(|| text(v, "simple_icon_url")),
            animated_icon: text(v, "complex_icon_animated_url"),
            nitro,
        });
    }
}

pub fn connection_url(kind: &str, id: &str, name: &str) -> Option<String> {
    Some(match kind {
        "steam" => format!("https://steamcommunity.com/profiles/{id}"),
        "twitch" => format!("https://www.twitch.tv/{name}"),
        "youtube" => format!("https://www.youtube.com/channel/{id}"),
        "github" => format!("https://github.com/{name}"),
        "reddit" => format!("https://www.reddit.com/u/{name}"),
        "spotify" => format!("https://open.spotify.com/user/{id}"),
        "twitter" => format!("https://x.com/{name}"),
        "tiktok" => format!("https://www.tiktok.com/@{name}"),
        "instagram" => format!("https://www.instagram.com/{name}"),
        "bluesky" => format!("https://bsky.app/profile/{id}"),
        "ebay" => format!("https://www.ebay.com/usr/{name}"),
        _ => return None,
    })
}

pub fn parse_connections(v: Option<&Value>) -> Vec<Connection> {
    let Some(list) = v.and_then(Value::as_array) else { return Vec::new() };
    list.iter()
        .filter_map(|c| {
            let kind = c.get("type")?.as_str()?;
            let name = c.get("name").and_then(Value::as_str).unwrap_or_default();
            let id = c.get("id").and_then(Value::as_str).unwrap_or_default();
            let since = c.get("metadata").and_then(|m| m.get("created_at")).and_then(Value::as_str).and_then(iso_to_unix);
            Some(Connection { kind: kind.to_owned().into(), name: name.to_owned().into(), url: connection_url(kind, id, name).map(Into::into), since })
        })
        .collect()
}

pub fn profile_from_api(p: &phoenix_api::rest::profile::UserProfile, note: String) -> Profile {
    let u = &p.user;
    if std::env::var_os("PHX_DEBUG_PROFILE").is_some() {
        eprintln!(
            "profile {}: badges={} widgets={} extra_keys={:?}",
            u.id,
            Value::Array(p.badges.clone()),
            Value::Array(p.widgets.clone()),
            p.extra.keys().collect::<Vec<_>>()
        );
    }
    let ext = |h: &str| if h.starts_with("a_") { "gif" } else { "png" };
    let guild_banner = p.guild_member_profile.as_ref().and_then(|g| Some((g.guild_id?, g.banner.clone()?))).map(|(g, h)| {
        SharedString::from(format!("https://cdn.discordapp.com/guilds/{}/users/{}/banners/{h}.{}?size=600", g.0, u.id, ext(&h)))
    });
    let banner = guild_banner.or_else(|| {
        p.user_profile
            .as_ref()
            .and_then(|g| g.banner.clone())
            .or_else(|| u.banner.clone())
            .map(|h| SharedString::from(format!("https://cdn.discordapp.com/banners/{}/{h}.{}?size=600", u.id, ext(&h))))
    });
    let decoration = u
        .avatar_decoration_data
        .as_ref()
        .and_then(phoenix_model::deco::url);
    let accent = p
        .user_profile
        .as_ref()
        .and_then(|x| x.theme_colors.as_ref().and_then(|t| t.first().copied()).or(x.accent_color))
        .or(u.accent_color);
    let gm = p.guild_member.as_ref();
    let fx = [p.guild_member_profile.as_ref(), p.user_profile.as_ref()]
        .into_iter()
        .flatten()
        .map(|m| phoenix_backend::types::collectibles::applied_skus(&m.collectibles))
        .find(|f| f.0.is_some() || f.1.is_some())
        .unwrap_or_default();
    let applied = applied(p);
    Profile {
        user: Id(u.id.0),
        banner,
        accent,
        decoration,
        pronouns: p.pronouns().to_owned().into(),
        bio: p.bio().to_owned().into(),
        roles: gm.map(|m| m.roles.iter().map(|r| Id(r.0)).collect()).unwrap_or_default(),
        nick: gm.and_then(|m| m.nick.clone()).map(Into::into),
        created: snowflake_time(u.id.0),
        premium_since: p.premium_since.as_deref().and_then(iso_to_unix),
        joined: gm.and_then(|m| m.joined_at.as_deref()).and_then(iso_to_unix),
        note: note.into(),
        mutual_guilds: p.mutual_guilds.len(),
        mutual_friends_count: p.mutual_friends_count.unwrap_or(0).max(p.mutual_friends.len() as u32) as usize,
        mutual_friends: p.mutual_friends.iter().map(crate::convert::user).collect(),
        mutual_guild_ids: p.mutual_guilds.iter().map(|g| Id(g.id.0)).collect(),
        badges: p
            .badges
            .iter()
            .filter_map(|b| {
                let icon = b.get("icon")?.as_str()?;
                let text = |k: &str| b.get(k).and_then(Value::as_str).unwrap_or_default().to_owned();
                Some(Badge {
                    id: text("id").into(),
                    description: text("description").into(),
                    icon: format!("https://cdn.discordapp.com/badge-icons/{icon}.png").into(),
                    link: b.get("link").and_then(Value::as_str).filter(|l| !l.is_empty()).map(|l| l.to_owned().into()),
                    tip: None,
                })
            })
            .collect(),
        theme: [p.guild_member_profile.as_ref(), p.user_profile.as_ref()]
            .into_iter()
            .flatten()
            .find_map(|x| x.theme_colors.as_ref())
            .and_then(|t| Some((*t.first()?, *t.get(1)?))),
        effect_sku: fx.0,
        frame_sku: fx.1,
        applied,
        look_skus: look_skus(p, fx),
        discriminator: Some(u.discriminator.as_str()).filter(|d| !d.is_empty() && *d != "0").map(|d| d.to_owned().into()),
        connections: parse_connections(p.extra.get("connected_accounts")),
        private: p.extra.get("private").and_then(Value::as_bool).unwrap_or(false),
        popular_commands: popular_commands(&p.extra),
    }
}

pub fn popular_commands(extra: &serde_json::Map<String, Value>) -> Vec<Id> {
    extra
        .get("application")
        .and_then(|a| a.get("popular_application_command_ids"))
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|v| v.as_str().and_then(|s| s.parse().ok()).or_else(|| v.as_u64()))
        .map(Id)
        .collect()
}

pub fn sku_of(v: Option<&Value>) -> Option<u64> {
    v?.get("sku_id")?.as_str()?.parse().ok()
}

pub fn applied(p: &phoenix_api::rest::profile::UserProfile) -> phoenix_backend::types::collectibles::Applied {
    let now = chrono::Utc::now().timestamp();
    let gm = p.guild_member.as_ref();
    let scoped = gm.is_some() || p.guild_member_profile.is_some();
    let (decoration, nameplate, profile) = if scoped {
        (
            gm.and_then(|m| m.avatar_decoration_data.as_ref()),
            gm.and_then(|m| m.collectibles.as_ref()),
            p.guild_member_profile.as_ref(),
        )
    } else {
        (p.user.avatar_decoration_data.as_ref(), p.user.collectibles.as_deref(), p.user_profile.as_ref())
    };
    let live: Vec<Option<(u64, u64)>> = profile
        .into_iter()
        .flat_map(|m| &m.collectibles)
        .filter(|c| c.get("expires_at").and_then(Value::as_str).and_then(iso_to_unix).is_none_or(|t| t > now))
        .map(|c| Some((c.get("type")?.as_u64()?, sku_of(Some(c))?)))
        .collect();
    phoenix_backend::types::collectibles::Applied {
        decoration: sku_of(decoration),
        nameplate: sku_of(nameplate.and_then(|c| c.get("nameplate"))),
        partial: live.iter().any(Option::is_none),
        profile: live.into_iter().flatten().collect(),
    }
}

pub fn look_skus(p: &phoenix_api::rest::profile::UserProfile, fx: (Option<u64>, Option<u64>)) -> Vec<u64> {
    let gm = p.guild_member.as_ref();
    let deco = sku_of(gm.and_then(|m| m.avatar_decoration_data.as_ref())).or_else(|| sku_of(p.user.avatar_decoration_data.as_ref()));
    let plate = sku_of(gm.and_then(|m| m.collectibles.as_ref()).and_then(|c| c.get("nameplate")))
        .or_else(|| sku_of(p.user.collectibles.as_deref().and_then(|c| c.get("nameplate"))));
    [deco, plate, fx.0, fx.1].into_iter().flatten().collect()
}

pub fn iso_to_unix(s: &str) -> Option<i64> {
    chrono::DateTime::parse_from_rfc3339(s).ok().map(|d| d.timestamp())
}

pub fn ranges_for(first_visible: usize) -> Vec<[u32; 2]> {
    let chunk = (first_visible / 100) as u32;
    let mut v = vec![[0, 99]];
    for c in [chunk, chunk + 1] {
        if c > 0 && !v.contains(&[c * 100, c * 100 + 99]) {
            v.push([c * 100, c * 100 + 99]);
        }
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use phoenix_api::gateway::MemberListItem;
    use serde_json::json;

    #[test]
    fn applied_collectibles_follow_the_edited_scope() {
        let read = |v: Value| applied(&serde_json::from_value(v).unwrap());
        let user = json!({"id": "5", "username": "a", "avatar_decoration_data": {"asset": "x", "sku_id": "11"},
            "collectibles": {"nameplate": {"asset": "n/", "sku_id": "22"}}});
        let global = read(json!({"user": user, "user_profile": {"collectibles": [
            {"sku_id": "33", "type": 1}, {"sku_id": "44", "type": 3, "expires_at": "2000-01-01T00:00:00+00:00"}]}}));
        assert_eq!((global.decoration, global.nameplate, global.profile), (Some(11), Some(22), vec![(1, 33)]));
        let server = read(json!({"user": user, "user_profile": {"collectibles": [{"sku_id": "33", "type": 1}]},
            "guild_member": {"roles": []}, "guild_member_profile": {"collectibles": [{"sku_id": "55", "type": 3}]}}));
        assert_eq!((server.decoration, server.nameplate, server.profile), (None, None, vec![(3, 55)]));
        assert!(!global.partial && !server.partial);
        let odd = read(json!({"user": user, "user_profile": {"collectibles": [{"sku_id": "33", "type": 1}, {"sku_id": 66, "type": 9}]}}));
        assert!(odd.partial);
        let gone = read(json!({"user": user, "user_profile": {"collectibles": [{"type": 9, "expires_at": "2000-01-01T00:00:00+00:00"}]}}));
        assert!(!gone.partial);
    }

    #[test]
    fn badge_catalog_gives_the_nitro_tier_title_and_info_label() {
        let mut badges = vec![
            Badge { id: "premium".into(), description: "Abonné depuis le 31 déc. 2025".into(), icon: "p.png".into(), link: None, tip: None },
            Badge { id: "hypesquad_house_1".into(), description: "HypeSquad Bravery".into(), icon: "h.png".into(), link: None, tip: None },
            Badge { id: "unknown_badge".into(), description: "x".into(), icon: "x.png".into(), link: None, tip: None },
        ];
        let catalog = json!({"badges": [
            {"badge_id": 1, "name": "Nitro", "info_label": "Abonné depuis 31/12/2025", "current_tier": "gold",
             "tiers": [{"key": "gold", "name": "Or"}], "complex_icon_static_url": "s.svg", "complex_icon_animated_url": "a.png"},
            {"badge_id": 5, "name": "HypeSquad Bravery", "complex_icon_static_url": "b.svg"}
        ]});
        apply_badge_catalog(&mut badges, &catalog, None);
        let nitro = badges[0].tip.as_ref().unwrap();
        assert_eq!(nitro.title.as_ref(), "Nitro Or");
        assert_eq!(nitro.eyebrow, None);
        assert_eq!(nitro.body.as_deref(), Some("Abonné depuis 31/12/2025"));
        assert_eq!(nitro.animated_icon.as_deref(), Some("a.png"));
        assert!(nitro.nitro);
        let house = badges[1].tip.as_ref().unwrap();
        assert_eq!(house.title.as_ref(), "HypeSquad Bravery");
        assert!(!house.nitro);
        assert!(badges[2].tip.is_none());
        assert_eq!(catalog_badge_id("premium_tenure_24_month_v2"), Some(1));
        assert_eq!(catalog_badge_id("guild_booster_lvl3"), Some(12));
        assert_eq!(catalog_badge_id("account_age"), Some(18));
    }

    #[test]
    fn account_age_badge_shows_its_tier_under_the_badge_name() {
        let mut badges = vec![Badge { id: "account_age".into(), description: "Discord".into(), icon: "a.png".into(), link: None, tip: None }];
        let catalog = json!({"badges": [
            {"badge_id": 18, "name": "Account Age", "owned": true, "current_tier": "y5",
             "tiers": [{"key": "y1", "name": "1 Year"}, {"key": "y5", "name": "5 Years"}],
             "tier_obtained_at": {"y5": "2025-03-01T12:00:00+00:00"}, "simple_icon_url": "t.png"}
        ]});
        apply_badge_catalog(&mut badges, &catalog, None);
        let tip = badges[0].tip.as_ref().unwrap();
        assert_eq!(tip.eyebrow.as_deref(), Some("Account Age"));
        assert_eq!(tip.title.as_ref(), "5 Years");
        assert!(tip.body.is_some());
        assert_eq!(tip.static_icon.as_deref(), Some("t.png"));
        assert!(!tip.nitro);
    }

    #[test]
    fn shop_this_look_reads_decoration_nameplate_effect_and_frame() {
        let p: phoenix_api::rest::profile::UserProfile = serde_json::from_value(json!({
            "user": {"id": "5", "username": "a", "avatar_decoration_data": {"asset": "x", "sku_id": "11"},
                "collectibles": {"nameplate": {"asset": "n/", "sku_id": "22"}}},
            "user_profile": {"bio": "", "collectibles": [{"sku_id": "33", "type": 1}, {"sku_id": "44", "type": 3}]}
        }))
        .unwrap();
        let prof = profile_from_api(&p, String::new());
        assert_eq!(prof.look_skus, vec![11, 22, 33, 44]);
        let p: phoenix_api::rest::profile::UserProfile = serde_json::from_value(json!({
            "user": {"id": "5", "username": "a", "avatar_decoration_data": {"asset": "x", "sku_id": "11"}},
            "guild_member": {"roles": [], "avatar_decoration_data": {"asset": "y", "sku_id": "12"}}
        }))
        .unwrap();
        assert_eq!(look_skus(&p, (None, None)), vec![12]);
    }

    #[test]
    fn custom_status_custom_emoji_become_tokens() {
        let a = parse_activities(&[json!({"type": 4, "name": "Custom Status", "emoji": {"name": "dance", "id": "42", "animated": true}})]);
        assert_eq!(a[0].emoji.as_deref(), Some("<a:dance:42>"));
        let a = parse_activities(&[json!({"type": 4, "name": "Custom Status", "state": "x", "emoji": {"name": "blob", "id": "7"}})]);
        assert_eq!(a[0].emoji.as_deref(), Some("<:blob:7>"));
    }

    #[test]
    fn activities() {
        let a = parse_activities(&[
            json!({"type": 4, "name": "Custom Status", "state": "coding", "emoji": {"name": "🦀"}}),
            json!({"type": 0, "name": "Factorio", "timestamps": {"start": 5}}),
            json!({"type": 2, "name": "Spotify", "details": "Song", "state": "Artist", "assets": {"large_image": "spotify:ab12"}}),
            json!({"type": 4, "name": "Custom Status"}),
        ]);
        assert_eq!(a.len(), 3);
        assert_eq!(a[0].headline().as_ref(), "🦀 coding");
        assert_eq!(a[1].headline().as_ref(), "Playing Factorio");
        assert_eq!(a[1].start, Some(5));
        assert!(a[2].is_spotify());
        assert_eq!(a[2].image.as_deref(), Some("https://i.scdn.co/image/ab12"));
        assert_eq!(summary(&a[1..]).as_deref(), Some("Playing Factorio"));
        assert_eq!(summary(&a).as_deref(), Some("🦀 coding"));
        assert_eq!(summary(&[]), None);
    }

    #[test]
    fn list_rows_and_ranges() {
        let items: Vec<Option<MemberListItem>> = serde_json::from_value::<Vec<MemberListItem>>(json!([
            {"group": {"id": "online", "count": 1}},
            {"member": {"user": {"id": "9", "username": "u"}, "roles": ["3"],
                        "presence": {"status": "dnd", "activities": [{"type": 0, "name": "Game"}]}}},
        ]))
        .unwrap()
        .into_iter()
        .map(Some)
        .chain([None])
        .collect();
        let (rows, acts) = list_rows(items.iter());
        assert_eq!(rows.len(), 3);
        assert!(matches!(&rows[0], ListEntry::Group { id, count: 1 } if id.as_ref() == "online"));
        match &rows[1] {
            ListEntry::Member(m, nick) => {
                assert!(nick.is_none());
                assert_eq!(m.user, Id(9));
                assert_eq!(m.presence, Presence::Dnd);
                assert_eq!(m.roles, vec![Id(3)]);
                assert_eq!(m.activity.as_deref(), Some("Playing Game"));
            }
            _ => panic!(),
        }
        assert!(matches!(rows[2], ListEntry::Loading));
        assert_eq!(acts[0].0, Id(9));

        assert_eq!(ranges_for(0), vec![[0, 99], [100, 199]]);
        assert_eq!(ranges_for(250), vec![[0, 99], [200, 299], [300, 399]]);
    }

    #[test]
    fn snowflake_epoch() {
        assert_eq!(snowflake_time(0), 1_420_070_400);
    }

    #[test]
    fn reads_bot_popular_commands_and_activity_extras() {
        let extra = json!({"application": {"id": "5", "popular_application_command_ids": ["11", "12", "x"]}});
        assert_eq!(popular_commands(extra.as_object().unwrap()), vec![Id(11), Id(12)]);
        let a = parse_activity(&json!({"type": 0, "name": "Game", "state": "Squad", "party": {"id": "p", "size": [2, 4]}, "timestamps": {"start": 1, "end": 9}, "buttons": ["Join"], "session_id": "abc"})).unwrap();
        assert_eq!(a.party_size, Some((2, 4)));
        assert_eq!(a.end, Some(9));
        assert_eq!(a.buttons, vec![SharedString::from("Join")]);
        assert_eq!(a.session_id.as_deref(), Some("abc"));
    }
}
