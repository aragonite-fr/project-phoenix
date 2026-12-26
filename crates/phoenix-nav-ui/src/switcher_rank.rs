use std::collections::{HashMap, HashSet};

use gpui::SharedString;
use phoenix_backend::types::home::RelationshipKind;
use phoenix_home_ui::state::NavState;
use phoenix_model::{Channel, ChannelKind, Guild, Id, Member, User};

use crate::switcher::*;

pub trait SwitcherSource {
    fn me(&self) -> Id;
    fn users(&self) -> &HashMap<Id, User>;
    fn guilds(&self) -> &[Guild];
    fn channels(&self) -> &HashMap<Id, Channel>;
    fn guild_channels(&self) -> &HashMap<Id, Vec<Id>>;
    fn dms(&self) -> &[Id];
    fn members(&self) -> &HashMap<Id, Vec<Member>>;
    fn nav(&self) -> &NavState;
    fn sel_guild(&self) -> Option<Id>;
    fn sel_channel(&self) -> Option<Id>;
    fn recent_authors(&self, channel: Id) -> Box<dyn Iterator<Item = Id> + '_>;
}

#[derive(Clone, Copy, Debug)]
struct Hit {
    target: Target,
    score: f64,
}

pub struct Boost {
    places: HashMap<u64, i64>,
    max: f64,
    users: HashMap<Id, f64>,
}

fn is_voice(k: ChannelKind) -> bool {
    matches!(k, ChannelKind::Voice | ChannelKind::Stage)
}

fn dm_recipient<S: SwitcherSource + ?Sized>(app: &S, ch: Id) -> Option<Id> {
    let c = app.channels().get(&ch)?;
    if c.guild.is_some() || is_group(app, ch) {
        return None;
    }
    c.voice_users.first().copied()
}

fn is_group<S: SwitcherSource + ?Sized>(app: &S, ch: Id) -> bool {
    app.nav().extras.get(&ch).is_some_and(|e| e.is_group_dm())
}

impl Boost {
    pub fn new<S: SwitcherSource + ?Sized>(app: &S, places: HashMap<u64, i64>) -> Self {
        let max = places.values().copied().max().unwrap_or(0) as f64;
        let mut users: HashMap<Id, f64> = HashMap::new();
        if max > 0. {
            for d in app.dms() {
                let Some(f) = places.get(&d.0) else { continue };
                let share = *f as f64 / max;
                if is_group(app, *d) {
                    let rs = &app.channels()[d].voice_users;
                    for r in rs {
                        users.insert(*r, 1. + share / rs.len().max(1) as f64);
                    }
                } else if let Some(r) = dm_recipient(app, *d) {
                    users.insert(r, 1. + share);
                }
            }
        }
        for r in app.nav().relationships.iter().filter(|r| r.kind == RelationshipKind::Friend) {
            *users.entry(r.user).or_insert(1.) += 0.2;
        }
        for d in app.dms() {
            if let Some(r) = dm_recipient(app, *d) {
                *users.entry(r).or_insert(1.) += 0.1;
            }
        }
        Self { places, max, users }
    }

    fn frecency(&self, id: Id) -> i64 {
        self.places.get(&id.0).copied().unwrap_or(0)
    }

    fn place(&self, id: Id) -> f64 {
        match self.places.get(&id.0) {
            Some(f) if self.max > 0. => 1. + *f as f64 / self.max,
            _ => 1.,
        }
    }
}

fn guild_name<S: SwitcherSource + ?Sized>(app: &S, g: Option<Id>) -> Option<SharedString> {
    let g = g?;
    app.guilds().iter().find(|x| x.id == g).map(|x| x.name.clone())
}

