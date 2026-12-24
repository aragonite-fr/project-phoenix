# Anti-abuse parity: message send

Context: on 2026-11-29 and again on 2026-12-02 the account was restricted ("You violated the Community Guidelines", chat blocked) after about four short messages sent from Phoenix within ten seconds. The same burst from the official client does not trigger anything, so the server can tell the two clients apart. This file lists every difference found between Phoenix and the official desktop client (web build 679055 in the local cache, `web.b63d846b329d6470.js` and `19e87af7ba2ddf6a.js`), ranked by how likely it is to be the cause.

The official references come from the cached JS only. No request was sent and no live CDP capture of a send was made for this audit.

## Ranked differences

| # | Area | Official client | Phoenix before | Status |
|---|------|-----------------|----------------|--------|
| 1 | Body: `enforce_nonce` | Never sent. The string does not appear anywhere in the client JS. It is a bot library field (discord.js, discord.py). | `"enforce_nonce": true` on every message | Fixed: field removed |
| 2 | Body: `mobile_network_type` | Always first key: `{mobile_network_type: NetworkStore.getType(), ...message}` (`MessageQueue.handleSend`). The desktop value is `"unknown"` (`wY_.UNKNOWN`). | Missing | Fixed |
| 3 | Typing before each message | `TYPING_START_LOCAL` throttles `POST /channels/{id}/typing` at 0.8 × 10 s, but `MESSAGE_CREATE` with `optimistic` clears the throttle. Each new message in a burst is therefore preceded by its own typing request. | Throttle kept for 8 s across sends: messages 2 to 4 of a burst went out with no typing request | Fixed: the throttle is reset for the channel on every send |
| 4 | Send concurrency | `MessageQueue` (max 5) drains one request at a time and waits for the response before the next one, with `retry-after` on 429. | Concurrent POSTs allowed, only a 300 ms gap from `SendPacer` | Fixed: one send in flight per client, like the queue |
| 5 | Body: `tts`, `flags` | `tts: false` and `flags: 0` always present (`flags` defaults to 0 in `_sendMessage`). | Both omitted when false or zero | Fixed |
| 6 | Body: reply reference | `{guild_id, channel_id, message_id}` (`getSendMessageOptionsForReply`). `fail_if_not_exists` is never sent. | `fail_if_not_exists: false` added, no `guild_id` | Fixed: `fail_if_not_exists` removed, `guild_id` taken from the channel cache (omitted in DMs like `getGuildId() ?? void 0`), keys serialized as `guild_id, channel_id, message_id` |
| 7 | Body key order | `JSON.stringify` order: `mobile_network_type, content, nonce, tts, message_reference, allowed_mentions, flags, components, sticker_ids`. | `serde_json::Value` without `preserve_order` sorts keys alphabetically | Fixed for every send. Multipart is gone (see below), attachments are emitted in the `OW` key order |
| 8 | TLS fingerprint (JA3/JA4) | Chromium 152 BoringSSL ClientHello: GREASE, permuted extensions, Chrome cipher list, ALPS, compressed certificates. | rustls ClientHello: a different, well-known non-browser fingerprint | Fixed (decision 2026-12-02): wreq + BoringSSL, see "Network fingerprint". JA4 part c still differs (ML-DSA signature algorithms) |
| 9 | HTTP/2 fingerprint | Chromium SETTINGS values, window update and pseudo-header order `:method :authority :scheme :path`. | hyper/h2 defaults | Fixed: identical Akamai fingerprint, measured |
| 10 | Header order | Chromium order, measured on the wire (see below). | `HeaderMap` insertion order, no `Accept-Encoding`, one joined `Cookie` header | Fixed: measured order, `accept-encoding: gzip, deflate, br, zstd`, one `cookie` field per cookie like Chromium over HTTP/2 |
| 11 | `X-Context-Properties` on sends | Added when the send has an analytics location. Normal chat input sends likely have none, still to confirm on a live capture. | Not sent | To verify |
| 12 | Science events | The client posts `/science` batches around sends (`SEND_MESSAGE_ROUNDTRIP`, 10 % sampled, queue metrics). | Science only with release consent, never for agents | Low impact, not changed |

