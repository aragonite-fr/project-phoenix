# Platform support

Phoenix is developed and tested daily on Linux (Wayland and X11). Windows builds are produced by the release workflow and a few contributors run them, but most Windows code paths have never been exercised by the main developers. This page lists what differs between the two platforms, what is missing on Windows, and how to build and test there.

Status as of 2026-11-30. Legend: ✅ works, 🟡 partial or untested, ❌ missing.

## Windows status

| Area | Linux | Windows | Notes |
|---|---|---|---|
| Window frame and title bar | ✅ client decorations on Wayland, server decorations elsewhere | ✅ client-drawn, like the official client | `ui/title_bar.rs`: minimize, maximize and close are drawn by Phoenix and mapped to `WindowControlArea::{Min,Max,Close}` so Windows handles hit testing, Snap Layouts and the system menu. The drag region covers the bar outside the buttons. The maximize glyph does not switch to the "restore" glyph when maximized yet. |
| Close button behaviour | ✅ saves the chat position, honours "minimize to tray" | 🟡 | On Windows the close button goes through the OS (`WM_CLOSE`) and ends in `on_window_should_close`; "minimize to tray" has no effect because there is no tray (below). |
| UI font (gg sans) | ✅ | ✅ | gg sans is extracted at runtime from the local Discord install or cache, same code path on every OS. |
| Font fallback | ✅ fontconfig (`fc-match`) | ✅ DirectWrite native fallback | `fonts/fallback.rs`: `fc-match` is never called on Windows. The CSS stack `gg sans, Noto Sans, Helvetica Neue, Helvetica, Arial` ends in Arial on a stock Windows install, like the official client. Script fonts per locale include Yu Gothic, Malgun Gothic, Microsoft YaHei/JhengHei, Leelawadee UI, Nirmala UI and Segoe UI. |
| Code block font | ✅ | ✅ (fixed 2026-11-30) | Without fontconfig the code font used to fall back to "DejaVu Sans Mono", which Windows does not ship. It now falls back to Consolas, the first font of Discord's code stack present on Windows. |
| Config, cache and data paths | ✅ XDG | ✅ (fixed 2026-11-30) | Config: `%APPDATA%\discord-phoenix`. Cache: `%LOCALAPPDATA%\discord-phoenix`. Before the fix, config landed in `%USERPROFILE%\.config\discord-phoenix` when `HOME` was set (Git Bash, MSYS) and nowhere at all otherwise, because the home directory only came from `HOME`. `USERPROFILE` is now the home fallback. |
| Local Discord install (build number, splash, sounds, icons) | ✅ | ✅ (fixed 2026-11-30) | Splash and resources scan `%LOCALAPPDATA%\Discord*\app-*\resources`. Icons and fonts scan `%APPDATA%\discord*\Cache\Cache_Data`. The build-info probe now also looks at `%LOCALAPPDATA%\Discord` (its `app-x.y.z` folders) and `%APPDATA%\discord`, so the client build number matches the installed client. |
| Token storage | ✅ Secret Service | 🟡 Windows Credential Manager | `keyring` with `windows-native`. Untested by the main developers. |
| Notifications | ✅ D-Bus, actions, click to open, close by tag | 🟡 | `notify-rust` (WinRT toast) with title and body only. No click action, no "clear when read": both need a registered AppUserModelID (Start menu shortcut) and the `windows` crate `ToastNotification` API with an `Activated` handler, which cannot be tested without a Windows machine. |
| System tray and taskbar badge | ✅ StatusNotifierItem, Unity launcher count | ❌ | `tray.rs` is D-Bus only and is skipped on other platforms. Needs a `Shell_NotifyIcon` backend, and `ITaskbarList3::SetOverlayIcon` for the unread badge (the count to show is already computed by `tray::unread_icon` and the launcher count). The tray icons should come from `%LOCALAPPDATA%\Discord\app-*\modules\discord_desktop_core-*\discord_desktop_core\app\images\systemtray`. |
| Idle detection (auto "Idle" status) | ✅ Wayland `ext-idle-notify` | 🟡 (added 2026-11-30, untested) | `phoenix-base/src/idle.rs` polls `GetLastInputInfo` every 5 s and fires each timeout once (`poll_changes`, unit tested). Screen lock is still Linux only (logind). |
| Global hotkeys (push to talk, mute, deafen) | ✅ XDG portal `GlobalShortcuts` | 🟡 | Windows backend in `keybinds.rs` and `phoenix-voice` (`windows-sys` keyboard APIs). Untested by the main developers. |
| Voice audio | ✅ cpal (PipeWire/ALSA) | 🟡 cpal (WASAPI) | Same code. Device names and default device switching are untested. |
| Camera | ✅ V4L2 / PipeWire | 🟡 | `phoenix-voice/src/media/camera.rs` has a Windows path; untested. |
| Screen share (Go Live) | ✅ XDG portal ScreenCast | 🟡 `xcap` | Window and screen pickers in `ui/modals/go_live.rs`, cursor capture fixed in PR #19. |
| Local clips | n/a | 🟡 | Windows only (PR #39). |
| Game overlay | 🟡 X11 only | 🟡 | Unavailable on native Wayland. On Linux the window cannot be dragged, and Ctrl+Shift+O is global only with the XDG portal `GlobalShortcuts`. |
| Streamer mode auto-detect (OBS) | ✅ `/proc` scan | ❌ | `streamer.rs` skips the scan off Linux. |
| Deep links (`discord://`) | ✅ `.desktop` + `xdg-mime` | 🟡 | Registered under `HKCU\Software\Classes\discord` with `reg add`. This overrides the official client's handler, like on Linux. |
| Single instance | ✅ Unix socket | 🟡 loopback TCP port file | `deeplink/ipc.rs`. |
| Auto-update | ✅ AppImage replace, `.deb`/`.tar.gz` download | 🟡 | Windows downloads the `.exe` and opens its folder; no in-place replace. |
| Local build watch (`REV`, dev only) | ✅ inotify | ❌ | `local_update.rs` only watches on Linux. Not needed for contributors. |
| Spell check dictionaries | ✅ system hunspell | 🟡 | Only the dictionaries downloaded by Phoenix; no system lookup on Windows. |
| Memory trim, mmap of assets | ✅ glibc | n/a | Linux-only optimisations, no-ops elsewhere. |
| Automation MCP (`phoenix-mcp`) | ✅ Unix socket | ❌ | `automation.rs` is compiled out off Unix. Agents and the parity tooling need Linux. |
| Hardware acceleration probe | ✅ Vulkan ICD / EGL scan | n/a | GPUI uses DirectX 11 on Windows. |
| Super properties (`os`, `os_version`) | ✅ | 🟡 | `phoenix-api/src/props.rs` presents the host system (User-Agent, `sec-ch-ua-platform`, super properties). Values come from the official packages and bundle (`parity/network.md`); never compared with an official Windows or macOS client on the wire. |

## Known Windows problems already fixed

- Window buttons missing (issue #14, PR #17): the client draws its own buttons on Windows.
- Stack overflow when opening settings in debug builds (issue #44, PR #49): `build.rs` links `discord-phoenix` with `/STACK:33554432` on MSVC.
- Build broken by a GPUI change to `FontRun` (issue #55, PR #56). GPUI is a pinned git revision, so check Windows when bumping the GPUI `rev`.
- Mixed path separators in the NVIDIA driver test (issue #57, PR #58). Compare `Path` values in tests, never strings with `/`.

## Building on Windows

Requirements:

- Windows 10 21H2 or later, x86_64.
- Rust stable through `rustup`, with the MSVC toolchain (`x86_64-pc-windows-msvc`). The GNU target is not supported for release builds.
- Visual Studio 2022 Build Tools with the "Desktop development with C++" workload (MSVC linker and Windows SDK).
- Git. Long paths help: `git config --global core.longpaths true`.
- Optional, for parity assets: the official Discord client installed and opened once, so `%LOCALAPPDATA%\Discord` and `%APPDATA%\discord\Cache` exist. Phoenix reads fonts, icons and sounds from there at runtime and never ships them.

```powershell
git clone https://github.com/RoxasYTB/project-phoenix
cd project-phoenix
cargo build -p phoenix-app --bin discord-phoenix
.\target\debug\discord-phoenix.exe
```

Release build, same command as the release workflow:

```powershell
cargo build --release --locked -p phoenix-app --bin discord-phoenix --target x86_64-pc-windows-msvc
```

Debug builds open a console window; release builds use the Windows subsystem (`main.rs`). Logs: set `RUST_LOG` (for example `$env:RUST_LOG="debug"`) before launching.

## Testing on Windows

- Demo data, no account needed: `$env:PHOENIX_MOCK=1; .\target\debug\discord-phoenix.exe`.
- Isolated profile, so a test run never touches your real config: `$env:PHOENIX_DATA_DIR="$env:TEMP\phoenix-test"`.
- Unit tests: `cargo test -p phoenix-api` and `cargo test -p phoenix-app`. Tests run in a sandbox under `%TEMP%` and never read your Discord install. A few tests are Linux-only (`cfg(target_os = "linux")`).
- Before opening a PR, run `cargo clippy --workspace --all-targets -- -D warnings` on Windows. The main developers cannot build Windows locally, so a Windows-only warning or compile error will otherwise only show up in the release workflow.
- Things worth checking by hand on every Windows PR: drag the window by the title bar, double-click it to maximize, hover the maximize button (Snap Layouts), resize from every edge, close and reopen (window position restored), code blocks render in Consolas, `discord://` links open Phoenix, push to talk with the window unfocused.

## Linux-only code to keep in mind

When adding a feature, put platform code behind `cfg(target_os = "linux")` / `cfg(windows)` and give the other platforms a no-op or a fallback, as the modules above do. Avoid:

- `std::os::unix` without `#[cfg(unix)]`, and `libc` outside `cfg(target_os = "linux")` (it is a Linux-only dependency of `phoenix-app`).
- Hardcoded `/usr/share`, `/proc`, `~/.config` paths. Use `crate::paths` (`config_dir`, `cache_dir`, `home`, `env_dir`), which also keeps tests sandboxed.
- Shelling out to `fc-match`, `xdg-open`, `dbus-send` and other Linux tools without a Windows alternative.

## macOS

Status: never built or run on macOS by the maintainers. Everything below comes from a static read of `crates/`.

### What is handled
- Shortcuts: app bindings declared with `ctrl` (`app.rs`, `shortcuts.rs`) go through `shortcuts::platform_keys` (leaked once at bind time on macOS), which turns them into `cmd` on macOS. `ctrl-tab` / `ctrl-shift-tab` stay on Control, like other macOS apps. Quit is `cmd-q`.
- Shortcut labels: the shortcuts modal, boot tips and key caps show `⌘` and `⌥` on macOS. The text area context menu shows `⌘X`, `⌘C`, `⌘V`.
- Composer passthrough (`shortcuts/message.rs`) treats Cmd like Ctrl on macOS.
- Fonts: gg sans is loaded from the local Discord cache; fallback uses the native CoreText cascade (`fonts/fallback.rs`, no fontconfig).
- Keyring: the `keyring` crate is built with `apple-native` (Keychain).
- Local Discord client cache (parity reference, icons, fonts, splash): `~/Library/Application Support/discord{,canary,ptb}` and `/Applications/Discord.app/Contents/Resources` are searched.
- Window: `appears_transparent` title bar, so GPUI draws the native traffic lights and Phoenix draws its own bar under them.
- Updater: has a macOS asset branch (`updater.rs`).

### Missing or unverified
- Title bar layout: the official macOS client leaves room for the traffic lights on the left (about 72 px) and the whole top bar is a drag region. `ui/title_bar.rs` only sets drag areas and custom min/max/close buttons for Windows; on macOS the custom window buttons may still render next to the traffic lights and the left inset is not reserved. Needs a real Mac to measure.
- App menu bar: added 2026-11-30, untested. `app_menu.rs` sets a "Discord Phoenix" menu (Settings, Hide `⌘H`, Hide Others `⌥⌘H`, Show All, Quit), an Edit menu wired to the OS Undo/Redo/Cut/Copy/Paste/Select All actions and the text input actions, and a Window menu. The menu is built on every platform (so Linux builds type-check it) and only installed on macOS. Labels are English, not translated yet.
- Tray / dock: `tray.rs` is Linux only (StatusNotifier). No menu bar icon, no dock badge for unread mentions. The badge needs `NSApp.dockTile.badgeLabel` through `objc2-app-kit`, fed by the same count as the Linux launcher entry.
- Notifications: off Linux, `notifications.rs` shows them through `notify-rust` (`mac-notification-sys`, the legacy `NSUserNotification` path): title and body, no click to open, no clear when read. `UNUserNotificationCenter` would add both but requires a signed `.app` bundle.
- Idle detection: added 2026-11-30, untested. `phoenix-base/src/idle.rs` polls `CGEventSourceSecondsSinceLastEventType` (CoreGraphics) every 5 s. Screen lock is not tracked.
- Deep links: macOS has no runtime registration. The `.app` bundle must declare the scheme in `Info.plist` (`CFBundleURLTypes` with `CFBundleURLSchemes = [discord]`), and the URL then arrives through `cx.on_open_urls`, which `deeplink.rs` does not listen to yet. Both wait for packaging.
- The local self-update (`local_update.rs`) is Linux only.
- Voice: audio goes through cpal (CoreAudio should work). Screen capture and camera (`phoenix-voice/src/media/*`, `streamer.rs`) are Linux backends (PipeWire / V4L2); macOS needs ScreenCaptureKit / AVFoundation, plus camera, microphone and screen recording permissions in `Info.plist`.
- Config and cache dirs: since 2026-11-30, `~/Library/Application Support/discord-phoenix` and `~/Library/Caches/discord-phoenix` (`phoenix-api/src/paths.rs`). `XDG_CONFIG_HOME` / `XDG_CACHE_HOME` still win when set. An existing `~/.config/discord-phoenix` or `~/.cache/discord-phoenix` is moved once to the new place (`migrate_dir`, unit tested), never over an existing folder. Untested on a Mac.
- Packaging: no `.app` bundle, signing or notarization. Auto-update to a new `.app` is not wired.
- `main.rs` allocator tuning is glibc only (no effect on macOS).
- Global voice keybinds (`keybinds.rs`) use Windows and Linux portal backends only.
