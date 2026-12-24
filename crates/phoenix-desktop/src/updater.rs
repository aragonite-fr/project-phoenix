use std::{
    cmp::Ordering,
    io::Write,
    path::{Path, PathBuf},
    sync::{
        Arc, OnceLock,
        atomic::{AtomicU64, Ordering as AtomicOrdering},
    },
    time::Duration,
};

use parking_lot::RwLock;
use serde_json::Value;
use sha2::{Digest, Sha256};

pub const RELEASES_API_URL: &str = "https://api.github.com/repos/RoxasYTB/project-phoenix/releases";
pub const RELEASES_PAGE_URL: &str = "https://github.com/RoxasYTB/project-phoenix/releases";
pub const TEST_FEED_ENV: &str = "PHOENIX_UPDATE_URL";

fn releases_url() -> String {
    feed_url(if cfg!(debug_assertions) { std::env::var(TEST_FEED_ENV).ok() } else { None })
}

fn feed_url(requested: Option<String>) -> String {
    requested
        .filter(|u| reqwest::Url::parse(u).is_ok_and(|u| u.scheme() == "http" && u.host_str() == Some("127.0.0.1") && u.username().is_empty()))
        .unwrap_or_else(|| RELEASES_API_URL.to_owned())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PreId {
    Num(u64),
    Str(String),
}

impl Ord for PreId {
    fn cmp(&self, other: &Self) -> Ordering {
        match (self, other) {
            (PreId::Num(a), PreId::Num(b)) => a.cmp(b),
            (PreId::Num(_), PreId::Str(_)) => Ordering::Less,
            (PreId::Str(_), PreId::Num(_)) => Ordering::Greater,
            (PreId::Str(a), PreId::Str(b)) => a.cmp(b),
        }
    }
}

impl PartialOrd for PreId {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SemVer {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
    pub pre: Option<Vec<PreId>>,
}

impl SemVer {
    pub fn parse(raw: &str) -> Option<Self> {
        let s = raw.trim().strip_prefix('v').or_else(|| raw.trim().strip_prefix('V')).unwrap_or(raw.trim());
        let s = s.split('+').next()?;
        let (core, pre_str) = match s.split_once('-') {
            Some((c, p)) => (c, Some(p)),
            None => (s, None),
        };
        let mut parts = core.split('.');
        let major = parts.next()?.parse::<u64>().ok()?;
        let minor = parts.next()?.parse::<u64>().ok()?;
        let patch = parts.next()?.parse::<u64>().ok()?;
        if parts.next().is_some() {
            return None;
        }
        let pre = match pre_str {
            Some(p) => {
                if p.is_empty() {
                    return None;
                }
                let mut ids = Vec::new();
                for seg in p.split('.') {
                    if seg.is_empty() {
                        return None;
                    }
                    if seg.bytes().all(|b| b.is_ascii_digit()) {
                        ids.push(PreId::Num(seg.parse::<u64>().ok()?));
                    } else {
                        ids.push(PreId::Str(seg.to_owned()));
                    }
                }
                Some(ids)
            }
            None => None,
        };
        Some(Self { major, minor, patch, pre })
    }

    pub fn current() -> Self {
        Self::parse(env!("CARGO_PKG_VERSION")).unwrap_or(Self { major: 0, minor: 0, patch: 0, pre: None })
    }

    pub fn is_prerelease(&self) -> bool {
        self.pre.is_some()
    }
}

impl Ord for SemVer {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.major, self.minor, self.patch)
            .cmp(&(other.major, other.minor, other.patch))
            .then_with(|| match (&self.pre, &other.pre) {
                (None, None) => Ordering::Equal,
                (None, Some(_)) => Ordering::Greater,
                (Some(_), None) => Ordering::Less,
                (Some(a), Some(b)) => {
                    for (x, y) in a.iter().zip(b.iter()) {
                        let c = x.cmp(y);
                        if c != Ordering::Equal {
                            return c;
                        }
                    }
                    a.len().cmp(&b.len())
                }
            })
    }
}

