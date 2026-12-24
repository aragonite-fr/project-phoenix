use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

use std::time::Duration;

use futures::{StreamExt, channel::mpsc};
use gpui::{App, Global, WeakEntity};

use crate::host::DesktopHost;
use zbus::object_server::SignalEmitter;

pub use crate::activation;

pub static RUNNING: AtomicBool = AtomicBool::new(false);

pub fn running() -> bool {
    RUNNING.load(Ordering::Relaxed)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TrayState {
    pub connected: bool,
    pub muted: bool,
    pub deafened: bool,
    pub speaking: bool,
    pub server_mute: bool,
    pub suppress: bool,
    pub server_deaf: bool,
    pub unread: bool,
    pub count: u32,
}

impl TrayState {
    pub fn icon(&self) -> &'static str {
        if self.connected {
            if self.deafened || self.server_deaf {
                "tray-deafened"
            } else if self.muted || self.server_mute || self.suppress {
                "tray-muted"
            } else if self.speaking {
                "tray-speaking"
            } else {
                "tray-connected"
            }
        } else if self.unread {
            "tray-unread"
        } else {
            "tray"
        }
    }
}

pub fn unread_icon(badge: bool, any_unread: bool, mentions: u32, pending: u32) -> bool {
    badge && (any_unread || mentions > 0 || pending > 0)
}

pub fn unread_totals(channels: impl IntoIterator<Item = (bool, u32, bool)>) -> (bool, u32) {
    channels.into_iter().fold((false, 0), |(any, total), (unread, mentions, muted)| {
        (any || (unread && !muted) || mentions > 0, total + mentions)
    })
}

pub const LAUNCHER_PATH: &str = "/com/canonical/unity/launcherentry/discord_phoenix";

pub fn launcher_uri() -> String {
    format!("application://{}.desktop", phoenix_base::APP_ID)
}

pub fn launcher_props(count: u32) -> HashMap<&'static str, zbus::zvariant::Value<'static>> {
    HashMap::from([("count", zbus::zvariant::Value::from(i64::from(count))), ("count-visible", zbus::zvariant::Value::from(count > 0))])
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cmd {
    Open,
    Quit,
    ToggleMute,
    ToggleDeafen,
    VoiceSettings,
    CheckUpdates,
    Acknowledgements,
}







pub const ICON_NAMES: [&str; 6] = ["tray", "tray-unread", "tray-connected", "tray-speaking", "tray-muted", "tray-deafened"];

type Pixmap = Vec<(i32, i32, Vec<u8>)>;

pub struct Labels {
    pub open: String,
    pub mute: String,
    pub deafen: String,
    pub suppressed: String,
    pub server_muted: String,
    pub server_deafened: String,
    pub voice_settings: String,
    pub check_updates: String,
    pub acknowledgements: String,
    pub quit: String,
}

fn client_tray_dirs() -> Vec<PathBuf> {
    let Some(home) = phoenix_base::paths::home() else { return Vec::new() };
    let mut out = Vec::new();
    for root in [home.join(".config/discord"), home.join(".var/app/com.discordapp.Discord/config/discord")] {
        let Ok(entries) = std::fs::read_dir(&root) else { continue };
        let mut versions: Vec<PathBuf> = entries.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
        versions.sort();
        for v in versions.into_iter().rev() {
            let Ok(mods) = std::fs::read_dir(v.join("modules")) else { continue };
            for m in mods.flatten() {
                let dir = m.path().join("discord_desktop_core/app/images/systemtray");
                if dir.join("linux/tray.png").is_file() {
                    out.push(dir);
                }
            }
        }
    }
    out
}

fn argb(img: &image::RgbaImage) -> (i32, i32, Vec<u8>) {
    let data = img.pixels().flat_map(|p| [p[3], p[0], p[1], p[2]]).collect();
    (img.width() as i32, img.height() as i32, data)
}

fn load_png(path: &Path) -> Option<image::RgbaImage> {
    let bytes = std::fs::read(path).ok()?;
    Some(image::load_from_memory_with_format(&bytes, image::ImageFormat::Png).ok()?.to_rgba8())
}

fn app_image() -> Option<image::RgbaImage> {
    let img = image::load_from_memory_with_format(crate::WINDOW_ICON_PNG, image::ImageFormat::Png).ok()?;
    Some(image::imageops::resize(&img.to_rgba8(), 24, 24, image::imageops::FilterType::Lanczos3))
}

fn state_dot(name: &str) -> Option<[u8; 3]> {
    match name {
        "tray-unread" => Some([242, 63, 66]),
        "tray-connected" => Some([181, 186, 193]),
        "tray-speaking" => Some([35, 165, 90]),
        "tray-muted" => Some([240, 178, 50]),
        "tray-deafened" => Some([128, 24, 28]),
        _ => None,
    }
}

fn fallback_pixmap(base: &image::RgbaImage, name: &str) -> Pixmap {
    let mut img = base.clone();
    if let Some([r, g, b]) = state_dot(name) {
        let radius = img.width() as f32 * 0.25;
        let (cx, cy) = (img.width() as f32 - radius, img.height() as f32 - radius);
        for (x, y, p) in img.enumerate_pixels_mut() {
            let d = (x as f32 + 0.5 - cx).hypot(y as f32 + 0.5 - cy);
            if d <= radius {
                *p = image::Rgba([r, g, b, 255]);
            }
        }
    }
    vec![argb(&img)]
}

pub fn tray_file(dir: &Path, name: &str) -> PathBuf {
    dir.join("linux").join(format!("{name}.png"))
}

fn client_pixmaps(dir: &Path, name: &str) -> Pixmap {
    load_png(&tray_file(dir, name)).map(|img| vec![argb(&img)]).unwrap_or_default()
}

pub fn icons() -> HashMap<&'static str, Pixmap> {
    let fallback = app_image();
    let dir = client_tray_dirs().into_iter().next();
    ICON_NAMES
        .iter()
        .map(|&n| {
            let px = dir.as_ref().map(|d| client_pixmaps(d, n)).filter(|p| !p.is_empty()).unwrap_or_else(|| fallback.as_ref().map(|b| fallback_pixmap(b, n)).unwrap_or_default());
            (n, px)
        })
        .collect()
}




