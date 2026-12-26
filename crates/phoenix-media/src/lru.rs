use std::{
    cell::RefCell,
    collections::{HashMap, HashSet, VecDeque},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

use gpui::{
    AnyElement, App, AppContext, Bounds, Element, ElementId, Entity, Global, GlobalElementId, ImageCache, ImageCacheError, ImageCacheItem, InspectorElementId, IntoElement, LayoutId,
    ParentElement, Pixels, RenderImage, Resource, SharedString, Styled, WeakEntity, Window, hash,
};

pub const BUDGET_BYTES: u64 = 80 * 1024 * 1024;
pub const RECENT_EXTRA_BYTES: u64 = 120 * 1024 * 1024;
const HOT_IDLE_BYTES: u64 = 32 * 1024 * 1024;
const COLD_MAX_IMAGE_BYTES: u64 = 64 * 1024 * 1024;
const COLD_LEVEL: i32 = 1;
const RECENT_CONTEXTS: usize = 14;
const KEEP_FRAMES: u64 = 2;
const KEEP_FOR: Duration = Duration::from_secs(5);
const MAX_FAILED_ITEMS: usize = 512;
const SWEEP_EVERY: u64 = 64;
const SWEEP_AFTER: Duration = Duration::from_secs(6);

static FRAME: AtomicU64 = AtomicU64::new(1);

thread_local! {
    static CONTEXT: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    static RECENT: RefCell<VecDeque<u64>> = const { RefCell::new(VecDeque::new()) };
    static DRAW: std::cell::Cell<u64> = const { std::cell::Cell::new(1) };
    static REGION: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static LAID_OUT: RefCell<[u64; REGIONS]> = const { RefCell::new([0; REGIONS]) };
    static READY: RefCell<HashSet<u64>> = RefCell::new(HashSet::new());
    static PLACED: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    static DRAWN: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    static ARMED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

const REGIONS: usize = 16;

fn laid_out(region: usize) -> u64 {
    LAID_OUT.with_borrow(|l| l.get(region).copied().unwrap_or(0))
}

fn regions_placed(mask: u32) {
    let gone = PLACED.replace(mask) & !mask;
    LAID_OUT.with_borrow_mut(|l| {
        for (region, count) in l.iter_mut().enumerate() {
            if gone & (1 << region) != 0 {
                *count += 1;
            }
        }
    });
}

pub fn arm_sweep(placed: impl Fn(&App) -> Option<u32> + 'static, cx: &mut App) {
    let mut seen = DRAWN.get() + 1;
    DRAWN.set(seen);
    if ARMED.replace(true) {
        return;
    }
    cx.spawn(async move |cx| {
        loop {
            cx.background_executor().timer(SWEEP_AFTER).await;
            let settled = DRAWN.get() == seen;
            seen = DRAWN.get();
            if settled {
                ARMED.set(false);
            }
            cx.update(|cx| {
                if let Some(mask) = placed(cx) {
                    regions_placed(mask);
                }
                if chat().is_some_and(|cache| cache.update(cx, |c, cx| c.sweep(cx))) {
                    phoenix_base::memory::release_soon();
                }
            });
            if settled {
                break;
            }
        }
    })
    .detach();
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Seen {
    layouts: [u64; REGIONS],
    pinned: bool,
    untracked: u64,
}

impl Seen {
    pub fn mark(&mut self) {
        let region = REGION.get();
        *self = self.load(region, laid_out(region), DRAW.get());
    }

    pub fn left_screen(self) -> bool {
        self.off_screen(laid_out)
    }

    fn load(mut self, region: usize, layout: u64, draw: u64) -> Self {
        if region == 0 {
            self.pinned = true;
            self.untracked = draw;
        } else {
            self.layouts[region] = layout;
            self.pinned &= self.untracked == draw;
        }
        self
    }

    fn off_screen(self, laid_out: impl Fn(usize) -> u64) -> bool {
        let mut seen = self.layouts.iter().enumerate().filter(|(_, layout)| **layout != 0).peekable();
        !self.pinned && seen.peek().is_some() && seen.all(|(region, layout)| laid_out(region) > *layout)
    }
}

pub struct Tracked {
    region: usize,
    child: AnyElement,
}

pub fn tracked(region: usize, child: impl IntoElement) -> Tracked {
    Tracked { region: region.min(REGIONS - 1), child: child.into_any_element() }
}

fn within<R>(region: usize, f: impl FnOnce() -> R) -> R {
    let outer = REGION.replace(region);
    let out = f();
    REGION.set(outer);
    out
}

impl IntoElement for Tracked {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}

impl Element for Tracked {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, window: &mut Window, cx: &mut App) -> (LayoutId, ()) {
        let region = self.region;
        LAID_OUT.with_borrow_mut(|l| l[region] += 1);
        PLACED.set(PLACED.get() | (1 << region));
        (within(region, || self.child.request_layout(window, cx)), ())
    }

    fn prepaint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, _: Bounds<Pixels>, _: &mut (), window: &mut Window, cx: &mut App) {
        let region = self.region;
        let child = &mut self.child;
        window.with_image_cache(chat().map(gpui::AnyImageCache::from), |window| within(region, || child.prepaint(window, cx)));
    }

    fn paint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, _: Bounds<Pixels>, _: &mut (), _: &mut (), window: &mut Window, cx: &mut App) {
        within(self.region, || self.child.paint(window, cx));
    }
}