Checked and already identical: API path `/api/v9/channels/{id}/messages`, nonce format (snowflake from the current time, increment bits at zero), User-Agent, `X-Super-Properties` fields (same object and launch id for REST and gateway IDENTIFY, build number detected from the local install), `X-Discord-Locale`, `X-Discord-Timezone`, `X-Debug-Options: bugReporterEnabled`, `Referer`, `Origin` on non-GET, `Accept-Language`, `sec-ch-ua*`, `sec-fetch-*`, `priority`, `X-Failed-Requests` on retry. Cookies were only partly handled before 2026-12-02 (four names, memory only), see "Network fingerprint".

## Attachments

The client never sends messages as `multipart/form-data` (`payload_json` and `files[n]` do not exist in the web build). Every attachment goes through the cloud upload flow (`CloudUploadItem`, `getUploadPayload`, `uploadFileWithResumption`):

1. One `POST /channels/{id}/attachments` per file, body `{"files":[{filename, file_size, id, is_clip, original_content_type}]}` in that key order. `id` comes from lodash `uniqueId()`, a process-wide counter starting at `"1"`. Clip fields are only set for clips.
2. One `PUT` of the whole file to `upload_url`, `Content-Type: application/octet-stream`, no auth header. `Content-Range` is only added when resuming after a failure.
3. `POST /channels/{id}/messages` with `attachments: [{id, description?, filename, uploaded_filename, is_spoiler?, duration_secs?, waveform?, original_content_type}]` (`OW`, `id` is the index as a string), placed after `flags`/`components`/`sticker_ids` in the message body.

Phoenix before: one `/attachments` request for all files with ids `0..n`, the file split into 4 MiB `PUT`s with `Content-Range`, attachment keys sorted alphabetically, and `send_message_with_files` / forum posts with files sent as multipart. Now: one request per file with a counter id, a single streamed `PUT` (progress is still reported per chunk), ordered keys, and both former multipart paths use the upload flow. The `multipart` reqwest feature is dropped.

## Other frequent writes

| Write | Official client | Phoenix before | Status |
|-------|-----------------|----------------|--------|
| Add reaction | `PUT /channels/{c}/messages/{m}/reactions/{name or name:id}/@me?location=Message&type=0`, no body | No query string, `:` encoded as `%3A` | Fixed |
| Remove own reaction | `DELETE …/reactions/{emoji}/0/@me?location=Message&burst=false` (`REACTION_WITH_TYPE`, `useTypeEndpoint: true`) | `DELETE …/reactions/{emoji}/@me` | Fixed |
| Remove someone's reaction | Same route with the user id | `…/{emoji}/{user}` | Fixed (REST and guarded write) |
| Ack | `POST …/messages/{m}/ack` body `{token, last_viewed, flags?}`, `last_viewed = ceil((now - discord epoch) / 1 day)` from `recordLastViewedTime` | `{"token": …}` only | Fixed (`flags` only sent by the client when the read state flags change, not sent) |
| Typing | `POST /channels/{c}/typing`, no body | No body and no `Content-Length` | Fixed: `Content-Length: 0` like Chromium for a body-less POST, PUT or PATCH |
| Edit | `PATCH /channels/{c}/messages/{m}` body `{content, allowed_mentions?, components?}` (`allowed_mentions` only when editing a reply whose author is not mentioned) | `{content}` | Same for normal edits. The reply case is not reproduced yet |
| Delete | `DELETE /channels/{c}/messages/{m}`, no body | Same | Identical |

## Tests

