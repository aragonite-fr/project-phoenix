#[cfg(unix)]
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::{
    fs,
    io::{BufWriter, Write},
    path::PathBuf,
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, SystemTime},
};

use phoenix_api::{
    Cache, GatewayEvent,
    gateway::{RawDispatchHook, RawPayload, ResumeState, events::Ready, expand, parse_dispatch},
};

use phoenix_backend::backend::AppEvent;
use phoenix_backend::backend::ReadyData;
use phoenix_model::Id;
use phoenix_backend::types::home::NavEvent;

use super::{
    convert::{self, Adapter},
    nav,
};

const NAMES: [&str; 2] = ["READY", "READY_SUPPLEMENTAL"];
const RESUME_WINDOW: Duration = Duration::from_secs(150);
const JOURNAL_CAP: u64 = 48 * 1024 * 1024;
const COMPACT_AT: usize = 8192;
const COALESCE: Duration = Duration::from_secs(1);
const JOURNAL_BUFFER: usize = 64 * 1024;

pub fn dir() -> Option<PathBuf> {
    Some(phoenix_base::paths::cache_dir()?.join("session"))
}

fn file(name: &str) -> Option<PathBuf> {
    Some(dir()?.join(format!("{name}.json")))
}

fn journal_path() -> Option<PathBuf> {
    Some(dir()?.join("journal.log"))
}

fn owner_path() -> Option<PathBuf> {
    Some(dir()?.join("owner.lock"))
}

fn try_own(p: &std::path::Path) -> Option<fs::File> {
    let mut o = fs::OpenOptions::new();
    o.read(true).write(true).create(true).truncate(false);
    #[cfg(unix)]
    o.mode(0o600);
    let f = o.open(p).ok()?;
    match f.try_lock() {
        Ok(()) => Some(f),
        Err(fs::TryLockError::WouldBlock) => None,
        Err(fs::TryLockError::Error(e)) if e.kind() == std::io::ErrorKind::Unsupported => Some(f),
        Err(fs::TryLockError::Error(_)) => None,
    }
}

fn other_owner() -> bool {
    static HELD: Mutex<Option<fs::File>> = Mutex::new(None);
    let mut held = HELD.lock().unwrap_or_else(|e| e.into_inner());
    if held.is_none() {
        *held = owner_path().and_then(|p| try_own(&p));
    }
    held.is_none()
}

fn open_private(p: &std::path::Path, append: bool) -> std::io::Result<fs::File> {
    let mut o = fs::OpenOptions::new();
    o.create(true);
    #[cfg(unix)]
    o.mode(0o600);
    if append {
        o.append(true);
    } else {
        o.write(true).truncate(true);
    }
    o.open(p)
}

fn write_atomic(p: &std::path::Path, bytes: &[u8]) {
    let tmp = p.with_extension("part");
    let ok = open_private(&tmp, false).and_then(|mut f| f.write_all(bytes)).is_ok();
    if !(ok && fs::rename(&tmp, p).is_ok()) {
        let _ = fs::remove_file(&tmp);
    }
}

struct Rec {
    name: String,
    raw: RawPayload,
    seq: Option<u64>,
}

struct Files {
    jp: PathBuf,
    journal: Option<BufWriter<fs::File>>,
    size: u64,
}

impl Files {
    fn handle(&mut self, r: Rec) {
        match r.name.as_str() {
            "READY" => {
                self.journal = open_private(&self.jp, false).ok().map(|f| BufWriter::with_capacity(JOURNAL_BUFFER, f));
                self.size = 0;
                if let Some(p) = file("READY") {
                    write_atomic(&p, r.raw.as_str().as_bytes());
                }
            }
            "READY_SUPPLEMENTAL" => {
                if let Some(p) = file("READY_SUPPLEMENTAL") {
                    write_atomic(&p, r.raw.as_str().as_bytes());
                }
            }
            "TYPING_START" => {}
            _ => {
                if self.journal.is_none() && self.size == 0 && exists() {
                    self.journal = open_private(&self.jp, true).ok().map(|f| BufWriter::with_capacity(JOURNAL_BUFFER, f));
                    self.size = fs::metadata(&self.jp).map_or(0, |m| m.len());
                }
                if let Some(w) = self.journal.as_mut() {
                    let seq = r.seq.unwrap_or(0).to_string();
                    let raw = r.raw.as_str();
                    self.size += (seq.len() + r.name.len() + raw.len() + 3) as u64;
                    let wrote = [seq.as_bytes(), b"\t", r.name.as_bytes(), b"\t", raw.as_bytes(), b"\n"].iter().try_for_each(|b| w.write_all(b));
                    if wrote.is_err() || self.size > JOURNAL_CAP {
                        self.journal = None;
                        self.size = u64::MAX;
                        let _ = fs::remove_file(&self.jp);
                    }
                }
            }
        }
    }
}

