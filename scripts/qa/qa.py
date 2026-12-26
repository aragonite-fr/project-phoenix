import json
import os
import re
import subprocess
import time

MCP = os.environ.get("PHX_MCP", os.path.expanduser("~/discord-phoenix/int-bin/phoenix-mcp"))
PREFIX = "[Test Phoenix]"
MIN_GAP = 30.0
UNICODE_WHITESPACE = (
    " \t\n\v\f\r\x85\xa0\u1680\u2000\u2001\u2002\u2003\u2004\u2005\u2006\u2007"
    "\u2008\u2009\u200a\u2028\u2029\u202f\u205f\u3000"
)


def load_channels(path):
    required = ("TEXTE", "GENERAL", "VOCAL")
    keys = (*required, "VOCAL2", "ACTIVITE")
    channels = {}
    with open(path, "rb") as source:
        data = source.read(4097)
    if len(data) > 4096:
        raise ValueError("test channel configuration exceeds 4 KiB")
    try:
        content = data.decode("utf-8")
    except UnicodeDecodeError:
        raise ValueError("test channel configuration is not UTF-8") from None
    lines = content.removesuffix("\n").split("\n") if content else []
    for number, line in enumerate(lines, 1):
        line = line.strip(UNICODE_WHITESPACE)
        if not line:
            continue
        key, sep, value = line.partition("=")
        key = key.strip(UNICODE_WHITESPACE)
        if not sep:
            word = re.split(f"[{UNICODE_WHITESPACE}]", line, maxsplit=1)[0]
            label = word if word in keys else "<unknown>"
            raise ValueError(f"line {number}, key {label}: missing '='")
        if key not in keys:
            label = key if re.fullmatch(r"[A-Za-z][A-Za-z0-9_]*", key) else "<unknown>"
            raise ValueError(f"line {number}, key {label}: unknown key")
        if key in channels:
            raise ValueError(f"line {number}, key {key}: duplicate key")
        value = value.strip(UNICODE_WHITESPACE)
        channel = value.lstrip("0")
        if not re.fullmatch(r"[0-9]+", channel) or len(channel) > 20 or int(channel) >= 2**64:
            raise ValueError(f"line {number}, key {key}: expected a nonzero channel ID")
        if channel in channels.values():
            raise ValueError(f"line {number}, key {key}: channel ID already assigned")
        channels[key] = channel
    for key in required:
        if key not in channels:
            raise ValueError(f"line {len(lines) + 1}, key {key}: missing key")
    return channels


def configured_channels():
    path = os.environ.get("PHX_TEST_SALONS", "")
    if not os.path.isabs(path):
        home = os.environ.get("HOME", "")
        if os.environ.get("PHOENIX_DATA_DIR") or not os.path.isabs(home):
            raise SystemExit("test channel configuration path unavailable: set PHX_TEST_SALONS")
        path = os.path.join(home, ".config/phoenix-test/salons")
    try:
        return load_channels(path)
    except (OSError, ValueError) as error:
        raise SystemExit(f"cannot load test channels: {error}") from None


CHANNELS = configured_channels()
TEXT = CHANNELS["TEXTE"]
VOICE = CHANNELS["VOCAL"]


def gap_from(raw):
    try:
        v = float(raw)
    except (TypeError, ValueError):
        return MIN_GAP
    return v if v >= MIN_GAP else MIN_GAP


GAP = gap_from(os.environ.get("PHX_QA_GAP", "30"))


class StepFailed(Exception):
    pass


def mcp(tool, args=None, check=True):
    cmd = [MCP, "call", tool] + ([json.dumps(args)] if args is not None else [])
    r = subprocess.run(cmd, capture_output=True, text=True, timeout=180)
    if r.returncode != 0:
        if check:
            raise StepFailed(f"{tool}: {(r.stderr or r.stdout).strip()[:300]}")
        return None
    try:
        return json.loads(r.stdout)
    except ValueError:
        return r.stdout


def tree(filt=None):
    return mcp("ui_tree", {"filter": filt} if filt else {})["elements"]


def find(pred, filt=None):
    return [e for e in tree(filt) if pred(e)]


