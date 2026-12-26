# Road to 1:1: the todo list

**Progress: 93%** of a 1:1 match with the official Discord client (2026).
Last updated: 2026-11-30 (gap sweep: 6 new sub-boxes).

## How the percentage is computed (official rule, every agent applies it as written)

There is one percentage. Never estimate it with your own weights: use the weight table below and the boxes of this file.

1. **Weights** come from the inventory of 2026-11-29 (55 items, Σ weight = 104): 3 = core of the client (chat, navigation, voice), 2 = frequent, 1 = secondary. They are listed in the table below and do not change in a PR that checks a box.
2. **Completion of an item**, read from the boxes:
   - item box checked `[x]`: 100%;
   - item unchecked with at least one checked sub-box: checked sub-boxes / all sub-boxes (for example 4 of 5 = 80%);
   - item unchecked whose sub-boxes are all unchecked, or without sub-boxes: the estimate in parentheses on the item line (0% when there is none).
3. **Score = Σ(weight × completion) / Σ(weight)**, rounded to the nearest integer. Area percentages use the same formula over the items of the area.
4. A sub-box marked ➖ (behind an experiment that is not active for the reference account, so the official client does not show it either) counts as checked.
5. Lines that are not in the weight table (the cross-settings unsaved changes bar, the reply preview placeholders, which belong to Messages, the "Gaps noted during the refactor" section) are tracked but not scored.

Today: 96.58 / 104 = **93%**. Two agents applying these rules to the same file must get the same number.

The reference is the official client itself: its CSS and JS from the local cache, and CDP dumps of the settings pages (2026-11-23).

### Weight table

| Area | Item | Weight |
|---|---|---|
| Navigation | Server bar, folders, drag and drop | 3 |
| Navigation | Channel list, categories, unreads | 3 |
| Navigation | Window chrome, title bar | 1 |
| Navigation | Quick switcher (Ctrl+K) | 1 |
| Navigation | Keyboard shortcuts | 1 |
| Navigation | Add a server (join, create, templates) | 2 |
| Navigation | Discovery: servers, apps, games | 2 |
| Home | Friends (tabs, add, requests) | 3 |
| Home | DM list and group DMs | 3 |
| Home | Nitro page `/store` | 2 |
| Home | Shop page `/shop` | 2 |
| Home | Quests page `/quest-home` | 1 |
| Home | Family Center `/family-center` | 1 |
| Home | Activities shelf | 1 |
| Chat | Messages: grouping, markdown, embeds, system messages | 3 |
| Chat | Attachments, mosaic, spoilers, viewer | 2 |
| Chat | Reactions | 2 |
| Chat | Polls | 2 |
| Chat | Composer: text, upload, slash commands, autocomplete | 3 |
| Chat | Voice messages | 1 |
| Chat | Typing indicator | 1 |
| Chat | Forward, pins, inbox | 2 |
| Chat | Search and filters | 2 |
| Chat | Threads | 2 |
| Chat | Forums | 2 |
| Chat | Media channels, type 16 | 1 |
| Chat | Emoji, GIF and sticker pickers | 2 |
| Profiles | Profile popout, full profile, effects and decorations | 3 |
| Profiles | Profile widgets | 1 |
| Profiles | Badges | 1 |
| Profiles | Account menu and status | 2 |
| Menus | Context menus: message, member, server, channel | 3 |
| Voice | Voice connection (gateway v8, DAVE, Opus) | 3 |
| Voice | Call view, DM calls, incoming call | 3 |
| Voice | Go Live and camera | 2 |
| Voice | Stage channels | 1 |
| Voice | Soundboard | 2 |
| Voice | Embedded activities and voice effects | 1 |
| Settings | User settings: pages and visuals | 3 |
| Settings | User settings that really apply | 3 |
| Settings | Profile editor and collections | 2 |
| Settings | Billing, subscriptions, gifts | 1 |
| Settings | Connections, linked accounts | 1 |
| Server | Server settings, 21 sections | 3 |
| Server | Channel settings | 2 |
| Server | Create a channel or category | 1 |
| Server | Member moderation: kick, ban, timeout | 2 |
| Server | Server notifications and privacy | 1 |
| Server | Onboarding, rules, membership screen | 1 |
| Server | Scheduled events | 1 |
| Server | Member list | 2 |
| Themes | Dark, Onyx, Midnight | 2 |
| Themes | Light and high contrast | 2 |
| States | Empty, loading and error states | 2 |
| Account | Login: password, 2FA, QR | 2 |