`crates/phoenix-api/src/rest/mod.rs`:
- `text_message_matches_client_body`: exact bytes of a plain message.
- `reply_body_matches_client_order`: exact bytes of a reply without mention.
- `client_never_sends_enforce_nonce`: no `enforce_nonce`, and the nonce is a snowflake for the current time.
- `guild_reply_reference_matches_get_send_message_options_for_reply`: exact bytes of a guild reply.
- `frequent_writes_match_the_client_routes`: reaction add and remove routes.
- `ack_cycles_the_token_like_the_client`: exact ack body.

`crates/phoenix-api/src/rest/uploads.rs`:
- `slots_body_matches_the_client`: exact bytes of one `/attachments` request, counter ids.
- `message_attachment_keys_follow_the_client_order`: exact bytes of a message with an attachment.
- `upload_flow_order_headers_and_bodies`: one slot request, one PUT without range, then the message.
- `typing_and_delete_match_the_client_requests`: raw request lines and headers.

`crates/phoenix-discord/src/lib.rs`: `sending_resets_the_typing_throttle_like_the_client`.

## Network fingerprint (decision 2026-12-02)

The user decided that Phoenix requests must be as close as possible to the official client, TLS included. REST, uploads and the gateway WebSocket now go through `crates/phoenix-api/src/rest/net.rs`: `wreq` (BoringSSL) with the `wreq-util` Chrome 149 TLS and HTTP/2 profile, emulation headers off, every header set by Phoenix. The `chrome-tls` cargo feature selects it. It is off by default since 24/12/2026: Discord answers that emulated handshake with HTTP 403 code 40333 at login (reported on Windows and Linux, upstream issue 122), so the reqwest/rustls stack is used.

### How it was measured

Nothing was sent to Discord. A local TLS server (`ClientHello` parser, JA3/JA4, HTTP/2 frame and HPACK dump) received:

- the Chromium 152 network stack of the installed official client: the `Discord` binary of `~/.config/discord/app-1.0.172` (Electron 44.11.5, `Chrome/152.0.7977.169`) started with a private test app and a temporary profile, headless, doing `net.fetch`, a same-origin XHR with the client headers, and `new WebSocket()`;
- Phoenix before (reqwest 0.12 + rustls, same builder as `RestClient`) and after (wreq profile above).

Versions come from the local install: `resources/build_info.json` (1.0.172), `Preferences` and the CDP `/json/version` (`Chrome/152.0.7977.169`), the binary (Electron 44.11.5), the web cache (build 683143), `installer.db` (native build 99848). A passive CDP capture of the running client (Network domain, read only, 75 s) gave the reference header values and cookie names.

### Results

| | Chromium 152 (official) | Phoenix before | Phoenix after |
|---|---|---|---|
| JA4 | `t13d1516h2_8daaf6152771_7876f607db57` | `t13d1011h2_61a7ad8aa9b6_3a8073edd8ef` | `t13d1516h2_8daaf6152771_d8a2da3f94cd` |
| JA3 with sorted extensions | `8e19337e7524d2573be54efb2b0784c9` | `24dd0f987266c37f39231f6f2130d12e` | `8e19337e7524d2573be54efb2b0784c9` |
| Cipher suites / extensions | 15 / 16, GREASE, permuted | 10 / 11, no GREASE | 15 / 16, GREASE, permuted |
| Groups | GREASE, X25519MLKEM768, X25519, P-256, P-384 | rustls defaults | identical |
| HTTP/2 (Akamai) | `1:65536;2:0;4:6291456;6:262144\|15663105\|0\|m,a,s,p` | `2:0;4:2097152;5:16384;6:16384\|5177345\|0\|m,s,a,p` | identical to Chromium |
| HEADERS priority for `u=1, i` | exclusive, weight 220 | none | exclusive, weight 220 |

Plain JA3 changes on every connection for both Chromium and Phoenix after (extension permutation), so the sorted form is the one to compare.

