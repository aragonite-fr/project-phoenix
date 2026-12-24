# Network identity

Measured on 2026-11-29 against the official Linux desktop client (stable 1.0.171, Electron 44.11.4, Chrome 152.0.7977.169) by passive CDP observation (`Network.requestWillBeSent` on requests the client already made) and by reading its bundles. No token, launch id or other personal value is recorded here, only field names and how they are produced.

## REST

- Base URL: `https://discord.com/api/v9` (`GLOBAL_ENV.API_VERSION` is 9). Phoenix used v10 before.
- Header order seen by CDP for a GET: `sec-ch-ua-platform`, `Authorization`, `Referer`, `X-Debug-Options`, `Accept-Language`, `sec-ch-ua`, `sec-ch-ua-mobile`, `X-Discord-Timezone`, `X-Super-Properties`, `X-Discord-Locale`, `User-Agent`; POST adds `Content-Type`, PUT on some routes adds `X-Context-Properties`. Chromium then adds `accept: */*`, `origin` on non-GET, `priority: u=1, i`, `sec-fetch-dest: empty`, `sec-fetch-mode: cors`, `sec-fetch-site: same-origin`, and the cookie header. Everything goes over HTTP/2, so names are lowercase on the wire.
- `sec-ch-ua`: `"Not?A_Brand";v="24", "Chromium";v="<chrome major>"`; `sec-ch-ua-platform`: `"Linux"` (see below for other systems); `sec-ch-ua-mobile`: `?0`.
- `User-Agent`: `Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) discord/<client_version> Chrome/<chrome> Electron/<electron> Safari/537.36`.
- `X-Debug-Options: bugReporterEnabled`, `X-Discord-Locale: <app locale>`, `X-Discord-Timezone: <IANA zone>`.
- `Accept-Language`: Chromium's list, e.g. `fr,fr-FR;q=0.9,fr-FR;q=0.8`. Phoenix sends `fr,fr-FR;q=0.9`; the duplicated tail comes from Chromium's accept-languages pref and is not reproduced.
- `Referer`: the current route (`https://discord.com/channels/...`). Phoenix sends `https://discord.com/channels/@me`.
- Cookies: `__dcfduid`, `__sdcfduid`, `_cfuvid` (Set-Cookie from API responses), plus `cf_clearance`, `__stripe_mid`, `dbind` from page loads and Stripe, and `locale=<locale>; path=/` set in JS (`web.b63d846b329d6470.js`, module `855522`). Phoenix persists expiry-bearing cookies (`__dcfduid`, `__sdcfduid`, etc.) in `config_dir/network/cookies.json` (mode `0600`), sets the session `locale` cookie on startup and locale updates, and awaits `GET /experiments?with_guild_experiments=true` before `GET /users/@me` whenever `__dcfduid`/`__sdcfduid` are absent or expired so early requests never race on an empty jar.

## X-Super-Properties

Base64 JSON, key order:

`os, browser, release_channel, client_version, os_version, os_version_is_release, os_arch, app_arch, system_locale, has_client_mods, client_launch_id, browser_user_agent, browser_version, window_manager, distro, runtime_environment, display_server, client_build_number, native_build_number, client_event_source, launch_signature, client_heartbeat_session_id, client_app_state`

- `client_launch_id`: UUID v4 per launch.
- `launch_signature`: produced by libdiscore WASM `generateLaunchSignature`. Observed values are UUID v4 with 12 fixed bits cleared (bits 119, 108, 100, 91, 84, 75, 61, 55, 48, 38, 24, 11 of the 128-bit value). Phoenix draws a v4 UUID per launch and clears the same mask (`props::launch_signature`).
- `client_heartbeat_session_id`: UUID v4, rotated by the client's heartbeat session logic.
- `client_build_number`: the web build (`parseInt("<n>")` in the bundle, 681709 at measurement time); Phoenix reads it from the client's HTTP cache (`build_info`), with a fallback constant.
- `native_build_number`: `DiscordNative.app.getBuildNumber()`, read by Phoenix from `installer.db`.
- `window_manager`, `distro`, `runtime_environment`, `display_server`: crashReporter metadata (`XDG_CURRENT_DESKTOP,GDMSESSION`, os-release `PRETTY_NAME`, native/flatpak/snap, `XDG_SESSION_TYPE`).
- `client_event_source`: `null` outside the overlay. `client_app_state`: `focused` / `unfocused`.