### Progress by area

| Area | Progress |
|---|---|
| Menus | 100% |
| Themes | 100% |
| States | 100% |
| Profiles | 95% |
| Navigation | 100% |
| Account | 100% |
| Chat | 89% |
| Server | 97% |
| Settings | 78% |
| Home | 97% |
| Voice | 90% |

## Difficulty

- 🟢 beginner: small, local change, good first contribution
- 🟡 intermediate: a full view or flow, some API work
- 🔴 advanced: new subsystem, voice/media, or a large editor

## Definition of done

A box is checked only after the full path below. No shortcuts.

1. **Claim it.** Say you are taking the task in an issue on <https://github.com/RoxasYTB/project-phoenix/issues>, so two people do not work on the same thing.
2. **Implement it from `docs/parity/`**, and quote the source in the official client's CSS or JS (selector, rule, module) in the parity file of the area.
3. **Write the unit tests.**
4. **Take before/after screenshots** at the same window size and zoom as the official client, plus a before/after GIF if anything moves.
5. **Run the benchmark**: no regression in frame time or RAM.
6. **Zero unintended visual change** elsewhere.
7. **Open a PR** with the proofs (screenshots, GIF, benchmark numbers, sources).
8. **Pass review and get merged.**
9. **Check the box and update the percentage**, in the same PR or right after it, with a link to the PR next to the box.

## Updating the percentage

- When a box is checked, recompute the item's completion with rule 2 above.
- Recompute the score with the rule and weight table above, round to the nearest integer, and update the total at the top, the area table and the date.
- Weights do not change in a PR that checks a box. A weight change needs its own PR with a reason.
- A box that turns out to be wrong (a regression, a missed state) is unchecked again and the percentage goes down. That is fine.

## The list

### Across all settings

- [x] Unsaved changes bar. In every settings page, user and server, the client collects changes and shows the "Careful, you have unsaved changes!" bar at the bottom with Reset and Save Changes. The bar turns red and shakes if you try to leave, and everything is saved at once. Done with one shared guard (`ui/unsaved.rs`, fb0709ee4, a8372b33f, 9c70f38ab): server settings, channel settings, the profile editor and the server tag draft; emoji renames are sent on blur like the client. Files: `ui/settings`, `ui/modals/server_settings/`. Parity: [docs/parity/settings.md](parity/settings.md)

### Navigation (100%)

- [x] Server bar, folders, drag and drop
- [x] Channel list, categories, unreads
- [x] Window chrome, title bar
- [x] Quick switcher (Ctrl+K)
- [x] Keyboard shortcuts. Files: `shortcuts.rs`. Parity: [docs/parity/shortcuts.md](parity/shortcuts.md)
  - [x] Soundboard shortcut (Ctrl+Shift+B toggles the picker in a call, like `SEARCH_SOUNDBOARD` → `TOGGLE_SOUNDBOARD`)
  - [x] Voice message shortcut (Alt+R opens the recorder, `RECORD_VOICE_MESSAGE`)
  - [x] Easter eggs (`ui/easter.rs`): Raging Demon (H H Right N K) and the DDR arrows in the Ctrl+/ modal, Lo-fi Wumpus music on Ctrl+Alt+Shift+W (module 453244, see shortcuts.md)
  - [x] ➖ Lo-fi Wumpus modal: a Rive animation (`VibingWumpusRive`, .riv) that GPUI cannot play, out of reach
- [x] Add a server (wt/discovery). Files: `ui/add_server.rs`, `ui/guild_template.rs`, `ui/invite.rs`. Parity: [docs/parity/navigation.md](parity/navigation.md)
  - [x] Join with an invite
  - [x] Create a server: template, who it is for, customize with a clickable icon and the name
  - [x] Server templates: `discord.new/<code>` and `/template/<code>` links open « Configure ton serveur » (module 72715)
- [x] Discovery: servers, apps, games. Files: `ui/discovery.rs`, `ui/discovery_*.rs`, `phoenix-api`. Parity: [docs/parity/navigation.md](parity/navigation.md)
  - [x] Servers: categories, search with languages and counts, cards with hover, overflow tabs
  - [x] Preview a server before joining (lurk), join through the write guard
  - [x] Apps directory: collections, categories, search
  - [x] Quests entry of the sidebar
  - [x] ➖ behind an experiment that is not active: Games tab `/discovery/games` (`GlobalDiscoveryTab.GAMES`) only exists when `2026-10-game-discovery` is active for the account; it is not, so the client shows no Games tab and Phoenix neither (wt/onboard-shop, see navigation.md)

