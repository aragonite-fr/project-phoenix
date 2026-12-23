import argparse
import os
import signal
import subprocess
import sys
import time

import gi

gi.require_version("Atspi", "2.0")
from gi.repository import Atspi, GLib


SIDEBARS = ("Servers sidebar", "Channels")
MESSAGES = "Messages in …"
MESSAGE_ELEMENTS = (MESSAGES, "Article", "Message input")
HEADER_BUTTONS = tuple(f"button: {name}" for name in ("Threads", "Notification Settings", "Pinned Messages"))
MEMBER_BUTTONS = ("button: Show Member List", "button: Hide Member List")
COMPOSER_BUTTONS = tuple(f"button: {name}" for name in ("Upload a File", "Gift Nitro", "GIFs", "Stickers", "Emoji", "Apps"))
BUTTONS = (*HEADER_BUTTONS, "Member list button", *COMPOSER_BUTTONS)
CHECKS = (*SIDEBARS, *MESSAGE_ELEMENTS, *BUTTONS)
HOVER_BUTTONS = ("button: Add Reaction", "button: More")
MENU_ENTRIES = ("Menu", "menu item: Reply", "menu item: Copy Text")


def children(node):
    return (node.get_child_at_index(i) for i in range(node.get_child_count()))


def snapshot(desktop, pid):
    context = GLib.MainContext.default()
    while context.pending():
        context.iteration(False)
    desktop.clear_cache()
    found = {}
    for app in children(desktop):
        if not app or app.get_process_id() != pid:
            continue
        app.set_cache_mask(Atspi.Cache.NONE)
        pending = [app]
        while pending:
            node = pending.pop()
            name = node.get_name() or ""
            role = node.get_role()
            if name in SIDEBARS:
                found[name] = node
            elif name.startswith("Messages in ") and name.removeprefix("Messages in ").strip():
                found[MESSAGES] = node
            elif role == Atspi.Role.ARTICLE:
                found.setdefault("Article", []).append(node)
            elif role == Atspi.Role.ENTRY and name.startswith("Message "):
                found["Message input"] = node
            elif role == Atspi.Role.PUSH_BUTTON:
                found[f"button: {name}"] = node
                if f"button: {name}" in MEMBER_BUTTONS:
                    found["Member list button"] = node
            elif role == Atspi.Role.MENU:
                found["Menu"] = node
            elif role == Atspi.Role.MENU_ITEM:
                found[f"menu item: {name}"] = node
            pending.extend(child for child in children(node) if child)
        break
    return found


def xdo(*args):
    subprocess.run(["xdotool", *map(str, args)], check=True, timeout=5)


def focus(pid, previous):
    result = subprocess.run(
        ["xdotool", "search", "--onlyvisible", "--pid", str(pid)],
        capture_output=True, text=True, timeout=5,
    )
    windows = result.stdout.split()
    if windows and windows[-1] != previous:
        xdo("windowfocus", "--sync", windows[-1])
        return windows[-1]
    return previous


def report(stage, keys, found):
    for key in keys:
        print(f"{stage} | {key} | {'OK' if key in found else 'MISSING'}", flush=True)
    return all(key in found for key in keys)


def rect(node):
    return node.get_extents(Atspi.CoordType.SCREEN)


def visible_article(found):
    viewport = rect(found[MESSAGES])
    for article in found["Article"]:
        box = rect(article)
        left, top = max(viewport.x, box.x), max(viewport.y, box.y)
        right = min(viewport.x + viewport.width, box.x + box.width)
        bottom = min(viewport.y + viewport.height, box.y + box.height)
        if right > left and bottom > top:
            return (left + right) // 2, (top + bottom) // 2
    raise RuntimeError("no visible article to hover")


def menu_check(desktop, pid, found):
    hover = visible_article(found)
    xdo("mousemove", *hover)
    time.sleep(0.5)
    hovered = report("after hover", HOVER_BUTTONS, snapshot(desktop, pid))
    xdo("click", 3)
    time.sleep(0.5)
    opened = report("context menu", MENU_ENTRIES, snapshot(desktop, pid))
    return hovered and opened


