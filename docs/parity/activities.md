# Activities (Embedded App SDK) and voice lobby variants

Sources: chunk `c76f31703f6181cd.js` (module 175203, CallTile), `9c90d6f3aabcf794.js` (804980, ActivityTile), `9cf4c852c9727cd1.js` (484191 ChannelCallEmpty, 526369 participant grid, 874739 call content), `d6caa202792cce11.js` (304047 tile game badge, 345812 width rules), `web.b63d846b329d6470.js` (597798 `selectVoiceChannel`, 147036 `Pd` channel full, 890615 connect check, 550151 activity joinability, 913659 application assets, 283488 `embedded_background`), `bb98d1ee1758f772.js` (361698 channel full alert, fetched by GET from the CDN). CSS `120933.986663c05fca8ee0.css` (`*_oEq_gK`), `655282.bf86a1d84104cab5.css` (`*_7NOr2f`), `587882.16f444432b7c5123.css` (`*_m-EqeQ`, UserSummaryItem). Module-to-chunk lookups were read from `webpackChunkdiscord_app` over CDP (read only, no view opened).

## Voice lobby (not connected)

| Item | Client | Phoenix |
|---|---|---|
| no CONNECT | ChannelCallEmpty gets `hasConnectPermission = can(CONNECT, channel)`; the only change is the `overlay-primary` button: text « Salon verrouillé » (`TVBCKZ`) and `disabled` (`button_F7qvhY:disabled` opacity .5, pointer-events none). No other icon in the lobby: the lock is the header channel icon (`voice-lock`, already drawn from the channel's locked state) | `call_view::render_lobby`: opacity .5, no hover, no click, `call.lobby_locked` ✅ |
| full channel | the lobby is unchanged; clicking « Rejoindre » runs `selectVoiceChannel`, which opens the alert 361698 when `Pd` is true: `userLimit > 0 && voiceStates >= userLimit && !(MOVE_MEMBERS && CONNECT)` (or the guild video limit when someone has video). Alert: title « Ce salon est plein » (`elyVbv`), text « Oups ! Ce salon a atteint sa limite max de membres ! » (`nIeRep`), one primary « OK » (`BddRzS`) | `call_view::channel_full` + `lobby_join`: the same alert as a one-button form (the form now hides « Annuler » when it is a plain OK alert). ➖ the guild video limit (`maxVideoChannelUsers`) is not checked. ⚠ the sidebar click still goes through `enter_voice_channel` (app.rs, owned by the voice-switch work) without this check |
| empty channel | no tiles, subtitle « Personne n'est actuellement dans un salon vocal. » (`zSqdrS`) | already drawn (`call.lobby_empty`) ✅ |
| AFK channel | no lobby variant (ChannelCallEmpty has no AFK branch). In the call, the grid 526369 skips the invite / activity tile when `guild.afkChannelId === channel.id` | `call_view::solo_tile_allowed` ✅ |
| invite tile rules | 526369: only in a guild (`null != P`), not AFK, not Stage, `userLimit <= 0 \|\| userLimit > 1`, one user participant, and `isPrivate() \|\| canInvite` | same; the tile is no longer drawn in DM calls ✅ |

## Activities

### What the client does
- Launch: `POST /activities/{channel_id}/{application_id}` with `{session_id, guild_id}` (`ACTIVITY_CHANNEL_LAUNCH`); joining an instance sends the same launch request (the web code defines `.../activity-instances/{instance}/join` but never calls it, and it answers 404); leave: `POST /applications/{app}/activities/{location}/instances/{instance}/leave` with `{session_id}`.
- The instance list arrives in `GUILD_CREATE.activity_instances` and `EMBEDDED_ACTIVITY_UPDATE_V2` (`location.channel_id`, `application_id`, `participants[].user_id`). Phoenix already stores them in `guild_live`.
- The app runs in an iframe on `https://{application_id}.discordsays.com` and talks to the client with the Embedded App SDK over `postMessage`: handshake, then RPC commands (`AUTHORIZE`, `AUTHENTICATE`, `GET_CHANNEL`, `GET_ACTIVITY_INSTANCE_CONNECTED_PARTICIPANTS`, `SET_ACTIVITY`, voice state subscriptions, `ACTIVITY_INSTANCE_PARTICIPANTS_UPDATE`, layout mode, orientation, thermal state, etc.).
- `AUTHORIZE` makes the client call `POST /oauth2/authorize` for the application. That adds the app to the account's authorized apps.

### Call grid tile (activity started by someone else), drawn from gateway data ✅
- Participant type `ACTIVITY` (index key `\x01` + sort key) comes before streams and users; an instance the current user is in is filtered out (874739).
- ActivityTile 804980 when not running locally: `embedded_background` asset at 1024 (`GET /oauth2/applications/{id}/assets`, url `app-assets/{app}/{asset}.png?size=1024`), `object-fit: cover`; `splash_oEq_gK` veil `--opacity-black-60`, centred column; UserSummaryItem max 4 (3 + « +N » beyond 4) at 56 / 32 / 24 for widths > 400 / > 300 / else (overlap 14 / 8 / 6); subheader `text-default` 14/18 margin-top 4 (12/16 medium, hidden small): « {username} joue à » (`7Uuia2`) or « {username} et N autres » (`cpe6CK`); header `--white` 32/40 bold margin 4 0 (20/24 medium, 14/18 small) = application name; buttons margin-top 4, `overlay-primary` « Rejoindre l'activité » (`4i2vj+`), `md` when width > 400, else `sm`.
- Phoenix: `ui/call_activity.rs` (`channel_activities`, `tile`), name and icon from `GET /applications/{id}/public`. The join button « Rejoindre l'activité » joins the instance in Phoenix through the launch request; without the `phoenix-activity` program it opens the voice channel in the web client in the browser (`join_url`). Join tried for real on 26/12/2026 with a second participant. ➖ the avatar cut-out mask (`svg-mask-voice-user-summary-item`) is drawn as a plain overlap; the `sm` label size (14/18) is not measured.

### Game badge on user tiles ✅ (unverified against a real tile)
- CallTileOverlay (175203): `em ?? eu`, where `eu` is the `application_id` of the user's first PLAYING activity (672979); hidden when the tile is idle, ≤ 160 px wide (`DO`), or when the game record has no icon. Name hidden at ≤ 220 px (`VE`, padding 6). It sits after the name pill in `overlayIconsContainer` (gap 8, compact 4).
- Look: `experimentOverlayTitle` (`--control-overlay-secondary-background-default`, tile radius, padding 6 8, gap 4, min-height 20), icon 20 px radius 4 with a 1 px `--border-subtle` inner border, name body-sm ellipsis.
- Phoenix: `call_activity::badge`. ⚠ The client uses the game record icon (`getCanonicalGameId` → games API); Phoenix uses the application icon. Not checked against a live tile: no member of the test channel was playing.

### Activity shelf (launcher) ✅ wt/voice-1to1
- Client: the AppsIcon button (« Commencer une activité », `qJvTKQ`) in the voice panel, the call tray and the solo tile calls module 975412 with `{context: {type: "channel", channel}, analyticsLocation: "open-activity-shelf"}`, which opens the app launcher (chunk `f301dde2f258ebb0.js`) as a modal layer (`popout` in a call popout). The shelf data is `GET /activities/shelf?guild_id={guild}` (`EMBEDDED_ACTIVITY_FETCH_SHELF`, `web.b63d846b329d6470.js`, `retries: 0`): `activities[]` (`application_id`, `shelf_rank`, platform config), `applications[]`, `assets{app_id: [{id, name}]}` (cards use `embedded_cover`). Checked with a single GET on the real account (91 activities, no write).
- Phoenix: `app_launcher::open_activities` + `parse_shelf`. Same launcher shell (500×680, radius 8, search), centred in the window, one « Activités » card section ordered by `shelf_rank` with the `embedded_cover` asset (or `cover_image`), search filters the shelf. In a voice channel a card launches the activity (`activity_launch`); without the `phoenix-activity` program the web page opens in the browser. Unit test `shelf_orders_by_rank_and_uses_the_embedded_cover`.
- ➖ The official shelf itself was never opened (it sends `PATCH /users/@me/settings-proto/1`), so its exact sections in a voice context are not measured; the composer launcher measurements are reused.

### Running an activity in Phoenix ✅
- Window: a separate process, `phoenix-activity` (`crates/phoenix-activity`, feature `webview`; `webkit2gtk-4.1` on Linux, `wry` on Windows and macOS), found next to the Phoenix binary. It loads `https://{application_id}.discordsays.com` in its own top-level window with a cleared environment and no account token. The Linux packaging script installs it when it is built next to the main binary.
- Calls: launch (also used to join) and leave as above, plus `POST /applications/{app}/proxy-tickets`. Hanging up or changing voice channel closes the window and sends the leave.
- SDK bridge: handshake, read commands, participants; `AUTHORIZE` shows a consent dialog, then `POST /oauth2/authorize` (`integration_type` 1 when `applications.commands` is requested, 0 otherwise; with 0 Discord refused and asked to select a server) and only the code goes back to the page; `AUTHENTICATE` checks the application token without the account credentials. External links and other commands are refused.
- Seen on 26/12/2026, test account, Linux VM under sway: Watch Together launched from the test voice channel, consent shown then granted, activity loaded with the video list, hang-up closed the window and sent the leave.
- Same day: an activity started by a second participant on the official client was joined from Phoenix, after the Join button was switched to the launch request.
- Limits: no video played; the proxy ticket request answers 404 (the launch goes on without a ticket); Windows and macOS not compiled; the releases do not build `phoenix-activity` yet (workflow unchanged); no other activity tried.

### Voice effects
- Out of reach for now: the client's voice effects (voice filters) run in its native media engine (`discord_voice` node module), not in JS, so there is no reference to reproduce from the cache. Not built.

## Members list activity block (sweep 02/12)
- ✅ Content inventory type 6 (`ContentInventoryEntryType.TOP_ARTIST`) cards: title `extra.artist.name`, 48 px art `extra.media.image_url`, trait 12 (`AGGREGATE_COUNT`) shown with `TrophyIcon` as `jq/Bmu` "{count} tracks this week" (CARD location; `HtifnG` only in popouts). No time badge, as the client's `K[TOP_ARTIST] = [es]`. Cards keep the inventory order, so the client's order (top artist second) now matches.
- Note: the 274 px "members[0]" in the sweep is the whole activity block (header + 3 cards) paired with the client's 42 px header; "Administration — 1" sits at y≈356 on both sides.