pub fn next_frame(context: u64, advance: bool) {
    DRAW.set(DRAW.get() + 1);
    if advance {
        FRAME.fetch_add(1, Ordering::Relaxed);
    }
    if CONTEXT.replace(context) != context && context != 0 {
        RECENT.with_borrow_mut(|r| {
            r.retain(|c| *c != context);
            r.push_back(context);
            while r.len() > RECENT_CONTEXTS {
                r.pop_front();
            }
        });
    }
}

fn previous_context() -> Option<u64> {
    let current = CONTEXT.get();
    RECENT.with_borrow(|r| r.iter().rev().copied().find(|c| *c != current && *c != 0))
}

fn stays_hot(context: u64, previous: Option<u64>, hot: &mut u64, bytes: u64, budget: u64) -> bool {
    if previous != Some(context) {
        return false;
    }
    *hot += bytes;
    *hot <= budget
}

fn recent_rank(context: u64) -> Option<u64> {
    if context == 0 {
        return None;
    }
    RECENT.with_borrow(|r| r.iter().position(|c| *c == context).map(|i| i as u64 + 1))
}

fn env_mb(name: &str, default: u64) -> u64 {
    std::env::var(name).ok().and_then(|v| v.parse::<u64>().ok()).map_or(default, |mb| mb * 1024 * 1024)
}

fn frame() -> u64 {
    FRAME.load(Ordering::Relaxed)
}

struct Cold {
    data: Box<[u8]>,
    width: u32,
    height: u32,
    full: bool,
}

impl Cold {
    fn pack(img: &RenderImage, full: bool) -> Option<Self> {
        if img.frame_count() != 1 {
            return None;
        }
        let s = img.size(0);
        let (width, height) = (u32::try_from(s.width.0).ok()?, u32::try_from(s.height.0).ok()?);
        let raw = img.as_bytes(0)?;
        let mut out = Vec::with_capacity(zstd_safe::compress_bound(raw.len()));
        zstd_safe::compress(&mut out, raw, COLD_LEVEL).ok()?;
        Some(Self { data: out.into_boxed_slice(), width, height, full })
    }

    fn raw_len(&self) -> u64 {
        u64::from(self.width) * u64::from(self.height) * 4
    }

    fn restore(&self) -> Option<Arc<RenderImage>> {
        let len = usize::try_from(self.raw_len()).ok()?;
        let mut out = Vec::with_capacity(len);
        let n = zstd_safe::decompress(&mut out, &self.data).ok()?;
        if n != len {
            return None;
        }
        let buf = image::RgbaImage::from_raw(self.width, self.height, out)?;
        Some(Arc::new(RenderImage::new(vec![image::Frame::new(buf)])))
    }
}