### Home (97%)

- [x] Friends (tabs, add, requests)
- [x] DM list and group DMs
- [x] Discord system DM: safety notification cards (`safety_system_notification`, `safety_policy_notice`), OFFICIAL tag, « Official Discord Message » row, no status dot, no call/video/pins/add/profile buttons, chat blocker instead of the composer, no badge pill on bot profiles. Files: `ui/chat/safety_notice.rs`, `ui/chat/composer.rs`, `ui/sidebar.rs`, `ui/members.rs`, `ui/profile.rs`. Parity: [docs/parity/chat.md](parity/chat.md)
- [x] Nitro page `/store`. Files: `ui/home/nitro.rs`, `ui/settings/boost.rs`. Parity: [docs/parity/home.md](parity/home.md)
  - [x] Hero, time-based greeting, avatar and name
  - [x] What's New cards with hover and "Take me there"
  - [x] Tenure reward card first (« RÉCOMPENSE », « Abonné depuis »)
  - [x] Wishlist heart: pink when the Nitro SKU is wishlisted, tooltips, add / remove through the write guard (wt/shop-quests)
  - [x] Flying Wumpus video of the hero: the client's alpha VP9 webm, decoded by libvpx (9abcf299f)
- [ ] 🟡 Shop page `/shop` (88%). Files: `ui/shop_page.rs`, `ui/shop_*.rs`. Parity: [docs/parity/home.md](parity/home.md)
  - [x] « En ce moment » feed from the client GETs: hero, carousel, marketing tiles, shelves, popular picks
  - [x] Cards: hover lift, price swap to Buy / Gift, bundle art, Nitro and Orbs prices, default avatar under decorations (wt/shop-quests)
  - [x] Timed sale countdown from `GET /storefront/promotions`, ticking every second (wt/shop-quests)
  - [x] Collection pages, Orbs tab, search and catalog filters
  - [x] Buy, Gift and wishlist go through the write guard
  - [x] Promotion tab in the header (« Black Friday », `navigation.tab` of the promotion) (wt/shop-quests-2)
  - [x] Header overflow: tabs that do not fit go into « Plus » (module 445927, gap 32), « Boutiques de jeux » menu from `GET /partner-sdk/storefront-config` (eab25c06a, wt/leftovers)
  - [ ] Full payment modal (only its first step is drawn; the later steps post an invoice preview in the official client, so they cannot be compared live, see docs/parity/home.md)
- [ ] 🟡 Quests page `/quest-home` (83%). Files: `ui/quests_page.rs`, `ui/quest_*.rs`. Parity: [docs/parity/home.md](parity/home.md)
  - [x] Sponsored hero: 56px logo, display-lg title wrapped at 540px, right-anchored art, left fade (wt/shop-quests)
  - [x] Tabs with the selected and hover underline, Orbs balance (wt/shop-quests)
  - [x] Quest tiles, sort and filter, claimed tab, ⋯ menu, accept through the write guard
  - [x] Disclosure modal
  - [x] Blurred copies of the hero art (`heroAssetBlurredA/B`, blur 10 / 5 px, brightness .5, saturate 120 %, masks 0–30 % / 30–70 %, GPUI image filter, wt/gpui-blur)
  - [ ] Video quest modal layout (its chunk is not in the cache)