fn rail_rank<S: SwitcherSource + ?Sized>(app: &S, ch: &Channel) -> (usize, i64) {
    let g = ch.guild.and_then(|g| app.guilds().iter().position(|x| x.id == g)).unwrap_or(usize::MAX);
    let parent = ch.parent.and_then(|p| app.channels().get(&p)).map(|p| p.position);
    let pos = match parent {
        None if ch.kind == ChannelKind::Category => (i64::from(ch.position) + 1) * 1000,
        None => i64::from(ch.position),
        Some(pp) => (i64::from(pp) + 1) * 1000 + i64::from(ch.position) + if is_voice(ch.kind) { 500 } else { 0 },
    };
    (g, pos)
}

fn text_like(k: ChannelKind) -> bool {
    matches!(k, ChannelKind::Text | ChannelKind::Announcement | ChannelKind::Forum)
}

fn channels<S: SwitcherSource + ?Sized>(app: &S, b: &Boost, q: &str, guild: Option<Id>, voice_only: bool, limit: usize) -> Vec<Hit> {
    let toks = tokens(q, q.is_empty());
    let mut hits: Vec<(Hit, (usize, i64))> = Vec::new();
    let pool: Vec<&Channel> = match guild {
        Some(g) => app.guild_channels().get(&g).into_iter().flatten().filter_map(|id| app.channels().get(id)).collect(),
        None => app.channels().values().filter(|c| c.guild.is_some()).collect(),
    };
    for ch in pool {
        let voice = is_voice(ch.kind);
        if ch.kind == ChannelKind::Category || (voice_only && !voice) || (!voice_only && !voice && !text_like(ch.kind)) {
            continue;
        }
        if guild.is_some() && !voice_only && voice {
            continue;
        }
        let mut r = toks.clone();
        let mut s = f64::from(best(&ch.name.to_lowercase(), &mut r, true));
        if s == 0. {
            continue;
        }
        if !r.is_empty() {
            let gname = guild_name(app, ch.guild).map(|n| n.to_lowercase());
            let pname = ch.parent.and_then(|p| app.channels().get(&p)).map(|p| p.name.to_lowercase());
            for t in [gname, pname].into_iter().flatten() {
                if t.is_empty() {
                    continue;
                }
                let e = best(&t, &mut r, false);
                if e != 0 {
                    s += 0.5 * f64::from(e);
                }
            }
            s = s.min(6.);
        }
        if s == 0. || r.len() > 1 || (r.len() == 1 && !r[0].full) {
            continue;
        }
        if !voice_only && voice {
            s = (s - 1.).max(0.5);
        }
        let cap = if s >= 7. { 10. } else { 7. };
        s = (s + if b.frecency(ch.id) >= 1 { 3. } else { 0. }).min(cap);
        let booster = if voice && !voice_only { 1. } else { b.place(ch.id) };
        hits.push((Hit { target: Target::Channel(ch.id), score: 1000. * s * booster }, rail_rank(app, ch)));
    }
    hits.sort_by(|x, y| y.0.score.total_cmp(&x.0.score).then_with(|| x.1.cmp(&y.1)));
    hits.truncate(limit);
    hits.into_iter().map(|(h, _)| h).collect()
}

fn guilds<S: SwitcherSource + ?Sized>(app: &S, b: &Boost, q: &str, skip: Option<Id>, limit: usize) -> Vec<Hit> {
    let t = Tok::new(q);
    let mut hits: Vec<Hit> = app
        .guilds()
        .iter()
        .filter(|g| Some(g.id) != skip)
        .filter_map(|g| {
            let s = eg(&g.name.to_lowercase(), &t, true);
            (s > 0).then(|| Hit { target: Target::Guild(g.id), score: 1000. * f64::from(s) * b.place(g.id) })
        })
        .collect();
    hits.sort_by(|x, y| y.score.total_cmp(&x.score));
    hits.truncate(limit);
    hits
}

fn nick<S: SwitcherSource + ?Sized>(app: &S, guild: Option<Id>, user: Id) -> Option<String> {
    let g = guild?;
    phoenix_model::member_index::find(app.members().get(&g)?, g, user)?.nick.as_ref().map(|n| n.to_lowercase())
}