enum Msg {
    Rec(Rec),
    Flush(mpsc::Sender<()>),
}

fn writer(rx: mpsc::Receiver<Msg>) {
    let Some(d) = dir() else { return };
    let mut db = fs::DirBuilder::new();
    db.recursive(true);
    #[cfg(unix)]
    db.mode(0o700);
    if db.create(&d).is_err() || other_owner() {
        return;
    }
    let Some(jp) = journal_path() else { return };
    let mut files = Files { jp, journal: None, size: 0 };
    while let Ok(first) = rx.recv() {
        let mut acks = Vec::new();
        let mut next = Some(first);
        let mut waited = false;
        loop {
            while let Some(m) = next.take() {
                match m {
                    Msg::Rec(r) => files.handle(r),
                    Msg::Flush(ack) => acks.push(ack),
                }
                next = rx.try_recv().ok();
            }
            if waited || !acks.is_empty() {
                break;
            }
            std::thread::park_timeout(COALESCE);
            waited = true;
            next = rx.try_recv().ok();
        }
        if let Some(w) = files.journal.as_mut() {
            let _ = w.flush();
        }
        for ack in acks {
            let _ = ack.send(());
        }
    }
}

struct Writer {
    tx: Mutex<mpsc::Sender<Msg>>,
    thread: Option<std::thread::Thread>,
}

static WRITER: OnceLock<Writer> = OnceLock::new();

fn writer_handle() -> &'static Writer {
    WRITER.get_or_init(|| {
        let (tx, rx) = mpsc::channel();
        let thread = std::thread::Builder::new().name("phoenix-snapshot".into()).spawn(move || writer(rx)).ok().map(|h| h.thread().clone());
        Writer { tx: Mutex::new(tx), thread }
    })
}

pub fn hook() -> RawDispatchHook {
    let w = writer_handle();
    Arc::new(move |name: &str, raw: RawPayload, seq: Option<u64>| {
        if name == "TYPING_START" {
            return;
        }
        let rec = Rec { name: name.to_owned(), raw, seq };
        let _ = w.tx.lock().unwrap_or_else(|e| e.into_inner()).send(Msg::Rec(rec));
    })
}

type Held = Vec<(String, RawPayload, Option<u64>)>;

pub fn held(to: RawDispatchHook) -> (RawDispatchHook, impl FnOnce() + Send) {
    let held = Arc::new(Mutex::new(Some(Held::new())));
    let (queue, target) = (held.clone(), to.clone());
    let hook: RawDispatchHook = Arc::new(move |name: &str, raw: RawPayload, seq: Option<u64>| {
        let mut q = queue.lock().unwrap_or_else(|e| e.into_inner());
        match q.as_mut() {
            Some(q) => q.push((name.to_owned(), raw, seq)),
            None => target(name, raw, seq),
        }
    });
    let release = move || {
        let mut q = held.lock().unwrap_or_else(|e| e.into_inner());
        for (name, raw, seq) in q.take().into_iter().flatten() {
            to(&name, raw, seq);
        }
    };
    (hook, release)
}

pub fn flush() {
    let Some(w) = WRITER.get() else { return };
    let (ack, done) = mpsc::channel();
    if w.tx.lock().unwrap_or_else(|e| e.into_inner()).send(Msg::Flush(ack)).is_err() {
        return;
    }
    if let Some(t) = &w.thread {
        t.unpark();
    }
    let _ = done.recv_timeout(Duration::from_millis(500));
}

