use std::{
    alloc::{GlobalAlloc, Layout},
    cell::{Cell, RefCell},
    collections::BTreeMap,
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

use gpui::{AppContext, Entity, HeadlessAppContext, size, px};
use gpui_component::Root;
use phoenix_api::{
    Cache, GatewayEvent,
    gateway::{expand, parse_dispatch, zstd::{ZstdEncoder, ZstdStream}},
};
use phoenix_app::{
    app::PhoenixApp,
    assets::Assets,
    backend::AppEvent,
    discord_backend::{convert, nav},
    mock::MockBackend,
};
use serde::Deserialize;
use serde_json::value::RawValue;

struct Counting;

thread_local! {
    static COUNT: Cell<(u64, u64)> = const { Cell::new((0, 0)) };
}

fn bump(n: usize) {
    let _ = COUNT.try_with(|c| {
        let (a, b) = c.get();
        c.set((a + 1, b + n as u64));
    });
}

fn counts() -> (u64, u64) {
    COUNT.with(Cell::get)
}

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        bump(l.size());
        unsafe { mimalloc::MiMalloc.alloc(l) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        unsafe { mimalloc::MiMalloc.dealloc(p, l) }
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
        bump(n);
        unsafe { mimalloc::MiMalloc.realloc(p, l, n) }
    }
}

#[global_allocator]
static A: Counting = Counting;

#[derive(Deserialize)]
struct Incoming<'a> {
    #[serde(rename = "op")]
    _op: u8,
    #[serde(borrow, default)]
    d: Option<&'a RawValue>,
    #[serde(default)]
    s: Option<u64>,
    #[serde(default)]
    t: Option<String>,
}

fn thread_cpu_ns() -> u64 {
    std::fs::read_to_string("/proc/thread-self/schedstat")
        .ok()
        .and_then(|s| s.split_whitespace().next().and_then(|v| v.parse().ok()))
        .unwrap_or(0)
}

#[derive(Default, Clone, Copy)]
struct Cost {
    ns: u64,
    allocs: u64,
    bytes: u64,
}

impl Cost {
    fn add(&mut self, o: Cost) {
        self.ns += o.ns;
        self.allocs += o.allocs;
        self.bytes += o.bytes;
    }
    fn min(self, o: Cost) -> Cost {
        if o.ns < self.ns { o } else { self }
    }
}

fn measure<T>(f: impl FnOnce() -> T) -> (T, Cost) {
    let (a0, b0) = counts();
    let t = Instant::now();
    let r = f();
    let ns = t.elapsed().as_nanos() as u64;
    let (a1, b1) = counts();
    (r, Cost { ns, allocs: a1 - a0, bytes: b1 - b0 })
}

struct Line {
    seq: u64,
    name: String,
    raw: String,
}

fn read_journal(path: &std::path::Path) -> Vec<Line> {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    text.lines()
        .filter_map(|l| {
            let mut p = l.splitn(3, '\t');
            let (seq, name, raw) = (p.next()?, p.next()?, p.next()?);
            Some(Line { seq: seq.parse().unwrap_or(0), name: name.to_owned(), raw: raw.to_owned() })
        })
        .collect()
}

fn app_label(e: &AppEvent) -> &'static str {
    match e {
        AppEvent::MessageCreate(_) => "MessageCreate",
        AppEvent::MessageUpdate(_) => "MessageUpdate",
        AppEvent::MessageDelete { .. } => "MessageDelete",
        AppEvent::TypingStart { .. } => "TypingStart",
        AppEvent::PresenceUpdate { .. } => "PresenceUpdate",
        AppEvent::GuildMembers { .. } => "GuildMembers",
        AppEvent::ChannelUnread { .. } => "ChannelUnread",
        AppEvent::VoiceStateUpdate { .. } => "VoiceStateUpdate",
        AppEvent::VoiceFlags { .. } => "VoiceFlags",
        AppEvent::Users(_) => "Users",
        AppEvent::GuildChannels { .. } => "GuildChannels",
        AppEvent::GuildUnread { .. } => "GuildUnread",
        AppEvent::DmUpsert(_) => "DmUpsert",
        AppEvent::Nav(_) => "Nav",
        AppEvent::MemberListRows { .. } => "MemberListRows",
        AppEvent::Activities { .. } => "Activities",
        AppEvent::PresenceReset(_) => "PresenceReset",
        AppEvent::Parity(_) => "Parity",
        _ => "other",
    }
}