fn blocked<S: SwitcherSource + ?Sized>(app: &S, u: Id) -> bool {
    app.nav().relationships.iter().any(|r| r.user == u && (r.kind == RelationshipKind::Blocked || r.ignored))
}

fn users<S: SwitcherSource + ?Sized>(app: &S, b: &Boost, q: &str, pool: &[Id], limit: usize) -> Vec<Hit> {
    let u = q.to_lowercase();
    let un = fold(&u);
    let mut strong: Vec<(Hit, String)> = Vec::new();
    let mut weak: Vec<(Hit, String)> = Vec::new();
    for id in pool {
        let Some(user) = app.users().get(id) else { continue };
        if user.id == app.me() || blocked(app, user.id) {
            continue;
        }
        let n = user.name.to_lowercase();
        let r = fold(&n);
        let e = nick(app, app.sel_guild(), user.id);
        let d = e.as_deref().map(fold);
        let f = (user.display_name != user.name).then(|| user.display_name.to_lowercase());
        let h = f.as_deref().map(fold);
        let sortable = h.clone().or_else(|| d.clone()).unwrap_or_else(|| r.clone());
        let booster = b.users.get(&user.id).copied().unwrap_or(1.);
        let pre = |x: Option<&str>| x.is_some_and(|x| x.starts_with(u.as_str()));
        let pre_n = |x: Option<&str>| x.is_some_and(|x| x.starts_with(un.as_str()));
        let hit = |s: f64| Hit { target: Target::User(user.id), score: 1000. * s * booster };
        if q == user.id.0.to_string() || [Some(n.as_str()), Some(r.as_str()), e.as_deref(), d.as_deref(), f.as_deref(), h.as_deref()].into_iter().any(pre) {
            strong.push((hit(10.), sortable));
        } else if [Some(r.as_str()), d.as_deref(), h.as_deref()].into_iter().any(pre_n) {
            strong.push((hit(1.), sortable));
        } else if weak.len() < FUZZY_TAIL
            && [r.as_str(), d.as_deref().unwrap_or(""), h.as_deref().unwrap_or("")]
                .into_iter()
                .filter(|x| !x.is_empty())
                .any(|x| subseq(&u, x) || subseq(&un, x))
        {
            weak.push((hit(1.), sortable));
        }
    }
    let order = |v: &mut Vec<(Hit, String)>| v.sort_by(|x, y| y.0.score.total_cmp(&x.0.score).then_with(|| x.1.cmp(&y.1)));
    order(&mut strong);
    if strong.len() < limit {
        order(&mut weak);
        let room = limit - strong.len();
        strong.extend(weak.into_iter().take(room));
    }
    strong.truncate(limit);
    strong.into_iter().map(|(h, _)| h).collect()
}

fn group_dms<S: SwitcherSource + ?Sized>(app: &S, b: &Boost, q: &str, limit: usize) -> Vec<Hit> {
    let t = Tok::new(&fold(q));
    let mut hits: Vec<Hit> = Vec::new();
    for id in app.dms().iter().filter(|d| is_group(app, **d)) {
        let Some(ch) = app.channels().get(id) else { continue };
        let mut s = eg(&fold(&ch.name), &t, true);
        for r in &ch.voice_users {
            let Some(u) = app.users().get(r) else { continue };
            for name in [&u.name, &u.display_name] {
                s = s.max(eg(&fold(name), &t, true).min(5));
            }
        }
        if s > 0 {
            hits.push(Hit { target: Target::Dm(*id), score: 1000. * f64::from(s) * b.place(*id) });
        }
    }
    hits.sort_by(|x, y| y.score.total_cmp(&x.score));
    hits.truncate(limit);
    hits
}

fn all_users<S: SwitcherSource + ?Sized>(app: &S) -> Vec<Id> {
    let mut v: Vec<Id> = app.users().keys().copied().collect();
    v.sort_by_key(|i| i.0);
    v
}