### Windows and macOS

Not observed on the wire. Read on 2026-12-24 from public files, nothing executed: the update manifests `https://updates.discord.com/distributions/app/manifests/latest?channel=stable&platform=<win|osx>&arch=x64`, the host and `discord_desktop_core` packages they list, and the web bundle `web.c1abb343fd4e9e5d.js`.

| Value | Windows | macOS | Source |
|---|---|---|---|
| `os` | `Windows` | `Mac OS X` | web bundle, `switch` on `process.platform` |
| `client_version` | `1.0.9275` | `0.0.429` | manifest and `resources/build_info.json` |
| Electron / Chrome | `44.13.2` / `152.0.7977.169` | same | strings of `Discord.exe` and of `Electron Framework` |
| User-Agent platform | `Windows NT 10.0; Win64; x64` | `Macintosh; Intel Mac OS X 10_15_7` | same binaries |
| `os_version` | `10.0.<build>` (`RtlGetVersion`) | product version, three parts | `discord_desktop_core`: `process.getSystemVersion()` |
| `os_sdk_version` | `<build>` | Darwin major | web bundle, from `os.release()` |
| `os_build_revision` | registry `UBR` | not sent | web bundle and `getWindowsBuildRevision()` |
| `sec-ch-ua-platform` | `"Windows"` | `"macOS"` | Chromium client hint values, not observed |

`window_manager`, `distro`, `runtime_environment` and `display_server` are Linux only. `native_build_number` is sent only when `installer.db` of an installed client gives it: the manifest requested above does not carry it. `install_source` is not sent. `client_build_number` is the web build, shared by all systems.

### Fallback constants

Read on 2026-12-24 from public files, nothing executed. An installed client or its cache overrides them.

| Constant | Value | Source |
|---|---|---|
| Web build (all systems) | `700817` | `build_number` in `web.c1abb343fd4e9e5d.js` from `https://discord.com/app` |
| Linux client | `1.0.177` | `https://updates.discord.com/distributions/app/manifests/latest?channel=stable&platform=linux&arch=x64` and `resources/build_info.json` of the package |
| Linux Electron | `44.13.3` | strings of the `Discord` binary of that package |
| Linux Chrome | `152.0.7977.169` (unchanged) | same binary |

## Gateway

- URL built by the inline fast-connect script: `GATEWAY_ENDPOINT + "/?encoding=" + (desktop ? "etf" : "json") + "&v=" + API_VERSION`, then `&compress=zstd-stream` on desktop (zlib-stream in browsers). Phoenix now uses v=9; it still uses `encoding=json&compress=zlib-stream` (the browser combination). ETF and zstd need a decoder and are not done.
- IDENTIFY: `{token, capabilities: 1767421, properties: {...super properties, is_fast_connect: true, installation_id?}, client_state: {guild_versions: {}}}`. Phoenix sends the same capabilities and client_state, `is_fast_connect: false` plus `gateway_connect_reasons` (as the non fast-connect path does), `presence`, `compress: false`.

## Science

Source: `web.b63d846b329d6470.js` (module `613412` `AnalyticsTrackingStore`, module `187207` `ClientUuid`, `SessionHeartbeatScheduler` at offset `4587500`).