pub async fn serve(
    tx: mpsc::UnboundedSender<Cmd>,
    mut states: mpsc::UnboundedReceiver<TrayState>,
    labels: Labels,
    icons: HashMap<&'static str, Pixmap>,
) -> zbus::Result<()> {
    let name = format!("org.kde.StatusNotifierItem-{}-1", std::process::id());
    let conn = zbus::connection::Builder::session()?
        .name(name.as_str())?
        .serve_at("/StatusNotifierItem", Item { tx: tx.clone(), icons, state: TrayState::default() })?
        .serve_at("/MenuBar", Menu { tx, labels, state: TrayState::default(), revision: 1 })?
        .build()
        .await?;
    conn.call_method(
        Some("org.kde.StatusNotifierWatcher"),
        "/StatusNotifierWatcher",
        Some("org.kde.StatusNotifierWatcher"),
        "RegisterStatusNotifierItem",
        &(name.as_str(),),
    )
    .await?;
    RUNNING.store(true, Ordering::Relaxed);
    let mut count = 0;
    while let Some(st) = states.next().await {
        if st.count != count {
            count = st.count;
            let _ = conn.emit_signal(None::<&str>, LAUNCHER_PATH, "com.canonical.Unity.LauncherEntry", "Update", &(launcher_uri(), launcher_props(count))).await;
        }
        let item = conn.object_server().interface::<_, Item>("/StatusNotifierItem").await?;
        let icon_changed = {
            let mut i = item.get_mut().await;
            let changed = i.state.icon() != st.icon();
            i.state = st;
            changed
        };
        if icon_changed {
            Item::new_icon(item.signal_emitter()).await?;
        }
        let menu = conn.object_server().interface::<_, Menu>("/MenuBar").await?;
        let rev = {
            let mut m = menu.get_mut().await;
            if m.state == st {
                continue;
            }
            m.state = st;
            m.revision += 1;
            m.revision
        };
        Menu::layout_updated(menu.signal_emitter(), rev, 0).await?;
    }
    Ok(())
}

struct Item {
    tx: mpsc::UnboundedSender<Cmd>,
    icons: HashMap<&'static str, Pixmap>,
    state: TrayState,
}

