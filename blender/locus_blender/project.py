"""The project a .blend belongs to, and the engine that runs in it. Without bpy."""

import json
import os
import socket
from pathlib import Path

# Authored types as the engine last gave them, so that the panel works without one.
TYPES = Path(".locus/types.json")


class Trouble(Exception):
    """Something a person is to read."""


def find(start):
    """The nearest directory from `start` up that has scenes/ or assets/."""
    start = Path(start).absolute()
    for directory in [start, *start.parents]:
        if any((directory / mark).is_dir() for mark in ("scenes", "assets")):
            return directory
    return None


def engine_socket(project):
    """The newest engine that runs in the project, as crates/protocol/src/wire.rs lays the sockets out."""
    runtime = os.environ.get("XDG_RUNTIME_DIR")
    sockets = Path(runtime, "locus3d").glob("*.sock") if runtime else []
    found = []
    for path in sockets:
        try:
            # An engine is started in its project; the socket is named by its process.
            if Path("/proc", path.stem, "cwd").resolve(strict=True) == Path(project).resolve():
                found.append((path.stat().st_mtime, path))
        except OSError:
            pass  # Left over from an engine that died.
    return max(found)[1] if found else None


def ask(path, command, seconds=2.0):
    """One command, its answer. This is also how a live drag would send `set`, over a connection that is kept."""
    with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as engine:
        engine.settimeout(seconds)
        engine.connect(str(path))
        engine.sendall(json.dumps({"number": 1, "command": command}).encode() + b"\n")
        for line in engine.makefile("rb"):
            # News comes in between.
            if answer := json.loads(line).get("answer"):
                result = answer["result"]
                if "Ok" not in result:
                    raise Trouble(f"the engine refused {command['do']}: {result['Err']}")
                return result["Ok"].get("value")
    raise Trouble("the engine closed the connection")


def fetch_types(project):
    """Asks the running engine for the authored types and keeps them. False without an engine."""
    path = engine_socket(project)
    if path is None:
        return False
    text = json.dumps(ask(path, {"do": "types"}))
    replace(Path(project) / TYPES, text.encode(), project)
    return True


def read_types(project):
    """The kept types by name; none before an engine was asked."""
    try:
        return {kind["name"]: kind for kind in json.loads((Path(project) / TYPES).read_text())}
    except FileNotFoundError:
        return {}


def replace(path, data, project):
    """Puts a file there whole or not at all; False if it is there already.

    The new file is made in .locus/ and moved. Made beside, the move would be a rename inside assets/, and that is an
    event for which Bevy's file watcher reloads nothing (AssetSourceEvent::RenamedAsset, bevy_asset 0.20).
    """
    path = Path(path)
    if path.is_file() and path.read_bytes() == data:
        return False
    path.parent.mkdir(parents=True, exist_ok=True)
    staging = Path(project) / ".locus"
    staging.mkdir(exist_ok=True)
    if staging.stat().st_dev != path.parent.stat().st_dev:
        # A move between file systems is a slow copy.
        staging = path.parent
    new = staging / f"{path.name}.{os.getpid()}.new"
    try:
        new.write_bytes(data)
        new.replace(path)
    finally:
        new.unlink(missing_ok=True)
    return True
