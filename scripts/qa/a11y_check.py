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
    for attempt in range(3):
        try:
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
        except GLib.Error:
            if attempt == 2:
                raise
            time.sleep(0.5)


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


def survey(desktop, pid, names, unnamed, roles=CONTROL_ROLES):
    for attempt in range(3):
        try:
            for node in walk(desktop, pid):
                name = (node.get_name() or "").strip()
                if name:
                    names.add(name)
                elif node.get_role() in roles or clickable(node):
                    box = rect(node)
                    unnamed.add(f"{role_name(node)} at {box.x},{box.y} {box.width}x{box.height}")
            return
        except GLib.Error:
            if attempt == 2:
                raise
            time.sleep(0.5)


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
    elif action == "reveal":
        node = find(desktop, app.pid, value)
        previous = None
        for _ in range(20):
            if node is None:
                return False
            box = rect(node)
            if 180 <= box.y and box.y + box.height <= 560 or box.y == previous:
                break
            previous = box.y
            xdo("mousemove", "--window", window, box.x + box.width // 2, 350)
            xdo("click", "--repeat", 2, "--delay", 40, 5 if box.y + box.height > 560 else 4)
            time.sleep(0.6)
            node = find(desktop, app.pid, value)
        time.sleep(1.5)
        node = find(desktop, app.pid, value)
        if node is None:
            return False
        click(window, node)
    elif action == "context":
        node = find(desktop, app.pid, value)
        if node is None:
            return False
        box = rect(node)
        xdo("mousemove", "--window", window, box.x + box.width // 2, box.y + box.height // 2, "click", 3)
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


def picker_page(desktop, app, window, label, steps, expected, roles=CONTROL_ROLES):
    for action, value in steps:
        if not act(desktop, app, window, action, value):
            print("\n".join(sorted(elements(desktop, app.pid))), flush=True)
            return verdict(f"{label} | {value} found", False)
    time.sleep(1.5)
    if app.poll() is not None:
        raise RuntimeError(f"demo exited with status {app.returncode}")
    names, unnamed = set(), set()
    survey(desktop, app.pid, names, unnamed, roles)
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
    roles = (*CONTROL_ROLES, Atspi.Role.ENTRY)
    return all([picker_page(desktop, app, window, *page, roles) for page in PICKER_PAGES])


ESCAPE = (("key", "Escape"), ("key", "Escape"), ("key", "Escape"))
GPUI = ("reveal", "tree item: Unread messages, GPUI Devs")
GPUI_MENU = (*ESCAPE, GPUI, ("click", "button: GPUI Devs, server actions"))


def server_menu(entry):
    return (*GPUI_MENU, ("click", f"menu item: {entry}"))


def server_tab(name):
    return (("reveal", f"page tab: {name}"),)


def user_page(name):
    return (*ESCAPE, ("click", "button: User Settings"), ("reveal", f"link: {name}"))


MODAL_PAGES = (
    ("add server", (*ESCAPE, ("reveal", "button: Add a Server")), ("dialog: Add a Server", "button: Create My Own", "button: Gaming", "button: Close")),
    ("invite friends", (*ESCAPE, ("click", "button: Invite to Server")), ("dialog: Invite friends", "entry: Find friends", "button: Invite", "button: Close")),
    ("server menu", GPUI_MENU, ("menu item: Server Settings", "menu item: Create Channel")),
    ("create channel", (("click", "menu item: Create Channel"),), ("radio button: Text", "radio button: Forum", "toggle button: Private Channel", "entry: Channel Name", "button: Create Channel", "button: Cancel")),
    ("create category", server_menu("Create Category"), ("entry: Category Name", "toggle button: Private Category", "button: Create Category")),
    ("create event", (*server_menu("Create Event"), ("click", "radio button: Voice Channel")), ("radio button: Stage Channel", "radio button: Somewhere Else", "combo box: ", "button: Next", "page tab: Location")),
    ("event details", (("click", "button: Next"),), ("entry: Event Topic", "combo box: Event Frequency: Does not repeat", "button: Upload Cover Image", "button: Back")),
    ("notification settings", server_menu("Notification Settings"), ("toggle button: Mute GPUI Devs", "radio button: All Messages", "entry: Select a channel or category", "button: Done")),
    ("server privacy", server_menu("Privacy Settings"), ("toggle button: Direct Messages", "toggle button: Message Requests", "toggle button: Share my activity")),
    ("server boost", server_menu("Server Boost"), ("button: Boost This Server", "button: Question 1", "button: Close")),
    ("security actions", server_menu("Security Actions"), ("toggle button: Pause Invites", "toggle button: Pause DMs", "combo box: ", "button: Save")),
    ("leave server", (*ESCAPE, ("reveal", "tree item: 2 mentions, Rust Programming"), ("click", "button: Rust Programming, server actions"), ("click", "menu item: Leave Server")), ("dialog: Leave 'Rust Programming'", "button: Leave Server", "button: Cancel")),
    ("channel overview", (*ESCAPE, GPUI, ("context", "link: welcome"), ("click", "menu item: Edit Channel")), ("page tab: Overview", "combo box: ", "entry: Channel topic", "button: Bold", "button: Choose an emoji", "button: Close")),
    ("channel permissions", (("click", "page tab: Permissions"),), ("radio button: Allow", "radio button: Deny", "toggle button: Private Channel", "entry: Search permissions")),
    ("channel invites", (("click", "page tab: Invites"),), ("button: Revoke", "button: Pause Invites")),
    ("channel integrations", (("click", "page tab: Integrations"),), ("button: Webhooks", "button: Channels Followed")),
    ("server profile", server_menu("Server Settings"), ("page tab: Server Profile", "radio button: Banner colour 1", "button: Change Server Icon", "button: Upload a banner")),
    ("server engagement", server_tab("Engagement"), ("combo box: System Messages Channel", "combo box: Inactive Channel", "combo box: Inactive Timeout", "combo box: Invite Channel", "toggle button: Enable Server Widget", "radio button: All Messages")),
    ("server boost perks", server_tab("Boost Perks"), ("toggle button: Show Boost progress bar", "button: Upload Background", "entry: Custom invite link")),
    ("server emoji", server_tab("Emoji"), ("button: Upload Emoji", "entry: Emoji name")),
    ("server stickers", server_tab("Stickers"), ("button: Unlock More Slots",)),
    ("server soundboard", server_tab("Soundboard"), ("button: Upload Sound",)),
    ("server members", server_tab("Members"), ("button: Prune", "entry: Search Members", "combo box: Member since", "combo box: Signals")),
    ("prune members", (("click", "button: Prune"),), ("combo box: Last Seen", "combo box: Also include members with these roles", "button: Cancel")),
    ("prune closed", (("click", "button: Cancel"),), ("entry: Search Members",)),
    ("server invites", server_tab("Invites"), ("page tab: Invites", "button: Create Invite Link", "button: Pause Invites")),
    ("server access", server_tab("Access"), ("page tab: Access", "button: Add a rule", "entry: Enter a rule", "toggle button: Server Rules")),
    ("server integrations", server_tab("Integrations"), ("button: Webhooks", "button: Phoenix Bot", "button: Connect Twitch")),
    ("server safety setup", server_tab("Safety Setup"), ("button: Edit",)),
    ("server audit log", server_tab("Audit Log"), ("combo box: Filter by User", "combo box: Filter by Action", "button: ferris banned spammer")),
    ("server bans", server_tab("Bans"), ("entry: Search Bans by User Id or Username", "button: spammer", "button: Search")),
    ("server community settings", server_tab("Community Settings"), ("button: Disable Community", "combo box: Server Primary Language: Français", "button: Apply for Discovery")),
    ("server onboarding", server_tab("Onboarding"), ("button: Take a look",)),
    ("server server insights", server_tab("Server Insights"), ("button: Go to Server Insights",)),
    ("server web presence", server_tab("Web Presence"), ("button: View Page", "combo box: Social links: GitHub", "combo box: Category: Bots")),
    ("server server template", server_tab("Server Template"), ("button: Generate Template",)),
    ("server roles", server_tab("Roles"), ("page tab: Roles", "button: Create Role", "button: Default Permissions")),
    ("role members", (("click", "button: Moderator"),), ("entry: Search members", "button: Add Members", "page tab: Permissions")),
    ("role permissions", (("click", "page tab: Permissions"),), ("toggle button: Administrator", "toggle button: Connect")),
    ("role display", (("click", "page tab: Display"),), ("radio button: Gradient", "button: Custom color", "button: Choose Image")),
    ("user account", (*ESCAPE, ("click", "button: User Settings")), ("dialog: User Settings", "button: Edit", "link: Log Out", "link: Copy debug info")),
    ("account edit", (("click", "button: Edit"),), ("button: Done", "button: Cancel", "button: Close")),
    ("settings data & privacy", user_page("Data & Privacy"), ("radio button: Friends only", "button: Request Data")),
    ("settings message permissions", user_page("Message Permissions"), ("radio button: Show all DMs", "toggle button: Server members")),
    ("settings notifications", user_page("Notifications"), ("toggle button: Tips emails", "button: Unsubscribe")),
    ("settings nitro", user_page("Nitro"), ("button: Manage subscription in Subscriptions", "button: Learn more about my Nitro")),
    ("settings server boost", user_page("Server Boost"), ("button: Question 2",)),
    ("settings subscriptions", user_page("Subscriptions"), ("button: Switch Plans",)),
    ("settings gift inventory", user_page("Gift Inventory"), ("button: Redeem",)),
    ("settings billing", user_page("Billing"), ("button: Add Payment Method", "button: Transaction History")),
    ("settings appearance", user_page("Appearance"), ("radio button: Dark",)),
    ("settings accessibility", user_page("Accessibility"), ("radio button: Always animate", "toggle button: Play animated emoji")),
    ("settings voice & video", user_page("Voice & Video"), ("combo box: ", "button: Sound preview")),
    ("settings language & time", user_page("Language & Time"), ("radio button: 24-hour", "combo box: Language & Time: English")),
    ("settings system", user_page("System"), ("button: Add a Keybind", "button: Check for Updates")),
    ("settings registered games", user_page("Registered Games"), ("button: Added Games",)),
    ("settings activity privacy", user_page("Activity Privacy"), ("radio button: Share in all servers",)),
    ("settings connected apps", user_page("Connected Apps"), ("button: Connect GitHub",)),
    ("settings developer", user_page("Developer"), ("toggle button: Developer Mode",)),
    ("shop", (*ESCAPE, ("reveal", "tree item: Direct Messages"), ("click", "link: Shop")), ("entry: Search the Shop", "page tab: Browse", "page tab: Featured")),
    ("quests", (("click", "link: Quests"),), ("page tab: All Quests", "page tab: Claimed Quests", "button: Orbs balance")),
    ("discovery", (*ESCAPE, ("reveal", "button: Discover")), ("page tab: Gaming", "page tab: Apps", "button: Search")),
    ("app directory", server_menu("App Directory"), ("button: Sketchboard", "page tab: Apps", "entry: Search")),
    ("voice call", (*ESCAPE, ("reveal", "tree item: Discord Phoenix"), ("reveal", "button: Lounge (voice")), ("button: Disconnect", "button: Turn On Camera", "button: Share Your Screen", "button: Open Soundboard", "button: Full Screen", "button: Pop Out")),
    ("go live", (("click", "button: Share Your Screen"),), ("button: Choose What to Share", "page tab: Devices", "page tab: Applications")),
    ("activities", (*ESCAPE, ("click", "button: Start An Activity")), ("dialog: Apps", "entry: Search apps and commands", "button: Watch Party")),
    ("poll", (*ESCAPE, ("click", "button: Disconnect"), GPUI, ("click", "button: Upload a File"), ("click", "menu item: Create Poll")), ("check box: Allow Multiple Answers", "combo box: Duration: 24 hours", "button: Post", "entry: What question do you want to ask?")),
)


def modal_check(desktop, app):
    window = ready(desktop, app)
    time.sleep(2)
    roles = (*CONTROL_ROLES, Atspi.Role.ENTRY)
    return all([picker_page(desktop, app, window, *page, roles) for page in MODAL_PAGES])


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


USAGE_EVENTS = ("object:announcement", "object:state-changed:focused", "object:text-changed:insert")
DELETED = "message deleted"


def pump(seconds, done=lambda: False):
    context = GLib.MainContext.default()
    deadline = time.monotonic() + seconds
    while True:
        while context.pending():
            context.iteration(False)
        if done() or time.monotonic() > deadline:
            return done()
        time.sleep(0.05)


def article_with(desktop, pid, text):
    try:
        return any(node.get_role() == Atspi.Role.ARTICLE and text in (node.get_name() or "") for node in walk(desktop, pid))
    except GLib.Error:
        return None


def wait_article(desktop, pid, text, present):
    deadline = time.monotonic() + 15
    while time.monotonic() < deadline:
        pump(0.2)
        if article_with(desktop, pid, text) is present:
            return True
    return False


def delete_own_message(desktop, app, window, events, number):
    label = f"deletion {number}"
    text = f"usage probe {number} {time.monotonic_ns()}"
    events.clear()
    xdo("type", "--delay", 40, text)
    pump(0.5)
    typed = any(kind.startswith("object:text-changed:insert") for kind, *_ in events)
    xdo("key", "--window", window, "Return")
    if not verdict(f"{label} | message sent", wait_article(desktop, app.pid, text, True)):
        return False
    events.clear()
    xdo("key", "--window", window, "shift+Tab")
    pump(1)
    focused = any(kind.startswith("object:state-changed:focused") and detail == 1 for kind, detail, *_ in events)
    xdo("key", "--window", window, "BackSpace")
    pump(1)
    events.clear()
    xdo("key", "--window", window, "Return")

    def announced():
        return any(kind.startswith("object:announcement") and data == DELETED for kind, _, data in events)

    heard = pump(10, announced)
    gone = wait_article(desktop, app.pid, text, False)
    pump(1)
    for kind, detail, data in events:
        if kind.startswith("object:announcement"):
            print(f"{label} | announcement | {data!r}", flush=True)
    print(f"{label} | text insert while typing | {typed}", flush=True)
    print(f"{label} | focus moved on Shift+Tab | {focused}", flush=True)
    xdo("key", "--window", window, "Escape")
    pump(0.5)
    return all([
        verdict(f"{label} | announced '{DELETED}'", heard),
        verdict(f"{label} | message is gone", gone),
    ])


def states(node):
    return node.get_state_set()


def focused_nodes(desktop, pid):
    try:
        return [
            node for node in walk(desktop, pid)
            if states(node).contains(Atspi.StateType.FOCUSED) and node.get_role() not in (Atspi.Role.FRAME, Atspi.Role.APPLICATION)
        ]
    except GLib.Error:
        return []


def label_of(node):
    return f"{role_name(node)}: {node.get_name() or ''}"


def inside(node, role):
    while node is not None:
        if node.get_role() == role:
            return True
        node = node.get_parent()
    return False


def press_key(window, key, seconds=0.35):
    xdo("key", "--window", window, key)
    pump(seconds)


def ancestry(node):
    names = []
    while node is not None:
        names.append(label_of(node))
        node = node.get_parent()
    return " < ".join(names)


def tab_step(desktop, pid, window, key):
    press_key(window, key, 0.15)
    nodes = focused_nodes(desktop, pid)
    if len(nodes) != 1 or not (nodes[0].get_name() or "").strip():
        pump(0.5)
        nodes = focused_nodes(desktop, pid)
    good = len(nodes) == 1 and bool((nodes[0].get_name() or "").strip())
    label = label_of(nodes[0]) if len(nodes) == 1 else f"{len(nodes)} focused nodes"
    where = ancestry(nodes[0]) if len(nodes) == 1 else ""
    return good, label, where


def composer(desktop, pid):
    for node in walk(desktop, pid):
        if node.get_role() == Atspi.Role.ENTRY and (node.get_name() or "").startswith("Message "):
            return node
    return None


def tab_round(desktop, app, window):
    composer(desktop, app.pid).get_component_iface().grab_focus()
    pump(1)
    start = focused_nodes(desktop, app.pid)
    start = label_of(start[0]) if len(start) == 1 else None
    trail, bad, back = [], [], False
    for _ in range(120):
        good, label, where = tab_step(desktop, app.pid, window, "Tab")
        print(f"tab | {len(trail) + 1} | {label}", flush=True)
        trail.append((label, where))
        if not good:
            bad.append(label)
        if label == start:
            back = True
            break
    steps = [f"{label} < {where}" for label, where in trail]
    wanted = {
        "a server": lambda s: "Servers sidebar" in s,
        "a channel": lambda s: "(text channel)" in s.split(" < ")[0],
        "a composer button": lambda s: s.split(" < ")[0] in COMPOSER_BUTTONS,
        "a member": lambda s: "Members" in s,
        "User Settings": lambda s: s.startswith("button: User Settings"),
    }
    results = [verdict("tab | every step has one named focused node", not bad), verdict("tab | comes back to the message input", back)]
    results += [verdict(f"tab | reaches {name}", any(test(s) for s in steps)) for name, test in wanted.items()]
    if len(trail) > 1:
        press_key(window, "Tab")
        press_key(window, "Tab")
        _, label, _ = tab_step(desktop, app.pid, window, "shift+Tab")
        results.append(verdict("tab | Shift+Tab goes back one step", label == trail[0][0]))
    return all(results)


def dialog_stop(desktop, pid, window, key, label):
    press_key(window, key)
    nodes = focused_nodes(desktop, pid)
    if len(nodes) != 1 or not inside(nodes[0], Atspi.Role.DIALOG) or not (nodes[0].get_name() or "").strip():
        print(f"{label} | bad stop after {key} | {[ancestry(node) for node in nodes]}", flush=True)
        return None
    box = rect(nodes[0])
    return label_of(nodes[0]), box.x, box.y


def trapped(desktop, app, window, label):
    ring = []
    closed = False
    for _ in range(120):
        stop = dialog_stop(desktop, app.pid, window, "Tab", label)
        if stop is None:
            break
        if stop in ring:
            closed = stop == ring[0]
            break
        ring.append(stop)
    print(f"{label} | stops | {[name for name, *_ in ring]}", flush=True)
    results = [verdict(f"{label} | Tab loops inside the dialog on named nodes", closed and len(ring) > 1)]
    if closed:
        back = dialog_stop(desktop, app.pid, window, "shift+Tab", label)
        results.append(verdict(f"{label} | Shift+Tab from the first stop goes to the last", back == ring[-1]))
    return all(results)


def send(desktop, app, window, text):
    field = composer(desktop, app.pid)
    field.get_component_iface().grab_focus()
    pump(0.5)
    xdo("type", "--delay", 40, text)
    pump(0.5)
    press_key(window, "Return")
    return wait_article(desktop, app.pid, text, True)


def focused_article(desktop, pid):
    nodes = focused_nodes(desktop, pid)
    if len(nodes) == 1 and nodes[0].get_role() == Atspi.Role.ARTICLE:
        return nodes[0].get_name() or ""
    return None


def message_keys(desktop, app, window, events):
    text = f"keyboard probe {time.monotonic_ns()}"
    if not verdict("messages | sent", send(desktop, app, window, text)):
        return False
    press_key(window, "shift+Tab", 1)
    first = focused_article(desktop, app.pid)
    results = [verdict("messages | Shift+Tab focuses the article", first is not None and text in first)]
    events.clear()
    press_key(window, "Up", 1)
    second = focused_article(desktop, app.pid)
    moved = any(kind.startswith("object:state-changed:focused") and detail == 1 for kind, detail, *_ in events)
    results.append(verdict("messages | Up focuses another article and says so", second is not None and second != first and moved))
    press_key(window, "Escape")
    return all(results)


def confirmation_trap(desktop, app, window):
    text = f"trap probe {time.monotonic_ns()}"
    if not send(desktop, app, window, text):
        return verdict("confirmation | message sent", False)
    press_key(window, "shift+Tab", 1)
    press_key(window, "BackSpace", 1.5)
    results = [trapped(desktop, app, window, "confirmation")]
    for _ in range(6):
        nodes = focused_nodes(desktop, app.pid)
        if len(nodes) == 1 and label_of(nodes[0]) == "button: Cancel":
            break
        press_key(window, "Tab")
    press_key(window, "Return", 1.5)
    results.append(verdict("confirmation | Enter on Cancel keeps the message", article_with(desktop, app.pid, text) is True and find_named(desktop, app.pid, "button: Cancel") is None))
    press_key(window, "Escape")
    return all(results)


def find_named(desktop, pid, prefix):
    try:
        return next((node for node in walk(desktop, pid) if label_of(node).startswith(prefix)), None)
    except GLib.Error:
        return None


def await_named(desktop, pid, prefix, present=True):
    deadline = time.monotonic() + 10
    while True:
        pump(0.3)
        node = find_named(desktop, pid, prefix)
        if (node is not None) is present or time.monotonic() > deadline:
            return node


def invoke(desktop, pid, prefix, label):
    node = await_named(desktop, pid, prefix)
    if node is None or not clickable(node):
        print("\n".join(sorted(elements(desktop, pid))), flush=True)
        return verdict(f"{label} | {prefix} offers an action", False)
    Atspi.Action.do_action(node.get_action_iface(), 0)
    pump(1.5)
    return True


def switched_on(node):
    current = states(node)
    return current.contains(Atspi.StateType.CHECKED) or current.contains(Atspi.StateType.PRESSED)


def actions_without_mouse(desktop, app, window):
    results = []
    shown = find_named(desktop, app.pid, "button: Hide Member List") is not None
    before, after = ("Hide", "Show") if shown else ("Show", "Hide")
    results.append(invoke(desktop, app.pid, f"button: {before} Member List", "action"))
    results.append(verdict("action | member list toggles", await_named(desktop, app.pid, f"button: {after} Member List") is not None))
    results.append(invoke(desktop, app.pid, f"button: {after} Member List", "action"))
    entry = channel_entry(desktop, app.pid, CHAT_PAGES[0][0])
    if entry is None:
        results.append(verdict("action | second channel found", False))
    else:
        Atspi.Action.do_action(entry.get_action_iface(), 0)
        pump(2)
        results.append(verdict("action | other channel opens", any((node.get_name() or "") == CHAT_PAGES[0][1] for node in walk(desktop, app.pid))))
    header = next((label for label in elements(desktop, app.pid) if label.endswith(", server actions")), "button: server actions")
    server = header.removeprefix("button: ").removesuffix(", server actions")
    results.append(invoke(desktop, app.pid, header, "action"))
    results.append(invoke(desktop, app.pid, "menu item: Notification Settings", "action"))
    results.append(verdict("action | menu item opens its dialog", await_named(desktop, app.pid, f"toggle button: Mute {server}") is not None))
    results.append(trapped(desktop, app, window, "server dialog"))
    press_key(window, "Escape", 1)
    results.append(invoke(desktop, app.pid, "button: User Settings", "settings"))
    results.append(verdict("settings | open", await_named(desktop, app.pid, "dialog: User Settings") is not None))
    results.append(trapped(desktop, app, window, "settings"))
    results.append(invoke(desktop, app.pid, "link: Notifications", "settings"))
    await_named(desktop, app.pid, "toggle button: ")
    prefix = next((
        label for label, node in elements(desktop, app.pid).items()
        if label.startswith("toggle button: ") and label not in ("toggle button: Mute", "toggle button: Deafen")
        and rect(node).width > 0 and 60 <= rect(node).y and rect(node).y + rect(node).height <= 900
    ), None)
    if prefix is None:
        results.append(verdict("settings | a visible switch is found", False))
    else:
        was = switched_on(find_named(desktop, app.pid, prefix))
        results.append(invoke(desktop, app.pid, prefix, "settings"))
        now = find_named(desktop, app.pid, prefix)
        print(f"settings | {prefix} | on {was} then {None if now is None else switched_on(now)}", flush=True)
        results.append(verdict("settings | switch changes state", now is not None and switched_on(now) is not was))
    press_key(window, "Escape", 1)
    results.append(verdict("settings | closed", await_named(desktop, app.pid, "dialog: User Settings", False) is None))
    return all(results)


def input_without_mouse(desktop, app, window, events):
    field = composer(desktop, app.pid)
    field.get_component_iface().grab_focus()
    pump(0.5)
    text = f"field probe {time.monotonic_ns()}"
    events.clear()
    xdo("type", "--delay", 40, text)
    pump(1)
    field = composer(desktop, app.pid)
    read = Atspi.Text.get_text(field, 0, Atspi.Text.get_character_count(field))
    results = [
        verdict("input | typed text is read back", text in read),
        verdict("input | text-changed is sent", any(kind.startswith("object:text-changed:insert") for kind, *_ in events)),
    ]
    press_key(window, "Return", 1)
    results.append(verdict("input | Enter creates the article", wait_article(desktop, app.pid, text, True)))
    field = composer(desktop, app.pid)
    results.append(verdict("input | field is empty after Enter", text not in Atspi.Text.get_text(field, 0, Atspi.Text.get_character_count(field))))
    return all(results)


def breadcrumb(desktop, app, window):
    results = [invoke(desktop, app.pid, "button: User Settings", "breadcrumb")]
    if await_named(desktop, app.pid, "dialog: User Settings") is None:
        return verdict("breadcrumb | settings open", False)
    pump(1)
    if not act(desktop, app, window, "reveal", "button: Logged-in Devices"):
        return verdict("breadcrumb | Logged-in Devices found", False)
    pump(1)
    trail = next((node for node in walk(desktop, app.pid) if node.get_name() == "Breadcrumb"), None)
    results.append(verdict("breadcrumb | navigation is named", trail is not None and trail.get_role() == Atspi.Role.LANDMARK))
    crumbs = [] if trail is None else [label_of(node) for node in descendants(trail)]
    print(f"breadcrumb | nodes | {crumbs}", flush=True)
    parent = next((label for label in crumbs if label.startswith("link: ")), "link: ")
    results.append(verdict("breadcrumb | parent link is named by its page", parent not in ("link: ", "link: Go back")))
    results.append(invoke(desktop, app.pid, parent, "breadcrumb"))
    results.append(verdict("breadcrumb | parent link goes back", await_named(desktop, app.pid, "landmark: Breadcrumb", False) is None))
    results.append(invoke(desktop, app.pid, "link: Profiles", "profiles"))
    pump(2)
    nodes = focused_nodes(desktop, app.pid)
    focused = [label_of(node) for node in nodes]
    print(f"profiles | focused | {focused}", flush=True)
    results.append(verdict("profiles | focus is inside the settings dialog", bool(nodes) and all(within(node, "dialog: User Settings") for node in nodes)))
    results.append(invoke(desktop, app.pid, "button: Close", "profiles"))
    if await_named(desktop, app.pid, "dialog: User Settings", False) is not None:
        press_key(window, "Escape", 1)
    results.append(verdict("profiles | settings close", await_named(desktop, app.pid, "dialog: User Settings", False) is None))
    return all(results)


def within(node, label):
    while node is not None:
        if label_of(node) == label:
            return True
        node = node.get_parent()
    return False


def message_edit(desktop, app, window):
    text = f"edit probe {time.monotonic_ns()}"
    composer(desktop, app.pid).get_component_iface().grab_focus()
    pump(0.5)
    if not verdict("edit | message sent", send(desktop, app, window, text)):
        return False
    press_key(window, "Up", 1)
    field = await_named(desktop, app.pid, "entry: Edit message")
    if not verdict("edit | the field is named", field is not None):
        return False

    def read():
        node = find_named(desktop, app.pid, "entry: Edit message")
        return None if node is None else Atspi.Text.get_text(node, 0, Atspi.Text.get_character_count(node))

    results = [verdict("edit | the field reads the message", read() == text)]
    press_key(window, "ctrl+End")
    xdo("type", "--delay", 40, " again")
    pump(1)
    results.append(verdict("edit | typed text is read back", read() == f"{text} again"))
    press_key(window, "Return", 1)
    results.append(verdict("edit | Enter closes the field", await_named(desktop, app.pid, "entry: Edit message", False) is None))
    results.append(verdict("edit | Enter saves the message", wait_article(desktop, app.pid, f"{text} again", True)))
    return all(results)


def descendants(node):
    for child in children(node):
        if child:
            yield child
            yield from descendants(child)


def filter_pill(desktop, app, window):
    composer(desktop, app.pid).get_component_iface().grab_focus()
    pump(0.5)
    for action, value in (("key", "ctrl+f"), ("type", "a"), ("key", "Return"), ("click", "button: Filters"), ("click", "combo box: From"), ("type", "nelly"), ("click", "list item: Nelly, nelly")):
        if not act(desktop, app, window, action, value):
            return verdict(f"filters | {value} found", False)
    pill = "button: Remove Nelly"
    results = [verdict("filters | pill is added", await_named(desktop, app.pid, pill) is not None)]
    dialog = rect(find_named(desktop, app.pid, "dialog: Filters"))
    xdo("mousemove", "--window", window, dialog.x + 8, rect(find_named(desktop, app.pid, "combo box: From")).y, "click", 1)
    results.append(verdict("filters | the list is closed", await_named(desktop, app.pid, "list box: From", False) is None))
    results.append(invoke(desktop, app.pid, "combo box: From", "filters"))
    results.append(verdict("filters | the action on the field opens its list", await_named(desktop, app.pid, "list box: From") is not None))
    results.append(verdict("filters | the action on the field keeps the pill", find_named(desktop, app.pid, pill) is not None))
    for _ in range(3):
        press_key(window, "Escape", 1)
    return all(results)


def message_link(desktop, app, window):
    stamp = time.monotonic_ns()
    shown = f"https://example.invalid/shown-{stamp}"
    text = f"link probe {shown} ||zorglub https://example.invalid/veiled-{stamp}||"
    field = composer(desktop, app.pid)
    field.get_component_iface().grab_focus()
    pump(0.5)
    xdo("type", "--delay", 40, text)
    pump(1)
    press_key(window, "Return", 1)
    results = [verdict("link | message sent", wait_article(desktop, app.pid, "link probe", True))]
    results.append(verdict("link | the message link is exposed", await_named(desktop, app.pid, f"link: {shown}") is not None))
    heard = exposed(desktop, app.pid)
    results.append(verdict("link | hidden spoiler text is not exposed", "zorglub" not in heard and f"veiled-{stamp}" not in heard))
    return all(results)


def usage_check(desktop, app):
    window = ready(desktop, app)
    events = []

    def heard(event):
        data = event.any_data
        events.append((event.type, event.detail1, data if isinstance(data, str) else None))

    listener = Atspi.EventListener.new(heard)
    for kind in USAGE_EVENTS:
        listener.register(kind)
    channel = CHAT_PAGES[1][0]
    deadline = time.monotonic() + 20
    entry = None
    while entry is None and time.monotonic() < deadline:
        entry = channel_entry(desktop, app.pid, channel)
        pump(0.2)
    if entry is None:
        return verdict(f"{channel} | channel found", False)
    click(window, entry)
    pump(2)
    results = [delete_own_message(desktop, app, window, events, number) for number in (1, 2)]
    results += [
        input_without_mouse(desktop, app, window, events),
        message_keys(desktop, app, window, events),
        confirmation_trap(desktop, app, window),
        tab_round(desktop, app, window),
        actions_without_mouse(desktop, app, window),
        message_link(desktop, app, window),
        message_edit(desktop, app, window),
        breadcrumb(desktop, app, window),
        filter_pill(desktop, app, window),
    ]
    if app.poll() is not None:
        raise RuntimeError(f"demo exited with status {app.returncode}")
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
    stage.add_argument("--modals", action="store_true")
    stage.add_argument("--usage", action="store_true")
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
        if args.modals:
            return modal_check(desktop, app)
        if args.usage:
            return usage_check(desktop, app)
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