def partial_check(desktop, pid, found):
    hover = visible_article(found)
    entry = rect(found["Message input"])
    if entry.width <= 0 or entry.height <= 0:
        raise RuntimeError("message input has no bounds")
    xdo("mousemove", entry.x + entry.width // 2, entry.y + entry.height // 2, "click", 1)
    time.sleep(0.3)
    focused = report("after focus", SIDEBARS, snapshot(desktop, pid))
    xdo("mousemove", *hover)
    time.sleep(0.3)
    hovered = report("after hover", SIDEBARS, snapshot(desktop, pid))
    xdo("type", "a")
    time.sleep(0.3)
    typed = report("after typing", SIDEBARS, snapshot(desktop, pid))
    return focused and hovered and typed


LOGIN_ELEMENTS = (
    "heading: Welcome back!", "heading: Log in with QR Code", "entry: Email or Phone Number",
    "password text: Password", "button: Show password", "button: Log In",
    "link: Forgot your password?", "link: Register", "link: Or sign in with a passkey",
)
REGISTER_ELEMENTS = (
    "heading: Create an account", "entry: Email", "entry: Display Name", "entry: Username",
    "password text: Password", "button: Show password", "combo box: Month: ", "combo box: Day: ",
    "combo box: Year: ", "link: Terms of Service", "link: Privacy Policy", "button: Create Account",
    "link: Already have an account? Log in",
)
EMAIL_PROBE = "probe@example.invalid"
LOGIN_SECRET = "Zq7-login-sentinel"
REGISTER_SECRET = "Zq7-register-sentinel"


def walk(desktop, pid):
    context = GLib.MainContext.default()
    while context.pending():
        context.iteration(False)
    desktop.clear_cache()
    for app in children(desktop):
        if not app or app.get_process_id() != pid:
            continue
        app.set_cache_mask(Atspi.Cache.NONE)
        pending = [app]
        while pending:
            node = pending.pop()
            yield node
            pending.extend(child for child in children(node) if child)
        break


def role_name(node):
    role = node.get_role()
    if role == Atspi.Role.PUSH_BUTTON:
        return "button"
    return Atspi.role_get_name(role)


def elements(desktop, pid):
    return {f"{role_name(node)}: {node.get_name() or ''}": node for node in walk(desktop, pid)}


def exposed(desktop, pid):
    texts = []
    for node in walk(desktop, pid):
        texts += [node.get_name() or "", node.get_description() or ""]
        texts += (node.get_attributes() or {}).values()
        if Atspi.Role.PASSWORD_TEXT == node.get_role() or node.get_role() == Atspi.Role.ENTRY:
            try:
                texts.append(Atspi.Text.get_text(node, 0, Atspi.Text.get_character_count(node)))
            except GLib.Error:
                pass
    return "\n".join(texts)


def wait_for(desktop, pid, keys, timeout=20):
    deadline = time.monotonic() + timeout
    while True:
        try:
            found = elements(desktop, pid)
        except GLib.Error:
            found = {}
        if all(key in found for key in keys) or time.monotonic() > deadline:
            return found
        time.sleep(0.2)


def click(window, node):
    box = rect(node)
    if box.width <= 0 or box.height <= 0:
        raise RuntimeError(f"{node.get_name()} has no bounds")
    xdo("mousemove", "--window", window, box.x + box.width // 2, box.y + box.height // 2)
    time.sleep(0.2)
    xdo("click", 1)
    time.sleep(0.5)


def verdict(label, passed):
    print(f"{label} | {'OK' if passed else 'FAILED'}", flush=True)
    return passed


def type_control(desktop, pid, window, key, text):
    for _ in range(3):
        click(window, elements(desktop, pid)[key])
        xdo("key", "ctrl+a", "BackSpace")
        xdo("type", "--delay", 40, text)
        time.sleep(0.5)
        if text in exposed(desktop, pid):
            return True
    return False


def type_secret(desktop, pid, window, stage, secret):
    click(window, elements(desktop, pid)["password text: Password"])
    xdo("type", "--delay", 40, secret)
    time.sleep(0.5)
    field = elements(desktop, pid)["password text: Password"]
    focused = verdict(f"{stage} | password field focused while typing", field.get_state_set().contains(Atspi.StateType.FOCUSED))
    hidden = verdict(f"{stage} | password absent while masked", secret not in exposed(desktop, pid))
    click(window, elements(desktop, pid)["button: Show password"])
    found = wait_for(desktop, pid, ("button: Hide password", "password text: Password"), 5)
    shown = report(f"{stage} revealed", ("button: Hide password", "password text: Password"), found)
    absent = verdict(f"{stage} | password absent while revealed", secret not in exposed(desktop, pid))
    return focused and hidden and shown and absent


def login_check(desktop, app):
    pid = app.pid
    deadline = time.monotonic() + 40
    window = None
    while time.monotonic() < deadline:
        if app.poll() is not None:
            raise RuntimeError(f"demo exited with status {app.returncode}")
        window = focus(pid, window)
        if window and "button: Log In" in wait_for(desktop, pid, (), 0):
            break
        time.sleep(0.2)
    found = wait_for(desktop, pid, LOGIN_ELEMENTS)
    results = [report("login", LOGIN_ELEMENTS, found)]
    if not results[0]:
        print("\n".join(sorted(found)))
        return False
    typed = type_control(desktop, pid, window, "entry: Email or Phone Number", EMAIL_PROBE)
    results.append(verdict("login | typed email readable (control)", typed))
    results.append(type_secret(desktop, pid, window, "login", LOGIN_SECRET))
    click(window, elements(desktop, pid)["link: Register"])
    found = wait_for(desktop, pid, REGISTER_ELEMENTS)
    results.append(report("register", REGISTER_ELEMENTS, found))
    if not results[-1]:
        print("\n".join(sorted(found)))
        return False
    results.append(type_secret(desktop, pid, window, "register", REGISTER_SECRET))
    click(window, elements(desktop, pid)["combo box: Month: "])
    options = ("list box: Month", "list item: January")
    results.append(report("register month list", options, wait_for(desktop, pid, options, 5)))
    xdo("key", "Escape")
    click(window, elements(desktop, pid)["combo box: Month: "])
    consent = [node for key, node in elements(desktop, pid).items() if key.startswith("check box: ")]
    print(f"register | check boxes | {len(consent)}", flush=True)
    for node in consent:
        results.append(verdict("register | check box is named", bool(node.get_name())))
        click(window, node)
    click(window, elements(desktop, pid)["button: Create Account"])
    time.sleep(1)
    found = elements(desktop, pid)
    alerts = sorted(key for key in found if key.startswith(("alert: ", "notification: ")))
    print("register alerts |", alerts, flush=True)
    results.append(verdict("register | validation errors announced", any("Required" in key for key in alerts)))
    if app.poll() is not None:
        raise RuntimeError(f"demo exited with status {app.returncode}")
    return all(results)


def check(desktop, app, partial, menu):
    deadline = time.monotonic() + 40
    window = None
    found = {}
    while time.monotonic() < deadline:
        if app.poll() is not None:
            raise RuntimeError(f"demo exited with status {app.returncode}")
        window = focus(app.pid, window)
        try:
            found = snapshot(desktop, app.pid)
        except GLib.Error:
            found = {}
        if window and all(key in found for key in MESSAGE_ELEMENTS):
            break
        time.sleep(0.2)
    initial = report("initial", CHECKS, found)
    stage = partial_check if partial else menu_check if menu else None
    if not stage or not all(key in found for key in MESSAGE_ELEMENTS):
        return initial
    if not window:
        raise RuntimeError("no focused demo window")
    passed = stage(desktop, app.pid, found)
    if app.poll() is not None:
        raise RuntimeError(f"demo exited with status {app.returncode}")
    return passed and initial


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("binary")
    stage = parser.add_mutually_exclusive_group()
    stage.add_argument("--partial", action="store_true")
    stage.add_argument("--menu", action="store_true")
    stage.add_argument("--login", action="store_true")
    args = parser.parse_args()
    bus = os.environ.get("PHX_QA_PRIVATE_BUS")
    if not bus or bus != os.environ.get("DBUS_SESSION_BUS_ADDRESS") or os.environ.get("PHOENIX_MOCK") != "1":
        parser.error("run scripts/qa/a11y.sh")
    desktop = Atspi.get_desktop(0)
    if desktop is None:
        raise RuntimeError("AT-SPI desktop unavailable")
    app = subprocess.Popen([args.binary])
    try:
        if args.login:
            return login_check(desktop, app)
        return check(desktop, app, args.partial, args.menu)
    finally:
        app.terminate()
        try:
            app.wait(timeout=5)
        except subprocess.TimeoutExpired:
            app.kill()
            app.wait()


def interrupted(signum, frame):
    raise SystemExit(128 + signum)


if __name__ == "__main__":
    signal.signal(signal.SIGHUP, interrupted)
    signal.signal(signal.SIGTERM, interrupted)
    try:
        sys.exit(0 if main() else 1)
    except (GLib.Error, OSError, RuntimeError, subprocess.SubprocessError) as error:
        sys.exit(f"a11y: {error}")