pub fn exists() -> bool {
    file("READY").is_some_and(|p| p.is_file())
}

pub fn clear() {
    for n in NAMES {
        if let Some(p) = file(n) {
            let _ = fs::remove_file(p);
        }
    }
    if let Some(p) = journal_path() {
        let _ = fs::remove_file(p);
    }
    if let Some(d) = dir() {
        let _ = fs::remove_file(d.join("owner.pid"));
    }
}

pub struct Core {
    pub cache: Cache,
    pub ready: Box<Ready>,
    pub adapter: Adapter,
    pub resume: Option<ResumeState>,
}

type Ui = (ReadyData, Vec<AppEvent>);
type Loaded = (Ui, Option<Core>);
type HintRx = mpsc::Receiver<Option<ResumeState>>;

struct Stored {
    ready: String,
    supplemental: Option<String>,
    journal: Option<Vec<u8>>,
}

fn read_all() -> Option<Stored> {
    let ready = fs::read_to_string(file("READY")?).ok()?;
    let supplemental = file("READY_SUPPLEMENTAL").and_then(|p| fs::read_to_string(p).ok());
    let journal = journal_path().and_then(|p| fs::read(p).ok());
    Some(Stored { ready, supplemental, journal })
}

fn journal_fresh() -> bool {
    journal_path()
        .and_then(|p| fs::metadata(p).ok())
        .and_then(|m| m.modified().ok())
        .and_then(|t| SystemTime::now().duration_since(t).ok())
        .is_some_and(|age| age < RESUME_WINDOW)
}

fn last_seq(journal: &[u8]) -> Option<u64> {
    journal_records(journal).filter_map(|(seq, _, _)| seq.parse::<u64>().ok().filter(|s| *s > 0)).last()
}

fn ready_head(raw: &str) -> Option<(String, Option<String>)> {
    let head: std::collections::HashMap<String, &serde_json::value::RawValue> = serde_json::from_str(raw).ok()?;
    let session_id = serde_json::from_str(head.get("session_id")?.get()).ok()?;
    let resume_url = head.get("resume_gateway_url").map_or(Some(None), |v| serde_json::from_str(v.get()).ok())?;
    Some((session_id, resume_url))
}

fn hint(fresh: bool, raw: &str, journal: Option<&[u8]>) -> Option<ResumeState> {
    if !fresh || other_owner() {
        return None;
    }
    let seq = last_seq(journal?)?;
    let (session_id, resume_url) = ready_head(raw)?;
    Some(ResumeState { session_id, resume_url, seq })
}

fn load(fresh: bool, hint_tx: mpsc::Sender<Option<ResumeState>>) -> Option<Loaded> {
    let t0 = std::time::Instant::now();
    let Some(Stored { ready: raw, supplemental, journal }) = read_all() else {
        let _ = hint_tx.send(None);
        return None;
    };
    phoenix_base::perf::span("snapshot_read", t0);
    let _ = hint_tx.send(hint(fresh, &raw, journal.as_deref()));
    let GatewayEvent::Ready(ready) = parse_dispatch("READY", &raw) else { return None };
    phoenix_base::perf::span("snapshot_parsed", t0);
    drop(raw);
    let cache = Cache::default();
    let ev = GatewayEvent::Ready(ready);
    cache.apply(&ev);
    let GatewayEvent::Ready(ready) = ev else { return None };
    let me = convert::id(ready.user.id);
    let mut adapter = Adapter::new(ready.user.id, convert::Prefs::from_ready(&ready));
    adapter.note_ready_status(&ready);
    let mut people = Vec::new();
    if let Some(sup) = supplemental {
        let ev = parse_dispatch("READY_SUPPLEMENTAL", &sup);
        if matches!(ev, GatewayEvent::ReadySupplemental(_)) {
            cache.apply(&ev);
            people.extend(presence_events(nav::on_gateway(&cache, &ev)));
            people.extend(presence_events(adapter.map(&cache, &ev)));
        }
    }
    let last_seq = journal.and_then(|j| replay(&j, &cache, &mut adapter, &mut people, me));
    compact_people(&mut people, me);
    phoenix_base::perf::span("snapshot_replayed", t0);
    let data = convert::build_ready(&cache, &ready, &adapter.prefs);
    phoenix_base::perf::span("snapshot_built", t0);
    let mut events: Vec<AppEvent> = convert::self_activities(&ready).into_iter().collect();
    events.extend(convert::self_status(&ready));
    phoenix_api::rest::experiments::set_apex(ready.apex_experiments.as_ref());
    events.extend(nav::snapshot(&cache, &ready));
    events.extend(people);
    let resume = (fresh && !other_owner())
        .then_some(last_seq)
        .flatten()
        .map(|seq| ResumeState { session_id: ready.session_id.clone(), resume_url: ready.resume_gateway_url.clone(), seq });
    let core = resume.is_some().then(|| Core { cache, ready, adapter, resume });
    Some(((data, events), core))
}

