<p align="center">
  <img src="packaging/icons/discord-phoenix.png" width="128" height="128" alt="Discord Phoenix icon">
</p>

<h1 align="center">Discord Phoenix</h1>

<p align="center">
  A native Discord desktop client written in Rust and rendered on the GPU with <a href="https://gpui.rs">GPUI</a>.<br>
  No Electron, no Chromium, no JavaScript runtime.
</p>

<p align="center">

  <a href="https://github.com/RoxasYTB/project-phoenix/releases"><img src="https://img.shields.io/github/v/release/RoxasYTB/project-phoenix?include_prereleases&label=release" alt="Latest release"></a>
  <img src="https://img.shields.io/badge/license-Apache--2.0%20OR%20MIT-blue" alt="License: Apache-2.0 OR MIT">
  <img src="https://img.shields.io/badge/status-beta-orange" alt="Status: beta">
  <a href="https://discord.gg/uF3wtckHkN"><img src="https://img.shields.io/badge/Discord-join%20the%20community-5865F2?logo=discord&logoColor=white" alt="Join the community on Discord"></a>
</p>

<p align="center"><b><a href="https://discord.gg/uF3wtckHkN">Join the community on Discord</a></b></p>

> [!WARNING]
> **Discord Phoenix is not affiliated with, endorsed by, or sponsored by Discord Inc.**
> "Discord" and the Discord logo are trademarks of Discord Inc. This is an independent, unofficial project.
> Third-party clients are not permitted by Discord's Terms of Service, and using one can lead to your
> account being limited or terminated. You use this software at your own risk.

<p align="center">
  <img src="https://raw.githubusercontent.com/RoxasYTB/project-phoenix/5e5783e58105d01f83ec9ff6db2c68bc6d8f5c47/pr-48/narrow-after.png" alt="Discord Phoenix demo showing a text channel and member list in a narrow window" width="900">
</p>

## Why

The official desktop client is a web application shipped inside Electron. Discord Phoenix reimplements it
as a native application with the goals of:

- **Looking and behaving like the official client**, so there is nothing new to learn.
- **Using far less memory and CPU**, by rendering with the GPU and keeping only what is on screen alive.
- **Reliable audio/video.** Camera and screen share can run at the same time. The client never sends
  H.265/HEVC and only negotiates encodings that decode correctly on Windows, Linux, macOS, iOS and Android
  peers (AV1, H.264 4:2:0 8-bit, VP8), falling back to another codec instead of crashing when an encoder fails.

## Status