fn coolable(resource: &Resource) -> bool {
    let Resource::Uri(uri) = resource else {
        return false;
    };
    let s: &str = uri;
    let path = s.split(['?', '#']).next().unwrap_or(s);
    let svg = path.get(path.len().saturating_sub(4)..).is_some_and(|e| e.eq_ignore_ascii_case(".svg"));
    !svg && (s.starts_with("https://cdn.discordapp.com/") || s.starts_with("https://media.discordapp.net/") || s.starts_with("https://images-ext-"))
}

fn settles(context: u64, current: u64, off_screen: bool, img: &Arc<RenderImage>, owners: usize) -> bool {
    (context != current || off_screen) && Arc::strong_count(img) <= owners
}

struct Entry {
    item: Option<ImageCacheItem>,
    still: Option<Arc<RenderImage>>,
    warm: Option<Arc<RenderImage>>,
    cold: Option<Cold>,
    packing: bool,
    coolable: bool,
    frame: u64,
    used: Instant,
    context: u64,
    bytes: Option<u64>,
    seen: Seen,
}

impl Entry {
    fn off_screen(&self) -> bool {
        self.seen.left_screen()
    }

    fn held(&self) -> Option<(Arc<RenderImage>, bool)> {
        if let Some(w) = &self.warm {
            return Some((w.clone(), true));
        }
        if let Some(s) = &self.still {
            return Some((s.clone(), false));
        }
        match self.item.as_ref().and_then(ImageCacheItem::get) {
            Some(Ok(img)) => Some((img, true)),
            _ => None,
        }
    }

    fn release(&mut self, mut window: Option<&mut Window>, cx: &mut App) {
        let loaded = match self.item.take().as_ref().and_then(ImageCacheItem::get) {
            Some(Ok(img)) => Some(img),
            _ => None,
        };
        for img in [self.warm.take(), self.still.take(), loaded].into_iter().flatten() {
            cx.drop_image(img, window.as_deref_mut());
        }
        self.bytes = None;
    }
}