- `POST /api/v9/science` with `{token: <analytics_token from READY>, events: [{type, properties}]}`.
- Each event carries `client_track_timestamp`, `client_heartbeat_session_id`, `event_sequence_number` (monotonic from 1), `client_uuid` (24-byte LE base64: `user_id: u64`, `random_prefix: u32`, `creation_time_ms: u64`, `seq: u32`), and `client_send_timestamp` stamped at flush time.
- Events are queued and flushed in batches after a `1500 ms` drain timeout (queue cap `10_000`); the first `/science` POST in a session includes `x-science-test: <uuid v4>`.
- `SessionHeartbeatScheduler` emits `client_heartbeat` every 15 min with `client_heartbeat_initialization_timestamp`, `client_heartbeat_version: 31`, `is_idle`, `idle_duration_ms`, `is_afk`, `is_system_suspended`, `is_system_locked`.
- ✅ Phoenix deserializes `analytics_token` and `consents` from `READY`, syncs `usage_statistics` from `READY.consents`, `GET /users/@me/consent`, and consent toggles, and wires `phoenix_discord::science::ScienceSession` (1500 ms batching, `ClientUuid`, `event_sequence_number`, `x-science-test`, 15 min `client_heartbeat`, `channel_opened`, throttled `guild_viewed` and `ack_messages`).
- Gated by `science::permitted(released, usage_statistics, agent)`: released only in `phoenix-app` for non-mock, non-agent sessions, off when `usage_statistics` is disabled, and always off when `PHX_AGENT` / `PHX_AUTOMATION` is active.

## Message requests and nonces (08/12)

Source: `web.b63d846b329d6470.js` (modules `195880`, `363270`, `381941`, `handleSend` at `4078158`, `sendGreetMessage` at `2706287`, `sendPoll` at `2706791`), `ceb73656db6e6af4.js` (`32237`), `0c62fcff99686819.js` (`968`–`1501`).

- ✅ Nonces: `fromTimestampWithSequence(Date.now(), seq)` resets `seq` to `0` on a new millisecond and increments `0..=4095` within the same millisecond (`((ms - DISCORD_EPOCH_MS) << 22) | seq`); `enforce_nonce` is never sent. Phoenix `Snowflake::next_nonce()` matches this across `send_message`, `forward_message` (fixed missing `DISCORD_EPOCH_MS` subtraction), `poll_body`, `commands`, and `make_nonce`.
- ✅ `X-Context-Properties`: `handleSend` strips `analyticsLocation` from the JSON body and sends `x-context-properties: base64({"location": ...})` (`"chat_input"` for chat messages, `"voice_message"` for voice messages, `"forwarding"` for forwards and forward comments, `"poll_creation"` for polls, `"greet"` / `"send_wave"` for greets). Phoenix now sends the matching `x-context-properties` header and preserves client JSON key order (`mobile_network_type, content, nonce, tts, message_reference?, allowed_mentions?, flags, ...`) through `send_queue` on text, uploads, forwards, and polls.

## Send pacing

The client relies on server buckets. Phoenix keeps its bucket limiter (`X-RateLimit-*`, `retry_after`, global 429) and adds `SendPacer` in front of message, reaction and thread creation routes, so a burst can never leave Phoenix:

| kind | session | min gap | window | max per window | max per channel |
|---|---|---|---|---|---|
| message | user | 300 ms | 10 s | 10 | 5 |
| message | agent (`PHX_AGENT`) | 5 s | 60 s | 6 | 6 |
| reaction | user | 250 ms | 10 s | 20 | 20 |
| reaction | agent | 2 s | 60 s | 10 | 10 |
| thread | user | 1 s | 60 s | 5 | 5 |
| thread | agent | 10 s | 60 s | 2 | 2 |

Requests wait in order instead of failing.