#[zbus::interface(name = "org.kde.StatusNotifierItem")]
impl Item {
    fn activate(&self, _x: i32, _y: i32) {
        let _ = self.tx.unbounded_send(Cmd::Open);
    }
    fn secondary_activate(&self, _x: i32, _y: i32) {
        let _ = self.tx.unbounded_send(Cmd::Open);
    }
    fn context_menu(&self, _x: i32, _y: i32) {}
    fn scroll(&self, _delta: i32, _orientation: String) {}
    fn provide_xdg_activation_token(&self, token: String) {
        activation::provide(token);
    }
    #[zbus(signal)]
    async fn new_icon(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;
    #[zbus(property)]
    fn category(&self) -> String {
        "Communications".into()
    }
    #[zbus(property)]
    fn id(&self) -> String {
        phoenix_base::APP_ID.into()
    }
    #[zbus(property)]
    fn title(&self) -> String {
        "Discord Phoenix".into()
    }
    #[zbus(property)]
    fn status(&self) -> String {
        "Active".into()
    }
    #[zbus(property)]
    fn icon_name(&self) -> String {
        "".into()
    }
    #[zbus(property)]
    fn icon_pixmap(&self) -> Pixmap {
        self.icons.get(self.state.icon()).or_else(|| self.icons.get("tray")).cloned().unwrap_or_default()
    }
    #[zbus(property)]
    fn tool_tip(&self) -> (String, Pixmap, String, String) {
        (String::new(), Vec::new(), "Discord Phoenix".into(), String::new())
    }
    #[zbus(property)]
    fn item_is_menu(&self) -> bool {
        false
    }
    #[zbus(property)]
    fn menu(&self) -> zbus::zvariant::OwnedObjectPath {
        zbus::zvariant::OwnedObjectPath::try_from("/MenuBar").expect("static object path")
    }
}

struct Menu {
    tx: mpsc::UnboundedSender<Cmd>,
    labels: Labels,
    state: TrayState,
    revision: u32,
}

const ID_OPEN: i32 = 1;
const ID_SEP_VOICE: i32 = 2;
const ID_MUTE: i32 = 3;
const ID_DEAFEN: i32 = 4;
const ID_VOICE_SETTINGS: i32 = 5;
const ID_SEP_META: i32 = 6;
const ID_ACK: i32 = 7;
const ID_SEP_QUIT: i32 = 8;
const ID_QUIT: i32 = 9;
const ID_UPDATES: i32 = 10;

type Props = HashMap<String, zbus::zvariant::OwnedValue>;

fn props(pairs: &[(&str, zbus::zvariant::Value<'_>)]) -> Props {
    pairs
        .iter()
        .filter_map(|(k, v)| Some(((*k).to_string(), zbus::zvariant::OwnedValue::try_from(v.try_clone().ok()?).ok()?)))
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MuteLabel {
    Mute,
    Suppressed,
    ServerMuted,
    Deafen,
    ServerDeafened,
}

pub fn mute_item(s: &TrayState) -> (MuteLabel, bool) {
    if s.suppress {
        (MuteLabel::Suppressed, false)
    } else if s.server_mute {
        (MuteLabel::ServerMuted, false)
    } else {
        (MuteLabel::Mute, true)
    }
}

pub fn deafen_item(s: &TrayState) -> (MuteLabel, bool) {
    if s.server_deaf {
        (MuteLabel::ServerDeafened, false)
    } else {
        (MuteLabel::Deafen, true)
    }
}

pub fn menu_ids(state: &TrayState) -> Vec<i32> {
    let mut ids = vec![ID_OPEN];
    if state.connected {
        ids.extend([ID_SEP_VOICE, ID_MUTE, ID_DEAFEN, ID_VOICE_SETTINGS]);
    }
    ids.extend([ID_SEP_META, ID_UPDATES, ID_ACK, ID_SEP_QUIT, ID_QUIT]);
    ids
}

impl Menu {
    fn item_props(&self, id: i32) -> Props {
        use zbus::zvariant::Value;
        let check = |label: &str, on: bool, enabled: bool| {
            props(&[
                ("label", Value::from(label)),
                ("enabled", Value::from(enabled)),
                ("toggle-type", Value::from("checkmark")),
                ("toggle-state", Value::from(i32::from(on))),
            ])
        };
        match id {
            ID_OPEN => props(&[("label", Value::from(self.labels.open.as_str()))]),
            ID_SEP_VOICE | ID_SEP_META | ID_SEP_QUIT => props(&[("type", Value::from("separator"))]),
            ID_MUTE => {
                let (label, enabled) = mute_item(&self.state);
                let label = match label {
                    MuteLabel::Suppressed => &self.labels.suppressed,
                    MuteLabel::ServerMuted => &self.labels.server_muted,
                    MuteLabel::ServerDeafened => &self.labels.server_deafened,
                    MuteLabel::Mute => &self.labels.mute,
                    MuteLabel::Deafen => &self.labels.deafen,
                };
                check(label, self.state.muted || self.state.server_mute || self.state.suppress, enabled)
            }
            ID_DEAFEN => {
                let (label, enabled) = deafen_item(&self.state);
                let label = if label == MuteLabel::ServerDeafened { &self.labels.server_deafened } else { &self.labels.deafen };
                check(label, self.state.deafened || self.state.server_deaf, enabled)
            }
            ID_VOICE_SETTINGS => props(&[("label", Value::from(self.labels.voice_settings.as_str()))]),
            ID_UPDATES => props(&[("label", Value::from(self.labels.check_updates.as_str()))]),
            ID_ACK => props(&[("label", Value::from(self.labels.acknowledgements.as_str()))]),
            ID_QUIT => props(&[("label", Value::from(self.labels.quit.as_str()))]),
            _ => props(&[("children-display", Value::from("submenu"))]),
        }
    }
}

#[zbus::interface(name = "com.canonical.dbusmenu")]
impl Menu {
    fn get_layout(
        &self,
        _parent_id: i32,
        _recursion_depth: i32,
        _property_names: Vec<String>,
    ) -> (u32, (i32, Props, Vec<zbus::zvariant::OwnedValue>)) {
        let children = menu_ids(&self.state)
            .into_iter()
            .filter_map(|id| {
                let node = (id, self.item_props(id), Vec::<zbus::zvariant::OwnedValue>::new());
                zbus::zvariant::OwnedValue::try_from(zbus::zvariant::Value::from(zbus::zvariant::Structure::from(node))).ok()
            })
            .collect();
        (self.revision, (0, self.item_props(0), children))
    }

    fn get_group_properties(&self, ids: Vec<i32>, _property_names: Vec<String>) -> Vec<(i32, Props)> {
        ids.into_iter().map(|id| (id, self.item_props(id))).collect()
    }

    fn event(&self, id: i32, event_id: String, _data: zbus::zvariant::OwnedValue, _timestamp: u32) {
        if event_id != "clicked" {
            return;
        }
        let cmd = match id {
            ID_OPEN => Cmd::Open,
            ID_MUTE => Cmd::ToggleMute,
            ID_DEAFEN => Cmd::ToggleDeafen,
            ID_VOICE_SETTINGS => Cmd::VoiceSettings,
            ID_UPDATES => Cmd::CheckUpdates,
            ID_ACK => Cmd::Acknowledgements,
            ID_QUIT => Cmd::Quit,
            _ => return,
        };
        let _ = self.tx.unbounded_send(cmd);
    }

    fn about_to_show(&self, _id: i32) -> bool {
        false
    }

    #[zbus(signal)]
    async fn layout_updated(emitter: &SignalEmitter<'_>, revision: u32, parent: i32) -> zbus::Result<()>;

    #[zbus(property)]
    fn version(&self) -> u32 {
        3
    }
    #[zbus(property)]
    fn status(&self) -> String {
        "normal".into()
    }
    #[zbus(property)]
    fn text_direction(&self) -> String {
        "ltr".into()
    }
}

pub struct Target<H: 'static>(pub WeakEntity<H>);

impl<H: 'static> Global for Target<H> {}

pub fn set_target<H: DesktopHost>(cx: &mut App, app: WeakEntity<H>) {
    cx.set_global(Target(app.clone()));
    if let Some(e) = app.upgrade() {
        cx.observe(&e, |_, cx| schedule::<H>(cx)).detach();
    }
    schedule::<H>(cx);
}

struct Feed {
    tx: mpsc::UnboundedSender<TrayState>,
    last: Option<TrayState>,
    queued: bool,
    polling: bool,
}

impl Global for Feed {}

fn schedule<H: DesktopHost>(cx: &mut App) {
    let Some(f) = cx.try_global::<Feed>() else { return };
    if f.queued {
        return;
    }
    cx.global_mut::<Feed>().queued = true;
    cx.spawn(async move |cx| {
        cx.background_executor().timer(Duration::from_millis(250)).await;
        cx.update(push::<H>);
    })
    .detach();
}

fn push<H: DesktopHost>(cx: &mut App) {
    let st = cx.try_global::<Target<H>>().and_then(|t| t.0.upgrade()).map(|t| t.read(cx).tray_state());
    let Some(f) = cx.try_global::<Feed>() else { return };
    let changed = st.is_some() && f.last != st;
    let poll = st.is_some_and(|s| s.connected) && !f.polling;
    let f = cx.global_mut::<Feed>();
    f.queued = false;
    if changed {
        f.last = st;
        if let Some(st) = st {
            let _ = f.tx.unbounded_send(st);
        }
    }
    if poll {
        f.polling = true;
        cx.spawn(async move |cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(500)).await;
                let on = cx.update(|cx| {
                    push::<H>(cx);
                    cx.try_global::<Feed>().and_then(|f| f.last).is_some_and(|s| s.connected)
                });
                if !on {
                    break;
                }
            }
            cx.update(|cx| {
                if cx.has_global::<Feed>() {
                    cx.global_mut::<Feed>().polling = false;
                }
            });
        })
        .detach();
    }
}

pub fn spawn<H: DesktopHost>(cx: &mut App) {
    if !cfg!(target_os = "linux") || std::env::var_os("PHOENIX_NO_TRAY").is_some() {
        return;
    }
    let (tx, mut rx) = mpsc::unbounded::<Cmd>();
    let (state_tx, state_rx) = mpsc::unbounded::<TrayState>();
    let labels = Labels {
        open: phoenix_i18n::t!("tray.open").to_string(),
        mute: phoenix_i18n::t!("tray.mute").to_string(),
        deafen: phoenix_i18n::t!("tray.deafen").to_string(),
        suppressed: phoenix_i18n::t!("tray.suppressed").to_string(),
        server_muted: phoenix_i18n::t!("tray.server_muted").to_string(),
        server_deafened: phoenix_i18n::t!("tray.server_deafened").to_string(),
        voice_settings: phoenix_i18n::t!("tray.voice_settings").to_string(),
        check_updates: phoenix_i18n::t!("tray.check_updates").to_string(),
        acknowledgements: phoenix_i18n::t!("tray.acknowledgements").to_string(),
        quit: phoenix_i18n::t!("tray.quit").to_string(),
    };
    let spawned = std::thread::Builder::new().name("phoenix-tray".into()).spawn(move || {
        let icons = icons();
        if let Err(e) = zbus::block_on(serve(tx, state_rx, labels, icons)) {
            tracing::warn!("tray icon unavailable: {e}");
        }
        RUNNING.store(false, Ordering::Relaxed);
    });
    if spawned.is_err() {
        return;
    }
    cx.spawn(async move |cx| {
        while let Some(cmd) = rx.next().await {
            cx.update(|cx| handle::<H>(cmd, cx));
            if cmd == Cmd::Quit {
                break;
            }
        }
    })
    .detach();
    cx.set_global(Feed { tx: state_tx, last: None, queued: false, polling: false });
    schedule::<H>(cx);
}

pub fn activate(cx: &mut App) {
    let mut token = activation::take();
    for w in cx.windows() {
        let _ = w.update(cx, |_, window, _| {
            let granted = token.as_deref().is_some_and(|t| activation::activate(window, t));
            if granted {
                token = None;
            } else {
                window.activate_window();
            }
        });
    }
}

fn handle<H: DesktopHost>(cmd: Cmd, cx: &mut App) {
    let target = cx.try_global::<Target<H>>().and_then(|t| t.0.upgrade());
    match cmd {
        Cmd::Quit => H::quit(cx),
        Cmd::Open => activate(cx),
        Cmd::Acknowledgements => cx.open_url("https://discord.com/acknowledgements"),
        Cmd::CheckUpdates | Cmd::ToggleMute | Cmd::ToggleDeafen | Cmd::VoiceSettings => {
            if cmd == Cmd::VoiceSettings {
                activate(cx);
            }
            if let Some(t) = target {
                t.update(cx, |a, cx| a.tray_command(cmd, cx));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tray_uses_the_linux_png_like_the_client() {
        assert_eq!(tray_file(Path::new("/s"), "tray-unread"), Path::new("/s/linux/tray-unread.png"));
    }

    #[test]
    fn fallback_icons_differ_per_state() {
        let base = app_image().expect("window icon");
        let all: Vec<Pixmap> = ICON_NAMES.iter().map(|n| fallback_pixmap(&base, n)).collect();
        for (i, a) in all.iter().enumerate() {
            assert!(all.iter().skip(i + 1).all(|b| a != b), "{}", ICON_NAMES[i]);
        }
        assert_eq!(all[0], vec![argb(&base)]);
    }

    #[test]
    fn icon_follows_the_client_priority() {
        let mut s = TrayState::default();
        assert_eq!(s.icon(), "tray");
        s.unread = true;
        assert_eq!(s.icon(), "tray-unread");
        s.connected = true;
        assert_eq!(s.icon(), "tray-connected");
        s.speaking = true;
        assert_eq!(s.icon(), "tray-speaking");
        s.muted = true;
        assert_eq!(s.icon(), "tray-muted");
        s.deafened = true;
        assert_eq!(s.icon(), "tray-deafened");
    }

    #[test]
    fn server_mute_and_suppress_drive_the_icon_and_lock_the_rows() {
        let base = TrayState { connected: true, ..Default::default() };
        assert_eq!(TrayState { server_mute: true, ..base }.icon(), "tray-muted");
        assert_eq!(TrayState { suppress: true, speaking: true, ..base }.icon(), "tray-muted");
        assert_eq!(TrayState { server_deaf: true, ..base }.icon(), "tray-deafened");
        assert_eq!(mute_item(&base), (MuteLabel::Mute, true));
        assert_eq!(mute_item(&TrayState { server_mute: true, ..base }), (MuteLabel::ServerMuted, false));
        assert_eq!(mute_item(&TrayState { server_mute: true, suppress: true, ..base }), (MuteLabel::Suppressed, false));
        assert_eq!(deafen_item(&base), (MuteLabel::Deafen, true));
        assert_eq!(deafen_item(&TrayState { server_deaf: true, ..base }), (MuteLabel::ServerDeafened, false));
    }

    #[test]
    fn menu_shows_voice_rows_only_when_connected() {
        let idle = menu_ids(&TrayState::default());
        assert_eq!(idle, vec![ID_OPEN, ID_SEP_META, ID_UPDATES, ID_ACK, ID_SEP_QUIT, ID_QUIT]);
        let call = menu_ids(&TrayState { connected: true, ..Default::default() });
        assert_eq!(call, vec![ID_OPEN, ID_SEP_VOICE, ID_MUTE, ID_DEAFEN, ID_VOICE_SETTINGS, ID_SEP_META, ID_UPDATES, ID_ACK, ID_SEP_QUIT, ID_QUIT]);
    }

    #[test]
    fn muting_suppresses_unread_but_preserves_mentions() {
        assert_eq!(unread_totals([(false, 9, true)]), (true, 9));
        assert_eq!(unread_totals([(true, 0, true)]), (false, 0));
        assert_eq!(unread_totals([(true, 0, false)]), (true, 0));
        assert_eq!(unread_totals([(true, 3, true), (true, 2, false), (false, 1, false)]), (true, 6));
        assert_eq!(unread_totals([(false, 0, false)]), (false, 0));
        assert_eq!(unread_totals([]), (false, 0));
    }

    #[test]
    fn unread_icon_follows_the_badge_setting() {
        assert!(unread_icon(true, true, 0, 0));
        assert!(unread_icon(true, false, 2, 0));
        assert!(unread_icon(true, false, 0, 1));
        assert!(!unread_icon(true, false, 0, 0));
        assert!(!unread_icon(false, true, 3, 1));
    }

    #[test]
    fn launcher_entry_carries_the_count() {
        assert_eq!(launcher_uri(), "application://discord-phoenix.desktop");
        let p = launcher_props(4);
        assert_eq!(p["count"], zbus::zvariant::Value::from(4i64));
        assert_eq!(p["count-visible"], zbus::zvariant::Value::from(true));
        assert_eq!(launcher_props(0)["count-visible"], zbus::zvariant::Value::from(false));
    }
}
