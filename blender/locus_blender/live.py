"""Live link: an object moved in Blender moves in the running engine at once, by its command `live`. What is shown there is how
the open scene differs from the exported files, so the next export holds just that. While nothing moves nothing runs.
"""

import atexit
import json
import socket
import struct

import bpy
from bpy.app.handlers import persistent
from mathutils import Matrix, Quaternion

from . import export
from . import project as projects
from .project import Trouble

# In seconds: how soon after a message its answer is looked for.
SOON = 0.01
# Blender's exporter turns lights so that they shine along -Z, as glTF has it (io_scene_gltf2, tree.py).
OF_LIGHTS = Quaternion((2**0.5 / 2, -(2**0.5) / 2, 0, 0)).to_matrix().to_4x4()
# Metres, parts of a quaternion, or times: less is rounding.
SMALL = 1e-5


class Model:
    """An exported file: where it has its nodes, and which of them are elsewhere now."""

    def __init__(self, project, path):
        self.project, self.path = project, path
        self.version = None
        self.nodes = {}
        self.moved = {}

    def read(self):
        """Takes in a new version of the file. True if there was one."""
        try:
            path = self.project / "assets" / self.path
            stat = path.stat()
            version = (stat.st_mtime_ns, stat.st_size, stat.st_ino)
            if version == self.version:
                return False
            with path.open("rb") as file:
                size = struct.unpack("<12xI4x", file.read(20))[0]
                gltf = json.loads(file.read(size))
        except (OSError, ValueError, struct.error):
            # Not exported yet: the engine has nothing to move.
            version, gltf = None, {}
        self.version = version
        self.nodes = {
            node["name"]: (
                tuple(node.get("translation", (0, 0, 0))),
                tuple(node.get("rotation", (0, 0, 0, 1))),
                tuple(node.get("scale", (1, 1, 1))),
            )
            for node in gltf.get("nodes", [])
            if "name" in node
        }
        return True

    def look(self, names):
        """Sees where these objects are."""
        for name in names:
            owner = bpy.data.objects.get(name)
            there = self.nodes.get(name)
            place = place_of(owner, self.nodes) if owner and there else None
            if place is None or is_near(place, there):
                self.moved.pop(name, None)
            else:
                self.moved[name] = place

    def command(self):
        nodes = {
            name: dict(zip(("translation", "rotation", "scale"), place)) for name, place in sorted(self.moved.items())
        }
        return {"do": "live", "model": self.path, "nodes": nodes}


def in_world(owner):
    return owner.matrix_world @ OF_LIGHTS if owner.type == "LIGHT" else owner.matrix_world


def goes_by_bones(owner):
    return any(modifier.type == "ARMATURE" and modifier.object for modifier in owner.modifiers)


def place_of(owner, nodes):
    """Where the exporter would put the node of an object: below its parent, Y up. None for what goes by bones."""
    parent = owner.parent if owner.parent and owner.parent.name in nodes else None
    if goes_by_bones(owner) or parent and (owner.parent_type == "BONE" or goes_by_bones(parent)):
        return None
    matrix = in_world(owner)
    if parent:
        matrix = in_world(parent).inverted_safe() @ matrix
    move, turn, size = matrix.decompose()
    if owner.instance_type == "COLLECTION" and owner.instance_collection:
        move = Matrix.LocRotScale(move, turn, size) @ -owner.instance_collection.instance_offset
    turn.normalize()
    return (move.x, move.z, -move.y), (turn.x, turn.z, -turn.y, turn.w), (size.x, size.z, size.y)


def is_near(place, other):
    def near(some, others):
        return all(abs(a - b) <= SMALL * max(1, abs(b)) for a, b in zip(some, others))

    (move, turn, size), (its_move, its_turn, its_size) = place, other
    # A quaternion and its opposite are one turn.
    turns = near(turn, its_turn) or near([-part for part in turn], its_turn)
    return near(move, its_move) and turns and near(size, its_size)


class Line:
    """The connection to an engine while things move. It never waits: what can't go out now goes out later."""

    def __init__(self, path):
        self.path = path
        self.out = b""
        self.heard = b""
        # Commands without an answer yet.
        self.asked = 0
        self.socket = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        self.socket.setblocking(False)
        try:
            self.socket.connect(str(path))
        except OSError:
            self.socket.close()
            raise

    def send(self, command):
        self.asked += 1
        self.out += json.dumps({"number": self.asked, "command": command}).encode() + b"\n"

    def go_on(self):
        """Moves what can be moved now. Gives why the engine refused something."""
        refused = None
        try:
            while self.out:
                self.out = self.out[self.socket.send(self.out) :]
        except BlockingIOError:
            pass
        try:
            while self.asked:
                data = self.socket.recv(1 << 16)
                if not data:
                    raise ConnectionError("the engine closed the connection")
                *lines, self.heard = (self.heard + data).split(b"\n")
                for line in lines:
                    # News comes in between.
                    if answer := json.loads(line).get("answer"):
                        self.asked -= 1
                        refused = answer["result"].get("Err") or refused
        except BlockingIOError:
            pass
        return refused