fn guild_or_friends<S: SwitcherSource + ?Sized>(app: &S, g: Id) -> Vec<Id> {
    let mut seen = HashSet::new();
    let mut v: Vec<Id> = app.members().get(&g).into_iter().flatten().map(|m| m.user).filter(|u| seen.insert(*u)).collect();
    for r in app.nav().relationships.iter().filter(|r| r.kind == RelationshipKind::Friend) {
        if seen.insert(r.user) {
            v.push(r.user);
        }
    }
    v
}

fn recently_talked<S: SwitcherSource + ?Sized>(app: &S) -> Vec<Target> {
    let Some(ch) = app.sel_channel() else { return Vec::new() };
    let guild = app.channels().get(&ch).and_then(|c| c.guild);
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for author in app.recent_authors(ch) {
        if author == app.me() || !seen.insert(author) {
            continue;
        }
        if let Some(g) = guild
            && app.members().get(&g).is_none_or(|ms| phoenix_model::member_index::find(ms, g, author).is_none())
        {
            continue;
        }
        if app.users().contains_key(&author) {
            out.push(Target::User(author));
        }
        if out.len() == MODE_LIMIT {
            break;
        }
    }
    out
}

fn as_target<S: SwitcherSource + ?Sized>(app: &S, id: Id, mode: Option<Mode>) -> Option<Target> {
    let ch = app.channels().get(&id)?;
    let t = if ch.guild.is_some() { Target::Channel(id) } else { Target::Dm(id) };
    let ok = match mode {
        None => true,
        Some(Mode::Text) => ch.guild.is_some() && !is_voice(ch.kind),
        Some(Mode::Voice) => ch.guild.is_some() && is_voice(ch.kind),
        _ => false,
    };
    ok.then_some(t)
}

fn sections<S: SwitcherSource + ?Sized>(app: &S) -> Vec<Row> {
    let current = app.sel_channel();
    let mut taken: HashSet<Id> = HashSet::new();
    let mut previous: Vec<Row> = Vec::new();
    for id in &app.nav().switcher_history {
        if Some(*id) == current {
            continue;
        }
        if let Some(t) = as_target(app, *id, None) {
            previous.push(Row::Hit(t));
            if taken.len() < 3 {
                taken.insert(*id);
            }
        }
    }
    let mut rest: Vec<Row> = Vec::new();
    let mut mentioned: Vec<Id> = app.dms().iter().copied().filter(|d| app.channels().get(d).is_some_and(|c| c.mentions > 0)).collect();
    for g in app.guilds() {
        mentioned.extend(app.guild_channels().get(&g.id).into_iter().flatten().copied().filter(|c| app.channels().get(c).is_some_and(|c| c.mentions > 0)));
    }
    let mentioned: Vec<Target> = mentioned
        .into_iter()
        .filter(|id| Some(*id) != current && !taken.contains(id))
        .filter_map(|id| as_target(app, id, None))
        .collect();
    if !mentioned.is_empty() {
        rest.push(Row::Header(phoenix_i18n::t!("switcher.mentions")));
        for t in mentioned {
            if let Target::Channel(id) | Target::Dm(id) = t {
                taken.insert(id);
            }
            rest.push(Row::Hit(t));
        }
    }
    if let Some(g) = app.sel_guild() {
        let unread: Vec<Target> = app
            .guild_channels()
            .get(&g)
            .into_iter()
            .flatten()
            .filter_map(|id| app.channels().get(id))
            .filter(|c| {
                text_like(c.kind)
                    && c.unread
                    && !c.muted
                    && Some(c.id) != current
                    && !taken.contains(&c.id)
                    && !c.parent.and_then(|p| app.channels().get(&p)).is_some_and(|p| p.muted)
            })
            .map(|c| Target::Channel(c.id))
            .collect();
        if !unread.is_empty() {
            rest.push(Row::Header(phoenix_i18n::t!("switcher.unread")));
            rest.extend(unread.into_iter().map(Row::Hit));
        }
    }
    previous.truncate(if rest.is_empty() { 7 } else { 3 });
    if previous.is_empty() {
        return rest;
    }
    let mut out = vec![Row::Header(phoenix_i18n::t!("switcher.previous"))];
    out.extend(previous);
    out.extend(rest);
    out
}