#[derive(Default)]
struct Row {
    n: u64,
    inflate: Cost,
    envelope: Cost,
    parse: Cost,
    apply: Cost,
    adapt: Cost,
    app_events: u64,
    ui: Cost,
    handler: Cost,
    frame: Cost,
    notifies: u64,
}

fn us(c: Cost, n: u64) -> String {
    format!("{:.1}", c.ns as f64 / 1000. / n.max(1) as f64)
}

fn per(v: u64, n: u64) -> String {
    format!("{:.1}", v as f64 / n.max(1) as f64)
}

fn ui_only(ev: &GatewayEvent) -> bool {
    matches!(ev, GatewayEvent::PresenceUpdate(_) | GatewayEvent::GuildMemberListUpdate(_) | GatewayEvent::TypingStart(_) | GatewayEvent::HeartbeatAck { .. })
}

fn backend_events(cache: &Cache, adapter: &mut convert::Adapter, ev: &GatewayEvent) -> Vec<AppEvent> {
    let mut out = nav::on_gateway(cache, ev);
    out.extend(adapter.map(cache, ev));
    out
}

fn main() -> anyhow::Result<()> {
    phoenix_shots::isolate_prefs();
    let dir = std::path::PathBuf::from(std::env::args().nth(1).ok_or_else(|| anyhow::anyhow!("usage: gateway_replay <session dir> [loops]"))?);
    let loops: usize = std::env::args().nth(2).and_then(|a| a.parse().ok()).unwrap_or(20);
    let ready_raw = std::fs::read_to_string(dir.join("READY.json"))?;
    let sup_raw = std::fs::read_to_string(dir.join("READY_SUPPLEMENTAL.json")).ok();
    let lines = read_journal(&dir.join("journal.log"));
    println!("journal events={} ready_bytes={} loops={loops}", lines.len(), ready_raw.len());

    let base = || {
        let GatewayEvent::Ready(ready) = parse_dispatch("READY", &ready_raw) else { panic!("READY did not parse") };
        let cache = Cache::default();
        let ev = GatewayEvent::Ready(ready);
        cache.apply(&ev);
        let GatewayEvent::Ready(ready) = ev else { unreachable!() };
        let mut adapter = convert::Adapter::new(ready.user.id, convert::Prefs::from_ready(&ready));
        let mut boot = Vec::new();
        if let Some(sup) = &sup_raw {
            let ev = parse_dispatch("READY_SUPPLEMENTAL", sup);
            cache.apply(&ev);
            boot.extend(backend_events(&cache, &mut adapter, &ev));
        }
        (cache, ready, adapter, boot)
    };

    let frames: Vec<String> = lines
        .iter()
        .map(|l| format!(r#"{{"t":"{}","s":{},"op":0,"d":{}}}"#, l.name, l.seq, l.raw))
        .collect();
    let mut enc = ZstdEncoder::new();
    let packed: Vec<Vec<u8>> = frames.iter().map(|f| enc.encode(f.as_bytes())).collect();

    let mut rows: BTreeMap<String, Row> = BTreeMap::new();
    let mut best: Vec<[Cost; 5]> = vec![[Cost { ns: u64::MAX, ..Default::default() }; 5]; lines.len()];
    let cpu0 = thread_cpu_ns();
    let wall0 = Instant::now();
    for _ in 0..loops {
        let (cache, _ready, mut adapter, _) = base();
        let mut z = ZstdStream::new();
        for (i, p) in packed.iter().enumerate() {
            let (text, c_inf) = measure(|| z.push(p).ok().flatten().unwrap_or_default());
            let ((name, raw), c_env) = measure(|| {
                let inc: Incoming = serde_json::from_str(&text).expect("envelope");
                let _ = inc.s;
                (inc.t.unwrap_or_default(), inc.d.map(|d| d.get().to_owned()).unwrap_or_default())
            });
            let (evs, c_parse) = measure(|| expand(parse_dispatch(&name, &raw)));
            let (_, c_apply) = measure(|| {
                for ev in &evs {
                    cache.apply(ev);
                }
            });
            let (_, c_adapt) = measure(|| {
                let mut n = 0;
                for ev in &evs {
                    n += backend_events(&cache, &mut adapter, ev).len();
                }
                n
            });
            let b = &mut best[i];
            for (slot, c) in b.iter_mut().zip([c_inf, c_env, c_parse, c_apply, c_adapt]) {
                *slot = slot.min(c);
            }
        }
    }
    let cpu_backend = thread_cpu_ns() - cpu0;
    let wall_backend = wall0.elapsed();
    for (l, b) in lines.iter().zip(&best) {
        let r = rows.entry(l.name.clone()).or_default();
        r.n += 1;
        r.inflate.add(b[0]);
        r.envelope.add(b[1]);
        r.parse.add(b[2]);
        r.apply.add(b[3]);
        r.adapt.add(b[4]);
    }
    println!(
        "backend loops={loops} cpu_ms_per_loop={:.2} wall_ms_per_loop={:.2}",
        cpu_backend as f64 / 1e6 / loops as f64,
        wall_backend.as_secs_f64() * 1000. / loops as f64
    );

    let (cache, ready, mut adapter, boot) = base();
    let data = convert::build_ready(&cache, &ready, &adapter.prefs);
    let mut boot_events: Vec<AppEvent> = convert::self_activities(&ready).into_iter().collect();
    boot_events.extend(convert::self_status(&ready));
    boot_events.extend(nav::snapshot(&cache, &ready));
    boot_events.extend(boot);
    let mut per_line: Vec<Vec<AppEvent>> = Vec::with_capacity(lines.len());
    let mut bumps: Vec<bool> = Vec::with_capacity(lines.len());
    let mut by_kind: BTreeMap<&'static str, u64> = BTreeMap::new();
    for l in &lines {
        let mut out = Vec::new();
        let mut bump = false;
        for ev in expand(parse_dispatch(&l.name, &l.raw)) {
            bump |= cache.apply(&ev) || !ui_only(&ev);
            out.extend(backend_events(&cache, &mut adapter, &ev));
        }
        bumps.push(bump);
        for e in &out {
            *by_kind.entry(app_label(e)).or_default() += 1;
        }
        rows.entry(l.name.clone()).or_default().app_events += out.len() as u64;
        per_line.push(out);
    }
    let busiest_guild = lines
        .iter()
        .filter(|l| l.name == "GUILD_MEMBER_LIST_UPDATE")
        .filter_map(|l| serde_json::from_str::<serde_json::Value>(&l.raw).ok()?.get("guild_id")?.as_str()?.parse::<u64>().ok())
        .fold(BTreeMap::<u64, u32>::new(), |mut m, g| {
            *m.entry(g).or_default() += 1;
            m
        })
        .into_iter()
        .max_by_key(|(_, n)| *n)
        .map(|(g, _)| phoenix_app::model::Id(g));

    let text = gpui_platform::current_platform(true).text_system();
    let mut cx = HeadlessAppContext::with_platform(text, Arc::new(Assets), gpui_platform::current_headless_renderer);
    let fonts: Vec<std::borrow::Cow<'static, [u8]>> = [
        "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
        "/usr/share/fonts/truetype/noto/NotoSans-Medium.ttf",
        "/usr/share/fonts/truetype/noto/NotoSans-SemiBold.ttf",
        "/usr/share/fonts/truetype/noto/NotoSans-Bold.ttf",
    ]
    .iter()
    .filter_map(|p| std::fs::read(p).ok().map(Into::into))
    .collect();
    cx.update(|cx| {
        let _ = cx.text_system().add_fonts(fonts);
        phoenix_app::init(cx);
    });
    let view: Rc<RefCell<Option<Entity<PhoenixApp>>>> = Rc::default();
    let v2 = view.clone();
    let win = cx.open_window(size(px(1280.), px(800.)), move |window, cx| {
        let v = cx.new(|cx| PhoenixApp::new(Arc::new(MockBackend::new()), window, cx));
        *v2.borrow_mut() = Some(v.clone());
        cx.new(|cx| Root::new(v, window, cx))
    })?;
    let win: gpui::AnyWindowHandle = win.into();
    let v = view.borrow().clone().expect("view");
    let notified = Rc::new(Cell::new(0u64));
    let n2 = notified.clone();
    let _sub = cx.update(|cx| cx.observe(&v, move |_, _| n2.set(n2.get() + 1)));
    let frame = |cx: &mut HeadlessAppContext| {
        cx.simulate_frame_request(win);
        cx.run_until_parked();
        cx.advance_clock(Duration::from_millis(16));
    };
    cx.update(|cx| {
        v.update(cx, |app, cx| {
            app.apply_ready(data, cx);
            for e in boot_events {
                app.handle_event(e, cx);
            }
            if let Some(g) = busiest_guild {
                app.select_guild(Some(g), cx);
            }
        })
    });
    for _ in 0..30 {
        frame(&mut cx);
    }
    let ui_cpu0 = thread_cpu_ns();
    let mut total_notifies = 0;
    let mut drawn_allocs = 0u64;
    for ((l, evs), bump) in lines.iter().zip(per_line).zip(bumps) {
        if bump {
            phoenix_api::live_revision::bump();
        }
        let before = notified.get();
        let mut c_handler = Cost::default();
        let (_, c_ui) = measure(|| {
            cx.update(|cx| {
                v.update(cx, |app, cx| {
                    c_handler = measure(|| {
                        for e in evs {
                            app.handle_event(e, cx);
                        }
                    })
                    .1;
                })
            })
        });
        let (_, c_frame) = measure(|| frame(&mut cx));
        let n = notified.get() - before;
        total_notifies += n;
        drawn_allocs += c_frame.allocs;
        let r = rows.entry(l.name.clone()).or_default();
        r.ui.add(c_ui);
        r.handler.add(c_handler);
        r.frame.add(c_frame);
        r.notifies += n;
    }
    let ui_cpu = thread_cpu_ns() - ui_cpu0;
    println!(
        "ui events={} notifies={} ui_cpu_ms={:.1} frame_allocs={}",
        lines.len(),
        total_notifies,
        ui_cpu as f64 / 1e6,
        drawn_allocs
    );
    println!();
    println!("| event | n | inflate us | envelope us | parse us | apply us | adapt us | backend allocs/ev | backend KB/ev | app events/ev | ui us/ev | ui allocs/ev | handler us/ev | handler allocs/ev | notify/ev | frame us/ev | frame allocs/ev |");
    println!("|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|");
    let mut sum = Row::default();
    for (name, r) in &rows {
        let n = r.n;
        let ba = r.inflate.allocs + r.envelope.allocs + r.parse.allocs + r.apply.allocs + r.adapt.allocs;
        let bb = r.inflate.bytes + r.envelope.bytes + r.parse.bytes + r.apply.bytes + r.adapt.bytes;
        println!(
            "| {name} | {n} | {} | {} | {} | {} | {} | {} | {:.1} | {} | {} | {} | {} | {} | {} | {} | {} |",
            us(r.inflate, n),
            us(r.envelope, n),
            us(r.parse, n),
            us(r.apply, n),
            us(r.adapt, n),
            per(ba, n),
            bb as f64 / 1024. / n.max(1) as f64,
            per(r.app_events, n),
            us(r.ui, n),
            per(r.ui.allocs, n),
            us(r.handler, n),
            per(r.handler.allocs, n),
            per(r.notifies, n),
            us(r.frame, n),
            per(r.frame.allocs, n),
        );
        sum.n += n;
        sum.inflate.add(r.inflate);
        sum.envelope.add(r.envelope);
        sum.parse.add(r.parse);
        sum.apply.add(r.apply);
        sum.adapt.add(r.adapt);
        sum.app_events += r.app_events;
        sum.ui.add(r.ui);
        sum.handler.add(r.handler);
        sum.frame.add(r.frame);
        sum.notifies += r.notifies;
    }
    let n = sum.n;
    let ba = sum.inflate.allocs + sum.envelope.allocs + sum.parse.allocs + sum.apply.allocs + sum.adapt.allocs;
    let bb = sum.inflate.bytes + sum.envelope.bytes + sum.parse.bytes + sum.apply.bytes + sum.adapt.bytes;
    println!(
        "| **all** | {n} | {} | {} | {} | {} | {} | {} | {:.1} | {} | {} | {} | {} | {} | {} | {} | {} |",
        us(sum.inflate, n),
        us(sum.envelope, n),
        us(sum.parse, n),
        us(sum.apply, n),
        us(sum.adapt, n),
        per(ba, n),
        bb as f64 / 1024. / n.max(1) as f64,
        per(sum.app_events, n),
        us(sum.ui, n),
        per(sum.ui.allocs, n),
        us(sum.handler, n),
        per(sum.handler.allocs, n),
        per(sum.notifies, n),
        us(sum.frame, n),
        per(sum.frame.allocs, n),
    );
    println!();
    println!("app events by kind: {}", by_kind.iter().map(|(k, n)| format!("{k}={n}")).collect::<Vec<_>>().join(" "));
    Ok(())
}