impl PartialOrd for SemVer {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Platform {
    WindowsX64,
    LinuxAppImage,
    LinuxDeb,
    LinuxTarGz,
    MacOsUniversal,
}

impl Platform {
    pub fn current() -> Self {
        #[cfg(target_os = "windows")]
        {
            Platform::WindowsX64
        }
        #[cfg(target_os = "macos")]
        {
            Platform::MacOsUniversal
        }
        #[cfg(target_os = "linux")]
        {
            if own_appimage().is_some() {
                return Platform::LinuxAppImage;
            }
            let in_usr = std::env::current_exe().ok().is_some_and(|p| p.starts_with("/usr/"));
            if in_usr && Path::new("/usr/bin/dpkg").exists() {
                return Platform::LinuxDeb;
            }
            Platform::LinuxTarGz
        }
        #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
        {
            Platform::LinuxTarGz
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReleaseAsset {
    pub name: String,
    pub download_url: String,
    pub size: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReleaseInfo {
    pub tag: String,
    pub name: String,
    pub body: String,
    pub html_url: String,
    pub prerelease: bool,
    pub published_at: String,
    pub asset: Option<ReleaseAsset>,
    pub sha256sums_url: Option<String>,
}

pub fn select_asset(assets: &[ReleaseAsset], platform: Platform) -> Option<ReleaseAsset> {
    let find_any = |needles: &[&str]| -> Option<ReleaseAsset> {
        for needle in needles {
            let n = needle.to_ascii_lowercase();
            if let Some(a) = assets.iter().find(|a| a.name.to_ascii_lowercase().ends_with(&n)) {
                return Some(a.clone());
            }
        }
        None
    };
    match platform {
        Platform::WindowsX64 => find_any(&["windows-x86_64.exe", ".exe", "windows-x86_64.zip", ".zip"]),
        Platform::LinuxAppImage => find_any(&["x86_64.appimage", ".appimage", "linux-x86_64.tar.gz"]),
        Platform::LinuxDeb => find_any(&["amd64.deb", ".deb", "linux-x86_64.tar.gz"]),
        Platform::LinuxTarGz => find_any(&["linux-x86_64.tar.gz", ".tar.gz", "x86_64.appimage", ".appimage"]),
        Platform::MacOsUniversal => find_any(&["macos-universal.dmg", ".dmg"]),
    }
}

pub fn find_sha256sums(assets: &[ReleaseAsset]) -> Option<String> {
    assets
        .iter()
        .find(|a| a.name.eq_ignore_ascii_case("SHA256SUMS.txt") || a.name.eq_ignore_ascii_case("SHA256SUMS"))
        .map(|a| a.download_url.clone())
}

pub fn parse_sha256sums(text: &str, filename: &str) -> Option<String> {
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let mut parts = trimmed.splitn(2, |c: char| c.is_ascii_whitespace());
        let hash = parts.next()?.trim();
        let rest = parts.next()?.trim();
        let name = rest.strip_prefix('*').unwrap_or(rest).trim();
        let base = name.rsplit('/').next().unwrap_or(name);
        if (name == filename || base == filename) && hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write as _;
        let _ = write!(out, "{b:02x}");
    }
    out
}

pub fn verify_sha256(bytes: &[u8], expected_hex: &str) -> bool {
    let expected = expected_hex.trim();
    if expected.len() != 64 || !expected.bytes().all(|b| b.is_ascii_hexdigit()) {
        return false;
    }
    sha256_hex(bytes).eq_ignore_ascii_case(expected)
}

pub fn parse_releases_json(json: &str, current: &SemVer, include_prerelease: bool, platform: Platform) -> Option<ReleaseInfo> {
    let items = serde_json::from_str::<Value>(json).ok()?.as_array()?.clone();
    let allow_pre = include_prerelease || current.is_prerelease();
    let mut best: Option<(SemVer, ReleaseInfo)> = None;
    for item in items {
        if item.get("draft").and_then(Value::as_bool).unwrap_or(false) {
            continue;
        }
        let tag = item.get("tag_name").and_then(Value::as_str).unwrap_or_default();
        let Some(ver) = SemVer::parse(tag) else {
            continue;
        };
        let is_pre = item.get("prerelease").and_then(Value::as_bool).unwrap_or(false) || ver.is_prerelease();
        if is_pre && !allow_pre {
            continue;
        }
        if &ver <= current {
            continue;
        }
        let assets: Vec<ReleaseAsset> = item
            .get("assets")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(|a| {
                        Some(ReleaseAsset {
                            name: a.get("name")?.as_str()?.to_owned(),
                            download_url: a.get("browser_download_url")?.as_str()?.to_owned(),
                            size: a.get("size").and_then(Value::as_u64).unwrap_or(0),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        let asset = select_asset(&assets, platform);
        let sha256sums_url = find_sha256sums(&assets);
        let name = item.get("name").and_then(Value::as_str).filter(|s| !s.is_empty()).unwrap_or(tag).to_owned();
        let body = item.get("body").and_then(Value::as_str).unwrap_or_default().to_owned();
        let html_url = item.get("html_url").and_then(Value::as_str).unwrap_or(RELEASES_PAGE_URL).to_owned();
        let published_at = item.get("published_at").and_then(Value::as_str).unwrap_or_default().to_owned();
        let info = ReleaseInfo {
            tag: tag.to_owned(),
            name,
            body,
            html_url,
            prerelease: is_pre,
            published_at,
            asset,
            sha256sums_url,
        };
        if best.as_ref().is_none_or(|(b, _)| ver > *b) {
            best = Some((ver, info));
        }
    }
    best.map(|(_, info)| info)
}

pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.1} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum UpdateStatus {
    Idle,
    Checking,
    UpToDate,
    Available(ReleaseInfo),
    Downloading { release: ReleaseInfo, downloaded: u64, total: u64 },
    Verifying(ReleaseInfo),
    ReadyToRestart { release: ReleaseInfo, path: PathBuf },
    Installed { release: ReleaseInfo, path: PathBuf },
    Error(String),
}

impl UpdateStatus {
    pub fn release(&self) -> Option<&ReleaseInfo> {
        match self {
            UpdateStatus::Available(r)
            | UpdateStatus::Downloading { release: r, .. }
            | UpdateStatus::Verifying(r)
            | UpdateStatus::ReadyToRestart { release: r, .. }
            | UpdateStatus::Installed { release: r, .. } => Some(r),
            _ => None,
        }
    }
}

static STATE: OnceLock<RwLock<UpdateStatus>> = OnceLock::new();
static REV: AtomicU64 = AtomicU64::new(0);
static MOCKED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn state() -> &'static RwLock<UpdateStatus> {
    STATE.get_or_init(|| RwLock::new(UpdateStatus::Idle))
}

fn set_status(next: UpdateStatus, on_change: &dyn Fn()) {
    if MOCKED.load(AtomicOrdering::Relaxed) {
        return;
    }
    *state().write() = next;
    REV.fetch_add(1, AtomicOrdering::Relaxed);
    on_change();
}

pub fn status() -> UpdateStatus {
    let remote = state().read().clone();
    match remote {
        UpdateStatus::Downloading { .. } | UpdateStatus::Verifying(_) | UpdateStatus::ReadyToRestart { .. } => remote,
        _ => crate::local_update::ready().unwrap_or(remote),
    }
}

pub fn revision() -> u64 {
    REV.load(AtomicOrdering::Relaxed)
}

pub fn available_release() -> Option<ReleaseInfo> {
    status().release().cloned()
}

pub fn restart_ready() -> bool {
    matches!(status(), UpdateStatus::ReadyToRestart { .. })
}

pub fn set_mock_available(release: ReleaseInfo) {
    MOCKED.store(true, AtomicOrdering::Relaxed);
    *state().write() = UpdateStatus::Available(release);
    REV.fetch_add(1, AtomicOrdering::Relaxed);
}

pub fn http_client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .user_agent(format!("Discord-Phoenix/{}", env!("CARGO_PKG_VERSION")))
        .timeout(Duration::from_secs(30))
        .build()
        .map_err(|e| e.to_string())
}

fn check_disabled(flag: Option<std::ffi::OsString>) -> bool {
    flag.is_some_and(|v| !v.is_empty() && v != "0")
}

pub fn check_now(include_beta: bool, on_change: Arc<dyn Fn() + Send + Sync>) {
    if MOCKED.load(AtomicOrdering::Relaxed) || check_disabled(std::env::var_os("PHX_NO_UPDATE_CHECK")) {
        return;
    }
    if matches!(status(), UpdateStatus::Checking | UpdateStatus::Downloading { .. } | UpdateStatus::Verifying(_)) {
        return;
    }
    set_status(UpdateStatus::Checking, &*on_change);
    std::thread::spawn(move || {
        let res = phoenix_base::net::block_on(async move {
            let client = http_client()?;
            let resp = client
                .get(releases_url())
                .header("Accept", "application/vnd.github+json")
                .send()
                .await
                .map_err(|e| e.to_string())?;
            if !resp.status().is_success() {
                return Err(format!("HTTP {}", resp.status().as_u16()));
            }
            resp.text().await.map_err(|e| e.to_string())
        });
        match res {
            Ok(body) => {
                let current = SemVer::current();
                let platform = Platform::current();
                match parse_releases_json(&body, &current, include_beta, platform) {
                    Some(info) => set_status(UpdateStatus::Available(info), &*on_change),
                    None => set_status(UpdateStatus::UpToDate, &*on_change),
                }
            }
            Err(e) => set_status(UpdateStatus::Error(e), &*on_change),
        }
    });
}

fn updates_dir() -> Result<PathBuf, String> {
    let base = phoenix_base::paths::cache_dir().ok_or_else(|| "cache directory unavailable".to_owned())?;
    let dir = base.join("updates");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir)
}

fn open_path_in_os(path: &Path) {
    #[cfg(target_os = "linux")]
    let _ = std::process::Command::new("xdg-open").arg(path).spawn();
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg(path).spawn();
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        let _ = std::process::Command::new("cmd").args(["/C", "start", ""]).arg(path).creation_flags(0x0800_0000).spawn();
    }
}

fn own_appimage_in(appimage: Option<std::ffi::OsString>, appdir: Option<std::ffi::OsString>, exe: &Path) -> Option<PathBuf> {
    let appimage = PathBuf::from(appimage?);
    let appdir = PathBuf::from(appdir?);
    let mounted = appdir.is_absolute() && appdir.parent().is_some() && exe.starts_with(&appdir);
    (mounted && appimage.is_absolute()).then_some(appimage)
}

pub fn own_appimage() -> Option<PathBuf> {
    own_appimage_in(phoenix_base::paths::env_dir("APPIMAGE"), phoenix_base::paths::env_dir("APPDIR"), &std::env::current_exe().ok()?)
}

fn try_atomic_replace_appimage(downloaded: &Path, target: Option<PathBuf>) -> Option<PathBuf> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(downloaded, std::fs::Permissions::from_mode(0o755));
        let target = target?;
        let parent = target.parent()?;
        let staged = parent.join(format!(".{}.new", target.file_name()?.to_string_lossy()));
        std::fs::copy(downloaded, &staged).ok()?;
        let _ = std::fs::set_permissions(&staged, std::fs::Permissions::from_mode(0o755));
        std::fs::rename(&staged, &target).ok()?;
        Some(target)
    }
    #[cfg(not(unix))]
    {
        let _ = (downloaded, target);
        None
    }
}

pub fn download_and_install(release: ReleaseInfo, on_change: Arc<dyn Fn() + Send + Sync>) {
    let Some(asset) = release.asset.clone() else {
        set_status(UpdateStatus::Error("no compatible asset for this platform".to_owned()), &*on_change);
        return;
    };
    let Some(sums_url) = release.sha256sums_url.clone() else {
        set_status(UpdateStatus::Error("release is missing a SHA256 checksum file".to_owned()), &*on_change);
        return;
    };
    set_status(UpdateStatus::Downloading { release: release.clone(), downloaded: 0, total: asset.size }, &*on_change);
    std::thread::spawn(move || {
        let on_c = on_change.clone();
        let rel = release.clone();
        let res: Result<PathBuf, String> = phoenix_base::net::block_on(async move {
            let dir = updates_dir()?;
            let part_path = dir.join(format!("{}.part", asset.name));
            let final_path = dir.join(&asset.name);
            let client = reqwest::Client::builder()
                .user_agent(format!("Discord-Phoenix/{}", env!("CARGO_PKG_VERSION")))
                .timeout(Duration::from_secs(300))
                .build()
                .map_err(|e| e.to_string())?;
            let sums_resp = client
                .get(&sums_url)
                .send()
                .await
                .map_err(|e| format!("could not fetch SHA256 checksums: {e}"))?;
            if !sums_resp.status().is_success() {
                return Err(format!("could not fetch SHA256 checksums: HTTP {}", sums_resp.status().as_u16()));
            }
            let sums_text = sums_resp
                .text()
                .await
                .map_err(|e| format!("could not read SHA256 checksums: {e}"))?;
            let expected = parse_sha256sums(&sums_text, &asset.name)
                .ok_or_else(|| format!("missing valid SHA256 checksum for {}", asset.name))?;
            let mut resp = client.get(&asset.download_url).send().await.map_err(|e| e.to_string())?;
            if !resp.status().is_success() {
                return Err(format!("HTTP {}", resp.status().as_u16()));
            }
            let total = resp.content_length().unwrap_or(asset.size);
            let mut file = std::fs::File::create(&part_path).map_err(|e| e.to_string())?;
            let mut downloaded: u64 = 0;
            let mut last_reported: u64 = 0;
            let mut all_bytes = Vec::with_capacity(total.min(128 * 1024 * 1024) as usize);
            while let Some(chunk) = resp.chunk().await.map_err(|e| e.to_string())? {
                file.write_all(&chunk).map_err(|e| e.to_string())?;
                all_bytes.extend_from_slice(&chunk);
                downloaded += chunk.len() as u64;
                if downloaded - last_reported >= 128 * 1024 || downloaded == total {
                    last_reported = downloaded;
                    set_status(UpdateStatus::Downloading { release: rel.clone(), downloaded, total }, &*on_c);
                }
            }
            file.flush().map_err(|e| e.to_string())?;
            drop(file);

            set_status(UpdateStatus::Verifying(rel), &*on_c);
            if !verify_sha256(&all_bytes, &expected) {
                let _ = std::fs::remove_file(&part_path);
                return Err("SHA256 checksum mismatch".to_owned());
            }

            std::fs::rename(&part_path, &final_path).map_err(|e| e.to_string())?;
            Ok(final_path)
        });

        match res {
            Ok(path) => {
                if let Some(replaced) = try_atomic_replace_appimage(&path, own_appimage()) {
                    set_status(UpdateStatus::ReadyToRestart { release, path: replaced }, &*on_change);
                } else {
                    open_path_in_os(&path);
                    set_status(UpdateStatus::Installed { release, path }, &*on_change);
                }
            }
            Err(e) => set_status(UpdateStatus::Error(e), &*on_change),
        }
    });
}

pub const RESTART_ENV: &str = "PHOENIX_RESTART_FROM";

pub fn wait_for_restarted_instance() -> bool {
    let Some(pid) = std::env::var(RESTART_ENV).ok().and_then(|v| v.parse::<u32>().ok()).filter(|p| *p != std::process::id()) else {
        return false;
    };
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while process_alive(pid) && std::time::Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(50));
    }
    true
}

