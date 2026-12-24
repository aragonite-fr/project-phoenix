use base64::Engine;
use serde::Serialize;
use std::sync::atomic::{AtomicBool, Ordering};

pub const DEFAULT_ELECTRON_VERSION: &str = "44.13.3";
pub const DEFAULT_CLIENT_VERSION: &str = "1.0.177";
pub const DEFAULT_BUILD_NUMBER: u64 = 700_817;
pub const DEFAULT_CHROME_VERSION: &str = "152.0.7977.169";
pub const WINDOWS_ELECTRON_VERSION: &str = "44.13.2";
pub const WINDOWS_CLIENT_VERSION: &str = "1.0.9275";
pub const MACOS_ELECTRON_VERSION: &str = "44.13.2";
pub const MACOS_CLIENT_VERSION: &str = "0.0.429";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DesktopOs {
    Linux,
    Windows,
    MacOs,
}

impl DesktopOs {
    pub const fn host() -> Self {
        if cfg!(windows) {
            Self::Windows
        } else if cfg!(target_os = "macos") {
            Self::MacOs
        } else {
            Self::Linux
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Linux => "Linux",
            Self::Windows => "Windows",
            Self::MacOs => "Mac OS X",
        }
    }

    const fn user_agent_platform(self) -> &'static str {
        match self {
            Self::Linux => "X11; Linux x86_64",
            Self::Windows => "Windows NT 10.0; Win64; x64",
            Self::MacOs => "Macintosh; Intel Mac OS X 10_15_7",
        }
    }
}

pub fn sec_ch_ua_platform(os: &str) -> &'static str {
    match os {
        "Windows" => "\"Windows\"",
        "Mac OS X" => "\"macOS\"",
        _ => "\"Linux\"",
    }
}

#[derive(Debug, Clone, Default)]
pub struct Host {
    pub os_version: String,
    pub os_release: String,
    pub os_build_revision: Option<u32>,
    pub arch: String,
    pub locale: String,
    pub window_manager: String,
    pub distro: String,
    pub runtime_environment: String,
    pub display_server: String,
}

impl Host {
    pub fn current() -> Self {
        let release = os_release();
        let os_version = if cfg!(target_os = "macos") { macos_product_version() } else { release.clone() };
        let linux = DesktopOs::host() == DesktopOs::Linux;
        Self {
            os_version,
            os_release: release,
            os_build_revision: windows_build_revision(),
            arch: if cfg!(target_arch = "aarch64") { "arm64" } else { "x64" }.into(),
            locale: os_discord_locale(),
            window_manager: if linux { format!("{},{}", env_or("XDG_CURRENT_DESKTOP", "unknown"), env_or("GDMSESSION", "unknown")) } else { String::new() },
            distro: if linux { linux_distro().unwrap_or_default() } else { String::new() },
            runtime_environment: if linux { runtime_environment().into() } else { String::new() },
            display_server: if linux { env_or("XDG_SESSION_TYPE", "unknown") } else { String::new() },
        }
    }
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct ClientProperties {
    pub os: String,
    pub browser: String,
    pub release_channel: String,
    pub client_version: String,
    pub os_version: String,
    pub os_version_is_release: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub os_sdk_version: Option<String>,
    pub os_arch: String,
    pub app_arch: String,
    pub system_locale: String,
    pub has_client_mods: bool,
    pub client_launch_id: String,
    pub browser_user_agent: String,
    pub browser_version: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub os_build_revision: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub window_manager: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub distro: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub runtime_environment: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub display_server: Option<String>,
    pub client_build_number: u64,
    pub native_build_number: Option<u64>,
    pub client_event_source: Option<String>,
    pub launch_signature: String,
    pub client_heartbeat_session_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub design_id: Option<u32>,
}

static APP_FOCUSED: AtomicBool = AtomicBool::new(true);

pub fn set_app_focused(focused: bool) {
    APP_FOCUSED.store(focused, Ordering::Relaxed);
}

pub fn client_app_state() -> &'static str {
    if APP_FOCUSED.load(Ordering::Relaxed) { "focused" } else { "unfocused" }
}

