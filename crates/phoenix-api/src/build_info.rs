use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::props::{
    DEFAULT_BUILD_NUMBER, DEFAULT_CHROME_VERSION, DEFAULT_CLIENT_VERSION, DEFAULT_ELECTRON_VERSION, DesktopOs,
    MACOS_CLIENT_VERSION, MACOS_ELECTRON_VERSION, WINDOWS_CLIENT_VERSION, WINDOWS_ELECTRON_VERSION,
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BuildInfo {
    pub build_number: u64,
    pub client_version: String,
    pub electron_version: String,
    pub chrome_version: String,
    pub release_channel: String,
    #[serde(default)]
    pub native_build_number: Option<u64>,
}

impl Default for BuildInfo {
    fn default() -> Self {
        Self::default_for(DesktopOs::host())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Install {
    pub resources: PathBuf,
    pub profile: PathBuf,
    pub binary: PathBuf,
    pub installer_db: PathBuf,
}

#[derive(Debug, Default)]
struct Roots {
    home: PathBuf,
    xdg_config: Option<PathBuf>,
    local_app_data: Option<PathBuf>,
    app_data: Option<PathBuf>,
    applications: Option<PathBuf>,
}

impl Roots {
    fn host() -> Option<Self> {
        let env = |name| crate::paths::env_dir(name).map(PathBuf::from);
        Some(Self {
            home: crate::paths::home()?,
            xdg_config: env("XDG_CONFIG_HOME"),
            local_app_data: env("LOCALAPPDATA"),
            app_data: env("APPDATA"),
            applications: (!crate::paths::is_sandboxed()).then(|| PathBuf::from("/Applications")),
        })
    }

    fn profiles(&self, os: DesktopOs) -> Vec<PathBuf> {
        match os {
            DesktopOs::Linux => vec![
                self.xdg_config.clone().unwrap_or_else(|| self.home.join(".config")).join("discord"),
                self.home.join(".var/app/com.discordapp.Discord/config/discord"),
                self.home.join("snap/discord/current/.config/discord"),
            ],
            DesktopOs::Windows => self.app_data.iter().map(|d| d.join("discord")).collect(),
            DesktopOs::MacOs => self.applications.iter().map(|_| self.home.join("Library/Application Support/discord")).collect(),
        }
    }

    fn installs(&self, os: DesktopOs) -> Vec<Install> {
        let versioned = |root: &Path, profile: PathBuf, binary: &str| {
            let dir = install_dir(root)?;
            Some(Install { resources: dir.join("resources"), binary: dir.join(binary), installer_db: root.join("installer.db"), profile })
        };
        match os {
            DesktopOs::Linux => self.profiles(os).into_iter().filter_map(|p| versioned(&p.clone(), p, "Discord")).collect(),
            DesktopOs::Windows => {
                let Some(root) = self.local_app_data.as_ref().map(|d| d.join("Discord")) else { return Vec::new() };
                self.profiles(os).into_iter().filter_map(|p| versioned(&root, p, "Discord.exe")).collect()
            }
            DesktopOs::MacOs => {
                let Some(contents) = self.applications.as_ref().map(|d| d.join("Discord.app/Contents")) else { return Vec::new() };
                self.profiles(os)
                    .into_iter()
                    .map(|profile| Install {
                        resources: contents.join("Resources"),
                        binary: contents.join("Frameworks/Electron Framework.framework/Electron Framework"),
                        installer_db: profile.join("installer.db"),
                        profile,
                    })
                    .collect()
            }
        }
    }
}

pub fn discord_config_dirs() -> Vec<PathBuf> {
    let Some(roots) = Roots::host() else { return Vec::new() };
    let mut dirs = roots.profiles(DesktopOs::host());
    dirs.retain(|p| p.is_dir());
    dirs
}

fn installs() -> Vec<Install> {
    Roots::host().map(|r| r.installs(DesktopOs::host())).unwrap_or_default()
}

#[derive(Serialize, Deserialize)]
struct Cached {
    #[serde(default)]
    os: Option<String>,
    #[serde(flatten)]
    info: BuildInfo,
}

fn from_cache(os: DesktopOs, bytes: &[u8]) -> Option<BuildInfo> {
    let cached: Cached = serde_json::from_slice(bytes).ok()?;
    let same_system = match cached.os.as_deref() {
        Some(name) => name == os.name(),
        None => os == DesktopOs::Linux,
    };
    (same_system && cached.info.build_number >= DEFAULT_BUILD_NUMBER).then_some(cached.info)
}

fn cache_file() -> Option<PathBuf> {
    Some(crate::paths::cache_dir()?.join("build_info.json"))
}

fn version_key(v: &str) -> Vec<u64> {
    v.split('.').map(|p| p.parse().unwrap_or(0)).collect()
}

fn valid_version(v: &str) -> bool {
    !v.is_empty() && v.len() < 32 && v.split('.').all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
}

fn install_dir(config: &Path) -> Option<PathBuf> {
    let best = std::fs::read_dir(config)
        .ok()?
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            let v = name.strip_prefix("app-")?.to_string();
            valid_version(&v).then(|| (version_key(&v), e.path()))
        })
        .max_by(|a, b| a.0.cmp(&b.0))
        .map(|(_, p)| p);
    best.or_else(|| config.join("resources/build_info.json").is_file().then(|| config.to_path_buf()))
}

pub fn parse_build_info_json(s: &str) -> Option<(String, Option<String>)> {
    let v: serde_json::Value = serde_json::from_str(s).ok()?;
    let ver = v.get("version")?.as_str()?.to_string();
    valid_version(&ver).then_some(())?;
    let ch = v.get("releaseChannel").and_then(|c| c.as_str()).map(str::to_string);
    Some((ver, ch))
}

pub fn find_native_build_number(installer_db: &[u8]) -> Option<u64> {
    let needle = b"\"metadata_version\":";
    let mut best = None;
    let mut from = 0;
    while let Some(i) = find(installer_db, needle, from) {
        let start = i + needle.len();
        let digits: Vec<u8> = installer_db[start..].iter().take_while(|c| c.is_ascii_digit()).copied().collect();
        if let Some(n) = std::str::from_utf8(&digits).ok().and_then(|d| d.parse::<u64>().ok()) {
            best = best.max(Some(n));
        }
        from = start;
    }
    best
}

pub fn find_chrome_version(s: &[u8]) -> Option<String> {
    find_version_after(s, b"Chrome/")
}

fn find_version_after(s: &[u8], needle: &[u8]) -> Option<String> {
    let mut from = 0;
    while let Some(i) = find(s, needle, from) {
        let start = i + needle.len();
        let end = s[start..].iter().position(|b| !(b.is_ascii_digit() || *b == b'.')).map_or(s.len(), |n| start + n);
        let v = std::str::from_utf8(&s[start..end]).ok()?.trim_end_matches('.');
        if valid_version(v) && v.contains('.') {
            return Some(v.to_string());
        }
        from = start;
    }
    None
}

pub fn find_build_number(js: &[u8]) -> Option<u64> {
    for needle in [&b"build_number:\""[..], b"buildNumber:\""] {
        let mut from = 0;
        while let Some(i) = find(js, needle, from) {
            let start = i + needle.len();
            let digits: Vec<u8> = js[start..].iter().take_while(|b| b.is_ascii_digit()).copied().collect();
            if (5..=8).contains(&digits.len())
                && js.get(start + digits.len()) == Some(&b'"')
                && let Ok(n) = std::str::from_utf8(&digits).unwrap_or("").parse()
            {
                return Some(n);
            }
            from = start;
        }
    }
    None
}

fn find(h: &[u8], n: &[u8], from: usize) -> Option<usize> {
    if from >= h.len() || n.is_empty() {
        return None;
    }
    h[from..].windows(n.len()).position(|w| w == n).map(|p| p + from)
}

impl BuildInfo {
    pub fn default_for(os: DesktopOs) -> Self {
        let (client, electron) = match os {
            DesktopOs::Linux => (DEFAULT_CLIENT_VERSION, DEFAULT_ELECTRON_VERSION),
            DesktopOs::Windows => (WINDOWS_CLIENT_VERSION, WINDOWS_ELECTRON_VERSION),
            DesktopOs::MacOs => (MACOS_CLIENT_VERSION, MACOS_ELECTRON_VERSION),
        };
        Self {
            build_number: DEFAULT_BUILD_NUMBER,
            client_version: client.into(),
            electron_version: electron.into(),
            chrome_version: DEFAULT_CHROME_VERSION.into(),
            release_channel: "stable".into(),
            native_build_number: None,
        }
    }

    pub fn detect_in<'a>(&mut self, installs: &'a [Install]) -> Option<&'a Install> {
        for install in installs {
            let Some((version, channel)) = std::fs::read_to_string(install.resources.join("build_info.json"))
                .ok()
                .and_then(|s| parse_build_info_json(&s))
            else {
                continue;
            };
            self.client_version = version;
            if let Some(channel) = channel {
                self.release_channel = channel;
            }
            if let Some(c) = std::fs::read(install.profile.join("Preferences")).ok().and_then(|p| find_chrome_version(&p)) {
                self.chrome_version = c;
            }
            if let Some(n) = std::fs::read(&install.installer_db).ok().and_then(|db| find_native_build_number(&db)) {
                self.native_build_number = Some(n);
            }
            return Some(install);
        }
        None
    }

    fn cached() -> Self {
        cache_file()
            .and_then(|p| std::fs::read(p).ok())
            .and_then(|bytes| from_cache(DesktopOs::host(), &bytes))
            .unwrap_or_default()
    }

    pub fn detect_fast() -> Self {
        let mut b = Self::cached();
        b.detect_in(&installs());
        b
    }

    pub fn refresh_cache() -> Self {
        let mut b = Self::cached();
        let installs = installs();
        let Some(install) = b.detect_in(&installs) else { return b };
        if let Some(e) = std::fs::read(&install.binary).ok().and_then(|bin| find_version_after(&bin, b"Electron v")) {
            b.electron_version = e;
        }
        if let Some(n) = newest_build_number(&install.profile.join("Cache/Cache_Data")) {
            b.build_number = b.build_number.max(n);
        }
        if let Some(p) = cache_file() {
            let _ = std::fs::create_dir_all(p.parent().unwrap_or(Path::new(".")));
            let cached = Cached { os: Some(DesktopOs::host().name().into()), info: b.clone() };
            if let Ok(s) = serde_json::to_vec_pretty(&cached) {
                let _ = std::fs::write(p, s);
            }
        }
        b
    }
}

