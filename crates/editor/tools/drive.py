#!/usr/bin/env python3
"""Runs the editor in a Mutter of its own, without a screen, and plays a script of input and screenshots to it. Run by
hand, to look at the result. From spikes/viewport/drive.py.

Nothing reaches the desktop: Mutter gets a runtime directory and a bus of its own (only PipeWire, which carries the
screenshots, is the user's), and the pointer is Mutter's virtual one. The bus starts no services: a second document
portal unmounts the desktop's own /run/user/<id>/doc. The
GPU is the real one, which Weston's software renderer (`cargo parallax shot`) can't offer dmabufs on.

usage: drive.py <output directory> <step>...
The list of projects and the trash are its own too, and go with it.

The environment may name: ENGINE (the binary the editor starts; default the stand-in), OPEN (a project's directory or a
scene file; the start screen without), DRIVE_SCREEN (WIDTHxHEIGHT), DRIVE_LOOK (dark, the default, or light), BUILD (the
directory with the binaries), FOREIGN (anything: the project is one that came from elsewhere).
steps: key KEYS (such as ctrl-shift-z) | hold KEYS (they stay down) | free KEYS | type TEXT | click X Y | double X Y | menu X Y (right click)
       move X Y | turn X Y (by so much, also for a caught pointer) | down | up | press BUTTON | release BUTTON (left, middle, right) | wheel N | drag X Y SECONDS
       wait SECONDS | shot NAME | kill (SIGKILL to the engine) | stall (SIGSTOP) | wake (SIGCONT)
       tell JSON (a command to the engine from outside, without waiting for the answer) | sh COMMAND
"""

import json
import os
import signal
import socket
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path

DISPLAY = "locus-editor-drive"
SIZE = os.environ.get("DRIVE_SCREEN", "1600x1000")
BUILD = Path(os.environ.get("BUILD", Path(__file__).parents[3] / "target/debug"))
ENGINE = os.environ.get("ENGINE", BUILD / "examples/stand-in")
OPEN = [os.environ["OPEN"]] if "OPEN" in os.environ else []
# Without these a window opens on the desktop of whoever runs this.
SCREEN = {"WAYLAND_DISPLAY": DISPLAY, "DISPLAY": ""}
LEFT, RIGHT, MIDDLE = 0x110, 0x111, 0x112
BUTTONS = {"left": LEFT, "right": RIGHT, "middle": MIDDLE}
# Linux's key codes (input-event-codes.h) by the names the editor's action table uses.
ROWS = {16: "qwertyuiop[]", 30: "asdfghjkl;'`", 43: "\\zxcvbnm,./", 2: "1234567890-="}
# What Shift makes of a key of a US keyboard.
SHIFTED = dict(zip('{}:"~|<>?!@#$%^&*()_+', "[];'`\\,./1234567890-="))
CODES = {letter: first + index for first, row in ROWS.items() for index, letter in enumerate(row)}
CODES |= {f"f{n}": 58 + n for n in range(1, 11)}
CODES |= {"ctrl": 29, "shift": 42, "alt": 56, "enter": 28, "escape": 1, "delete": 111, "backspace": 14, "tab": 15,
          "space": 57, " ": 57, "up": 103, "down": 108, "left": 105, "right": 106}
# What a desktop's portal tells of its settings: light or dark.
LOOK = {"dark": 1, "light": 2}[os.environ.get("DRIVE_LOOK", "dark")]
SETTINGS = """<node><interface name="org.freedesktop.portal.Settings">
  <method name="Read"><arg type="s" direction="in"/><arg type="s" direction="in"/><arg type="v" direction="out"/></method>
  <signal name="SettingChanged"><arg type="s"/><arg type="s"/><arg type="v"/></signal>
  <property name="version" type="u" access="read"/>
</interface></node>"""
# A session bus with no service directory.
BUS = """<!DOCTYPE busconfig PUBLIC "-//freedesktop//DTD D-Bus Bus Configuration 1.0//EN"
 "http://www.freedesktop.org/standards/dbus/1.0/busconfig.dtd">
<busconfig>
  <type>session</type>
  <listen>unix:tmpdir=/tmp</listen>
  <policy context="default">
    <allow send_destination="*" eavesdrop="true"/>
    <allow eavesdrop="true"/>
    <allow own="*"/>
  </policy>
</busconfig>
"""