Remaining TLS difference: Chromium 152 also offers the ML-DSA signature algorithms `0x0904 0x0905 0x0906` (and a GREASE value) before the usual eight. The BoringSSL fork used by wreq (`btls` 0.5.6, latest) has no ML-DSA, so JA4 part c differs. Closing it needs ML-DSA in that BoringSSL fork. Chrome 158 (checked with a local Google Chrome) adds one more extension (`0xca34`), so the profile has to follow the installed client, not the latest Chrome.

### Header order on the wire (Chromium 152, HTTP/2)

Measured with every optional header the client can send: `content-length, x-captcha-rqtoken, sec-ch-ua-platform, authorization, x-debug-options, sec-ch-ua, x-failed-requests, sec-ch-ua-mobile, x-discord-timezone, x-captcha-key, x-context-properties, x-super-properties, x-captcha-session-id, x-discord-locale, user-agent, content-type, x-fingerprint, accept, origin, sec-fetch-site, sec-fetch-mode, sec-fetch-dest, referer, accept-encoding, accept-language, cookie, priority`. Blink keeps request headers in a hash map, so this order is neither the insertion order of the JS (`Authorization`, `X-Super-Properties`, `X-Fingerprint`, `X-Discord-Locale`, `X-Discord-Timezone`, `X-Debug-Options`) nor alphabetical. Headers unknown to the table are placed with the custom ones, just before `user-agent`. Chromium sends one `cookie` field per cookie over HTTP/2 and `content-length` first on requests with a body. `net::chromium_order` applies this to every REST request.

### Gateway WebSocket

Chromium opens the gateway on its own HTTP/1.1 connection, ALPN `http/1.1` only (JA4 `t13d1516h1_8daaf6152771_…`), with `Host, Connection: Upgrade, Pragma: no-cache, Cache-Control: no-cache, User-Agent, Upgrade: websocket, Origin: https://discord.com, Sec-WebSocket-Version: 13, Accept-Encoding: gzip, deflate, br, zstd, Accept-Language, Sec-WebSocket-Key, Sec-WebSocket-Extensions: permessage-deflate; client_max_window_bits` in that order and case. Phoenix before: tungstenite over rustls with only `Host, Connection, Upgrade, Sec-WebSocket-Version, Sec-WebSocket-Key`, no User-Agent, no Origin. Phoenix now sends the same list through the same TLS profile and hands the upgraded stream to tungstenite. If the server ever accepts `permessage-deflate` (tungstenite cannot inflate it), Phoenix drops the connection and reconnects without offering it. Compression stays `compress=zstd-stream` (zlib fallback), like the client (`getAlgorithm()` returns `zstd-stream` when the native module supports it).

### Cookies

Captured on the official client: `__dcfduid`, `__sdcfduid` (host-only `discord.com`, path `/`), `__stripe_mid`, `cf_clearance`, `_cfuvid` (domain `.discord.com`), `dbind`, in creation order. Phoenix before kept four names in memory and sent them as one header. Now `rest/cookies.rs` stores every `Set-Cookie` from `discord.com` responses with domain, host-only flag, path (default path from the request URL), `Expires`/`Max-Age` and `Secure`, deletes on `Max-Age=0`, keeps the creation order on overwrite, and sends matching cookies longest path first like Chromium. Cookies with an expiry are saved to `<config>/network/cookies.json` (mode 0600, not in the keyring), shared by every account like the browser profile, and reloaded at start; session cookies (`__cfruid`, `_cfuvid`) stay in memory. Test servers and sandboxed runs get an empty memory jar. `__stripe_mid` is set by Stripe JS, not by a response, so Phoenix never has it.

### Still different

