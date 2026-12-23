# Real-account QA scenarios

`scripts/qa/run.sh [out dir]` starts the real-account QA host (`PHX_QA_REAL=1`, see docs/AUTOMATION.md), runs `scenarios.py` through `phoenix-mcp`, and closes the host. Output goes to `/mnt/windata/project-phoenix/qa/<date>/` by default: one screenshot per step, `report.md` and `report.json` (private data, never commit or post them).

The runner reads `~/.config/phoenix-test/salons` (or the absolute path in `PHX_TEST_SALONS`) before starting the host. Set `TEXTE`, `GENERAL` and `VOCAL` once each as `KEY=id`, with three distinct nonzero channel IDs. Text scenarios use `TEXTE` and voice scenarios use `VOCAL`. Messages start with `[Test Phoenix] QA <hhmmss>`, sends are spaced by `PHX_QA_GAP` seconds (default 30), and the run deletes only the messages it sent. The mic is muted and the headset deafened before joining voice.

Steps: open channel, send text, typing, mention, emoji, reply, edit, react, unreact, pin, unpin, upload image, slash command list, thread create, poll create, delete own messages, mute, deafen, join voice, leave voice, undeafen, unmute. `PHX_QA_ONLY=send-text,edit` runs a subset.

Voice steps only run with `PHX_QA_VOICE=1`. The QA host forbids every capture device (mic, camera, screen) before it logs in, so joining voice never opens a real device. Uploads use `attach_file`, which only accepts files under `/mnt/windata/project-phoenix/qa/assets/` (the run uses `qa-image.png` there).