fn presence_events(events: Vec<AppEvent>) -> impl Iterator<Item = AppEvent> {
    events.into_iter().filter(|e| {
        matches!(e, AppEvent::PresenceReset(_) | AppEvent::PresenceUpdate { .. } | AppEvent::Activities { .. } | AppEvent::Nav(NavEvent::Activity { .. }))
    })
}

fn compact_people(people: &mut Vec<AppEvent>, me: Id) {
    let reset = people.iter().rposition(|e| matches!(e, AppEvent::PresenceReset(_)));
    let key = |e: &AppEvent| match e {
        AppEvent::PresenceUpdate { user, .. } if *user != me => Some((0u8, *user)),
        AppEvent::Activities { user, .. } if *user != me => Some((1, *user)),
        AppEvent::Nav(NavEvent::Activity { user, .. }) if *user != me => Some((2, *user)),
        _ => None,
    };
    let mut seen = std::collections::HashSet::new();
    let mut keep = vec![true; people.len()];
    for (i, e) in people.iter().enumerate().rev() {
        if let Some(k) = key(e) {
            keep[i] = seen.insert(k) && !(k.0 < 2 && reset.is_some_and(|r| i < r));
        }
    }
    let mut keep = keep.into_iter();
    people.retain(|_| keep.next().unwrap_or(true));
    people.shrink_to_fit();
}

fn journal_lines(journal: &[u8]) -> impl Iterator<Item = Option<&str>> {
    let body = journal.strip_suffix(b"\n").unwrap_or(journal);
    let lines = (!journal.is_empty()).then(|| body.split(|b| *b == b'\n')).into_iter().flatten();
    lines.map(|l| std::str::from_utf8(l.strip_suffix(b"\r").unwrap_or(l)).ok())
}

fn journal_records(journal: &[u8]) -> impl Iterator<Item = (&str, &str, &str)> {
    journal_lines(journal).map_while(|line| {
        let mut parts = line?.splitn(3, '\t');
        Some((parts.next()?, parts.next()?, parts.next()?))
    })
}

fn replay(journal: &[u8], cache: &Cache, adapter: &mut Adapter, people: &mut Vec<AppEvent>, me: Id) -> Option<u64> {
    let mut last = None;
    let mut compact_at = COMPACT_AT;
    for (seq, name, raw) in journal_records(journal) {
        for ev in expand(parse_dispatch(name, raw)) {
            cache.apply(&ev);
            let mapped = adapter.map(cache, &ev);
            if matches!(ev, GatewayEvent::PresenceUpdate(_)) {
                people.extend(presence_events(nav::on_gateway(cache, &ev)));
                people.extend(presence_events(mapped));
                if people.len() >= compact_at {
                    compact_people(people, me);
                    compact_at = (people.len() * 2).max(COMPACT_AT);
                }
            }
        }
        if let Ok(s) = seq.parse::<u64>()
            && s > 0
        {
            last = Some(s);
        }
    }
    last
}

#[derive(Default)]
struct Shared {
    rx: Option<mpsc::Receiver<Option<Loaded>>>,
    ui: Option<Ui>,
    core: Option<Core>,
}