static COLD_START: AtomicBool = AtomicBool::new(true);
static APP_SKELETON: AtomicBool = AtomicBool::new(false);

pub fn set_app_skeleton(mounted: bool) {
    if mounted {
        COLD_START.store(false, Ordering::Relaxed);
    }
    APP_SKELETON.store(mounted, Ordering::Relaxed);
}

pub fn connect_reasons(cold_start: bool, app_skeleton: bool) -> &'static str {
    match (cold_start, app_skeleton) {
        (true, true) => "AppSkeleton,COLD_START",
        (true, false) => "COLD_START",
        (false, true) => "AppSkeleton",
        (false, false) => "NO_REASONS",
    }
}

pub fn gateway_connect_reasons() -> &'static str {
    connect_reasons(COLD_START.load(Ordering::Relaxed), APP_SKELETON.load(Ordering::Relaxed))
}

pub const LAUNCH_SIGNATURE_MASK: u128 = (1 << 119) | (1 << 108) | (1 << 100) | (1 << 91) | (1 << 84) | (1 << 75) | (1 << 61) | (1 << 55) | (1 << 48) | (1 << 38) | (1 << 24) | (1 << 11);

pub fn launch_signature(seed: uuid::Uuid) -> uuid::Uuid {
    uuid::Uuid::from_u128(seed.as_u128() & !LAUNCH_SIGNATURE_MASK)
}

pub fn sec_ch_ua(chrome_version: &str) -> String {
    let major = chrome_version.split('.').next().unwrap_or("0");
    format!("\"Not?A_Brand\";v=\"24\", \"Chromium\";v=\"{major}\"")
}

fn env_or(key: &str, fallback: &str) -> String {
    std::env::var(key).unwrap_or_else(|_| fallback.to_owned())
}

pub fn os_release() -> String {
    #[cfg(windows)]
    {
        windows_release()
    }
    #[cfg(not(windows))]
    {
        if cfg!(target_os = "macos") {
            sysctl("kern.osrelease")
        } else {
            std::fs::read_to_string("/proc/sys/kernel/osrelease").map(|s| s.trim().to_owned()).unwrap_or_default()
        }
    }
}

#[cfg(windows)]
fn windows_release() -> String {
    use windows_sys::Wdk::System::SystemServices::RtlGetVersion;
    use windows_sys::Win32::System::SystemInformation::OSVERSIONINFOW;
    // SAFETY: OSVERSIONINFOW holds only integers and a UTF-16 array, so all zeroes is a valid value.
    let mut info: OSVERSIONINFOW = unsafe { std::mem::zeroed() };
    info.dwOSVersionInfoSize = size_of::<OSVERSIONINFOW>() as u32;
    // SAFETY: info is a live, writable OSVERSIONINFOW whose size field is set.
    if unsafe { RtlGetVersion(&mut info) } != 0 {
        return String::new();
    }
    format!("{}.{}.{}", info.dwMajorVersion, info.dwMinorVersion, info.dwBuildNumber)
}

#[cfg(windows)]
fn windows_build_revision() -> Option<u32> {
    use windows_sys::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RegGetValueW};
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let key = wide("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion");
    let name = wide("UBR");
    let mut value = 0u32;
    let mut size = size_of::<u32>() as u32;
    // SAFETY: both strings are NUL terminated, value and size describe a writable u32, and the type pointer may be null.
    let status = unsafe {
        RegGetValueW(HKEY_LOCAL_MACHINE, key.as_ptr(), name.as_ptr(), RRF_RT_REG_DWORD, std::ptr::null_mut(), (&raw mut value).cast(), &mut size)
    };
    (status == 0).then_some(value)
}

#[cfg(not(windows))]
fn windows_build_revision() -> Option<u32> {
    None
}