fn process_alive(pid: u32) -> bool {
    std::fs::read_to_string(format!("/proc/{pid}/stat")).ok().as_deref().and_then(stat_state).is_some_and(|c| c != 'Z' && c != 'X')
}

fn stat_state(stat: &str) -> Option<char> {
    stat.rsplit_once(')').and_then(|(_, rest)| rest.trim_start().chars().next())
}


#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChangelogEntry {
    pub tag: String,
    pub name: String,
    pub body: String,
    pub published_at: String,
    pub prerelease: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Changelog {
    Loading,
    Loaded(Vec<ChangelogEntry>),
    Failed,
}

pub static CHANGELOG: RwLock<Option<Changelog>> = RwLock::new(None);

pub fn changelog() -> Changelog {
    CHANGELOG.read().clone().unwrap_or(Changelog::Loading)
}

pub fn parse_changelog(json: &str) -> Vec<ChangelogEntry> {
    let Ok(Value::Array(items)) = serde_json::from_str::<Value>(json) else {
        return Vec::new();
    };
    let s = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).unwrap_or_default().to_owned();
    items
        .iter()
        .filter(|i| !i.get("draft").and_then(Value::as_bool).unwrap_or(false))
        .map(|i| {
            let tag = s(i, "tag_name");
            let name = Some(s(i, "name")).filter(|n| !n.is_empty()).unwrap_or_else(|| tag.clone());
            ChangelogEntry {
                name,
                body: s(i, "body").replace("\r\n", "\n"),
                published_at: s(i, "published_at"),
                prerelease: i.get("prerelease").and_then(Value::as_bool).unwrap_or(false),
                tag,
            }
        })
        .collect()
}