- HTTP/3: the official client talks to `discord.com` over QUIC (`h3` on every request of the capture), after the `Alt-Svc` upgrade. wreq has no HTTP/3, so Phoenix stays on HTTP/2. The first requests of a Chromium session are also HTTP/2, so this is a plausible but not identical pattern.
- `Accept-Language` of the WebSocket upgrade uses the Discord locale (`fr` on this machine, same as Electron here). On other systems Electron may send a longer list.
- Upload `PUT` to Cloud Storage uses the same TLS profile but not the cross-site `sec-fetch-*`/`origin` set of the client.
- Windows and macOS builds of BoringSSL were not tested here (cmake, and NASM on Windows). If they fail, build with `--no-default-features` on `phoenix-api` to get the rustls stack back.
- Build cost: `btls-sys` compiles BoringSSL with cmake (about 3 minutes with 3 jobs, about 200 MB more in the debug target) and needs libclang headers: on this machine `BINDGEN_EXTRA_CLANG_ARGS=-I/usr/lib/gcc/x86_64-linux-gnu/16/include` in `~/.cargo/config.toml`.

## Referer, experiments and context headers (2026-12-02)

Sources: `web.b63d846b329d6470.js` (build 679055), AuthenticationStore (`ee`/`Z`), Routing/Utils `SB`, `PrivateChannelActions.createPrivateChannel`, `InviteActions.acceptInvite`/`getInviteContext`, `RelationshipActions`. The HTTP layer adds `X-Context-Properties` as `Buffer.from(JSON.stringify(context)).toString("base64")` whenever `context` is set, even when every field is undefined (`{}` gives `e30=`).

| Request | Official client | Phoenix now |
|---|---|---|
| Referer | Current pathname: `/channels/@me`, `/channels/@me/<dm>`, `/channels/<guild>`, `/channels/<guild>/<channel>`. Opening user settings is a layer and keeps the pathname. Logged out: `/login`. | The app pushes its route to the backend on every selection change (`Backend::set_route`, `RestClient::set_referer_route`), and a new session starts with the last route. Logged-out clients use `/login`. |
| Experiments | Once at store init, before the gateway: `GET /experiments?with_guild_experiments=true`, `X-Context-Properties` `{"location": SB(pathname)}` (the pathname itself on app routes, `Login` on `/login`), `X-Fingerprint` and `X-Installation-ID` only when stored, `retries: 3`. | Same path and context, sent once per REST client at connect, in parallel with the gateway, and cached: every experiment reader and `ensure_fingerprint` reuse it instead of sending their own `GET /experiments`. `X-Installation-ID` is not stored by Phoenix, so it is never sent, like a fresh client. |
| Open DM / group DM | `POST /users/@me/channels` `{recipients}` with context `{location}`; most callers pass no location, so the header is `e30=` | Same, `e30=` |
| Accept invite | `POST /invites/{code}` body `{session_id}` (other fields undefined), context `getInviteContext(location, invite)` = `location, location_guild_id, location_channel_id, location_channel_type` plus `invite_guild_scheduled_event_id` | Same body and key order, ids taken from the invite resolved just before. Locations: `Desktop Invite Modal` (deep link modal, measured), `Invite Button Embed` (chat embed, measured). The join-a-server modal uses `Join Guild`: that chunk is not in the local cache, value not confirmed |
| Friend request / accept | `{location: "Add Friend"}` / `{location: "Friends"}` | Already done (`nav::rel_context`) |

Tests: `rest::context::tests` (base64 of `JSON.stringify`, undefined fields dropped), `rest::experiments::tests::experiments_request_matches_the_client_template` (path, context, Referer, one request for two reads, local server), `logged_out_context_is_the_login_location`, `nav::rel_tests::accept_invite_matches_get_invite_context`, `app::render::referer_tests`.

## Identity per system (2026-12-24)

Until this date Phoenix presented every machine as a Linux client. It now presents the host system; values and sources are in `parity/network.md`, "Windows and macOS". A Windows user got `HTTP 403, code 40333` at login: the link with this identity is not confirmed, and no request to Discord was made to check it. The TLS and HTTP/2 profile is unchanged and was measured on Linux only.