fn sysctl(name: &str) -> String {
    std::process::Command::new("/usr/sbin/sysctl")
        .args(["-n", name])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .unwrap_or_default()
}

fn macos_product_version() -> String {
    three_part_version(&sysctl("kern.osproductversion"))
}

fn three_part_version(v: &str) -> String {
    match v.split('.').count() {
        _ if v.is_empty() => String::new(),
        1 => format!("{v}.0.0"),
        2 => format!("{v}.0"),
        _ => v.to_owned(),
    }
}

pub fn pretty_name(os_release: &str) -> Option<String> {
    let mut name = None;
    for line in os_release.trim_start_matches('\u{feff}').lines() {
        let Some(v) = line.trim().strip_prefix("PRETTY_NAME=") else { continue };
        let v = v.trim();
        let unquoted = match v.as_bytes().first() {
            Some(b'"') | Some(b'\'') if v.len() >= 2 && v.ends_with(&v[..1]) => &v[1..v.len() - 1],
            _ => v,
        };
        name = (!unquoted.is_empty()).then(|| unquoted.replace("\\\"", "\"").replace("\\\\", "\\"));
    }
    name
}

fn linux_distro() -> Option<String> {
    let flatpak = std::env::var_os("FLATPAK_ID").is_some() || std::path::Path::new("/.flatpak-info").exists();
    let snap = std::env::var_os("SNAP").is_some() || std::env::var_os("SNAP_NAME").is_some();
    let mut files: Vec<&str> = Vec::new();
    if flatpak {
        files.push("/run/host/os-release");
    }
    if snap {
        files.extend(["/var/lib/snapd/hostfs/etc/os-release", "/var/lib/snapd/hostfs/usr/lib/os-release"]);
    }
    files.extend(["/etc/os-release", "/usr/lib/os-release"]);
    files.into_iter().find_map(|f| std::fs::read_to_string(f).ok()).and_then(|t| pretty_name(&t))
}

fn runtime_environment() -> &'static str {
    if std::env::var_os("FLATPAK_ID").is_some() {
        "flatpak"
    } else if std::env::var_os("SNAP").is_some() || std::env::var_os("SNAP_NAME").is_some() {
        "snap"
    } else if std::env::var_os("APPIMAGE").is_some() || std::env::var_os("APPDIR").is_some() {
        "appimage"
    } else {
        "native"
    }
}

impl Default for ClientProperties {
    fn default() -> Self {
        Self::linux_desktop()
    }
}

impl ClientProperties {
    pub fn linux_desktop() -> Self {
        let linux = DesktopOs::Linux;
        Self::from_parts(linux, &crate::build_info::BuildInfo::default_for(linux), &Host::current())
    }

    pub fn current() -> Self {
        Self::from_build_info(&crate::build_info::BuildInfo::detect_fast())
    }

    pub fn from_build_info(b: &crate::build_info::BuildInfo) -> Self {
        Self::from_parts(DesktopOs::host(), b, &Host::current())
    }