static SHARED: Mutex<Option<Shared>> = Mutex::new(None);
static HINT: Mutex<Option<HintRx>> = Mutex::new(None);
static FRESH: AtomicBool = AtomicBool::new(false);

pub fn preload() {
    FRESH.store(false, Ordering::Relaxed);
    HINT.lock().unwrap_or_else(|e| e.into_inner()).take();
    if !exists() {
        return;
    }
    let fresh = journal_fresh();
    let (tx, rx) = mpsc::channel();
    let (hint_tx, hint_rx) = mpsc::channel();
    if std::thread::Builder::new()
        .name("phoenix-snapshot-load".into())
        .spawn(move || {
            let _ = tx.send(load(fresh, hint_tx));
        })
        .is_ok()
    {
        *SHARED.lock().unwrap_or_else(|e| e.into_inner()) = Some(Shared { rx: Some(rx), ..Default::default() });
        *HINT.lock().unwrap_or_else(|e| e.into_inner()) = Some(hint_rx);
        FRESH.store(fresh, Ordering::Relaxed);
    }
}

pub fn preload_once() {
    if SHARED.lock().unwrap_or_else(|e| e.into_inner()).is_none() {
        preload();
    }
}

pub fn resume_hint() -> Option<ResumeState> {
    let rx = HINT.lock().unwrap_or_else(|e| e.into_inner()).take()?;
    rx.recv().ok().flatten()
}

fn with_loaded<T>(f: impl FnOnce(&mut Shared) -> Option<T>) -> Option<T> {
    let mut g = SHARED.lock().unwrap_or_else(|e| e.into_inner());
    let sh = g.as_mut()?;
    if let Some(rx) = sh.rx.take()
        && let Ok(Some((ui, core))) = rx.recv()
    {
        sh.ui = Some(ui);
        sh.core = core;
    }
    f(sh)
}

pub fn take() -> Option<Ui> {
    with_loaded(|s| s.ui.take())
}

pub fn may_resume() -> bool {
    FRESH.load(Ordering::Relaxed)
}

pub fn settle() {
    with_loaded(|s| {
        s.core = None;
        Some(())
    });
}