fn newest_build_number(cache: &Path) -> Option<u64> {
    let mut entries: Vec<(std::time::SystemTime, PathBuf)> = std::fs::read_dir(cache)
        .ok()?
        .flatten()
        .filter_map(|e| {
            let m = e.metadata().ok()?;
            if m.is_file() && m.len() > 4096 { Some((m.modified().ok()?, e.path())) } else { None }
        })
        .collect();
    entries.sort_by_key(|e| std::cmp::Reverse(e.0));
    entries.into_iter().find_map(|(_, p)| {
        let mut head = [0u8; 512];
        let n = std::io::Read::read(&mut std::fs::File::open(&p).ok()?, &mut head).ok()?;
        find(&head[..n], b"/assets/", 0)?;
        find(&head[..n], b".js", 0)?;
        find_build_number(&std::fs::read(&p).ok()?)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_build_info_json() {
        let s = r#"{"releaseChannel":"stable","sentryDist":"stable-linux-x64","version":"1.0.171"}"#;
        assert_eq!(parse_build_info_json(s), Some(("1.0.171".into(), Some("stable".into()))));
        assert_eq!(parse_build_info_json(r#"{"version":"x"}"#), None);
    }

    #[test]
    fn finds_build_number() {
        let js = br#"foo,BUILD_NUMBER="DISCORD_APP_GET_BUILD_NUMBER",x={build_number:"679055",version:"1"}"#;
        assert_eq!(find_build_number(js), Some(679_055));
        assert_eq!(find_build_number(br#"buildNumber:"680001""#), Some(680_001));
        assert_eq!(find_build_number(br#"build_number:"abc""#), None);
    }

    #[test]
    fn finds_native_build_number() {
        let db = br#"\0\0{"modules":["discord_utils"],"metadata_version":99580,"x":1}\0{"metadata_version":99581,"required_update":true}"#;
        assert_eq!(find_native_build_number(db), Some(99_581));
        assert_eq!(find_native_build_number(b"nothing"), None);
    }

    #[test]
    fn finds_versions() {
        assert_eq!(find_chrome_version(b"UA Chrome/152.0.7977.169 Electron"), Some("152.0.7977.169".into()));
        assert_eq!(find_version_after(b"xx Electron v44.10.2\0", b"Electron v"), Some("44.10.2".into()));
        assert_eq!(find_chrome_version(b"Chrome/ nothing"), None);
    }

    #[test]
    fn picks_newest_install_dir() {
        let d = std::env::temp_dir().join(format!("phx-bi-{}", std::process::id()));
        for v in ["app-1.0.99", "app-1.0.170", "app-junk"] {
            std::fs::create_dir_all(d.join(v)).unwrap();
        }
        assert_eq!(install_dir(&d), Some(d.join("app-1.0.170")));
        let _ = std::fs::remove_dir_all(&d);
    }

    fn put(root: &Path, file: &str, content: &str) {
        let path = root.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, content).unwrap();
    }

    #[test]
    fn stale_cache_never_beats_defaults() {
        let cache = cache_file().unwrap();
        let old = BuildInfo { build_number: DEFAULT_BUILD_NUMBER - 1, client_version: "1.0.1".into(), ..BuildInfo::default() };
        put(cache.parent().unwrap(), "build_info.json", &serde_json::to_string(&old).unwrap());
        assert_eq!(BuildInfo::detect_fast(), BuildInfo::default());
        assert_eq!(BuildInfo::refresh_cache(), BuildInfo::default());
        assert_eq!(std::fs::read_to_string(&cache).unwrap(), serde_json::to_string(&old).unwrap());
    }

    #[test]
    fn cache_of_another_system_is_ignored() {
        let info = BuildInfo { build_number: DEFAULT_BUILD_NUMBER + 1, ..BuildInfo::default_for(DesktopOs::Linux) };
        let legacy = serde_json::to_vec(&info).unwrap();
        assert_eq!(from_cache(DesktopOs::Linux, &legacy), Some(info.clone()));
        assert_eq!(from_cache(DesktopOs::Windows, &legacy), None);
        assert_eq!(from_cache(DesktopOs::MacOs, &legacy), None);
        let windows = serde_json::to_vec(&Cached { os: Some("Windows".into()), info: info.clone() }).unwrap();
        assert_eq!(from_cache(DesktopOs::Windows, &windows), Some(info));
        assert_eq!(from_cache(DesktopOs::Linux, &windows), None);
    }

    #[test]
    fn detects_windows_and_macos_installs() {
        let root = crate::paths::sandbox_root().unwrap().join("fake");
        let roots = Roots {
            home: root.join("home"),
            xdg_config: None,
            local_app_data: Some(root.join("Local")),
            app_data: Some(root.join("Roaming")),
            applications: Some(root.join("Applications")),
        };
        put(&root, "Local/Discord/app-1.0.9300/resources/build_info.json", r#"{"releaseChannel":"stable","version":"1.0.9300"}"#);
        put(&root, "Local/Discord/installer.db", r#"{"metadata_version":42}"#);
        put(&root, "Roaming/discord/Preferences", "Chrome/153.0.1.2");
        put(&root, "Applications/Discord.app/Contents/Resources/build_info.json", r#"{"version":"0.0.500"}"#);
        put(&root, "home/Library/Application Support/discord/Preferences", "Chrome/154.0.1.2");

        let installs = roots.installs(DesktopOs::Windows);
        assert_eq!(installs[0].binary, root.join("Local/Discord/app-1.0.9300/Discord.exe"));
        let mut windows = BuildInfo::default_for(DesktopOs::Windows);
        assert!(windows.detect_in(&installs).is_some());
        assert_eq!((windows.client_version.as_str(), windows.chrome_version.as_str(), windows.native_build_number), ("1.0.9300", "153.0.1.2", Some(42)));

        let installs = roots.installs(DesktopOs::MacOs);
        let mut mac = BuildInfo::default_for(DesktopOs::MacOs);
        assert!(mac.detect_in(&installs).is_some());
        assert_eq!((mac.client_version.as_str(), mac.chrome_version.as_str()), ("0.0.500", "154.0.1.2"));

        let sandboxed = Roots { applications: None, ..roots };
        assert!(sandboxed.installs(DesktopOs::MacOs).is_empty() && sandboxed.profiles(DesktopOs::MacOs).is_empty());
    }

    #[test]
    fn props_follow_build_info() {
        let b = BuildInfo { build_number: 700_000, client_version: "1.0.200".into(), electron_version: "45.0.0".into(), chrome_version: "153.0.1.2".into(), release_channel: "stable".into(), native_build_number: Some(99_581) };
        let p = crate::ClientProperties::from_build_info(&b);
        assert_eq!(p.native_build_number, Some(99_581));
        assert_eq!(p.client_build_number, 700_000);
        assert_eq!(p.client_version, "1.0.200");
        assert_eq!(p.browser_version, "45.0.0");
        assert!(p.browser_user_agent.contains("discord/1.0.200 Chrome/153.0.1.2 Electron/45.0.0"));
    }
}

#[cfg(test)]
mod measure {
    #[test]
    #[ignore]
    fn on_this_machine() {
        let t = std::time::Instant::now();
        let fast = super::BuildInfo::detect_fast();
        let tf = t.elapsed();
        let t = std::time::Instant::now();
        let slow = super::BuildInfo::refresh_cache();
        eprintln!("fast {tf:?} {fast:?}\nslow {:?} {slow:?}", t.elapsed());
    }
}
