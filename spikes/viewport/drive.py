#!/usr/bin/env python3
"""Runs the editor in a Mutter of its own, without a screen, and plays a script of pointer input and screenshots to it.

Nothing reaches the desktop: Mutter gets a runtime directory and a bus of its own (only PipeWire, which carries the
screenshots, is the user's), and the pointer is Mutter's virtual one. The bus starts no services: a second document
portal unmounts the desktop's own /run/user/<id>/doc. The
GPU is the real one, which Weston's software renderer (`cargo parallax shot`) can't offer dmabufs on.

usage: drive.py <output directory> <step>...
steps: move X Y | down | up | wheel N | drag X Y SECONDS | wait SECONDS | shot NAME | kill (SIGKILL to the engine) | stall (SIGSTOP)
       jitter SECONDS (the pointer moves 125 times a second, button as it is) | cpu (of both processes, over 3 s)
"""

import os
import signal
import subprocess
import sys
import tempfile
import time
from pathlib import Path

DISPLAY = "viewport-spike"
SIZE = os.environ.get("VIEWPORT_SCREEN", "1400x900")
BIN = Path(__file__).parent / "target" / os.environ.get("PROFILE", "debug")
LEFT = 0x110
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

if os.environ.get("VIEWPORT_DRIVE") != "inner":
    with tempfile.TemporaryDirectory(prefix="viewport-spike-") as runtime:
        inner = os.environ | {
            "VIEWPORT_DRIVE": "inner",
            "PIPEWIRE_REMOTE": os.environ["XDG_RUNTIME_DIR"] + "/pipewire-0",
            "XDG_RUNTIME_DIR": runtime,
            "GIO_USE_VFS": "local",
        }
        config = Path(runtime) / "bus.conf"
        config.write_text(BUS)
        command = ["dbus-run-session", f"--config-file={config}", "--", sys.executable, *sys.argv]
        raise SystemExit(subprocess.run(command, env=inner).returncode)

from gi.repository import Gio, GLib  # noqa: E402

out = Path(sys.argv[1])
out.mkdir(parents=True, exist_ok=True)
children = []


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
    found = subprocess.run(["pgrep", "-P", str(editor.pid), "-x", "viewport-engine"], capture_output=True, text=True)
    return int(found.stdout.split()[0])


def cpu_seconds(pid):
    fields = Path(f"/proc/{pid}/stat").read_text().rsplit(")", 1)[1].split()
    return (int(fields[11]) + int(fields[12])) / os.sysconf("SC_CLK_TCK")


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

    def jitter(seconds):
        x, y = at
        for step in range(int(float(seconds) * 125)):
            move(x + step % 40, y + step % 7)
            time.sleep(1 / 125)

    def cpu():
        pids = {"editor": editor.pid, "engine": engine_pid(editor)}
        before = {name: cpu_seconds(pid) for name, pid in pids.items()}
        time.sleep(3)
        print({name: f"{(cpu_seconds(pid) - before[name]) / 3:.1%} of a core" for name, pid in pids.items()}, flush=True)

    STEPS = {
        "move": (2, move),
        "down": (0, lambda: pointer("NotifyPointerButton", "(ib)", LEFT, True)),
        "up": (0, lambda: pointer("NotifyPointerButton", "(ib)", LEFT, False)),
        "wheel": (1, lambda n: pointer("NotifyPointerAxisDiscrete", "(ui)", 0, int(n))),
        "drag": (3, drag),
        "jitter": (1, jitter),
        "wait": (1, lambda seconds: time.sleep(float(seconds))),
        "shot": (1, shot),
        "kill": (0, lambda: os.kill(engine_pid(editor), signal.SIGKILL)),
        "stall": (0, lambda: os.kill(engine_pid(editor), signal.SIGSTOP)),
        "cpu": (0, cpu),
    }

    editor = start("editor", [BIN / "viewport-editor"], WAYLAND_DISPLAY=DISPLAY, DISPLAY="", RUST_BACKTRACE="1")
    # Mutter makes the virtual pointer on its first motion, which it then loses.
    move(1, 1)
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