fn header<S: SwitcherSource + ?Sized>(app: &S, mode: Mode) -> SharedString {
    match mode {
        Mode::User => match guild_name(app, app.sel_guild()) {
            Some(name) => phoenix_i18n::t!("switcher.search_users_in", name = name),
            None => phoenix_i18n::t!("switcher.search_users"),
        },
        Mode::UserGlobal => phoenix_i18n::t!("switcher.search_users"),
        Mode::Text => phoenix_i18n::t!("switcher.search_text"),
        Mode::Voice => phoenix_i18n::t!("switcher.search_voice"),
        Mode::Guild => phoenix_i18n::t!("switcher.search_guilds"),
        Mode::Game => phoenix_i18n::t!("switcher.search_games"),
    }
}

fn targets(hits: Vec<Hit>) -> Vec<Row> {
    let mut seen = HashSet::new();
    hits.into_iter().filter(|h| seen.insert(h.target)).map(|h| Row::Hit(h.target)).collect()
}

pub fn compute_with<S: SwitcherSource + ?Sized>(app: &S, b: &Boost, raw: &str) -> Vec<Row> {
    let (q, mode) = parse(raw);
    let q = q.trim();
    let Some(mode) = mode else {
        if q.is_empty() {
            return sections(app);
        }
        return merged(app, b, q);
    };
    let here = app.sel_guild();
    let rows: Vec<Row> = if q.is_empty() {
        match mode {
            Mode::User | Mode::UserGlobal => recently_talked(app).into_iter().map(Row::Hit).collect(),
            Mode::Guild => targets(guilds(app, b, "", None, MODE_LIMIT)),
            Mode::Text => targets(channels(app, b, "", here, false, MODE_LIMIT)),
            Mode::Voice => targets(channels(app, b, "", here, true, MODE_LIMIT)),
            Mode::Game => Vec::new(),
        }
    } else {
        match mode {
            Mode::User => {
                let pool = match here {
                    Some(g) => guild_or_friends(app, g),
                    None => all_users(app),
                };
                targets(users(app, b, q, &pool, MODE_LIMIT))
            }
            Mode::UserGlobal => targets(users(app, b, q, &all_users(app), MODE_LIMIT)),
            Mode::Guild => targets(guilds(app, b, q, None, MODE_LIMIT)),
            Mode::Text => targets(channels(app, b, q, None, false, MODE_LIMIT)),
            Mode::Voice => targets(channels(app, b, q, None, true, MODE_LIMIT)),
            Mode::Game => Vec::new(),
        }
    };
    let mut out = vec![Row::Header(header(app, mode))];
    out.extend(rows);
    out
}

fn merged<S: SwitcherSource + ?Sized>(app: &S, b: &Boost, q: &str) -> Vec<Row> {
    let pool = all_users(app);
    let skip = app.sel_guild();
    let run = |limit: usize| -> Vec<Vec<Hit>> {
        vec![users(app, b, q, &pool, limit), group_dms(app, b, q, limit), channels(app, b, q, None, false, limit), guilds(app, b, q, skip, limit)]
    };
    let mut cats = run(LIMIT);
    let filled: Vec<usize> = (0..cats.len()).filter(|i| !cats[*i].is_empty()).collect();
    if let [only] = filled.as_slice() {
        cats[*only] = run(REFETCH_LIMIT).swap_remove(*only);
    }
    let mut all: Vec<Hit> = cats.into_iter().flatten().collect();
    all.sort_by(|x, y| y.score.total_cmp(&x.score));
    targets(all)
}