# MCP + CDP sweep (scripts/compare/mcp_cdp.py --real)

Run on 30/11 against the official client at 1280x700, dpr 1.5, theme-dark midnight, on a read server channel. Overlays use `--open` (see docs/AUTOMATION.md): the client opens it by click / right-click, Phoenix opens the same one through `real_shots` `PHX_OPEN` / `PHX_PROFILE`, and each side is boxed by the largest region that changed against a shot taken before opening.

| view | max delta before | after | status |
| --- | --- | --- | --- |
| server channel layout (guilds, sidebar, chat, members) | 0.7 px | — | ✅ |
| sidebar rows | dw 9 | — | artefact: Discord measures the `li` without the scroller gutter |
| chat box | dw -17, dh -16 | — | artefact: messagesWrapper includes the scrollbar and composer gap |
| member list rows | dy up to 196 | — | not comparable: live activities changed between captures |
| emoji picker | 1.3 px | — | ✅ (last frecency tile differs: data) |
| GIF picker | 1.3 px | — | ✅ |
| sticker picker | 1.3 px | — | ✅ |
| user settings shell | 3 px by DOM rect (client frozen at its scale 0.9 open animation in CDP shots) | — | ✅ 40,40,1200x620 on both sides (offsetWidth/Height) |
| channel context menu | dh 2.7 | dh ~0 expected | ✅ fixed: separators and the menu inset are 1 device px in the client (0.667 CSS px at dpr 1.5, `separator_M3qk4j`, menu border 0.666667px), Phoenix used 1 CSS px (6 separators + inset = 2.67 px). Checked 2026-12-26 on the demo at 1.5 (`ui_tree` bounds, no capture kept): separators 0.667 CSS px high and 16.667 px pitch, row x = menu x + 8.67, rows 34 / 36 / 52, the client values of context-menus.md (`vanilla-menu-channel.json`, live `guild-context` 2026-12-02) |
| guild context menu | same as channel menu | — | same fix |
| member context menu | content differs | — | needs `usermenu:<user id>` (added to real_shots in this lot) for a same-user rerun |
| own profile popout (avatar in the user panel) | 0.7 px | — | ✅ |
| member profile popout | width 304 = 304 | — | display name colours: fixed (client contrast-adjusts against BACKGROUND_BASE_LOW of the profile theme scope, module 16371; Phoenix used the app theme so #000000 became grey). ✅ wishlist "N new items" card (module 573238 + 419731: count of wishlist items whose `added_at` is after `profile_read_state.sections.wishlist.acked_at` from `GET /users/{id}/profile`; row `newContentRow_mgabta` flex gap 8 padding 8 on the profile overlay, 8px `indicatorDot md primary` `--badge-primary-background`, body-xs/medium, string `wKJfIg`; placed after the bio as in chunk 094662; opens the Wishlist tab; tab dot `newContentDot_y4ZEM5` margin-left 4; viewing the tab acks with `PUT /users/@me/profile-read-states/{id}` `{sections:["wishlist"]}` (module 658946) through the write guard). Demo: Wumpus. Server tag wrap: font fallback width only |
| inbox | ≤1 px | — | ✅ geometry; a mention inside an app embed shows "@Utilisateur inconnu": the user is not in `message.mentions` (embed text), the client knows it from its long-lived cache; probable cold-cache artefact of real_shots, not fixed |
| other settings pages, Friends tabs, search popout, other channels | not run | — | to do with `--open settings:<label>` and `--phoenix-open settings:<Page>` |

Tool notes: the client keeps open animations frozen in CDP shots when its window is not focused (modal stays at `scale(0.9)`, opacity 0), so measure modal frames with offset sizes, not screenshots. Phoenix places popouts and menus at fixed points in `real_shots`, so dx/dy of overlays are not meaningful; compare sizes and inner offsets.

30/11 evening, tool fixes: the client keeps modal open animations frozen (inline `opacity: 0; transform: scale(0.9)`) while its window is not focused; `--open` now finishes `document.getAnimations()` and clears those inline values before measuring and capturing (visual only, nothing sent). Menus in `real_shots` open at the client's click point (`PHX_MENU_X/Y`), the member menu takes a user id. Escape sometimes does not close settings: the script falls back to the modal's Close button and refuses to start when an overlay is already open.

Stopped at 20:30: the client stopped answering `Runtime.evaluate` (8 s timeouts, even `1+1`) during a settings pass. Settings pages captured before the animation fix (Appearance, Accessibility, Voice, Notifications, Language, Data and privacy) are not usable; rerun once the client answers again.