pub fn spawn_check<T: 'static>(include_beta: bool, cx: &mut gpui::Context<T>) {
    use futures::StreamExt;
    let (tx, mut rx) = futures::channel::mpsc::unbounded::<()>();
    let on_change: Arc<dyn Fn() + Send + Sync> = Arc::new(move || {
        let _ = tx.unbounded_send(());
    });
    cx.spawn(async move |this, cx| {
        while rx.next().await.is_some() {
            if this.update(cx, |_, cx| cx.notify()).is_err() {
                break;
            }
        }
    })
    .detach();
    check_now(include_beta, on_change);
}

pub fn spawn_changelog<T: 'static>(cx: &mut gpui::Context<T>) {
    if matches!(*CHANGELOG.read(), Some(Changelog::Loaded(_))) {
        return;
    }
    *CHANGELOG.write() = Some(Changelog::Loading);
    let (tx, rx) = futures::channel::oneshot::channel::<Changelog>();
    std::thread::spawn(move || {
        let res = phoenix_base::net::block_on(async {
            let resp = http_client()?.get(releases_url()).header("Accept", "application/vnd.github+json").send().await.map_err(|e| e.to_string())?;
            if !resp.status().is_success() {
                return Err(format!("HTTP {}", resp.status().as_u16()));
            }
            resp.text().await.map_err(|e| e.to_string())
        });
        let _ = tx.send(match res {
            Ok(body) => Changelog::Loaded(parse_changelog(&body)),
            Err(_) => Changelog::Failed,
        });
    });
    cx.spawn(async move |this, cx| {
        let state = rx.await.unwrap_or(Changelog::Failed);
        *CHANGELOG.write() = Some(state);
        let _ = this.update(cx, |_, cx| cx.notify());
    })
    .detach();
}

