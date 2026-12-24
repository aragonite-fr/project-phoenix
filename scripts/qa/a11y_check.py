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


CONTROL_ROLES = (
    Atspi.Role.PUSH_BUTTON, Atspi.Role.TOGGLE_BUTTON, Atspi.Role.LINK, Atspi.Role.CHECK_BOX,
    Atspi.Role.RADIO_BUTTON, Atspi.Role.COMBO_BOX, Atspi.Role.MENU_ITEM,
)
CHAT_PAGES = (
    ("showcase (text channel)", "Messages in showcase", ("Image", "Spoiler", "phoenix-0.1.0.tar.gz", "Rich embed", "Remove Vote", "Play")),
    ("general (text channel)", "Messages in general", ("press to react", "press to remove your reaction")),
    ("help (forum channel)", None, ("New Post", "Sort & View", "How do I build with mold?, ", "Wayland")),
)


SOCIAL_PAGES = (
    ("friends online", ("tree item: Direct Messages", "link: Friends", "page tab: Online"), ("page tab: Online", "page tab: All", "page tab: Add Friend", "entry: Search", "list item: ", "button: Message", "button: More", "button: New Group DM", "button: Create DM", "link: Friends", "button: Inbox"), False),
    ("friends all", ("page tab: All",), ("list item: ",), False),
    ("friends pending", ("page tab: Pending",), ("list item: ", "button: Accept", "button: Ignore", "button: Cancel"), False),
    ("add friend", ("page tab: Add Friend",), ("entry: Enter a username", "button: Send Friend Request", "button: Explore Discoverable Servers"), False),
    ("message requests", ("link: Message Requests",), ("page tab: Requests", "list item: ", "button: Accept", "button: Ignore"), False),
    ("spam requests", ("page tab: Spam",), ("page tab: Spam",), False),
    ("direct message", ("link: Nelly (direct message)",), ("button: View Full Profile", "button: More", "entry: Message @Nelly", "button: 2 Mutual Servers"), False),
    ("new message", ("button: Create DM",), ("entry: ", "check box: ", "button: Cancel", "button: Create DM"), True),
    ("inbox unreads", ("button: Inbox",), ("page tab: Unreads", "page tab: Mentions", "button: Mark All as Read", "button: Collapse", "button: Mark As Read", "button: Notification Settings"), False),
    ("inbox mentions", ("page tab: Mentions",), ("button: Jump", "button: Done", "button: Filter"), False),
    ("inbox filter", ("button: Filter",), ("check box: ",), False),
    ("inbox bookmarks", ("page tab: Bookmarks",), ("page tab: Bookmarks", "button: Jump", "button: Remove Bookmark"), False),
    ("inbox reminders", ("page tab: Reminders",), ("page tab: Reminders",), False),
    ("inbox scheduled", ("page tab: Scheduled",), ("page tab: Scheduled",), True),
)


def clickable(node):
    action = node.get_action_iface()
    return action is not None and Atspi.Action.get_n_actions(action) > 0


def survey(desktop, pid, names, unnamed):
    try:
        for node in walk(desktop, pid):
            name = (node.get_name() or "").strip()
            role = node.get_role()
            if name:
                names.add(name)
            elif role in CONTROL_ROLES or clickable(node):
                box = rect(node)
                unnamed.add(f"{role_name(node)} at {box.x},{box.y} {box.width}x{box.height}")
    except GLib.Error:
        pass


def channel_entry(desktop, pid, suffix):
    try:
        for node in walk(desktop, pid):
            if (node.get_name() or "").endswith(suffix) and clickable(node):
                return node
    except GLib.Error:
        pass
    return None


