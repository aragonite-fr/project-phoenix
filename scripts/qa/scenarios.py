import os
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from qa import (PREFIX, TEXT, VOICE, Run, StepFailed, clear_composer, find, focus_composer, get, last_row,
                mcp, menu_items, menu_pick, open_menu, own_row, pace, region_png, send, state, text_of, tree, wait_gone, wait_text)

RUN = time.strftime("%H%M%S")
TAG = f"{PREFIX} QA {RUN}"
ROUTE = f"/channels/@me/{TEXT}"

L_REPLY = ["Reply", "Répondre"]
L_EDIT = ["Edit Message", "Modifier le message"]
L_REACT = ["Add Reaction", "Ajouter une réaction"]
L_PIN = ["Pin Message", "Épingler le message"]
L_UNPIN = ["Unpin Message", "Désépingler le message"]
L_THREAD = ["Create Thread", "Créer un fil"]
L_DELETE = ["Delete Message", "Supprimer le message"]
L_POLL = ["Create Poll", "Créer un sondage"]


def zoom():
    return mcp("ui_tree", {"filter": "window"}).get("zoom", 1.0)


def open_channel():
    mcp("navigate", {"route": ROUTE})
    mcp("wait_for", {"state": {"channel.id": TEXT}, "timeout_ms": 15000})
    s = state()
    if get(s, "channel.id") != TEXT:
        raise StepFailed(f"route is {s.get('route')}")
    return f"#{get(s, 'channel.name')}, {s.get('messages')} messages"


def send_text():
    send(f"{TAG} text")
    wait_text(f"{TAG} text")
    if state().get("composer_text"):
        raise StepFailed("composer not cleared after send")


def typing_indicator():
    focus_composer()
    mcp("type_text", {"text": f"{TAG} typing"})
    time.sleep(2)
    t = state().get("composer_text") or ""
    clear_composer()
    if "typing" not in t:
        raise StepFailed(f"composer_text is {t!r}")
    return "typed without sending; own typing is not shown locally, check logs for POST /typing"


def mention():
    focus_composer()
    mcp("type_text", {"text": f"{TAG} mention @"})
    time.sleep(1)
    before = len(tree())
    mcp("type_text", {"text": "p"})
    time.sleep(1)
    after = tree()
    popup = [e for e in after if "autocomplete" in e["id"] or e["role"] in ("listbox", "option")]
    mcp("key", {"keys": "tab"})
    time.sleep(0.5)
    t = state().get("composer_text") or ""
    clear_composer()
    send(f"{TAG} mention test")
    wait_text(f"{TAG} mention")
    if "<@" not in t:
        raise StepFailed(f"tab after '@p' inserted no mention ({before}->{len(after)} elements); composer {t!r}")
    if not popup:
        return f"mention inserted ({t!r}) but the autocomplete popup is not in ui_tree"
    return f"autocomplete shown, composer after tab {t!r}"


def emoji():
    focus_composer()
    mcp("type_text", {"text": f"{TAG} emoji :smil"})
    time.sleep(1)
    popup = [e for e in tree() if "autocomplete" in e["id"] or e["role"] in ("listbox", "option")]
    clear_composer()
    send(f"{TAG} emoji 😀 :thumbsup:")
    wait_text(f"{TAG} emoji")
    row = own_row(f"{TAG} emoji")
    if ":thumbsup:" in (row.get("text") or ""):
        return "sent; content still holds :thumbsup: shortcode (check render in screenshot)"
    if not popup:
        raise StepFailed("emoji sent, but no autocomplete element for ':smil'")
    return "sent"


def reply():
    open_menu(own_row(f"{TAG} text"))
    menu_pick(L_REPLY)
    time.sleep(0.5)
    send(f"{TAG} reply")
    wait_text(f"{TAG} reply")


def edit():
    open_menu(own_row(f"{TAG} reply"))
    menu_pick(L_EDIT)
    time.sleep(0.5)
    mcp("key", {"keys": ["ctrl-a", "backspace"]})
    mcp("type_text", {"text": f"{TAG} edited"})
    mcp("key", {"keys": "enter"})
    wait_text(f"{TAG} edited")


