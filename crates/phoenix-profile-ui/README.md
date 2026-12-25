# phoenix-profile-ui

Profile popouts, panels and editor pieces: bio, notes, games, profile backgrounds and effects.

## Contents

- `status_view.rs`: the account popout above the user panel (profile header, status, orbs, accounts and copy rows), generic over `StatusViewHost: StatusHost + HeaderHost + ToolbarHost + ShopHost`.
`app_directory.rs` (App Directory profile page: parsing of the directory JSON, permission order and labels, banner, carousel, overview, commands, data access, similar apps, the « Add App » button handed to the host, generic over `AppProfileHost`), `bio.rs`, `note.rs`, `games.rs`, `profile_bg.rs`, `fx.rs`, `toolbar.rs` (custom status bubble, react/reply toolbar and toast, custom status details for replies, generic over `ToolbarHost`), `voice.rs` (voice channel card, generic over `VoiceCardHost`), `roles.rs` (role pills, role dot, add/remove role buttons, generic over `RolesHost`), `sections.rs` (member since, connections, wishlist and mutual rows, generic over `SectionsHost`), `profile_view.rs` (user popout card and full profile modal composition, recent games, banner buttons and roles section, generic over `ProfileViewHost`), `card.rs` (popout and full profile modal shells, tabs, tab bar and panel scrollers, close and message buttons, generic over `CardHost`), `editor.rs` (profile editor leaves: swatches, colour maths for the themed gradient button, tiles, overlay and section labels, bio link markup, badges row, styles panel slide timing, unsaved changes bar), `editor_view.rs` (profile editor styles panel, scope switcher, preview card, tabs and page or modal layout, generic over `EditorHost`; saving and fetching stay in the app), `game_draft.rs` (new game widget cards in the editor: game search picker, suggestions, widget request body, generic over `EditorHost`), `collectible_picker.rs` (profile editor collectibles picker: decoration, effect, frame and nameplate tiles, the live preview card, apply and cancel, generic over `PickerHost` = `EditorHost + StatusHost`), `status_picker.rs` (account popout menus: status, accounts and Orbs wallet submenus, menu rows and groups, status labels, generic over `StatusHost`; the popout card itself stays in the app). Also `parts.rs` (popout geometry and shared parts), `bot.rs` (bot profile and `BotHost`), `dm_panel.rs` (DM profile panel and `DmPanelHost`), `board.rs`, `widgets.rs`, `fade_image.rs`.
- `dm_view.rs`: the DM profile side panel (activity cards, friend and game requests, blocked, private and provisional notices, hidden panel), generic over `DmProfileHost`; profile fetching stays in the app.

## Dependencies

- Uses: `phoenix-backend`, `phoenix-base`, `phoenix-chat-ui`, `phoenix-host`, `phoenix-i18n`, `phoenix-media`, `phoenix-members-ui`, `phoenix-modals-ui`, `phoenix-model`, `phoenix-server-pages-ui`, `phoenix-text`, `phoenix-theme`, `phoenix-ui-kit`, `phoenix-settings-ui`.
- Used by: `phoenix-app`.

## Testing

Has unit tests next to the code. Builds and tests go through the integrator (`phoenix-submit`), not a local cargo run. The crate's own tests are `cargo test -p phoenix-profile-ui`.

## Owner zone

Profile. Architecture overview: [docs/ARCHITECTURE.md](../../docs/ARCHITECTURE.md).
- `role_picker`: the add-role popover on profiles, generic over `RolesHost`.
- `editor_flow.rs`: profile editor loading, scope switch, reset and save, generic over `EditorFlowHost`.