def chat_page(desktop, app, window, channel, marker, expected):
    deadline = time.monotonic() + 20
    entry = None
    while entry is None and time.monotonic() < deadline:
        entry = channel_entry(desktop, app.pid, channel)
        time.sleep(0.2)
    if entry is None:
        return verdict(f"{channel} | channel found", False)
    click(window, entry)
    time.sleep(2)
    names, unnamed = set(), set()
    survey(desktop, app.pid, names, unnamed)
    results = []
    fixtures = marker == CHAT_PAGES[0][1]
    texts = [exposed(desktop, app.pid)] if fixtures else []
    if marker:
        results.append(verdict(f"{channel} | opened", marker in names))
        box = next((rect(node) for node in walk(desktop, app.pid) if (node.get_name() or "") == marker), None)
        if box:
            xdo("mousemove", "--window", window, box.x + box.width // 2, box.y + box.height // 2)
            for _ in range(60):
                xdo("click", "--repeat", 3, "--delay", 20, 4)
                time.sleep(0.25)
                survey(desktop, app.pid, names, unnamed)
                if fixtures:
                    texts.append(exposed(desktop, app.pid))
                if app.poll() is not None:
                    break
    if app.poll() is not None:
        raise RuntimeError(f"demo exited with status {app.returncode}")
    if fixtures:
        results.append(secrets_hidden("\n".join(texts), channel))
    for text in expected:
        results.append(verdict(f"{channel} | {text}", any(text in name for name in names)))
    for item in sorted(unnamed):
        print(f"{channel} | unnamed | {item}", flush=True)
    results.append(verdict(f"{channel} | every control is named", not unnamed))
    return all(results)


def chat_check(desktop, app):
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
    if not window:
        raise RuntimeError("no focused demo window")
    pages = [chat_page(desktop, app, window, *page) for page in CHAT_PAGES]
    return all(pages + [search_page(desktop, app, window)])


def search_page(desktop, app, window):
    entry = channel_entry(desktop, app.pid, CHAT_PAGES[0][0].split(" ")[0])
    if entry is not None:
        click(window, entry)
        time.sleep(2)
    xdo("key", "--window", window, "ctrl+f")
    time.sleep(1)
    xdo("type", "--delay", 40, "zorgdup")
    xdo("key", "Return")
    time.sleep(3)
    if app.poll() is not None:
        raise RuntimeError(f"demo exited with status {app.returncode}")
    names, unnamed = set(), set()
    survey(desktop, app.pid, names, unnamed)
    hits = [node for node in walk(desktop, app.pid) if "zorg-twice.bin" in (node.get_name() or "")]
    for item in sorted(unnamed):
        print(f"search | unnamed | {item}", flush=True)
    return all([
        verdict("search | duplicated attachments are listed", len(hits) >= 2),
        verdict("search | every control is named", not unnamed),
    ])


def find(desktop, pid, prefix, timeout=8):
    deadline = time.monotonic() + timeout
    while True:
        try:
            for node in walk(desktop, pid):
                if f"{role_name(node)}: {node.get_name() or ''}".startswith(prefix) and clickable(node):
                    box = rect(node)
                    if box.width > 0 and box.height > 0:
                        return node
        except GLib.Error:
            pass
        if time.monotonic() > deadline:
            return None
        time.sleep(0.2)


def social_page(desktop, app, window, label, path, expected):
    for prefix in path:
        node = find(desktop, app.pid, prefix)
        if node is None:
            print("\n".join(sorted(elements(desktop, app.pid))), flush=True)
            return verdict(f"{label} | {prefix} found", False)
        click(window, node)
    time.sleep(1.5)
    if app.poll() is not None:
        raise RuntimeError(f"demo exited with status {app.returncode}")
    names, unnamed = set(), set()
    survey(desktop, app.pid, names, unnamed)
    found = elements(desktop, app.pid)
    texts = [exposed(desktop, app.pid)]
    if label.startswith("inbox"):
        heading = rect(find(desktop, app.pid, "page tab: Unreads"))
        xdo("mousemove", "--window", window, heading.x + heading.width // 2, heading.y + 250)
        for _ in range(12):
            xdo("click", "--repeat", 5, "--delay", 20, 5)
            time.sleep(0.4)
            survey(desktop, app.pid, names, unnamed)
            texts.append(exposed(desktop, app.pid))
    results = [verdict(f"{label} | {prefix}", any(key.startswith(prefix) for key in found)) for prefix in expected]
    for item in sorted(unnamed):
        print(f"{label} | unnamed | {item}", flush=True)
    results.append(verdict(f"{label} | every control is named", not unnamed))
    leaks = sorted({line for text in texts for line in text.splitlines() if "zorglub" in line})
    for line in leaks:
        print(f"{label} | leaked | {line}", flush=True)
    results.append(verdict(f"{label} | hidden spoilers are not exposed", not leaks))
    if not all(results):
        print("\n".join(sorted(found)), flush=True)
    return all(results)


PICKER_PAGES = (
    ("emoji picker", (("click", "button: Emoji"),), ("page tab: Emoji", "button: Skin tone", "button: grinning", "button: Unicode emoji categories", "button: Add Emoji")),
    ("skin tones", (("click", "button: Skin tone"),), ("list item: Default skin tone", "list item: Skin tone 5")),
    ("sticker picker", (("click", "page tab: Stickers"),), ("page tab: Stickers", "dialog: Stickers", "button: Spark")),
    ("gif picker", (("click", "page tab: GIFs"),), ("button: Favorites", "button: Trending GIFs")),
    ("gif results", (("click", "button: Trending GIFs"),), ("button: GIF 1: ", "button: Add to Favorites")),
    ("app launcher", (("key", "Escape"), ("click", "button: Apps")), ("dialog: Apps",)),
    ("emoji autocomplete", (("key", "Escape"), ("type", ":smi")), ("list box: ", "list item: ")),
    ("slash commands", (("key", "ctrl+a"), ("key", "BackSpace"), ("type", "/")), ("list box: Commands", "list item: /")),
    ("search options", (("key", "ctrl+a"), ("key", "BackSpace"), ("key", "Escape"), ("key", "ctrl+f")), ("dialog: Search", "list item: From a specific user", "list item: More filters")),
    ("search answers", (("type", "from:"),), ("list item: Nelly",)),
    ("search results", (("key", "ctrl+a"), ("type", "a"), ("key", "Return")), ("button: Filters", "button: Sort", "list item: ")),
    ("search sort", (("click", "button: Sort"),), ("radio button: ",)),
    ("search filters", (("key", "Escape"), ("click", "button: Filters")), ("combo box: From", "combo box: Pinned", "button: Add Date", "button: Apply Filters", "button: Close")),
    ("search filter list", (("click", "combo box: From"),), ("list box: From", "list item: ")),
    ("search filter date", (("click", "button: Close"), ("click", "button: Filters"), ("click", "button: Add Date"), ("scroll", 4), ("click", "button: Date: "), ("hover", "button: Cancel"), ("hover", "button: Apply Filters")), ("button: Previous month", "combo box: Date filter type")),
    ("quick switcher", (("key", "Escape"), ("key", "Escape"), ("key", "Escape"), ("key", "ctrl+k")), ("dialog: Where would you like to go?", "list box: Where would you like to go?", "list item: ")),
    ("attach menu", (("key", "Escape"), ("click", "button: Upload a File")), ("menu item: Schedule Message",)),
    ("schedule modal", (("click", "menu item: Schedule"), ("click", "menu item: Custom")), ("dialog", "combo box: Date", "combo box: Time", "button: Set Schedule")),
    ("schedule time list", (("click", "combo box: Time"),), ("list box: Time", "list item: ")),
    ("announcement composer", (("key", "Escape"), ("key", "Escape"), ("click", "link: unread, announcements")), ("button: Send", "button: Upload Header Image", "button: Upload a File")),
    ("soundboard", (("hover", "link: general (text"), ("scroll", 20), ("click", "button: Lounge (voice"), ("click", "button: Open Soundboard")), ("dialog: Open Soundboard", "button: Soundboard Volume", "button: Discord Sounds")),
    ("emoji popout", (("key", "Escape"), ("click", "link: 2 mentions, showcase"), ("click", "button: a Kanna2")), ("dialog: Emoji",)),
    ("sticker popout", (("key", "Escape"), ("hover", "button: blue square"), ("scroll", 80), ("wheel_to", "button: Wumpus wave"), ("click", "button: Wumpus wave")), ("dialog: Stickers",)),
)


def act(desktop, app, window, action, value):
    if action == "key":
        xdo("key", "--window", window, value)
    elif action == "hover":
        node = find(desktop, app.pid, value)
        if node is None:
            return False
        box = rect(node)
        xdo("mousemove", "--window", window, box.x + box.width // 2, box.y + box.height // 2)
    elif action == "wheel_to":
        for _ in range(80):
            direction = 4
            node = find(desktop, app.pid, value, 0.2)
            try:
                listed = snapshot(desktop, app.pid).get("Message input")
                if node is not None and listed is not None:
                    if 120 < rect(node).y < rect(listed).y - 150:
                        break
                    direction = 5 if rect(node).y > 120 else 4
            except GLib.Error:
                pass
            xdo("click", "--repeat", 2 if node is None else 1, "--delay", 40, direction)
            time.sleep(0.2)
    elif action == "scroll":
        xdo("click", "--repeat", value, "--delay", 40, 5)
    elif action == "type":
        xdo("type", "--delay", 60, value)
    else:
        node = find(desktop, app.pid, value)
        if node is None:
            return False
        click(window, node)
    time.sleep(0.6)
    return True


def picker_page(desktop, app, window, label, steps, expected):
    for action, value in steps:
        if not act(desktop, app, window, action, value):
            print("\n".join(sorted(elements(desktop, app.pid))), flush=True)
            return verdict(f"{label} | {value} found", False)
    time.sleep(1.5)
    if app.poll() is not None:
        raise RuntimeError(f"demo exited with status {app.returncode}")
    names, unnamed = set(), set()
    survey(desktop, app.pid, names, unnamed)
    found = wait_for(desktop, app.pid, (), 0)
    results = [verdict(f"{label} | {prefix}", any(key.startswith(prefix) for key in found)) for prefix in expected]
    for item in sorted(unnamed):
        print(f"{label} | unnamed | {item}", flush=True)
    results.append(verdict(f"{label} | every control is named", not unnamed))
    if not all(results):
        print("\n".join(sorted(found)), flush=True)
    return all(results)


def picker_check(desktop, app):
    window = ready(desktop, app)
    time.sleep(2)
    return all([picker_page(desktop, app, window, *page) for page in PICKER_PAGES])


def ready(desktop, app):
    deadline = time.monotonic() + 40
    window = None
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
    if not window:
        raise RuntimeError("no focused demo window")
    return window


def social_check(desktop, app):
    window = ready(desktop, app)
    results = []
    for label, path, expected, leave in SOCIAL_PAGES:
        results.append(social_page(desktop, app, window, label, path, expected))
        if leave:
            xdo("key", "--window", window, "Escape")
            time.sleep(0.5)
    return all(results)


def secrets_hidden(text, where):
    for line in sorted({line for line in text.splitlines() if "zorglub" in line}):
        print(f"{where} | leaked | {line}", flush=True)
    return all([
        verdict(f"{where} | the spoiler message is read", "zorg secret Spoiler" in text),
        verdict(f"{where} | the component buttons are read", "Inner row" in text and "Outer row" in text),
        verdict(f"{where} | hidden spoilers are not exposed", "zorglub" not in text),
    ])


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
    stage.add_argument("--chat", action="store_true")
    stage.add_argument("--social", action="store_true")
    stage.add_argument("--pickers", action="store_true")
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
        if args.chat:
            return chat_check(desktop, app)
        if args.social:
            return social_check(desktop, app)
        if args.pickers:
            return picker_check(desktop, app)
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