class Link:
    """What the link is doing. It is of this session, and in no .blend: another person's file can't turn it on."""

    on = False
    models = []
    # The names of objects that may have moved since they were looked at.
    touched = set()
    # While something is on its way.
    line = None
    # By (engine, model) what the engine was told last.
    told = {}
    trouble = None


def reset():
    """The files of the open .blend, as they are planned now, and all that is elsewhere than in them."""
    known = {(model.project, model.path): model for model in Link.models}
    Link.models = []
    for scene in bpy.data.scenes:
        try:
            files = [(file.project, file.path) for file in export.plan(scene)]
        except Trouble:
            continue  # The panel shows it.
        Link.models.extend(known.get(file) or Model(*file) for file in files)
    look_over()


def look_over():
    """Has every object looked at."""
    Link.touched.update(name for model in Link.models for name in model.nodes)
    wake()


def wake():
    if not bpy.app.timers.is_registered(pump):
        bpy.app.timers.register(pump, first_interval=0)


def pump():
    """One step of the link, which never waits for the engine. Seconds until the next, or None when nothing is left."""
    if not Link.on:
        return None
    try:
        busy = step()
    except (OSError, ValueError) as error:
        # The engine is gone, or it is another program. The next move looks for one again.
        Link.trouble = str(error)
        Link.told = {}
        busy = False
    if busy:
        return SOON
    hang_up()
    return None


def step():
    if Link.line:
        if refused := Link.line.go_on():
            Link.trouble = f"the engine refused it: {refused}"
        if Link.line.asked:
            # Moves meanwhile go out as one when it has answered.
            return True
    for model in Link.models:
        if model.read():
            # The engine shows the new file as it is.
            Link.told = {key: told for key, told in Link.told.items() if key[1] != model.path}
            Link.touched.update(model.nodes)
    names, Link.touched = Link.touched, set()
    for model in Link.models:
        model.look(names)
        path = projects.engine_socket(model.project)
        if path is None:
            continue
        command = model.command()
        # The first time also if nothing is moved: another Blender may have left something.
        if Link.told.get((path, model.path)) == command["nodes"]:
            continue
        if Link.line is None or Link.line.path != path:
            hang_up()
            Link.line = Line(path)
            Link.trouble = None
        Link.line.send(command)
        Link.line.go_on()
        Link.told[path, model.path] = command["nodes"]
    return Link.line is not None and Link.line.asked > 0


def hang_up():
    """Kept open, it would have to read the engine's news for ever."""
    if Link.line:
        Link.line.socket.close()
        Link.line = None


def let_go():
    """The engine shows its files again."""
    hang_up()
    for (path, model), nodes in Link.told.items():
        if nodes:
            try:
                projects.ask(path, {"do": "live", "model": model, "nodes": {}}, 0.5)
            except (Trouble, OSError, ValueError):
                pass  # It has ended.
    Link.told = {}


@persistent
def after_update(_scene, depsgraph):
    """After every change in Blender, also many times a second in a drag: only what costs nothing."""
    moved = [
        update.id.name for update in depsgraph.updates if update.is_updated_transform and isinstance(update.id, bpy.types.Object)
    ]
    if moved:
        Link.touched.update(moved)
        wake()


@persistent
def after_undo(_scene, _more=None):
    look_over()


@persistent
def before_load(_blend, _more=None):
    let_go()
    Link.models = []


@persistent
def after_load(_blend, _more=None):
    reset()


HANDLERS = (
    (bpy.app.handlers.depsgraph_update_post, after_update),
    (bpy.app.handlers.undo_post, after_undo),
    (bpy.app.handlers.redo_post, after_undo),
    (bpy.app.handlers.load_pre, before_load),
    (bpy.app.handlers.load_post, after_load),
)


def turn(on):
    if on == Link.on:
        return
    Link.on = on
    for handlers, handler in HANDLERS:
        handlers.append(handler) if on else handlers.remove(handler)
    if on:
        atexit.register(let_go)
        reset()
    else:
        atexit.unregister(let_go)
        let_go()
        Link.models, Link.touched, Link.trouble = [], set(), None


def exported():
    """An export has ended: there may be new files."""
    if Link.on:
        reset()


def register():
    bpy.types.WindowManager.locus_live = bpy.props.BoolProperty(
        name="Live Link",
        description="Show in the running engine what is moved here, before it is saved. For this session",
        get=lambda _manager: Link.on,
        set=lambda _manager, on: turn(on),
    )


def unregister():
    turn(False)
    if bpy.app.timers.is_registered(pump):
        bpy.app.timers.unregister(pump)
    del bpy.types.WindowManager.locus_live