def react():
    row = own_row(f"{TAG} text")
    open_menu(row)
    menu_pick(L_REACT, open_sub=True)
    time.sleep(0.5)
    sub = [e for e in menu_items() if "sub" not in e["id"]]
    before = {e["id"] for e in tree("message-reactions-")}
    if not sub:
        raise StepFailed("Add Reaction submenu has no items")
    picks = [e for e in sub if e["id"].endswith("-d1")] or sub
    mcp("click", {"id": picks[0]["id"]})
    time.sleep(2)
    after = [e for e in tree("message-reactions-") if e["id"] not in before]
    if not after:
        raise StepFailed("no new message-reactions element after picking a reaction")
    return f"reaction row {after[0]['id']}"


def unreact():
    rows = tree("message-reactions-")
    if not rows:
        raise StepFailed("no reaction row to click")
    r = max(rows, key=lambda e: e["bounds"][1])
    z = zoom()
    mcp("click", {"id": r["id"], "corner": "l", "dx": 20 * z})
    time.sleep(2)
    if any(e["id"] == r["id"] for e in tree("message-reactions-")):
        raise StepFailed(f"{r['id']} still shown after clicking our reaction")


def confirm_modal():
    mcp("wait_for", {"state": {"modal": True}, "timeout_ms": 4000})
    mcp("key", {"keys": "enter"})
    time.sleep(1.5)
    if state().get("modal"):
        mcp("key", {"keys": "escape"})
        raise StepFailed("confirmation modal still open after Enter")


def pin():
    open_menu(own_row(f"{TAG} text"))
    menu_pick(L_PIN)
    confirm_modal()
    open_menu(own_row(f"{TAG} text"))
    labels = [e.get("text") for e in menu_items()]
    mcp("key", {"keys": "escape"})
    if not any((l or "").lower() in [x.lower() for x in L_UNPIN] for l in labels):
        raise StepFailed(f"menu does not offer Unpin after pinning: {labels}")


def unpin():
    open_menu(own_row(f"{TAG} text"))
    menu_pick(L_UNPIN)
    confirm_modal()


ASSET = "/mnt/windata/project-phoenix/qa/assets/qa-image.png"


def upload():
    mcp("navigate", {"route": ROUTE})
    mcp("attach_file", {"path": ASSET})
    time.sleep(1.5)
    focus_composer()
    mcp("type_text", {"text": f"{TAG} upload"})
    pace()
    mcp("key", {"keys": "enter"})
    wait_text(f"{TAG} upload", timeout=30)
    row = own_row(f"{TAG} upload")
    acc = [e for e in tree("message-accessories-")]
    if not acc:
        raise StepFailed(f"message sent but no attachment element on screen ({row['id']})")


def slash_list():
    focus_composer()
    mcp("type_text", {"text": "/"})
    time.sleep(1.5)
    els = tree()
    popup = [e for e in els if "autocomplete" in e["id"] or "command" in e["id"] or e["role"] in ("listbox", "option")]
    shot_note = state().get("composer_text")
    mcp("key", {"keys": "escape"})
    clear_composer()
    if not popup:
        raise StepFailed(f"no command list element in ui_tree after '/' (composer {shot_note!r})")
    return f"{len(popup)} entries"


def thread():
    open_menu(own_row(f"{TAG} text"))
    menu_pick(L_THREAD)
    time.sleep(1)
    mcp("type_text", {"text": f"{TAG} thread"})
    mcp("key", {"keys": "enter"})
    rows = []
    t0 = time.time()
    while not rows and time.time() - t0 < 12:
        time.sleep(1)
        rows = [e for e in tree() if e["id"].startswith("thread-msg-") and e["role"] == "message"]
    s = state()
    if not rows:
        raise StepFailed(f"no thread-msg-* rows in the thread panel; route {s.get('route')}")
    starter = [e for e in rows if f"{TAG} text".lower() in text_of(e)]
    return f"{len(rows)} thread messages, starter {'shown' if starter else 'absent'}, route {s.get('route')}"


