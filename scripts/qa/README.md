# Real-account QA scenarios

`scripts/qa/run.sh [out dir]` starts the real-account QA host (`PHX_QA_REAL=1`, see docs/AUTOMATION.md), runs `scenarios.py` through `phoenix-mcp`, and closes the host. Output goes to `/mnt/windata/project-phoenix/qa/<date>/` by default: one screenshot per step, `report.md` and `report.json` (private data, never commit or post them).

The runner reads `~/.config/phoenix-test/salons` (or the absolute path in `PHX_TEST_SALONS`) before starting the host. Set `TEXTE`, `GENERAL` and `VOCAL` once each as `KEY=id`, with three distinct nonzero channel IDs. `VOCAL2` is an optional fourth key, distinct from the others: a second voice channel that may only be joined through the gateway. `ACTIVITE` is an optional application ID, the only activity that may be launched, joined or left, in `VOCAL` only. Text scenarios use `TEXTE` and voice scenarios use `VOCAL`. Messages start with `[Test Phoenix] QA <hhmmss>`, sends are spaced by `PHX_QA_GAP` seconds (default 30), and the run deletes only the messages it sent. The mic is muted and the headset deafened before joining voice.

Steps: open channel, send text, typing, mention, emoji, reply, edit, react, unreact, pin, unpin, upload image, slash command list, thread create, poll create, delete own messages, mute, deafen, join voice, leave voice, undeafen, unmute. `PHX_QA_ONLY=send-text,edit` runs a subset.

Voice steps only run with `PHX_QA_VOICE=1`. The QA host forbids every capture device (mic, camera, screen) before it logs in, so joining voice never opens a real device. Uploads use `attach_file`, which only accepts files under `/mnt/windata/project-phoenix/qa/assets/` (the run uses `qa-image.png` there).

## AT-SPI demo check

Run `scripts/qa/a11y.sh` to build the debug binary offline and check its accessible tree in an isolated English demo session. Set `CARGO_TARGET_DIR` to reuse an existing build. The runner needs Xvfb, xauth, xdotool, dbus-run-session, gdbus, at-spi-bus-launcher and the Atspi 2.0 GI bindings for system Python.

The runner disables update checks and leaves the window at its original size. The initial report checks both sidebars as soon as the focused window exposes the message list, an article and the message input. It reports each of these five results, then the names of the header buttons (threads, notifications, pins, member list) and of the message bar buttons.

With `scripts/qa/a11y.sh --partial`, the runner checks both sidebars after clicking the input (`after focus`), hovering a visible message (`after hover`) and typing one letter (`after typing`). A missing sidebar at any stage leaves the remaining checks running and makes the command exit nonzero, even if the sidebar reappears. A missing initial message element or a failed run also returns nonzero.

With `scripts/qa/a11y.sh --menu`, the runner hovers a visible message and checks the `Add Reaction` and `More` buttons, then right-clicks it and checks that the context menu exposes a menu with the `Reply` and `Copy Text` items.

With `scripts/qa/a11y.sh --social`, the runner opens the Friends tabs, Add Friend, the message requests (`PHX_MOCK_REQUESTS`), a direct message with its profile panel, the new message window and every inbox tab (the `PHX_MOCK_A11Y` messages are bookmarked). It fails on a missing control, on any control or clickable node without a name, and if spoiler text is exposed.

With `scripts/qa/a11y.sh --chat`, the runner opens the showcase and general text channels (scrolling up through their history) and then the help forum, checks a few expected controls and fails on any button, link, check box or clickable node without a name. In this mode the mock adds messages (`PHX_MOCK_A11Y`) with repeated component ids, repeated attachments and hidden spoilers; it also searches them and fails if spoiler text is exposed.

With `scripts/qa/a11y.sh --pickers`, the runner opens the emoji, sticker and GIF pickers, the skin tones, the app launcher, emoji and command autocomplete, the search popout, results, sort menu, filters and date calendar, the quick switcher, the attach menu, the schedule window, the announcement composer (`PHX_MOCK_ANNOUNCE`), the soundboard in a mock voice channel and the emoji and sticker popouts. It expects named elements on each screen and fails on any button, link, check box, radio button, combo box, text entry, menu item or clickable node without a name. The soundboard preview and favorite buttons only exist while a sound is hovered and are not checked.

With `scripts/qa/a11y.sh --usage`, the runner listens to the AT-SPI `announcement`, `focused` and `text inserted` events, writes a message in the general channel, reaches it with Shift+Tab and deletes it with Backspace then Enter, twice. It fails unless each deletion sends a `message deleted` announcement and removes the message. The focus and text events are only reported. It also sends a link next to a hidden spoiler and expects a named link node without any spoiler text, opens Logged-in Devices and goes back through the breadcrumb link, opens Profiles and expects the focus to be inside the User Settings dialog, edits one of its own messages with Up and expects a named field that reads the text and saves it with Enter, and expects an action on a search filter field to open its list and keep the picked value.

Limit, for every mode: an element that has no AccessKit role is not in the tree, so none of these checks can detect it, even when it has a click handler. Look for new `on_click` and `on_mouse_down` handlers in the code.