    pub fn from_parts(os: DesktopOs, b: &crate::build_info::BuildInfo, host: &Host) -> Self {
        let electron = b.electron_version.as_str();
        let client = b.client_version.as_str();
        let chrome = b.chrome_version.as_str();
        let ua = format!(
            "Mozilla/5.0 ({}) AppleWebKit/537.36 (KHTML, like Gecko) \
             discord/{client} Chrome/{chrome} Electron/{electron} Safari/537.36",
            os.user_agent_platform()
        );
        let linux = os == DesktopOs::Linux;
        let arch = if linux { "x64" } else { host.arch.as_str() };
        let sdk_part = match os {
            DesktopOs::Linux => None,
            DesktopOs::Windows => host.os_release.split('.').nth(2),
            DesktopOs::MacOs => host.os_release.split('.').next(),
        };
        let linux_only = |v: &String| linux.then(|| v.clone());
        Self {
            os: os.name().into(),
            browser: "Discord Client".into(),
            release_channel: b.release_channel.clone(),
            client_version: client.into(),
            os_version: host.os_version.clone(),
            os_version_is_release: os != DesktopOs::MacOs || !host.os_version.is_empty(),
            os_sdk_version: sdk_part.filter(|v| !v.is_empty()).map(str::to_owned),
            os_arch: arch.into(),
            app_arch: arch.into(),
            system_locale: host.locale.clone(),
            has_client_mods: false,
            client_launch_id: uuid::Uuid::new_v4().to_string(),
            browser_user_agent: ua,
            browser_version: electron.into(),
            os_build_revision: host.os_build_revision.filter(|_| os == DesktopOs::Windows).map(|r| r.to_string()),
            window_manager: linux_only(&host.window_manager),
            distro: linux_only(&host.distro),
            runtime_environment: linux_only(&host.runtime_environment),
            display_server: linux_only(&host.display_server),
            client_build_number: b.build_number,
            native_build_number: b.native_build_number,
            client_event_source: None,
            launch_signature: launch_signature(uuid::Uuid::new_v4()).to_string(),
            client_heartbeat_session_id: uuid::Uuid::new_v4().to_string(),
            design_id: None,
        }
    }

    fn omits_native_build_number(&self) -> bool {
        self.native_build_number.is_none() && self.os != DesktopOs::Linux.name()
    }

    pub fn user_agent(&self) -> &str {
        &self.browser_user_agent
    }

    pub fn to_value(&self, app_state: &str) -> serde_json::Value {
        let mut v = serde_json::to_value(self).expect("properties serialize");
        if let Some(m) = v.as_object_mut() {
            if self.omits_native_build_number() {
                m.remove("native_build_number");
            }
            m.insert("client_app_state".into(), app_state.into());
        }
        v
    }

    pub fn to_header_with(&self, app_state: &str) -> String {
        let mut json = serde_json::to_string(self).expect("properties serialize");
        if self.omits_native_build_number() {
            json = json.replacen(",\"native_build_number\":null", "", 1);
        }
        let mut json = json.into_bytes();
        json.pop();
        json.extend_from_slice(format!(",\"client_app_state\":\"{app_state}\"}}").as_bytes());
        base64::engine::general_purpose::STANDARD.encode(json)
    }

    pub fn to_header(&self) -> String {
        self.to_header_with(client_app_state())
    }
}

#[cfg(any(windows, target_os = "macos"))]
pub fn os_locale_tag() -> String {
    sys_locale::get_locale().filter(|l| l.len() >= 2).map_or_else(|| "en-US".into(), |l| l.replace('_', "-"))
}

#[cfg(not(any(windows, target_os = "macos")))]
pub fn os_locale_tag() -> String {
    let raw = ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .filter_map(|k| std::env::var(k).ok())
        .find(|v| !v.is_empty() && v != "C" && v != "POSIX")
        .unwrap_or_default();
    let base = raw.split(['.', '@']).next().unwrap_or("");
    if base.len() < 2 {
        return "en-US".into();
    }
    base.replace('_', "-")
}

pub fn os_discord_locale() -> String {
    discord_locale_for(&os_locale_tag())
}

pub fn discord_locale_for(tag: &str) -> String {
    const REGIONAL: [&str; 8] = ["en-US", "en-GB", "es-ES", "es-419", "pt-BR", "sv-SE", "zh-CN", "zh-TW"];
    if REGIONAL.contains(&tag) {
        return tag.into();
    }
    let lang = tag.split('-').next().unwrap_or("en");
    match lang {
        "en" => "en-US".into(),
        "es" => "es-ES".into(),
        "pt" => "pt-BR".into(),
        "sv" => "sv-SE".into(),
        "zh" => "zh-CN".into(),
        l => l.into(),
    }
}