pub fn take_core(hint: &ResumeState) -> Option<Core> {
    with_loaded(|s| s.core.take()).filter(|c| c.resume.as_ref().is_some_and(|r| r.session_id == hint.session_id && r.resume_url == hint.resume_url && r.seq == hint.seq))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dispatches_are_held_until_the_connection_is_accepted() {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = seen.clone();
        let (hook, release) = held(Arc::new(move |_: &str, _: RawPayload, seq: Option<u64>| log.lock().unwrap().push(seq)));
        let payload = || RawPayload::new("{}");
        hook("READY", payload(), Some(1));
        assert!(seen.lock().unwrap().is_empty());
        release();
        hook("MESSAGE_CREATE", payload(), Some(2));
        assert_eq!(*seen.lock().unwrap(), vec![Some(1), Some(2)]);
    }

    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("phoenix-owner-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn replayed_presence_keeps_only_the_last_state_per_user() {
        use phoenix_model::Presence;
        let me = Id(1);
        let pu = |u: u64, presence| AppEvent::PresenceUpdate { user: Id(u), presence };
        let acts = |u: u64| AppEvent::Activities { user: Id(u), activities: Vec::new() };
        let nav = |u: u64, a: Option<&'static str>| AppEvent::Nav(NavEvent::Activity { user: Id(u), activity: a.map(Into::into) });
        let mut people = vec![
            pu(2, Presence::Online),
            acts(2),
            nav(2, Some("a")),
            pu(1, Presence::Idle),
            pu(3, Presence::Online),
            AppEvent::PresenceReset(me),
            pu(2, Presence::Dnd),
            pu(1, Presence::Online),
            nav(2, None),
            pu(2, Presence::Idle),
        ];
        compact_people(&mut people, me);
        let got: Vec<String> = people
            .iter()
            .map(|e| match e {
                AppEvent::PresenceUpdate { user, presence } => format!("p{}:{presence:?}", user.0),
                AppEvent::Activities { user, .. } => format!("a{}", user.0),
                AppEvent::Nav(NavEvent::Activity { user, activity }) => format!("n{}:{activity:?}", user.0),
                AppEvent::PresenceReset(_) => "reset".into(),
                _ => "other".into(),
            })
            .collect();
        assert_eq!(got, ["p1:Idle", "reset", "p1:Online", "n2:None", "p2:Idle"]);
    }

    #[test]
    fn journal_lines_match_buffered_line_reading() {
        use std::io::BufRead;
        let cases: [&[u8]; 6] = [b"", b"\n", b"1\tA\t{}\n2\tB\t{}\n", b"1\tA\t{}\r\n2\tB\t{\"x\":1}", b"1\tA\t{}\n\n3\tC\t{}\n", b"1\tA\t{}\n2\tB\t\xff\n3\tC\t{}\n"];
        for bytes in cases {
            let mut want = Vec::new();
            for line in std::io::Cursor::new(bytes).lines() {
                match line {
                    Ok(l) => want.push(Some(l)),
                    Err(_) => {
                        want.push(None);
                        break;
                    }
                }
            }
            let mut got = Vec::new();
            for line in journal_lines(bytes) {
                got.push(line.map(str::to_owned));
                if line.is_none() {
                    break;
                }
            }
            assert_eq!(got, want, "{bytes:?}");
        }
    }

    #[test]
    fn last_seq_stops_where_the_replay_stops() {
        assert_eq!(last_seq(b""), None);
        assert_eq!(last_seq(b"0\tREADY_X\t{}\n"), None);
        assert_eq!(last_seq(b"5\tA\t{}\n7\tB\tnot json\n0\tC\t{}\n"), Some(7));
        assert_eq!(last_seq(b"5\tA\t{}\nbroken line\n9\tB\t{}\n"), Some(5));
        assert_eq!(last_seq(b"5\tA\t{}\n8\tB\t\xff\n9\tC\t{}\n"), Some(5));
        assert_eq!(last_seq(b"5\tA\t{}\n12\tB\t{\"partial"), Some(12));
        let records: Vec<_> = journal_records(b"1\tA\t{\"a\":\"x\ty\"}\n2\tB\t{}\n").collect();
        assert_eq!(records, [("1", "A", "{\"a\":\"x\ty\"}"), ("2", "B", "{}")]);
    }

    #[test]
    fn ready_head_matches_the_full_ready_parse() {
        let raw = r#"{"v":9,"user":{"id":"1","username":"a","discriminator":"0"},"guilds":[{"id":"2","name":"x"}],"session_id":"abc","resume_gateway_url":"wss://r.example"}"#;
        assert_eq!(ready_head(raw), Some(("abc".into(), Some("wss://r.example".into()))));
        if let GatewayEvent::Ready(r) = parse_dispatch("READY", raw) {
            assert_eq!(ready_head(raw), Some((r.session_id.clone(), r.resume_gateway_url.clone())));
        }
        assert_eq!(ready_head(r#"{"session_id":"abc"}"#), Some(("abc".into(), None)));
        assert_eq!(ready_head(r#"{"session_id":"abc","resume_gateway_url":null}"#), Some(("abc".into(), None)));
        assert_eq!(ready_head(r#"{"user":{}}"#), None);
    }

    #[test]
    fn second_owner_is_refused_while_first_holds_the_lock() {
        let d = scratch("held");
        let p = d.join("owner.lock");
        let first = try_own(&p).expect("first owner");
        assert!(try_own(&p).is_none());
        drop(first);
        assert!(try_own(&p).is_some());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn stale_lock_file_does_not_block_a_new_owner() {
        let d = scratch("stale");
        let p = d.join("owner.lock");
        fs::write(&p, b"12345").unwrap();
        assert!(try_own(&p).is_some());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn lock_survives_its_file_being_reopened() {
        let d = scratch("reopen");
        let p = d.join("owner.lock");
        let _first = try_own(&p).expect("first owner");
        let again = fs::OpenOptions::new().read(true).write(true).open(&p).unwrap();
        assert!(matches!(again.try_lock(), Err(fs::TryLockError::WouldBlock)));
        let _ = fs::remove_dir_all(&d);
    }
}