if os.environ.get("EDITOR_DRIVE") != "inner":
    with tempfile.TemporaryDirectory(prefix="editor-drive-") as runtime:
        inner = os.environ | {
            "EDITOR_DRIVE": "inner",
            "PIPEWIRE_REMOTE": os.environ["XDG_RUNTIME_DIR"] + "/pipewire-0",
            "XDG_RUNTIME_DIR": runtime,
            "XDG_STATE_HOME": runtime + "/state",
            "XDG_DATA_HOME": runtime + "/data",
            "GIO_USE_VFS": "local",
        }
        if "FOREIGN" not in os.environ:
            trusted = Path(runtime) / "data/locus3d/trusted.json"
            trusted.parent.mkdir(parents=True)
            trusted.write_text('["/"]')
        config = Path(runtime) / "bus.conf"
        config.write_text(BUS)
        command = ["dbus-run-session", f"--config-file={config}", "--", sys.executable, *sys.argv]
        raise SystemExit(subprocess.run(command, env=inner).returncode)

from gi.repository import Gio, GLib  # noqa: E402

out = Path(sys.argv[1])
out.mkdir(parents=True, exist_ok=True)
children = []
clients = []


def start(name, command, **env):
    log = open(out / f"{name}.log", "w")
    child = subprocess.Popen(command, stdout=log, stderr=log, env=os.environ | env)
    children.append(child)
    return child


def call(path, interface, method, signature=None, *args, name=None):
    parameters = GLib.Variant(signature, args) if signature else None
    reply = bus.call_sync(name or interface, path, interface, method, parameters, None, 0, 10000, None)
    return reply.unpack()


def engine_pid(editor):
    found = subprocess.run(["pgrep", "-P", str(editor.pid)], capture_output=True, text=True)
    return int(found.stdout.split()[0])


def tell(command):
    # Kept open: the engine drops what a client that has gone still waits for.
    client = socket.socket(socket.AF_UNIX)
    client.connect(f"{os.environ['XDG_RUNTIME_DIR']}/locus3d/{engine_pid(editor)}.sock")
    client.sendall(json.dumps({"number": 1, "command": json.loads(command)}).encode() + b"\n")
    clients.append(client)