Public beta. Prebuilt previews are on the [releases page](https://github.com/RoxasYTB/project-phoenix/releases). The code has been split into feature crates; the split changes nothing visible. Screens were compared side by side with the official 2026 client
(same size, same zoom, same account) and measured values come from the client's own CSS. Since December 2026 the focus is on stability,
missing features and performance rather than pixel-level differences. The parity
tables in [`docs/parity/`](docs/parity) track about 1,950 checked items.

<p align="center">
  <a href="docs/PROGRESS.md"><img src="https://img.shields.io/badge/weighted%20real%20score-76%25-2ea043" alt="Weighted real score: 76%"></a>
</p>

<p align="center">
  <a href="docs/PROGRESS.md">
    <picture>
      <source media="(prefers-color-scheme: light)" srcset="docs/progress/treemap-light.svg">
      <img src="docs/progress/treemap.svg" alt="Progress map: one square per feature and per parity row, green when verified in the real client" width="900">
    </picture>
  </a>
</p>

Each square is one feature of [`docs/PROGRESS.md`](docs/PROGRESS.md) (weighted by importance) or one row of a
parity table. Dark green means verified in the real client, pale green coded but not verified, orange partial,
red broken, grey missing.

| Area | State | Notes |
|---|---|---|
| Login | Works | Email and password, TOTP, SMS and backup codes, QR code login, token. The token stays in the system keyring. |
| Gateway and start-up | Works | Compression, resume, reconnect. The last session is cached on disk, so the UI is on screen in 0.1 to 0.4 s after launch. |
| Servers, channels, folders | Works | Rail with folders and badges, Favorites, categories, Browse Channels, Server Guide, onboarding and join gates. |
| Messages | Works | Markdown, Twemoji, animated emoji and stickers, embeds, image mosaics, polls, components, forwarded messages, system messages. |
| Composer | Mostly works | Rich editor with live markdown, slash commands, autocomplete, uploads, voice messages, polls, scheduled messages. |
| Threads and forums | Works | Thread browser, private threads, forum list and gallery views, tags, guidelines. |
| DMs, group DMs, calls | Mostly works | Friends, message requests, group DMs, ringing and incoming calls, call view above the DM. |
| Voice, video, screen share | Partial | Real voice, push-to-talk, noise suppression, soundboard, camera and Go Live sending, stream viewing. DAVE end-to-end encryption was active in a real call. |
| Members and profiles | Works | Role groups, Activity section, nameplates, server tags, profile popout and full profile with themes, effects and widgets. |
| Inbox, search, pins | Works | Unreads, Mentions, Saved, Reminders and Scheduled; search with filters, sort and pagination. |
| User settings | Mostly works | The 2026 settings modal with search, synced through Discord's settings protocol. Account changes are off by default (see Known gaps). |
| Server and channel settings | Mostly works | The 2026 layout: roles, members, invites, AutoMod, audit log, bans, onboarding, channel permissions and webhooks. |
| Moderation | Mostly works | Mod View, timeout, kick and ban, report flows, View Server As Role. |
| Discover, Quests, Shop, Nitro | Partial | Real data is shown; nothing can be bought. |
| Notifications | Works | Desktop notifications with the client's rules, taskbar badge, tray icon, sound effects. |
| Themes, zoom, languages | Works | Light, Ash, Dark, Onyx, high contrast, density, font size, page zoom, English and French plus the client's own translations. Arabic since 0.1.0-beta.3.2, with right-to-left text. |
| Platforms | Mostly works | Linux (AppImage, `.deb`, tarball), Windows and macOS builds, built-in updater. Linux is the most tested. |

## Features

**Servers and navigation**
- Server rail with folders, unread and mention badges, voice badge and drag reordering.
- Channel list with categories, mute dimming, private channel locks and threads under their channel.
- Resizable channel list and the client's narrow-window breakpoints.
- Quick switcher (Ctrl+K), the client's keyboard shortcuts and the shortcuts modal.
- Add Server with templates, invite dialogs, Server Guide, onboarding, rules screening and verification gates.
- Server events and the three-step create event wizard.

**Messages and composer**
- Discord markdown: headings, lists, quotes, subtext, masked links, spoilers, timestamps, highlighted code blocks.
- Animated GIFs, WebP, Lottie stickers, avatar decorations, image mosaics with the client's geometry.
- Embeds, components v2, bot buttons and selects, polls with live results, invite cards.
- Replies, forwards, reactions, reminders, Mark As Unread and full context menus.
- Rich editor that styles markdown while you type, also used to edit messages.
- Slash commands, mention, channel, emoji and sticker autocomplete.
- Uploads by picker, drag and drop or paste, with ALT text and spoiler options.
- Emoji, GIF and sticker pickers; voice messages; scheduled messages and scheduled polls.
- Announcement post composer and the Follow modal.

**Threads and forums**
- Threads popout, All Active Threads, private threads, archive, lock and timed mutes.
- Forums in list or gallery view, with tags, sort, guidelines and the post reactions bar.

**DMs and calls**
- Friends page, message requests, group DMs with face piles, friend nicknames as DM names.
- Ringing, incoming call popup, call view above the DM and call system messages.

**Voice and video**
- Voice channels with real audio, ping and connection stats, privacy codes.
- Push-to-talk, noise suppression, input profiles, per-user volume.
- Call view with tiles, spotlight, side chat, picture-in-picture and a popout window.
- Camera and Go Live (screen or window) with AV1, H.264 or VP8. H.265 is never sent.
- Quality changes without restarting the stream; soundboard and emoji effects.

**Members and profiles**
- Member list with role groups, Activity section, nameplates, role icons and server tags.
- Profile popout and full profile: Nitro themes, effects, frames, widgets, game collection, mutuals, notes.
- Status bubble toolbar and the client's friend buttons.
- Profile editor, custom status, server and friend nicknames.

**Search, inbox and moderation**
- Server and DM search with filters, sort, pagination and highlighted hits.
- Inbox with Unreads, Mentions, Saved, Reminders and Scheduled.
- Mod View, AutoMod rules, audit log, bans, report flows.

**Settings and desktop**
- The 2026 settings modal with page search, synced with your other clients.
- Appearance, accessibility, notifications, voice and video, language, Streamer Mode, keybinds.
- Arabic (العربية) since 0.1.0-beta.3.2. The official client does not ship it, so Phoenix has its own translation. Text is right-aligned and mixed Arabic/Latin lines are reordered with the Unicode bidi rules. The layout itself is not mirrored yet: the server list stays on the left.
- Server and channel settings on the 2026 layout.
- Discover, Quests, Shop, Nitro and Server Boost pages with real data.
- Desktop notifications, taskbar badge, tray icon, sound effects, Lottie hover animations.
- Icons, fonts and sounds are loaded from your local Discord install, never shipped.

**Known gaps**
- Receiving other people's camera and streams has not been checked with a second account yet.
- Activities open in a separate window run by the `phoenix-activity` helper (tried on Linux with one activity). The releases do not ship it yet: without it, activities open in the browser.
- Account changes (email, phone, password, username, 2FA), moderation, server management and purchases are off by default.
  They only go through when "Allow protected actions" is turned on in Settings > Developer.

## Screenshots

> [!WARNING]
> <strong><ins>WORK IN PROGRESS. THESE SCREENSHOTS SHOW A DEVELOPMENT PREVIEW.</ins></strong>

Discord Phoenix rendered these views with demo data. The images were published on 2026-11-28 and come from an older development build.
The media commits record the publication date. The exact capture date and build revision were not recorded.

<p align="center">
  <img src="https://raw.githubusercontent.com/RoxasYTB/project-phoenix/5e5783e58105d01f83ec9ff6db2c68bc6d8f5c47/pr-48/narrow-after.png" alt="Demo text channel with replies and a member list in a narrow window" width="900"><br>
  <sub>Text channel and member list in a narrow window</sub>
</p>

<p align="center">
  <img src="https://raw.githubusercontent.com/RoxasYTB/project-phoenix/5e5783e58105d01f83ec9ff6db2c68bc6d8f5c47/pr-46/games-after.png" alt="Registered Games settings in the Phoenix demo" width="900"><br>
  <sub>Registered Games settings</sub>
</p>

## Benchmarks

Measured on 2026-11-25 against the official client 1.0.171 on the same machine
(i7-6700K, GTX 1050 Ti, Wayland). Every process of each app is summed from `/proc`.
Full method and caveats: [docs/perf.md](docs/perf.md) and [docs/BENCHMARKS.md](docs/BENCHMARKS.md).

| | Official Discord 1.0.171 | Phoenix, real account (dev build) | Phoenix, release build (mock data) |
|---|---|---|---|
| Memory (PSS) | 880 to 963 MiB | **342 MiB** | **202 MiB** |
| Memory (RSS) | 1,427 to 1,504 MiB | 423 MiB | 287 MiB |
| Processes | 9 + crash handler | 1 | 1 |
| Threads | 138 | 18 | 23 |
| CPU at rest | 8 to 11 % of one core | 4.1 % | **0.45 %** |
| Wakeups per second | 243 to 303 | 186 | 127 |
| On disk | 560 MB install + 708 MB profile | | **55.9 MB** binary |

PSS counts shared pages once, so it is the fair number for memory: Phoenix uses 2.6 to 2.8 times
less than Discord on a real account, and 4.4 to 4.8 times less in the release build.
The CPU columns are not like for like (the real-account run is an unoptimized dev build).

| Start-up | |
|---|---|
| Session on screen after launch (resume from disk) | about 0.12 s after connecting |
| Cold start, live READY then first channel | 1.27 s, then 0.37 s |
| Cached channel switch | 8 to 15 ms from memory, about 0.1 s from disk |

Reproduce with `scripts/bench/run.sh`.

## Installing

Prebuilt beta builds for Linux (AppImage, `.deb`, tarball), Windows and macOS are attached to
[releases](https://github.com/RoxasYTB/project-phoenix/releases). macOS builds are not notarized:
right-click the app and choose **Open** the first time.

## Building from source

Requires a recent stable Rust toolchain (`rustup`).

```sh
git clone https://github.com/RoxasYTB/project-phoenix
cd project-phoenix
cargo run -p phoenix-app --release
```

**Linux** also needs these development packages (Debian/Ubuntu names):

```sh
sudo apt install pkg-config libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev \
  libvulkan-dev libxcb1-dev libfontconfig-dev libssl-dev libasound2-dev
```

**macOS** needs the Xcode command line tools. **Windows** needs the MSVC build tools.

### Fast dev loop

A release build is slow. For day to day work, `scripts/dev-run.sh` builds only the binary (or one example with `--example NAME`) with the `dev-fast` profile, and uses Cranelift when the nightly component is installed:

```sh
rustup toolchain install nightly --profile minimal -c rustc-codegen-cranelift-preview
scripts/dev-run.sh          # build and run
scripts/dev-run.sh --hot    # theme and size changes without a rebuild
```

Keep the target directory on a fast local filesystem, and edit code in the smallest crate that owns it: an edit in a feature crate rebuilds much faster than one in phoenix-app. Measurements and the other levers are in [docs/DEV_LOOP.md](docs/DEV_LOOP.md).

## Project layout

The code is a Cargo workspace of 39 crates under [`crates/`](crates), each with its own README. From the bottom up:

- Discord protocol: [`phoenix-api`](crates/phoenix-api) (REST, gateway, models) and [`phoenix-voice`](crates/phoenix-voice) (voice and video transport, DAVE). Neither knows about the UI.
- Foundations: `phoenix-base`, `phoenix-i18n`, `phoenix-model`, `phoenix-theme`, `phoenix-text`, `phoenix-media`.
- Contracts: [`phoenix-backend`](crates/phoenix-backend) (the `Backend` trait and `AppEvent`) and [`phoenix-host`](crates/phoenix-host) (the `AppHost` trait that UI crates use instead of the app type).
- Backends: [`phoenix-discord`](crates/phoenix-discord) talks to Discord, [`phoenix-mock`](crates/phoenix-mock) serves the demo data.
- UI: [`phoenix-ui-kit`](crates/phoenix-ui-kit) for primitives, then one crate per area (`phoenix-chat-ui`, `phoenix-settings-ui`, `phoenix-voice-ui`, `phoenix-nav-ui` and so on). Each area declares its own host trait, such as `RailHost` or `BotHost`.
- [`phoenix-app`](crates/phoenix-app): the binary. It owns the app state, implements the host traits and wires everything together.

### Modularization

Until late November 2026 almost everything lived in `phoenix-app`: 246.6k lines of Rust. The UI was then split by area into its own crates, and `phoenix-app` is now about 26k lines. What is left there is the app state, event handling, the render root and the impls that connect the crates.

The split relies on two patterns:

- Host traits per area. A UI crate never sees `PhoenixApp`. It declares the trait it needs, such as `RailHost`, `ComposerHost` or `VoicePanelHost`, usually on top of `AppHost`, and is generic over it. `phoenix-app` implements each trait once.
- Slices. The app state is grouped into slices (selection, voice, view, lists, compose, side). UI crates read them through the `Slices` and `UiSlices` traits instead of one host method per field, so most read methods on the host traits have default bodies.

No before and after build times have been measured for the split yet.

- [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md): the layered crate graph, one entry per crate, and how a gateway event reaches the screen.
- [docs/COMPONENTS.md](docs/COMPONENTS.md): how UI components and host traits are written.
- [docs/REFACTOR_PLAN.md](docs/REFACTOR_PLAN.md): what is still being moved out of phoenix-app.
- [docs/README.md](docs/README.md): index of all the documentation.

## Privacy and security

Your token is only ever sent to Discord. The client has no telemetry and no analytics.
See [SECURITY.md](SECURITY.md) for how credentials are handled and how to report a vulnerability.
The local MCP server that lets AI agents drive the client is off by default, see [docs/MCP.md](docs/MCP.md).

## Contributing

Questions, help and news are on the [project Discord server](https://discord.gg/uF3wtckHkN). Bugs are tracked only through GitHub issues.

Found a bug? Read [how to report it](docs/REPORTING_BUGS.md) ([en français](docs/SIGNALER_UN_BUG.md)): version, debug info, logs and screenshots, and what never to post.

Contributions are welcome, from a one-pixel fix to a whole feature. Please read [CONTRIBUTING.md](CONTRIBUTING.md) first, then find the crate that owns the code you want to change in [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md); the parity tables in [docs/parity/](docs/parity/) show what is missing and how each value was measured. In short: everything is
aimed at 1:1 parity with the official client. The real client's CSS, behaviour and assets are the reference.
Binary assets are loaded from your local Discord install and are not shipped in this repository.

### Pull requests and issues need visual proof

Any change you can see needs before and after screenshots of the same view, at the same window size and scale.
Anything that moves (hover, animation, a menu opening, scrolling, video or GIF playback) also needs a before and after GIF.
A PR without them is not reviewed, unless it says it changes nothing visible.

Take them with the demo data, never with your own account, so that no names, messages or servers end up on GitHub:

```sh
# the app on demo data, to try the change by hand
PHOENIX_MOCK=1 PHOENIX_MOCK_AUTOLOGIN=1 cargo run -p phoenix-app

# offscreen render of the same view, on main ("before") and on your branch ("after")
PHX_W=1280 PHX_H=800 PHX_SCALE=1.5 cargo run -p phoenix-app --example screenshot -- after.png
```

For a GIF, add an input script with a `record` step, then convert the frames. See
[CONTRIBUTING.md](CONTRIBUTING.md#screenshots-and-gifs) for the details.

## License

Licensed under either of [Apache License 2.0](LICENSE-APACHE) or [MIT License](LICENSE-MIT), at your option.

Camera backgrounds use the MediaPipe selfie segmentation model by Google, under the
[Apache License 2.0](crates/phoenix-voice/assets/segmentation/LICENSE-APACHE-2.0.txt); see
[its origin](crates/phoenix-voice/assets/segmentation/README.md).