def text_of(e):
    return (e.get("text") or "").lower()


def chat_rows():
    return [e for e in tree("chat#") if e["role"] == "message"]


def last_row():
    rows = chat_rows()
    if not rows:
        raise StepFailed("no message rows on screen")
    return max(rows, key=lambda e: e["bounds"][1])


def own_row(marker):
    rows = [e for e in chat_rows() if marker.lower() in text_of(e)]
    if not rows:
        raise StepFailed(f"no message containing {marker!r} on screen")
    return max(rows, key=lambda e: e["bounds"][1])


def wait_text(marker, timeout=15):
    t0 = time.time()
    while time.time() - t0 < timeout:
        if any(marker.lower() in text_of(e) for e in chat_rows()):
            return True
        time.sleep(0.5)
    raise StepFailed(f"{marker!r} did not show up in the chat within {timeout}s")


def wait_gone(marker, timeout=15):
    t0 = time.time()
    while time.time() - t0 < timeout:
        if not any(marker.lower() in text_of(e) for e in chat_rows()):
            return True
        time.sleep(0.5)
    raise StepFailed(f"{marker!r} is still in the chat after {timeout}s")


def menu_items():
    return [e for e in tree("menu-") if e["role"] == "menuitem"]


def menu_pick(labels, open_sub=False):
    want = [l.lower() for l in labels]
    items = menu_items()
    for e in items:
        if text_of(e) in want or any(text_of(e).startswith(w) for w in want):
            mcp("hover" if open_sub else "click", {"id": e["id"]})
            return e
    names = [e.get("text") for e in items]
    mcp("key", {"keys": "escape"}, check=False)
    raise StepFailed(f"menu has no {labels[0]!r}; items: {names}")


def open_menu(row):
    mcp("right_click", {"id": row["id"]})
    mcp("wait_for", {"state": {"menus.message": True}, "timeout_ms": 4000})


def focus_composer():
    mcp("click", {"id": "composer"})


def clear_composer():
    focus_composer()
    mcp("key", {"keys": ["ctrl-a", "backspace"]})


_last_action = [0.0]


def pace():
    wait = GAP - (time.time() - _last_action[0])
    if wait > 0:
        time.sleep(wait)
    _last_action[0] = time.time()


def send(text):
    pace()
    focus_composer()
    mcp("type_text", {"text": text})
    mcp("key", {"keys": "enter"})


def state():
    return mcp("state")


def get(d, dotted):
    for k in dotted.split("."):
        if not isinstance(d, dict):
            return None
        d = d.get(k)
    return d


def region_png(eid, path):
    mcp("screenshot", {"id": eid, "path": path})
    with open(path, "rb") as f:
        return f.read()


class Run:
    def __init__(self, out):
        self.out = out
        self.results = []
        os.makedirs(out, exist_ok=True)

    def step(self, name, fn):
        n = len(self.results) + 1
        shot = os.path.join(self.out, f"{n:02d}-{name}.png")
        t0 = time.time()
        try:
            note = fn() or ""
            ok = True
        except StepFailed as e:
            ok, note = False, str(e)
        except Exception as e:
            ok, note = False, f"{type(e).__name__}: {e}"
        try:
            mcp("screenshot", {"path": shot})
        except Exception:
            shot = "(no screenshot)"
        self.results.append((n, name, ok, note, shot, time.time() - t0))
        print(f"{'PASS' if ok else 'FAIL'} {n:02d} {name}: {note} [{shot}]", flush=True)
        return ok

    def report(self):
        lines = ["| # | step | result | note | screenshot |", "| --- | --- | --- | --- | --- |"]
        for n, name, ok, note, shot, _ in self.results:
            lines.append(f"| {n} | {name} | {'pass' if ok else 'FAIL'} | {note.replace('|', '/')} | {shot} |")
        path = os.path.join(self.out, "report.md")
        with open(path, "w") as f:
            f.write("\n".join(lines) + "\n")
        with open(os.path.join(self.out, "report.json"), "w") as f:
            json.dump([dict(n=n, step=s, ok=o, note=t, shot=p) for n, s, o, t, p, _ in self.results], f, indent=1)
        return path