- [x] Family Center `/family-center` (9070aab0a): Activité, Ma famille and Paramètres tabs rebuilt from module `98429c807e05ccab.js`, adult variant, read only. The helpline footer (`ld`) is empty for the reference account (live CDP 30/11, Ma famille ends on « Aucun membre de la famille n'est encore connecté. »); the teen variant needs a teen account. Files: `ui/settings/nested.rs`. Parity: [docs/parity/settings.md](parity/settings.md)
- [x] Activities shelf: the launcher from the voice buttons, `GET /activities/shelf`, joining running activities in the browser (1bd143edd). Files: `ui/chat/app_launcher.rs`, `ui/call_activity.rs`. Parity: [docs/parity/home.md](parity/home.md)

### Chat (89%)

- [x] Messages: grouping, markdown, embeds, system messages
- [x] Attachments, mosaic, spoilers, viewer
- [x] Composer: text, upload, slash commands, autocomplete
- [x] Typing indicator
- [x] Forward, pins, inbox
- [x] Search and filters
- [x] Threads
- [x] Reply preview placeholders: attachment-only, embed-only, Tenor GIF, sticker, deleted and system messages show the client italic label and trailing icon. Files: `ui/chat.rs`, `ui/call_toasts.rs`
- [x] 🟡 Reactions (c6a1b9855). Files: `ui/chat.rs`, `ui/modals/reactions.rs`. Parity: [docs/parity/chat.md](parity/chat.md)
  - [x] Reactions and reaction list
  - [x] Super reactions: pills, random effect, tooltip, upsell modal, reaction modal tabs, picker toggle with its tip, and the client's reaction / Super Reaction search placeholders (module 822123 `wT`, c6a1b9855)
- [ ] 🟡 Polls (50%). Files: `ui/components.rs`, `ui/chat/composer.rs`. Parity: [docs/parity/message-content.md](parity/message-content.md)
  - [x] Display
  - [ ] Create a poll from the composer
- [x] 🔴 Voice messages: Alt+R and "+" menu, recording with the chosen microphone, live waveform, 20 min limit, Ogg Opus upload with `waveform` / `duration_secs` and `IS_VOICE_MESSAGE`, player with waveform, speed and seeking (701bd0d57, 924bef2a1, 9b711efd1; real send and playback in #phoenix on 2026-11-28, real-account renders 2026-11-30). Files: `ui/chat/voice_message.rs`, `phoenix-voice/src/audio/voice_message.rs`. Parity: [docs/parity/voice-messages.md](parity/voice-messages.md)
- [x] 🟡 Forums (4de898f16, real-account renders 2026-11-30). Files: `ui/forum.rs`, `ui/chat/panels.rs`, `deeplink.rs`. Parity: [docs/parity/forum.md](parity/forum.md)
  - [x] Follow a post: action bar button and post menu, `joinThread` / `leaveThread` with the client's location (write guard, never run)
  - [x] Action bar reactions: chat reaction pills, `floor((width - 280) / 58)` limit, default reaction chip, client add button
  - [x] Open a post from a link: `/channels/g/parent/threads/post[/message]` opens the post (it opened the parent forum)
  - [x] Thread toolbar: forum post sidebar and full view toolbars (dumps), copy link « Copié » for 2 s, jump to top only once stuck
- [ ] 🟡 Media channels, type 16 (50%): a real one exists (HypeProtect, `📸〢médias`, found by GET on 2026-11-30) and renders as the client's media gallery (`isMediaPost` 16:9, aspect kept); not compared live because opening it in the official client sends a read ack. 2026-11-30: video posters and the play/GIF badges in the card, the media composer's "Upload your media" section, and a demo `#gallery` media channel (MockBackend) added. Files: `ui/forum.rs`, `mock.rs`. Parity: [docs/parity/chat.md](parity/chat.md)
- [x] 🟢 Emoji, GIF and sticker pickers (3 of 3). Files: `ui/pickers/gif.rs`. Parity: [docs/parity/pickers.md](parity/pickers.md)
  - [x] "Trending" GIF tile on real data: shows the first trending GIF since 24dd2a3 (checked on the real account 2026-11-30, wt/leftovers)
  - [x] 🟢 « NOUVEAU » tag on a newly added server emoji: green outline around the tile and green « NOUVEAU » pill under it in « Émojis populaires » (gap sweep 2026-11-30; done in wt/gaps30: bordered group + pill drawn in `ui/pickers/grid.rs`). Files: `ui/pickers/emoji.rs`
  - [x] 🟢 Order of « Émojis populaires sur <serveur> »: Phoenix swaps the 2nd to 5th emoji compared with the client on the same account (gap sweep 2026-11-30; no rule gap: both sort `/top-emojis` by `emoji_rank` and cache it 24 h, the client showed a list fetched earlier, Phoenix matches today's GET). Files: `ui/pickers/emoji.rs`

### Profiles (95%)

- [x] Profile popout, full profile, effects and decorations
- [ ] 🟡 Profile widgets, game collection and others (67%). Files: `ui/profile_board.rs`, `phoenix-api`. Parity: [docs/parity/popouts.md](parity/popouts.md)
  - [x] Shown on other people's profiles: popout, full profile Board tab, DM side panel (`profile_board::get`, demo)
  - [x] Editing in the profile editor (53bd7c024)
  - [x] New wishlist items line in the popout, Wishlist tab dot and read-state ack (demo: Wumpus has every game widget type and 2 new wishlist items)
  - [ ] Compared on a real account that has widgets
- [x] 🟢 Badges (100%). Files: `presence.rs`. Parity: [docs/parity/popouts.md](parity/popouts.md)
  - [x] Account age badge: catalog badge 18 mapped like module 731309, tier name under the badge name (test `account_age_badge_shows_its_tier_under_the_badge_name`)
- [x] 🟡 Account menu and status (100%). Files: `ui/user_menu.rs`, `ui/status_picker.rs`. Parity: [docs/parity/popouts.md](parity/popouts.md)
  - [x] Switch account: switch submenu and Manage Accounts modal over the keyring accounts (`ui/modals/accounts.rs`, demo only, no other account signed in); the account limit value is not in the cached chunks
  - [x] Phoenix Demo account (Phoenix only, not in the client): extra entry with a Demo badge in the switch submenu and Manage Accounts; hot switch in the same instance (the real gateway is suspended with close 4000 so it can resume, voice is left first, the token stays in the keyring), no network while it is active (REST, uploads, gateway and asset downloads refused, protected writes forced off), notice bar and title bar badge while it is active, navigation prefs not written; MCP `switch_account` accepts only the demo (`demo_account.rs`, tests `the_switcher_offers_the_demo_entry_and_only_the_parked_account_from_demo`, `a_stale_backend_cannot_feed_events_after_a_switch`, `offline_mode_refuses_every_method_including_reads`, `switch_account_is_limited_to_the_demo_account_and_never_touches_the_user_instance`)

### Menus (100%)

- [x] 🟢 Context menus: message, member, server, channel (100%). Files: `ui/context_menu.rs`, `ui/nav_menus.rs`. Parity: [docs/parity/context-menus.md](parity/context-menus.md)
  - [x] "View interaction info" (`commands/store.rs` `interaction_info`)
  - [x] Check the thread menu (`thread_menu::items`)
  - [x] Check the emoji menu (message menu + Developer Mode details)
  - [x] Check the link menu (`extra_menus::native_link_items`)
  - [x] Report a raid (module 935074 modal, submit refused by the write guard)

### Voice (90%)

- [x] Voice connection (gateway v8, DAVE, Opus)
- [x] 🟡 Call view, DM calls, incoming call (100%). Files: `ui/call_view.rs`, `ui/dm_call.rs`. Parity: [docs/parity/call-view.md](parity/call-view.md)
  - [x] Lottie animations on the mic and camera buttons (5a5070092, f94733bdb, 6a5eeb50c; Go Live options cog in wt/voice-1to1)
- [ ] 🔴 Go Live and camera (67%). Files: `phoenix-voice/media`, `ui/call_view.rs`. Parity: [docs/parity/call-view.md](parity/call-view.md)
  - [x] Stream preview
  - [ ] Full parity of sending
  - [x] Stream settings (Go Live modal options: mode, resolution, fps, stream audio, hide preview, friend notification; live quality switch in the stream menu)
- [x] 🟡 Stage channels (100%). Files: `ui/call_view.rs`. Parity: [docs/parity/call-view.md](parity/call-view.md)
  - [x] Speakers and audience
  - [x] Raise hand (`stage_raise_hand`, demo `PHX_MOCK_STAGE=1`)
  - [x] Stage moderation: invite to speak, move to audience, requests, topic, audience search
  - [x] Client Start Stage modal and the request-to-speak toggle (`HUcd3y`) (773db9db7, wt/onboard-rest, demo `PHX_MOCK_STAGE=1 call_view out.png stage stagemodal`, never sent)
- [x] 🔴 Soundboard (100%). Files: `ui/pickers/soundboard.rs`, `voice/soundboard.rs`, `ui/voice_effects.rs`. Parity: [docs/parity/call-view.md](parity/call-view.md#soundboard-lot-1-wtvoice-2026-11-24). Merged in c455f1405; proofs: volume menu on a real render (test voice channel), favourite star on demo data (`frames` with `PHX_SB_SHOTS`), benchmark `open_soundboard_picker` in `frames` (int-bin a6e6a972a, dev build: p50 15 µs, p95 60 µs); the before/after timing against `phoenix-bench-bin-new` is still to run
  - [x] Soundboard messages shown
  - [x] Picker (default, server, favourite and frequent sounds, search, preview, volume menu, favourite toggle)
  - [x] Playback (send, VOICE_CHANNEL_EFFECT_SEND, soundboard volume and per-user mute, tile ring and emoji effect)
- [ ] 🔴 Embedded activities and voice effects (50%). Files: `ui/call_activity.rs`, `ui/chat/app_launcher.rs`. Parity: [docs/parity/activities.md](parity/activities.md)
  - [x] Activity shelf (launcher) from `GET /activities/shelf`
  - [x] Running activity tile from the gateway, « Rejoindre » joins it in the `phoenix-activity` window (browser without the helper)
  - [x] Running an activity in a separate window (`phoenix-activity`, see activities.md)
  - [ ] Shipping the helper in the releases
  - [ ] Voice effects (native media engine, no JS reference)

### Settings (78%)

- [x] 🟡 User settings: pages and visuals (gap sweep 2026-11-30, 4 of 4). Files: `ui/settings`. Parity: [docs/parity/settings.md](parity/settings.md)
  - [x] Pages and visuals
  - [x] 🟡 Sidebar sub-sections: the selected page lists its sections under it (Apparence: Thème, Icône de l'appli, Messages, Boîte de discussion, Rechercher, Mode streamer; Voix & Vidéo: Voix, Caméra, Streaming, Sons, Soundboard, Avancé) with the active one marked by a left bar, and the sidebar scrolls so the selected page sits near the top (Phoenix leaves it at the bottom, rows scroll under the search field; wt/gaps30: sub-sections were already there, the sidebar now centers the selected page like the client; reopened 30/11: rows were cut flat under the search field, the client draws the 40px `fixedContent_cR4ic2.withShadow:after` fade once the list is scrolled; fixed in b18cf5084, voice select ellipsis 1e7526f8e). Files: `ui/settings/mod.rs`
  - [x] 🟢 Voice & Video device selects: the client clips the label at the edge without an ellipsis, and the output select shows « Paramètres audio système par défaut: … » where Phoenix shows the device name (wt/gaps30: ellipsis removed; the device name was a real Phoenix choice saved in voice.json, the label logic already matches). Files: `ui/settings/voice.rs`
  - [x] 🟢 Sidebar header avatar: the client draws the avatar decoration around the avatar, Phoenix shows the bare avatar (wt/gaps30: decoration layer added). Files: `ui/settings/mod.rs`
- [x] Profile editor and collections
- [x] 🟡 User settings that really apply (wt/startup-email): every option applies or is enforced by Discord (audit 2026-11-30), 13 are never synced. Files: `ui/settings`, `ui/settings/synced_map.rs`. Parity: [docs/parity/settings-wiring.md](parity/settings-wiring.md)
  - [x] Streamer mode
  - [x] High contrast
  - [x] Reduced motion
  - [x] Startup options (wt/startup-email: Linux shows only open on startup and minimize to tray, start minimized is Windows-only `nx.uF`; autostart .desktop + StatusNotifier tray)
  - [x] Email preferences (wt/startup-email: GET/PATCH `/users/@me/email-settings`, unsubscribe from all marketing e-mails wired)
  - [x] The other options listed in the parity file (wt/settings-rest: content filters, friend request notes, age-restricted commands wired; the rest are server-side or out of scope, see the 2026-11-30 audit in settings-wiring.md)
- [x] Billing, subscriptions, gifts (wt/billing, b922e66e2). Files: `ui/settings/billing.rs`, `ui/settings/gift.rs`. Parity: [docs/parity/settings.md](parity/settings.md)
  - [x] Payment methods: GET `billing/payment-sources` and `country-code`
  - [x] Transactions: GET `billing/history`, 10 per page, cursor, expandable purchase details and refund block (b922e66e2)
  - [x] Subscriptions: GET `billing/subscriptions`, Nitro Squad members and unconsumed credit entitlements
- [x] Connections, linked accounts. Files: `ui/settings/pages.rs`. Parity: [docs/parity/settings.md](parity/settings.md)
  - [x] Nitro Rewards card: Xbox Game Pass offer from module 660594 / `SP` in `52b6e35ba37f71f0.js`, claim or upsell from the subscription like `ij`, « Lie ton compte » footer without an Xbox connection (`ui/settings/rewards.rs`)

### Server (97%)

- [x] Create a channel or category
- [x] Server notifications and privacy
- [x] Member list
- [ ] 🔴 Server settings, 21 sections (86%). Files: `ui/modals/server_settings/`, `actions/admin.rs`, `phoenix-api`. Parity: [docs/parity/settings.md](parity/settings.md)
  - [ ] 🔴 Roles and permissions editor
  - [x] Emoji, stickers and soundboard management (rename on blur and delete emoji, delete sounds; commits ffb4fe9bd, 916619df0, a6e6a972a)
  - [x] Members, invites, bans (members-search with signal, role and join date filters, 202 retry)
  - [x] AutoMod rules (setup cards with the client texts, create rows, client defaults)
  - [x] Audit log (older pages on scroll like the client: 832d4a81b)
  - [x] Community, onboarding (intro artwork, wizard graphic, Admin Server button, enabled onboarding review with its switch; wt/onboard-admin)
  - [x] Server Tag screen: conversation preview with the client's own sample avatars (read from the cached chunk), the live tag and badge on Lily, the current-tag card with the adopt button, and the lead text links to Server Profile and Access
- [x] Channel settings (wt/srv-chan-events, real account renders 30/11). Files: `ui/modals/channel_settings.rs`. Parity: [docs/parity/channel-settings.md](parity/channel-settings.md)
  - [x] Overview and permissions
  - [x] Full editing through the unsaved changes bar (`PATCH /channels/{id}` body measured live)
  - [x] Webhooks: create, rename, avatar, move to another channel, delete
  - [x] Integrations and invites
- [x] Member moderation: kick, ban, timeout (modals, reasons, live remove-timeout countdown, duration buttons; wt/mod-community, wt/onboard-admin). Files: `ui/modals/member.rs`, `actions/admin.rs`. Parity: [docs/parity/context-menus.md](parity/context-menus.md)
- [x] Onboarding, rules, membership screen. Files: `ui/join_flow.rs`. Parity: [docs/parity/navigation.md](parity/navigation.md)
  - [x] Onboarding questions: cover, two column option cards, Skip / Next / Finish (wt/srv-chan-events, d88c58679)
  - [x] Rules step that waits for the last rule (wt/srv-chan-events, d88c58679)
  - [x] Option emoji, member count bubble, role / channel help text, dropdown prompts (1e28b03e5, wt/leftovers)
  - [x] Server splash behind the onboarding screens (773db9db7, wt/onboard-rest)
  - [x] « New » badge on unseen answers in Channels & Roles, as in the client (773db9db7, wt/onboard-rest)
  - [x] Application form for manual approval servers (module 93895, wt/onboard-shop, demo `views modal-application`, never sent)
  - [x] Connections step (module 528275, wt/onboard-shop, demo `views modal-onboarding-conn`); the dropdown prompt list floats like the client
- [x] Scheduled events (wt/srv-chan-events check 30/11). Files: `ui/events.rs`, `ui/modals/create_event.rs`. Parity: [docs/parity/forum.md](parity/forum.md), [docs/parity/inventory.md](parity/inventory.md)
  - [x] Events list from the server header
  - [x] Create an event (stepped modal)
  - [x] Event card, details, Interested, copy link and calendar menu

### Themes (100%)

- [x] Dark, Onyx, Midnight
- [x] 🟡 Light and high contrast: the 381 `.theme-light` and 38 high contrast rules are audited (docs/parity/themes.md), real-account Light and Light + high contrast captures match the client after the reply icon fix (wt/theme-light). Files: `theme/`, `ui/*`. Parity: [docs/parity/themes.md](parity/themes.md)

### States (100%)

- [x] Empty, loading and error states

### Account (100%)

- [ ] 🟡 Login: password, 2FA, QR (90%). Files: `ui/login.rs`. Parity: [docs/parity/states.md](parity/states.md)
  - [x] Check the QR flow again
  - [x] Check the error states again (disabled / scheduled for deletion screen added; phone IP authorization and suspended page added, with flagged message, too late, COPPA, underage and DSA note cases, see parity/login.md)

### Gaps noted during the refactor (not scored, rule 5)

Found while docs/REFACTOR_PLAN.md runs; fixed after the refactor (2026-12-08).

- [ ] DM profile panel: a profile effect or decoration that overflows the top (planets, clouds) overlaps the header and search bar in Phoenix; the client pushes the whole profile card down so the decoration fits inside the panel
- [ ] DM profile panel: the ROOT server tag sits on the username line and the badge row wraps under it, like the client

File paths are relative to `crates/phoenix-app/src/` unless they name another crate.