pub struct LruImageCache {
    this: WeakEntity<LruImageCache>,
    items: HashMap<u64, Entry>,
    retired: Vec<(Arc<RenderImage>, u64)>,
    loads: u64,
    budget: u64,
    recent_extra: u64,
    hot_idle: u64,
    keep_for: Duration,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Tier {
    Old,
    Recent(u64),
    Fresh,
}

#[derive(Clone, Copy, Debug)]
struct Candidate {
    tier: Tier,
    frame: u64,
    key: u64,
    bytes: u64,
}

fn still_of(img: &RenderImage) -> Option<Arc<RenderImage>> {
    if img.frame_count() < 2 {
        return None;
    }
    let s = img.size(0);
    let buf = image::RgbaImage::from_raw(u32::try_from(s.width.0).ok()?, u32::try_from(s.height.0).ok()?, img.as_bytes(0)?.to_vec())?;
    Some(Arc::new(RenderImage::new(vec![image::Frame::new(buf)])))
}

fn bytes_of(img: &RenderImage) -> u64 {
    (0..img.frame_count())
        .map(|i| {
            let s = img.size(i);
            s.width.0.max(0) as u64 * s.height.0.max(0) as u64 * 4
        })
        .sum()
}

impl LruImageCache {
    pub fn new(budget: u64, cx: &mut App) -> Entity<Self> {
        let budget = env_mb("PHX_IMAGE_BUDGET_MB", budget);
        let recent_extra = env_mb("PHX_IMAGE_RECENT_MB", RECENT_EXTRA_BYTES);
        let hot_idle = env_mb("PHX_IMAGE_HOT_MB", HOT_IDLE_BYTES);
        let e = cx.new(|cx| Self { this: cx.weak_entity(), items: HashMap::new(), retired: Vec::new(), loads: 0, budget, recent_extra, hot_idle, keep_for: KEEP_FOR });
        cx.observe_release(&e, |c, cx| {
            READY.with_borrow_mut(HashSet::clear);
            for (_, mut e) in c.items.drain() {
                e.release(None, cx);
            }
            for (img, _) in c.retired.drain(..) {
                cx.drop_image(img, None);
            }
        })
        .detach();
        e
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn footprint(&self) -> (u64, u64, u64) {
        let current = CONTEXT.get();
        let (mut shown, mut left, mut packed) = (0, 0, 0);
        for e in self.items.values() {
            let decoded = e.held().map_or(0, |(img, _)| bytes_of(&img));
            if e.context == current {
                shown += decoded;
            } else {
                left += decoded;
            }
            packed += e.cold.as_ref().map_or(0, |c| c.data.len() as u64);
        }
        (shown, left, packed)
    }

    fn sweep(&mut self, cx: &mut App) -> bool {
        self.evict(None, None, cx)
    }

    fn evict(&mut self, protected: Option<u64>, mut window: Option<&mut Window>, cx: &mut App) -> bool {
        let mut freed = false;
        let mut entries: Vec<Candidate> = Vec::with_capacity(self.items.len());
        let fresh = frame().saturating_sub(KEEP_FRAMES);
        self.retired.retain(|(img, at)| {
            let keep = *at >= fresh;
            if !keep {
                freed = true;
                cx.drop_image(img.clone(), window.as_deref_mut());
            }
            keep
        });
        let current = CONTEXT.get();
        let keep_for = self.keep_for;
        for (k, e) in &mut self.items {
            let off = e.off_screen();
            let idle = Some(*k) != protected && e.used.elapsed() >= keep_for && (off || e.frame < fresh);
            let settle = idle && e.held().is_some_and(|(img, _)| settles(e.context, current, off, &img, 2));
            if settle
                && e.still.is_some()
                && let Some(Ok(img)) = e.item.take().as_ref().and_then(ImageCacheItem::get)
            {
                cx.drop_image(img, window.as_deref_mut());
                freed = true;
            } else if settle
                && e.still.is_none()
                && let Some(Ok(img)) = e.item.as_ref().and_then(ImageCacheItem::get)
                && let Some(still) = still_of(&img)
            {
                cx.drop_image(img, window.as_deref_mut());
                e.item = None;
                e.bytes = Some(bytes_of(&still));
                e.still = Some(still);
                freed = true;
            }
            if e.bytes.is_none() {
                e.bytes = e.held().map(|(img, _)| bytes_of(&img)).or_else(|| e.cold.as_ref().map(Cold::raw_len));
            }
            if let Some(bytes) = e.bytes {
                let tier = if idle { recent_rank(e.context).map_or(Tier::Old, Tier::Recent) } else { Tier::Fresh };
                entries.push(Candidate { tier, frame: e.frame, key: *k, bytes });
            }
        }
        let victims = select_evictions(&mut entries, self.budget, self.recent_extra);
        for k in victims {
            READY.with_borrow_mut(|r| r.remove(&k));
            if let Some(mut e) = self.items.remove(&k) {
                e.release(window.as_deref_mut(), cx);
                freed = true;
            }
        }
        freed |= self.cool(&mut entries, window, cx);
        if self.items.len() > MAX_FAILED_ITEMS {
            self.items.retain(|k, e| {
                Some(*k) == protected
                    || e.frame >= fresh
                    || e.still.is_some()
                    || e.warm.is_some()
                    || e.cold.is_some()
                    || !matches!(e.item.as_ref().and_then(ImageCacheItem::get), Some(Err(_)))
            });
        }
        freed
    }

    fn cool(&mut self, entries: &mut [Candidate], mut window: Option<&mut Window>, cx: &mut App) -> bool {
        let mut freed = false;
        entries.sort_unstable_by_key(|c| std::cmp::Reverse((c.frame, c.key)));
        let mut hot = 0u64;
        let current = CONTEXT.get();
        let previous = previous_context();
        for c in entries.iter().filter(|c| c.tier != Tier::Fresh) {
            let Some(e) = self.items.get_mut(&c.key) else {
                continue;
            };
            let Some((img, full)) = e.held() else {
                continue;
            };
            if !settles(e.context, current, e.off_screen(), &img, 2) {
                continue;
            }
            if stays_hot(e.context, previous, &mut hot, c.bytes, self.hot_idle) {
                continue;
            }
            if e.cold.is_some() {
                e.release(window.as_deref_mut(), cx);
                freed = true;
            } else if e.coolable && !e.packing && img.frame_count() == 1 && c.bytes <= COLD_MAX_IMAGE_BYTES {
                e.packing = true;
                let (this, key) = (self.this.clone(), c.key);
                cx.spawn(async move |cx| {
                    let src = img.clone();
                    let cold = cx.background_spawn(async move { Cold::pack(&src, full) }).await;
                    this.update(cx, |c, cx| c.packed(key, &img, cold, cx)).ok();
                })
                .detach();
            }
        }
        freed
    }

    fn packed(&mut self, key: u64, img: &Arc<RenderImage>, cold: Option<Cold>, cx: &mut App) {
        let fresh = frame().saturating_sub(KEEP_FRAMES);
        let Some(e) = self.items.get_mut(&key) else {
            return;
        };
        e.packing = false;
        if !e.held().is_some_and(|(h, _)| Arc::ptr_eq(&h, img)) {
            return;
        }
        let Some(cold) = cold else {
            e.coolable = false;
            return;
        };
        e.cold = Some(cold);
        let off = e.off_screen();
        if settles(e.context, CONTEXT.get(), off, img, 2) && (off || e.frame < fresh) && e.used.elapsed() >= self.keep_for {
            e.release(None, cx);
            phoenix_base::memory::release_soon();
        }
    }
}

fn select_evictions(entries: &mut [Candidate], budget: u64, recent_extra: u64) -> Vec<u64> {
    let mut used: u64 = entries.iter().map(|c| c.bytes).sum();
    if used <= budget {
        return Vec::new();
    }
    entries.sort_unstable_by_key(|c| (c.tier, c.frame, c.key));
    let mut victims = Vec::new();
    let mut pass = |tier: fn(Tier) -> bool, limit: u64, used: &mut u64| {
        let target = limit * 9 / 10;
        for c in entries.iter().filter(|c| tier(c.tier)) {
            if *used <= target {
                break;
            }
            *used = used.saturating_sub(c.bytes);
            victims.push(c.key);
        }
    };
    pass(|t| t == Tier::Old, budget, &mut used);
    if used > budget + recent_extra {
        pass(|t| matches!(t, Tier::Recent(_)), budget + recent_extra, &mut used);
    }
    victims
}

impl ImageCache for LruImageCache {
    fn load(&mut self, resource: &Resource, window: &mut Window, cx: &mut App) -> Option<Result<Arc<RenderImage>, ImageCacheError>> {
        self.loads += 1;
        let now = frame();
        let key = hash(resource);
        let inserted = !self.items.contains_key(&key);
        let context = CONTEXT.get();
        let entry = self.items.entry(key).or_insert_with(|| Entry {
            item: None,
            still: None,
            warm: None,
            cold: None,
            packing: false,
            coolable: coolable(resource),
            frame: now,
            used: Instant::now(),
            context,
            bytes: None,
            seen: Seen::default(),
        });
        entry.seen.mark();
        entry.frame = now;
        entry.used = Instant::now();
        entry.context = context;
        if entry.item.is_none()
            && entry.still.is_none()
            && entry.warm.is_none()
            && let Some(c) = entry.cold.take()
            && let Some(img) = c.restore()
        {
            if c.full {
                entry.warm = Some(img);
            } else {
                entry.still = Some(img);
            }
            entry.cold = Some(c);
            entry.bytes = None;
        }
        let out = if let Some(warm) = entry.warm.clone() {
            Some(Ok(warm))
        } else {
            let item = entry.item.get_or_insert_with(|| ImageCacheItem::new(resource, cx));
            match (item.use_image(window), entry.still.clone()) {
                (out, None) => out,
                (Some(Ok(full)), Some(still)) => {
                    entry.still = None;
                    entry.bytes = None;
                    self.retired.push((still, now));
                    Some(Ok(full))
                }
                (_, Some(still)) => Some(Ok(still)),
            }
        };
        if matches!(out, Some(Ok(_))) {
            READY.with_borrow_mut(|r| r.insert(key));
        }
        if inserted || self.loads.is_multiple_of(SWEEP_EVERY) {
            self.evict(Some(key), Some(window), cx);
        }
        out
    }
}

pub fn ready(url: &SharedString) -> bool {
    let key = hash(&Resource::Uri(gpui::SharedUri::from(url.clone())));
    READY.with_borrow(|r| r.contains(&key))
}

struct SharedCache(#[allow(dead_code)] Entity<LruImageCache>);
impl Global for SharedCache {}

thread_local! {
    static SHARED: RefCell<Option<WeakEntity<LruImageCache>>> = const { RefCell::new(None) };
}

pub fn init(cx: &mut App) {
    let c = LruImageCache::new(BUDGET_BYTES, cx);
    SHARED.with_borrow_mut(|s| *s = Some(c.downgrade()));
    cx.set_global(SharedCache(c));
}

pub fn chat() -> Option<Entity<LruImageCache>> {
    SHARED.with_borrow(|s| s.as_ref()?.upgrade())
}

pub fn cached(image: gpui::Img) -> gpui::Img {
    match chat() {
        Some(cache) => image.image_cache(&cache),
        None => image,
    }
}

pub fn scope(child: impl IntoElement) -> AnyElement {
    match chat() {
        Some(cache) => gpui::image_cache(cache).size_full().child(child).into_any_element(),
        None => child.into_any_element(),
    }
}

pub fn deferred(child: impl IntoElement) -> gpui::Deferred {
    match chat() {
        Some(cache) => gpui::deferred(gpui::image_cache(cache).child(child)),
        None => gpui::deferred(child),
    }
}

pub fn deferred_full(child: impl IntoElement) -> gpui::Deferred {
    match chat() {
        Some(cache) => gpui::deferred(gpui::image_cache(cache).absolute().top_0().left_0().size_full().child(child)),
        None => gpui::deferred(child),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(tier: Tier, frame: u64, key: u64, bytes: u64) -> Candidate {
        Candidate { tier, frame, key, bytes }
    }

    #[test]
    fn only_the_previous_channel_keeps_decoded_images_when_idle() {
        let mut hot = 0;
        assert!(stays_hot(7, Some(7), &mut hot, 10, 25));
        assert!(stays_hot(7, Some(7), &mut hot, 10, 25));
        assert!(!stays_hot(7, Some(7), &mut hot, 10, 25));
        let mut hot = 0;
        assert!(!stays_hot(8, Some(7), &mut hot, 1, 25));
        assert!(!stays_hot(8, None, &mut hot, 1, 25));
        assert_eq!(hot, 0);
    }

    #[test]
    fn evicts_oldest_first_when_over_budget() {
        let mut e = vec![c(Tier::Old, 1, 10, 50), c(Tier::Old, 2, 20, 50), c(Tier::Old, 3, 30, 50)];
        assert_eq!(select_evictions(&mut e, 100, 0), vec![10, 20]);
    }

    #[test]
    fn never_evicts_fresh_images() {
        let mut e = vec![c(Tier::Fresh, 100, 1, 60), c(Tier::Fresh, 101, 2, 60), c(Tier::Fresh, 102, 3, 60)];
        assert!(select_evictions(&mut e, 100, 0).is_empty());
        let mut e = vec![c(Tier::Old, 90, 1, 60), c(Tier::Fresh, 101, 2, 60), c(Tier::Fresh, 102, 3, 60)];
        assert_eq!(select_evictions(&mut e, 100, 0), vec![1]);
    }

    #[test]
    fn keeps_recent_channels_within_their_extra_budget() {
        let mut e = vec![c(Tier::Recent(1), 1, 1, 60), c(Tier::Old, 5, 2, 60), c(Tier::Recent(2), 2, 3, 60)];
        assert_eq!(select_evictions(&mut e, 100, 100), vec![2]);
        let mut e = vec![c(Tier::Recent(1), 1, 1, 60), c(Tier::Recent(2), 2, 3, 60), c(Tier::Recent(3), 3, 4, 60)];
        assert_eq!(select_evictions(&mut e, 50, 50), vec![1, 3]);
    }

    #[test]
    fn a_still_keeps_only_the_first_frame_with_its_pixels() {
        let frame = |v: u8| image::Frame::new(image::RgbaImage::from_pixel(3, 2, image::Rgba([v, v, v, 255])));
        let anim = RenderImage::new(vec![frame(10), frame(20), frame(30)]);
        let still = still_of(&anim).expect("still");
        assert_eq!(still.frame_count(), 1);
        assert_eq!(still.size(0), anim.size(0));
        assert_eq!(still.as_bytes(0), anim.as_bytes(0));
        assert_eq!(bytes_of(&still) * 3, bytes_of(&anim));
        assert!(still_of(&still).is_none());
    }

    #[test]
    fn a_cold_image_comes_back_with_the_same_pixels() {
        let mut buf = image::RgbaImage::new(37, 11);
        for (x, y, p) in buf.enumerate_pixels_mut() {
            *p = image::Rgba([x as u8, y as u8, (x * y) as u8, 200]);
        }
        let img = RenderImage::new(vec![image::Frame::new(buf)]);
        let cold = Cold::pack(&img, true).expect("packed");
        assert_eq!(cold.raw_len(), bytes_of(&img));
        let back = cold.restore().expect("restored");
        assert_eq!(back.frame_count(), 1);
        assert_eq!(back.size(0), img.size(0));
        assert_eq!(back.as_bytes(0), img.as_bytes(0));
        let frame = |v: u8| image::Frame::new(image::RgbaImage::from_pixel(2, 2, image::Rgba([v, v, v, 255])));
        assert!(Cold::pack(&RenderImage::new(vec![frame(1), frame(2)]), true).is_none());
    }

    #[test]
    fn only_raster_discord_media_goes_cold() {
        let uri = |s: &'static str| Resource::Uri(gpui::SharedUri::from(s));
        assert!(coolable(&uri("https://media.discordapp.net/attachments/1/2/a.png?width=550&height=275")));
        assert!(coolable(&uri("https://cdn.discordapp.com/avatars/1/abc.webp?size=128")));
        assert!(coolable(&uri("https://images-ext-1.discordapp.net/external/x/https/example.com/a.jpg")));
        assert!(!coolable(&uri("https://images-ext-1.discordapp.net/external/x/https/example.com/logo.SVG?width=4")));
        assert!(!coolable(&uri("https://example.com/a.png")));
        assert!(!coolable(&Resource::Path(std::path::Path::new("/tmp/a.png").into())));
    }

    #[test]
    fn images_still_drawn_or_of_the_open_channel_never_settle() {
        let img = Arc::new(RenderImage::new(vec![image::Frame::new(image::RgbaImage::new(2, 2))]));
        let cache_copy = img.clone();
        assert!(settles(7, 9, false, &cache_copy, 2));
        assert!(!settles(9, 9, false, &cache_copy, 2));
        assert!(settles(9, 9, true, &cache_copy, 2));
        let painter = img.clone();
        assert!(!settles(7, 9, false, &cache_copy, 2));
        assert!(!settles(9, 9, true, &cache_copy, 2));
        drop(painter);
        assert!(settles(7, 9, false, &cache_copy, 2));
    }

    #[test]
    fn an_image_leaves_the_screen_once_its_region_lays_out_without_it() {
        let laid = |n: u64| move |_: usize| n;
        let s = Seen::default().load(2, 5, 10);
        assert!(!s.off_screen(laid(5)));
        assert!(s.off_screen(laid(6)));
        assert!(!s.load(2, 6, 11).off_screen(laid(6)));
    }

    #[test]
    fn an_image_also_drawn_outside_a_region_never_leaves_the_screen_by_layout() {
        let laid = |_: usize| 99;
        let root = Seen::default().load(0, 0, 10);
        assert!(!root.off_screen(laid));
        assert!(!root.load(3, 4, 10).off_screen(laid));
        assert!(!Seen::default().load(3, 4, 10).load(0, 0, 10).off_screen(laid));
        assert!(root.load(3, 4, 11).off_screen(laid));
    }

    struct Panel {
        path: Arc<std::path::Path>,
        open: bool,
        second: bool,
    }

    impl gpui::Render for Panel {
        fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
            use gpui::Styled;
            let image = |region| tracked(region, scope(gpui::img(self.path.clone()).size(gpui::px(10.))));
            gpui::div().size_full().children(self.open.then(|| image(5))).children(self.second.then(|| image(6)))
        }
    }

    fn close_panel(name: &str, mask: u32, second: bool, cx: &mut gpui::TestAppContext) -> (u64, u64, u64) {
        let path = std::env::temp_dir().join(format!("phx-lru-{}-{name}.gif", std::process::id()));
        let file = std::fs::File::create(&path).unwrap();
        let mut encoder = image::codecs::gif::GifEncoder::new(file);
        encoder
            .encode_frames([10u8, 120, 240].map(|v| image::Frame::new(image::RgbaImage::from_pixel(4, 4, image::Rgba([v, v, v, 255])))))
            .unwrap();
        drop(encoder);
        cx.executor().allow_parking();
        cx.update(init);
        cx.update(|cx| chat().unwrap().update(cx, |c, _| c.keep_for = Duration::ZERO));
        let shown = |cx: &mut gpui::TestAppContext| cx.update(|cx| chat().unwrap().read(cx).footprint().0);
        let (panel, window) = cx.add_window_view(|_, _| Panel { path: path.clone().into(), open: true, second });
        let started = Instant::now();
        while shown(window) == 0 && started.elapsed() < Duration::from_secs(10) {
            std::thread::sleep(Duration::from_millis(5));
            window.run_until_parked();
            panel.update(window, |_, cx| cx.notify());
        }
        window.run_until_parked();
        let before = shown(window);
        panel.update(window, |p, cx| {
            p.open = false;
            p.second = false;
            cx.notify();
        });
        window.run_until_parked();
        window.update(|_, cx| arm_sweep(move |_| Some(mask), cx));
        window.executor().advance_clock(SWEEP_AFTER);
        window.run_until_parked();
        let after = shown(window);
        window.update(|_, cx| arm_sweep(|_| Some(0), cx));
        window.executor().advance_clock(SWEEP_AFTER);
        window.run_until_parked();
        let last = shown(window);
        std::fs::remove_file(path).ok();
        (before, after, last)
    }

    #[gpui::test]
    fn closing_a_region_releases_the_animation_of_its_images(cx: &mut gpui::TestAppContext) {
        assert_eq!(close_panel("closed", 0, false, cx), (3 * 64, 64, 64));
    }

    #[gpui::test]
    fn a_region_still_placed_keeps_its_images_without_laying_them_out(cx: &mut gpui::TestAppContext) {
        assert_eq!(close_panel("cached", 1 << 5, false, cx), (3 * 64, 3 * 64, 64));
    }

    #[gpui::test]
    fn an_image_shared_by_two_regions_is_released_only_once_both_dropped_it(cx: &mut gpui::TestAppContext) {
        assert_eq!(close_panel("shared", 1 << 5, true, cx), (3 * 64, 3 * 64, 64));
    }

    #[test]
    fn keeps_everything_under_budget() {
        let mut e = vec![c(Tier::Old, 1, 10, 40), c(Tier::Old, 2, 20, 40)];
        assert!(select_evictions(&mut e, 100, 0).is_empty());
    }
}