## Read acks and cross-client read state (29/11)
Source: `ReadStateStore` in the cached web bundle (`web.b63d846b329d6470.js`).
- ✅ `ack()` keeps one outgoing ack per channel, fired after 3000 ms, or at once when the channel has mentions (`o||a?0:3e3`). Phoenix: `ACK_DEBOUNCE` 3000 ms, `ack_delay(mentioned)` 0 ms, one pending ack per channel; opening a channel goes through the same timer instead of an immediate POST.
- ✅ `_ack` posts `{token, last_viewed, flags}` and stores `body.token` from the response for the next ack. Phoenix sends `{token}` and cycles the token the same way (`last_viewed`/`flags` not sent yet ❌).
- ✅ `MESSAGE_ACK` from another client: non-manual acks clear the channel; `manual: true` calls `rebuildChannelState(messageId, true, mention_count)` and drops the pending local ack. Phoenix sets `last_read = message_id`, `mentions = mention_count`, re-emits the channel and guild unread state, and the pending ack sees an older `last_read` and stays quiet.
- ✅ Channel `last_message_id` updates for lazy guilds arrive as `PASSIVE_UPDATE_V2.updated_channels` (the bundle has no `CHANNEL_UNREAD_UPDATE` handler any more); Phoenix maps them to `ChannelUnreads`.

## Read states, mention removal and CDN link refresh (30/11)

Source: client bundle `web.55063002a61599e3.js` (modules 567035, 679164, read-state store) and `e79003ed31999f0b.js` (channel and mentions views).

| Action | Client behaviour | Phoenix |
| --- | --- | --- |
| `BULK_ACK` `/read-states/ack-bulk` | "Mark as read" on a server: selectable + voice channels + active joined threads, kept only when unread or mentioned (forums always, with a snowflake from now). Body `{"read_states":[{"channel_id","message_id","read_state_type":0}]}`, 100 per call, 1 s between calls, queue dropped on the first error. Each guild also adds its `GUILD_EVENT` read state (type 1, latest active event id) when unread. "Mark folder as read" passes every folder guild to the same call (`225cc9ca3d5899d3.js`, `mark-folder-read`). | done, one queue for a whole folder, event read state included; onboarding (type 4) not sent, Phoenix has no onboarding badge |
| `RECENT_MENTION_DELETE` dispatch | `{message_id}` removes the entry from the recent mentions store; `MESSAGE_DELETE` does too. | done |
| Expired CDN links | `ex` (hex seconds) is expired when `<= now + 1 h`. Channel, mentions and pins views refetch their messages when one attachment `url` or embed `image`/`images`/`video` is expired. `/attachments/refresh-urls` `{"attachment_urls":[url]}` returns `refreshed_urls[0].refreshed`; module 679164 `AN()` is only called when an attachment link (CDN `/attachments/` or `/ephemeral-attachments/` in message text) is clicked and its `ex` is missing or within 1 h. | done: the click refreshes then opens |
| `PINS_ACK` | POST with no body when `lastPinTimestamp != ackPinTimestamp`, on pins popout mount. | done |
| `CHANNEL_ACK` | Client-internal action; the REST route is only used as `DELETE /channels/{}/messages/ack` `{"version":2,"read_state_type"}` to drop old read states. | not needed |
| `USER_NON_CHANNEL_ACK`, `GUILD_FEATURE_ACK` | Dispatch `{ack_type, entity_id}` (+ `resource_id` for guild features) moves the ack of read-state types 1, 3, 4 (guild) and 2, 5 (user). REST `POST /guilds/{g}/ack/{type}/{id}` and `/users/@me/{type}/{id}/ack`, body `{}`. | type 1 (guild events) done: READY `last_acked_id`, `GUILD_SCHEDULED_EVENT_CREATE/UPDATE/DELETE` move the latest active event (own events acked at once), the guild dot lights while it is newer than the ack, `GUILD_FEATURE_ACK` clears it. Types 2, 3, 4, 5 have no desktop badge in Phoenix or the client (message request badge = request count) |
| Notification centre "For you" | Desktop inbox popout forces `FOR_YOU` and `GAME_INVITES` back to `UNREADS` on every render (`web.4d3b6015e03beace.js`, `InboxPopoutRenderer` wrapper), so the desktop client has no "For you" tab. | not shown, same as the client |