pub fn accept_language(locale: &str, os_tag: &str) -> String {
    if locale.eq_ignore_ascii_case(os_tag) {
        locale.into()
    } else {
        format!("{locale},{os_tag};q=0.9")
    }
}

#[cfg(any(windows, target_os = "macos"))]
pub fn os_timezone() -> Option<String> {
    iana_time_zone::get_timezone().ok()
}

#[cfg(not(any(windows, target_os = "macos")))]
pub fn os_timezone() -> Option<String> {
    if let Ok(tz) = std::env::var("TZ") {
        let tz = tz.trim_start_matches(':');
        if tz.contains('/') && !tz.starts_with('/') {
            return Some(tz.into());
        }
    }
    let target = std::fs::read_link("/etc/localtime").ok()?;
    let s = target.to_string_lossy();
    let i = s.find("zoneinfo/")?;
    Some(s[i + "zoneinfo/".len()..].to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn connect_reasons_follow_the_app_skeleton() {
        assert_eq!(connect_reasons(true, false), "COLD_START");
        assert_eq!(connect_reasons(false, true), "AppSkeleton");
        assert_eq!(connect_reasons(false, false), "NO_REASONS");
        assert_eq!(connect_reasons(true, true), "AppSkeleton,COLD_START");
    }

    #[test]
    fn locale_headers() {
        assert_eq!(discord_locale_for("fr-FR"), "fr");
        assert_eq!(discord_locale_for("en-GB"), "en-GB");
        assert_eq!(discord_locale_for("pt-PT"), "pt-BR");
        assert_eq!(accept_language("fr", "fr-FR"), "fr,fr-FR;q=0.9");
        assert_eq!(accept_language("en-US", "en-US"), "en-US");
    }

    #[test]
    fn header_roundtrip() {
        let p = ClientProperties::default();
        let raw = base64::engine::general_purpose::STANDARD.decode(p.to_header_with("focused")).unwrap();
        let v: serde_json::Value = serde_json::from_slice(&raw).unwrap();
        assert_eq!(v["browser"], "Discord Client");
        assert_eq!(v["os"], "Linux");
        assert!(v["client_build_number"].is_u64());
        assert_eq!(v["os_version_is_release"], true);
        assert_eq!(v["client_app_state"], "focused");
        let raw = base64::engine::general_purpose::STANDARD.decode(p.to_header_with("unfocused")).unwrap();
        let text = String::from_utf8(raw).unwrap();
        let keys: Vec<&str> = text.split(",\"").map(|k| k.trim_start_matches("{\"").split('"').next().unwrap()).collect();
        assert_eq!(
            keys,
            [
                "os", "browser", "release_channel", "client_version", "os_version", "os_version_is_release", "os_arch",
                "app_arch", "system_locale", "has_client_mods", "client_launch_id", "browser_user_agent", "browser_version",
                "window_manager", "distro", "runtime_environment", "display_server", "client_build_number",
                "native_build_number", "client_event_source", "launch_signature", "client_heartbeat_session_id", "client_app_state",
            ]
        );
    }

    fn host_of(os: DesktopOs) -> Host {
        let (version, release) = match os {
            DesktopOs::Linux => ("6.1.0", "6.1.0"),
            DesktopOs::Windows => ("10.0.19045", "10.0.19045"),
            DesktopOs::MacOs => ("15.5.0", "24.5.0"),
        };
        Host {
            os_version: version.into(),
            os_release: release.into(),
            os_build_revision: Some(5247),
            arch: "x64".into(),
            locale: "fr".into(),
            window_manager: "GNOME,gnome".into(),
            distro: "Debian".into(),
            runtime_environment: "native".into(),
            display_server: "x11".into(),
        }
    }

    fn sent(os: DesktopOs) -> serde_json::Value {
        let p = ClientProperties::from_parts(os, &crate::build_info::BuildInfo::default_for(os), &host_of(os));
        let raw = base64::engine::general_purpose::STANDARD.decode(p.to_header_with("focused")).unwrap();
        let header: serde_json::Value = serde_json::from_slice(&raw).unwrap();
        assert_eq!(header, p.to_value("focused"));
        header
    }

    #[test]
    fn user_agent_matches_each_system() {
        for (os, name, platform, client, hint) in [
            (DesktopOs::Linux, "Linux", "(X11; Linux x86_64)", DEFAULT_CLIENT_VERSION, "\"Linux\""),
            (DesktopOs::Windows, "Windows", "(Windows NT 10.0; Win64; x64)", WINDOWS_CLIENT_VERSION, "\"Windows\""),
            (DesktopOs::MacOs, "Mac OS X", "(Macintosh; Intel Mac OS X 10_15_7)", MACOS_CLIENT_VERSION, "\"macOS\""),
        ] {
            let v = sent(os);
            let ua = v["browser_user_agent"].as_str().unwrap();
            assert_eq!(v["os"], name);
            assert!(ua.contains(platform) && ua.contains(&format!("discord/{client} ")), "{ua}");
            assert_eq!(v["client_version"], client);
            assert!(ua.contains(&format!("Electron/{} ", v["browser_version"].as_str().unwrap())));
            assert_eq!(sec_ch_ua_platform(name), hint);
        }
    }

    #[test]
    fn linux_fields_stay_on_linux() {
        for os in [DesktopOs::Windows, DesktopOs::MacOs] {
            let v = sent(os);
            for key in ["window_manager", "distro", "runtime_environment", "display_server", "native_build_number"] {
                assert!(v.get(key).is_none(), "{os:?} sends {key}");
            }
        }
        let linux = sent(DesktopOs::Linux);
        assert!(linux.get("os_sdk_version").is_none() && linux.get("os_build_revision").is_none());
        assert!(linux["native_build_number"].is_null() && linux.get("native_build_number").is_some());
        let windows = sent(DesktopOs::Windows);
        assert_eq!(windows["os_version"], "10.0.19045");
        assert_eq!(windows["os_sdk_version"], "19045");
        assert_eq!(windows["os_build_revision"], "5247");
        let mac = sent(DesktopOs::MacOs);
        assert_eq!(mac["os_version"], "15.5.0");
        assert_eq!(mac["os_sdk_version"], "24");
        assert!(mac.get("os_build_revision").is_none());
        assert_eq!(three_part_version("15.5"), "15.5.0");
        assert_eq!(three_part_version(""), "");
    }

    #[test]
    fn launch_signature_clears_the_client_bits() {
        let sig = launch_signature(uuid::Uuid::from_u128(u128::MAX));
        assert_eq!(sig.as_u128().count_zeros(), 12);
        assert_eq!(sig.as_u128() & LAUNCH_SIGNATURE_MASK, 0);
        let p = ClientProperties::default();
        let parsed: uuid::Uuid = p.launch_signature.parse().unwrap();
        assert_eq!(parsed.as_u128() & LAUNCH_SIGNATURE_MASK, 0);
        assert_eq!(parsed.get_version_num(), 4);
        assert_ne!(p.launch_signature, p.client_launch_id);
    }

    #[test]
    fn client_hints_follow_chromium() {
        assert_eq!(sec_ch_ua("152.0.7977.169"), "\"Not?A_Brand\";v=\"24\", \"Chromium\";v=\"152\"");
    }

    #[test]
    fn distro_is_the_os_release_pretty_name() {
        assert_eq!(pretty_name("NAME=\"Debian GNU/Linux\"\nPRETTY_NAME=\"Debian GNU/Linux forky/sid\"\n").as_deref(), Some("Debian GNU/Linux forky/sid"));
        assert_eq!(pretty_name("PRETTY_NAME=Arch\n").as_deref(), Some("Arch"));
        assert_eq!(pretty_name("PRETTY_NAME=\"\"\n"), None);
        assert_eq!(pretty_name("ID=x\n"), None);
    }
}