try:
    start("mutter", ["mutter", "--headless", "--wayland", "--no-x11", "--wayland-display", DISPLAY, "--virtual-monitor", SIZE])
    bus = Gio.bus_get_sync(Gio.BusType.SESSION)
    remote, cast = "org.gnome.Mutter.RemoteDesktop", "org.gnome.Mutter.ScreenCast"
    for _ in range(100):
        try:
            (session,) = call("/org/gnome/Mutter/RemoteDesktop", remote, "CreateSession")
            break
        except GLib.Error:
            time.sleep(0.1)
    session_id = call(session, "org.freedesktop.DBus.Properties", "Get", "(ss)", remote + ".Session", "SessionId", name=remote)[0]
    options = {"remote-desktop-session-id": GLib.Variant("s", session_id)}
    (casting,) = call("/org/gnome/Mutter/ScreenCast", cast, "CreateSession", "(a{sv})", options)
    # The pointer is drawn into the picture.
    options = {"cursor-mode": GLib.Variant("u", 1)}
    (stream,) = call(casting, cast + ".Session", "RecordMonitor", "(sa{sv})", "", options, name=cast)
    node = []
    bus.signal_subscribe(cast, cast + ".Stream", "PipeWireStreamAdded", stream, None, 0, lambda *a: node.append(a[5].unpack()[0]))
    call(session, remote + ".Session", "Start", name=remote)
    while not node:
        GLib.MainContext.default().iteration(True)

    def pointer(method, signature, *args):
        call(session, remote + ".Session", method, signature, *args, name=remote)

    at = [0.0, 0.0]

    def move(x, y):
        at[:] = [float(x), float(y)]
        pointer("NotifyPointerMotionAbsolute", "(sdd)", stream, *at)

    def shot(name):
        source = ["pipewiresrc", f"path={node[0]}", "num-buffers=1", "always-copy=true"]
        file = f"location={out / name}.png"
        subprocess.run(["gst-launch-1.0", "-q", *source, "!", "videoconvert", "!", "pngenc", "!", "filesink", file], check=True, timeout=20)

    def drag(x, y, seconds):
        begin, end, steps = list(at), (float(x), float(y)), max(1, int(float(seconds) * 125))
        for step in range(1, steps + 1):
            move(*(a + (b - a) * step / steps for a, b in zip(begin, end)))
            time.sleep(1 / 125)

    def keys(names, down):
        for name in names if down else names[::-1]:
            pointer("NotifyKeyboardKeycode", "(ub)", CODES[name], down)
            time.sleep(0.01)

    def press(names):
        keys(names, True)
        keys(names, False)

    def write(text):
        for letter in text:
            plain = SHIFTED.get(letter, letter.lower())
            press([plain] if plain == letter else ["shift", plain])

    def button(which, down):
        pointer("NotifyPointerButton", "(ib)", which, down)
        time.sleep(0.03)

    def click(x, y, which=LEFT, times=1):
        move(x, y)
        time.sleep(0.05)
        for _ in range(times):
            button(which, True)
            button(which, False)

    STEPS = {
        "key": (1, lambda names: press(names.split("-"))),
        "hold": (1, lambda names: keys(names.split("-"), True)),
        "free": (1, lambda names: keys(names.split("-"), False)),
        "type": (1, write),
        "click": (2, click),
        "double": (2, lambda x, y: click(x, y, times=2)),
        "menu": (2, lambda x, y: click(x, y, RIGHT)),
        "move": (2, move),
        "turn": (2, lambda x, y: pointer("NotifyPointerMotionRelative", "(dd)", float(x), float(y))),
        "down": (0, lambda: pointer("NotifyPointerButton", "(ib)", LEFT, True)),
        "up": (0, lambda: pointer("NotifyPointerButton", "(ib)", LEFT, False)),
        "press": (1, lambda which: button(BUTTONS[which], True)),
        "release": (1, lambda which: button(BUTTONS[which], False)),
        "wheel": (1, lambda n: pointer("NotifyPointerAxisDiscrete", "(ui)", 0, int(n))),
        "drag": (3, drag),
        "wait": (1, lambda seconds: time.sleep(float(seconds))),
        "shot": (1, shot),
        "tell": (1, tell),
        "sh": (1, lambda command: subprocess.run(command, shell=True, check=True, env=os.environ | SCREEN)),
        "kill": (0, lambda: os.kill(engine_pid(editor), signal.SIGKILL)),
        "stall": (0, lambda: os.kill(engine_pid(editor), signal.SIGSTOP)),
        "wake": (0, lambda: os.kill(engine_pid(editor), signal.SIGCONT)),
    }

    def read(_bus, _sender, _path, _interface, _method, parameters, reply):
        if parameters.unpack()[1] == "color-scheme":
            reply.return_value(GLib.Variant("(v)", (GLib.Variant("v", GLib.Variant("u", LOOK)),)))
        else:
            reply.return_dbus_error("org.freedesktop.portal.Error.NotFound", "no such setting")

    settings = Gio.DBusNodeInfo.new_for_xml(SETTINGS).interfaces[0]
    bus.register_object("/org/freedesktop/portal/desktop", settings, read, lambda *_: GLib.Variant("u", 2), None)
    threading.Thread(target=GLib.MainLoop().run, daemon=True).start()
    call("/org/freedesktop/DBus", "org.freedesktop.DBus", "RequestName", "(su)", "org.freedesktop.portal.Desktop", 0)

    editor = start("editor", [BUILD / "locus-editor", "--engine", ENGINE, *OPEN], RUST_BACKTRACE="1", **SCREEN)
    # Mutter makes the virtual pointer and keyboard on their first use, which it then loses.
    move(1, 1)
    press(["shift"])
    words = iter(sys.argv[2:])
    for word in words:
        count, step = STEPS[word]
        step(*(next(words) for _ in range(count)))
        if editor.poll() is not None:
            raise SystemExit(f"the editor ended with {editor.returncode} after {word}")
finally:
    for child in reversed(children):
        child.terminate()
        child.wait()