pub fn spawn_install<T: 'static>(release: ReleaseInfo, cx: &mut gpui::Context<T>) {
    use futures::StreamExt;
    let (tx, mut rx) = futures::channel::mpsc::unbounded::<()>();
    let on_change: Arc<dyn Fn() + Send + Sync> = Arc::new(move || {
        let _ = tx.unbounded_send(());
    });
    cx.spawn(async move |this, cx| {
        while rx.next().await.is_some() {
            if this.update(cx, |_, cx| cx.notify()).is_err() {
                break;
            }
        }
    })
    .detach();
    download_and_install(release, on_change);
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_restart_waits_only_for_a_live_previous_instance() {
        assert_eq!(super::stat_state("4242 (discord (phx)) Z 1 4242"), Some('Z'));
        assert_eq!(super::stat_state("7 (phoenix) S 1 7"), Some('S'));
        assert_eq!(super::stat_state("garbage"), None);
        if cfg!(target_os = "linux") {
            assert!(super::process_alive(std::process::id()));
        }
        assert!(!super::process_alive(u32::MAX));
    }

    use super::*;

    #[cfg(unix)]
    #[test]
    fn a_foreign_appimage_is_never_taken_for_ours() {
        let dir = std::env::temp_dir().join(format!("phoenix-foreign-appimage-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (other, downloaded) = (dir.join("Editor.AppImage"), dir.join("new.AppImage"));
        std::fs::write(&other, "editor").unwrap();
        std::fs::write(&downloaded, "phoenix").unwrap();
        let ours = |appdir: Option<&str>, exe: &str| own_appimage_in(Some(other.clone().into()), appdir.map(Into::into), Path::new(exe));
        for appdir in [Some("/tmp/.mount_editor"), Some("/"), Some(""), None] {
            assert_eq!(ours(appdir, "/usr/bin/discord-phoenix"), None, "{appdir:?}");
        }
        assert_eq!(try_atomic_replace_appimage(&downloaded, ours(Some("/tmp/.mount_editor"), "/usr/bin/discord-phoenix")), None);
        assert_eq!(std::fs::read_to_string(&other).unwrap(), "editor");
        let target = ours(Some("/tmp/.mount_phx"), "/tmp/.mount_phx/usr/bin/discord-phoenix");
        assert_eq!(try_atomic_replace_appimage(&downloaded, target), Some(other.clone()));
        assert_eq!(std::fs::read_to_string(&other).unwrap(), "phoenix");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_test_feed_only_accepts_loopback() {
        assert_eq!(feed_url(Some("http://127.0.0.1:8791/releases".into())), "http://127.0.0.1:8791/releases");
        for bad in ["http://example.com/r", "https://127.0.0.1/r", "http://127.0.0.1:80@example.com/r", "http://127.0.0.1.example.com/r", "file:///tmp/r", ""] {
            assert_eq!(feed_url(Some(bad.into())), RELEASES_API_URL, "{bad}");
        }
        assert_eq!(feed_url(None), RELEASES_API_URL);
    }

    #[test]
    fn no_update_check_flag_disables_the_check() {
        assert!(!check_disabled(None));
        assert!(!check_disabled(Some("".into())));
        assert!(!check_disabled(Some("0".into())));
        assert!(check_disabled(Some("1".into())));
    }

    #[test]
    fn changelog_lists_published_releases() {
        let json = r#"[
            {"tag_name":"v0.2.0","name":"","draft":false,"prerelease":false,"body":"- a\r\n- b","published_at":"2026-12-01T10:00:00Z"},
            {"tag_name":"v0.1.9","name":"Draft","draft":true,"body":"x"},
            {"tag_name":"v0.1.0-beta.1","name":"First beta","draft":false,"prerelease":true,"body":"hello","published_at":"2026-11-25T10:47:16Z"}
        ]"#;
        let list = parse_changelog(json);
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].name, "v0.2.0");
        assert_eq!(list[0].body, "- a\n- b");
        assert!(list[1].prerelease);
        assert_eq!(list[1].name, "First beta");
        assert!(parse_changelog("{}").is_empty());
    }

    #[test]
    fn semver_ordering_handles_betas_and_stable() {
        let v = |s: &str| SemVer::parse(s).unwrap();
        assert!(v("0.1.0-beta.1") < v("0.1.0-beta.2"));
        assert!(v("0.1.0-beta.2") < v("0.1.0-beta.10"));
        assert!(v("0.1.0-beta.10") < v("0.1.0-rc.1"));
        assert!(v("0.1.0-rc.1") < v("0.1.0"));
        assert!(v("0.1.0") < v("0.1.1"));
        assert!(v("0.1.1") < v("0.2.0"));
        assert!(v("0.2.0") < v("1.0.0"));
        assert_eq!(v("v0.1.0-beta.1+build.42"), v("0.1.0-beta.1"));
        assert!(SemVer::parse("0.1").is_none());
        assert!(SemVer::parse("0.1.0-").is_none());
        assert!(SemVer::parse("not-a-version").is_none());
    }

    #[test]
    fn development_version_is_newer_than_last_release() {
        let v = |s: &str| SemVer::parse(s).unwrap();
        assert!(v("0.1.0-beta.3.3") > v("0.1.0-beta.3.2"));
        assert!(v("0.1.0-beta.3.2") > v("0.1.0-beta.3"));
        assert!(SemVer::current() >= v("0.1.0-beta.3.3"));
        let json = r#"[{"tag_name":"v0.1.0-beta.3.2","draft":false,"prerelease":true,"body":"","html_url":"https://example/b332","assets":[]}]"#;
        assert!(parse_releases_json(json, &v("0.1.0-beta.3.3"), true, Platform::LinuxAppImage).is_none());
    }

    #[test]
    fn artifact_selection_matches_each_os() {
        let assets = vec![
            ReleaseAsset { name: "discord-phoenix-0.2.0-windows-x86_64.exe".into(), download_url: "u/win.exe".into(), size: 10 },
            ReleaseAsset { name: "discord-phoenix-0.2.0-windows-x86_64.zip".into(), download_url: "u/win.zip".into(), size: 11 },
            ReleaseAsset { name: "discord-phoenix-0.2.0-x86_64.AppImage".into(), download_url: "u/appimage".into(), size: 12 },
            ReleaseAsset { name: "discord-phoenix-0.2.0-amd64.deb".into(), download_url: "u/deb".into(), size: 13 },
            ReleaseAsset { name: "discord-phoenix-0.2.0-linux-x86_64.tar.gz".into(), download_url: "u/tar.gz".into(), size: 14 },
            ReleaseAsset { name: "discord-phoenix-0.2.0-macos-universal.dmg".into(), download_url: "u/dmg".into(), size: 15 },
            ReleaseAsset { name: "SHA256SUMS.txt".into(), download_url: "u/sums".into(), size: 16 },
        ];
        assert_eq!(select_asset(&assets, Platform::WindowsX64).unwrap().download_url, "u/win.exe");
        assert_eq!(select_asset(&assets, Platform::LinuxAppImage).unwrap().download_url, "u/appimage");
        assert_eq!(select_asset(&assets, Platform::LinuxDeb).unwrap().download_url, "u/deb");
        assert_eq!(select_asset(&assets, Platform::LinuxTarGz).unwrap().download_url, "u/tar.gz");
        assert_eq!(select_asset(&assets, Platform::MacOsUniversal).unwrap().download_url, "u/dmg");
        assert_eq!(find_sha256sums(&assets).as_deref(), Some("u/sums"));
    }

    #[test]
    fn sha256_known_vector() {
        assert_eq!(sha256_hex(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }

    #[test]
    fn sha256_parsing_and_verification() {
        let data = b"discord phoenix updater test payload";
        let digest = sha256_hex(data);
        assert_eq!(digest.len(), 64);
        assert!(verify_sha256(data, &digest));
        assert!(verify_sha256(data, &digest.to_ascii_uppercase()));
        assert!(!verify_sha256(b"tampered", &digest));
        assert!(!verify_sha256(data, "not-a-hash"));

        let sums = format!(
            "# checksums\n{digest}  dist/discord-phoenix-0.2.0-x86_64.AppImage\n0000000000000000000000000000000000000000000000000000000000000000 *other.zip\n"
        );
        assert_eq!(parse_sha256sums(&sums, "discord-phoenix-0.2.0-x86_64.AppImage").as_deref(), Some(digest.as_str()));
        assert_eq!(
            parse_sha256sums(&sums, "other.zip").as_deref(),
            Some("0000000000000000000000000000000000000000000000000000000000000000")
        );
        assert!(parse_sha256sums(&sums, "missing.deb").is_none());
    }

    #[test]
    fn release_filtering_respects_beta_channel_and_drafts() {
        let json = r#"[
            {"tag_name":"v0.3.0","draft":true,"prerelease":false,"body":"draft","html_url":"https://example/030","assets":[]},
            {"tag_name":"v0.2.0-beta.2","draft":false,"prerelease":true,"body":"beta","html_url":"https://example/020b2","assets":[]},
            {"tag_name":"v0.1.5","draft":false,"prerelease":false,"body":"stable","html_url":"https://example/015","assets":[]}
        ]"#;
        let stable = SemVer::parse("0.1.0").unwrap();
        let beta = SemVer::parse("0.1.0-beta.1").unwrap();

        let r_stable_no_beta = parse_releases_json(json, &stable, false, Platform::LinuxAppImage).unwrap();
        assert_eq!(r_stable_no_beta.tag, "v0.1.5");

        let r_stable_with_beta = parse_releases_json(json, &stable, true, Platform::LinuxAppImage).unwrap();
        assert_eq!(r_stable_with_beta.tag, "v0.2.0-beta.2");

        let r_beta_user = parse_releases_json(json, &beta, false, Platform::LinuxAppImage).unwrap();
        assert_eq!(r_beta_user.tag, "v0.2.0-beta.2");

        let newer = SemVer::parse("0.2.0").unwrap();
        assert!(parse_releases_json(json, &newer, true, Platform::LinuxAppImage).is_none());
    }
}