def poll():
    mcp("navigate", {"route": ROUTE})
    time.sleep(1)
    z = zoom()
    mcp("click", {"id": "composer", "corner": "l", "dx": 28 * z})
    time.sleep(1)
    labels = [e.get("text") for e in menu_items()]
    if not labels:
        raise StepFailed("composer + button opened no menu")
    menu_pick(L_POLL)
    mcp("wait_for", {"state": {"modal": True}, "timeout_ms": 4000})
    mcp("type_text", {"text": f"{TAG} poll?"})
    mcp("key", {"keys": "tab"})
    mcp("type_text", {"text": "yes"})
    mcp("key", {"keys": "tab"})
    mcp("type_text", {"text": "no"})
    region = "modal-card"
    mcp("screenshot", {"id": region, "path": os.path.join(OUT, "poll-modal.png")})
    mcp("key", {"keys": "ctrl-enter"})
    time.sleep(3)
    if state().get("modal"):
        mcp("key", {"keys": "escape"})
        raise StepFailed("poll modal still open after ctrl-enter (no way to post found)")
    wait_text(f"{TAG} poll")


PANEL_X = {"mute": 0.576, "deafen": 0.745}


def panel_crop(path, b):
    from PIL import Image
    im = Image.open(path)
    w = mcp("ui_tree", {"filter": "window"})["elements"][0]["bounds"][2]
    k = im.width / w
    return im.crop(tuple(int(v * k) for v in (b[0], b[1], b[0] + b[2], b[1] + b[3]))).tobytes()


def toggle(slot, name):
    b = find(lambda e: e["id"] == "user-panel")[0]["bounds"]
    pa, pb = os.path.join(OUT, f"{name}-before.png"), os.path.join(OUT, f"{name}-after.png")
    mcp("screenshot", {"path": pa})
    mcp("click", {"x": b[0] + b[2] * PANEL_X[slot], "y": b[1] + b[3] / 2})
    time.sleep(1)
    mcp("screenshot", {"path": pb})
    if panel_crop(pa, b) == panel_crop(pb, b):
        raise StepFailed(f"user panel unchanged after {name} click")


def mute():
    toggle("mute", "mute")


def deafen():
    toggle("deafen", "deafen")


def voice_rows():
    return [e for e in tree() if e["role"] in ("voice_user", "voice") or "voice" in e["id"]]


def join_voice():
    row = find(lambda e: e["id"] == f"channels___{VOICE}")
    for dy in [300] * 30 + [-300] * 60:
        if row:
            break
        mcp("scroll", {"id": "sidebar", "delta_y": dy})
        time.sleep(0.2)
        row = find(lambda e: e["id"] == f"channels___{VOICE}")
    if not row:
        raise StepFailed("test voice channel row not on screen")
    before = len(voice_rows())
    mcp("click", {"id": row[0]["id"]})
    time.sleep(5)
    after = len(voice_rows())
    if after <= before:
        raise StepFailed(f"no voice user row added under the channel ({before}->{after})")


def leave_voice():
    z = zoom()
    before = len(voice_rows())
    mcp("click", {"id": "user-panel", "corner": "tr", "dx": -24 * z, "dy": -30 * z})
    time.sleep(3)
    if len(voice_rows()) >= before:
        raise StepFailed("still in voice after clicking the disconnect button position")


def cleanup():
    mcp("navigate", {"route": ROUTE})
    time.sleep(2)
    deleted = 0
    for _ in range(12):
        rows = [e for e in tree("chat#") if e["role"] == "message" and f"qa {RUN}".lower() in text_of(e)]
        if not rows:
            break
        r = max(rows, key=lambda e: e["bounds"][1])
        open_menu(r)
        try:
            menu_pick(L_DELETE)
            confirm_modal()
            deleted += 1
        except StepFailed:
            mcp("key", {"keys": "escape"}, check=False)
            break
        time.sleep(3)
    left = [e.get("text") for e in tree("chat#") if f"qa {RUN}".lower() in text_of(e)]
    if left:
        raise StepFailed(f"deleted {deleted}, still on screen: {left[:3]}")
    return f"deleted {deleted}"


BLOCKERS = ("403", "429", "captcha")
LOG_WINDOW = 2000


def log_lines():
    return (mcp("logs", {"lines": LOG_WINDOW}) or {}).get("lines", [])


class LogCursor:
    def __init__(self, fetch=log_lines):
        self.fetch = fetch
        lines = fetch()
        self.anchor = lines[-1] if lines else None

    def new_lines(self):
        lines = self.fetch()
        if self.anchor is None:
            fresh = lines
        else:
            try:
                ix = len(lines) - 1 - lines[::-1].index(self.anchor)
            except ValueError:
                raise StepFailed("log cursor lost, more than the readable window since the last check")
            fresh = lines[ix + 1:]
        if lines:
            self.anchor = lines[-1]
        return fresh

    def guard(self):
        hit = [l for l in self.new_lines() if any(b in l.lower() for b in BLOCKERS)]
        if hit:
            raise StepFailed(f"stopped on blocker: {hit[-1][:200]}")


def speaking_on():
    return [e for e in tree() if "speaking" in (e.get("id", "") + " " + e.get("role", "")).lower()]


def check_voice_target():
    open_channel()
    row = find(lambda e: e["id"] == f"channels___{VOICE}")
    for dy in [300] * 30 + [-300] * 60:
        if row:
            break
        mcp("scroll", {"id": "sidebar", "delta_y": dy})
        time.sleep(0.2)
        row = find(lambda e: e["id"] == f"channels___{VOICE}")
    if not row:
        raise StepFailed(f"voice row channels___{VOICE} missing")


def voice_qa_node():
    if not os.environ.get("PHX_QA_CAPTURE_NODE"):
        raise StepFailed("PHX_QA_CAPTURE_NODE is not set, refusing to join with a mic")
    s = state()
    if "qa_capture_node" in s and s["qa_capture_node"] is not True:
        raise StepFailed("the host has no PHX_QA_CAPTURE_NODE, refusing to join with a mic")
    host_checked = "qa_capture_node" in s
    logs = LogCursor()
    check_voice_target()
    logs.guard()
    pace()
    join_voice()
    logs.guard()
    for _ in range(30):
        logs.guard()
        if speaking_on():
            break
        time.sleep(1)
    else:
        raise StepFailed("speaking indicator never lit")
    sound = "skipped"
    pace()
    if find(lambda e: e["id"] == "voice-soundboard"):
        mcp("click", {"id": "voice-soundboard"})
        time.sleep(1)
        logs.guard()
        tiles = sorted(e["id"] for e in tree() if e["id"].startswith("sb-sound-"))
        if tiles:
            pace()
            mcp("click", {"id": tiles[0]})
            sound = "one sound"
        mcp("key", {"keys": "escape"}, check=False)
        logs.guard()
    pace()
    leave_voice()
    logs.guard()
    return f"joined, spoke, soundboard {sound}, left" + ("" if host_checked else " (host state has no qa_capture_node)")


OUT = sys.argv[1] if len(sys.argv) > 1 else time.strftime("/mnt/windata/project-phoenix/qa/%Y%m%d-%H%M")

STEPS = [
    ("open-channel", open_channel),
    ("send-text", send_text),
    ("typing", typing_indicator),
    ("mention", mention),
    ("emoji", emoji),
    ("reply", reply),
    ("edit", edit),
    ("react", react),
    ("unreact", unreact),
    ("pin", pin),
    ("unpin", unpin),
    ("upload-image", upload),
    ("slash-list", slash_list),
    ("thread-create", thread),
    ("poll-create", poll),
    ("delete-own", cleanup),
    ("mute", mute),
    ("deafen", deafen),
    ("join-voice", join_voice),
    ("leave-voice", leave_voice),
    ("undeafen", deafen),
    ("unmute", mute),
    ("voice_qa_node", voice_qa_node),
]

if __name__ == "__main__":
    only = set(os.environ.get("PHX_QA_ONLY", "").split(",")) - {""}
    voice = {"mute", "deafen", "join-voice", "leave-voice", "undeafen", "unmute", "voice_qa_node"}
    skip = voice if os.environ.get("PHX_QA_VOICE") != "1" else set()
    run = Run(OUT)
    for name, fn in STEPS:
        if name in skip:
            continue
        if not only or name in only:
            run.step(name, fn)
    print("report:", run.report())
    sys.exit(0 if all(r[2] for r in run.results) else 1)
