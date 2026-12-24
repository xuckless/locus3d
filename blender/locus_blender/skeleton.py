"""The skeleton a game gets of a control rig: only the bones that deform or carry something, in one piece.

Blender's exporter keeps the parents that bones have in the rig. A bone's place below another is written as a move, a turn
and a scale, and that can't say where the end of a limb is that its controls stretch: every joint below it would be off. So
the exporter writes all bones side by side, each where it is, and here they are hung below each other such that each joint
stays there.
"""

import numpy as np
from mathutils import Matrix, Quaternion, Vector

PARTS = {"translation": (0, 0, 0), "rotation": (0, 0, 0, 1), "scale": (1, 1, 1)}


def lies_at(bone, other):
    """Whether two bones rest in the same place and are turned the same way, whatever their lengths."""
    if (bone.head_local - other.head_local).length > 1e-4:
        return False
    pairs = zip(bone.matrix_local, other.matrix_local)
    return all(abs(a - b) < 1e-3 for row in pairs for a, b in zip(*row))


# Of the size of a skeleton: how long a bone is at least that others are hung on by where it lies, and how near an end is.
LIMB = 0.05
NEAR = 0.005


def parents(bones, skins):
    """The parent of each bone among these alone, or None; parents come first. In a control rig a thigh often hangs on a
    bone that controls the hip, and not on the one that deforms it, though both lie in the same place. `skins` are the names
    of those that a mesh hangs on."""
    bones = dict.fromkeys(bones)
    stands_for = {}
    found = {}
    for bone in bones:
        found[bone] = None
        for above in bone.parent_recursive:
            if above not in stands_for:
                stands_for[above] = above if above in bones else next((other for other in bones if lies_at(other, above)), None)
            line = parent = stands_for[above]
            while line and line != bone:
                line = found.get(line)
            if parent and not line:
                found[bone] = parent
                break
    join(found, [bone for bone in bones if bone.name in skins])
    names = {bone.name: parent and parent.name for bone, parent in found.items()}
    return {name: names[name] for name in sorted(names, key=lambda name: depth(names, name))}


def join(found, skins):
    """Makes one piece of a skeleton whose parts only controls hold together: a foot goes on the shin that ends where it
    begins, and what is left over on the nearest limb. It changes no pose, but what bends a leg has to find it whole."""
    ends = [end for bone in found for end in (bone.head_local, bone.tail_local)]
    size = max((max(axis) - min(axis) for axis in zip(*ends)), default=0)
    limbs = [bone for bone in skins if bone.length >= size * LIMB]

    def line(bone):
        while bone:
            yield bone
            bone = found[bone]

    for bone in found:
        for limb in limbs:
            # Not on one that is beside what the rig itself says.
            if (limb.tail_local - bone.head_local).length < size * NEAR and bone not in line(limb):
                if found[bone] is None or found[bone] in line(limb):
                    found[bone] = limb
    parts = {}
    for bone in found:
        parts.setdefault(list(line(bone))[-1], []).append(bone)
    whole, *rest = sorted(parts, key=lambda top: -sum(bone.length for bone in parts[top])) or [None]
    held = [bone for bone in parts.get(whole, ()) if bone in limbs]
    for top in rest if held else ():
        found[top] = min(held, key=lambda limb: distance(top.head_local, limb))
        held += [bone for bone in parts[top] if bone in limbs]


def distance(point, bone):
    """From a point to the line of a bone."""
    way = bone.tail_local - bone.head_local
    along = (point - bone.head_local).dot(way) / max(way.length_squared, 1e-12)
    return (bone.head_local + way * min(max(along, 0), 1) - point).length


def depth(names, name):
    return 0 if name is None else 1 + depth(names, names[name])


def hang(gltf, blob, rigs):
    """Hangs the bones of each rig below each other. `rigs` has the parents of its bones by the rig's name. Gives the new
    binary part."""
    numbers = Numbers(gltf, blob)
    nodes = gltf["nodes"]
    for rig in [node for node in nodes if node.get("name") in rigs and "children" in node]:
        above = rigs[rig["name"]]
        bones = {nodes[child]["name"]: child for child in rig["children"] if nodes[child].get("name") in above}
        above = {name: parent for name, parent in above.items() if name in bones}
        rest = {name: [np.array([nodes[index].get(part, none)]) for part, none in PARTS.items()] for name, index in bones.items()}
        for name, values in below(above, rest).items():
            nodes[bones[name]].update({part: value[0].tolist() for part, value in zip(PARTS, values)})
            if parent := above[name]:
                rig["children"].remove(bones[name])
                nodes[bones[parent]].setdefault("children", []).append(bones[name])
        for animation in gltf.get("animations", []):
            repose(numbers, animation, bones, above, rest)
    return numbers.gather()


def below(above, places):
    """Places side by side as places below their parents: of each bone its moves, turns and scales, one a frame."""
    made = {name: [np.empty_like(value, dtype=np.float32) for value in values] for name, values in places.items()}
    for frame in range(max(len(values[0]) for values in places.values())):
        whole = {None: Matrix()}
        for name, parent in above.items():
            move, (x, y, z, w), scale = (value[min(frame, len(value) - 1)] for value in places[name])
            place = whole[parent].inverted_safe() @ Matrix.LocRotScale(Vector(move), Quaternion((w, x, y, z)), Vector(scale))
            move, turn, scale = place.decompose()
            # Not where the bone is in Blender, but where the engine will have it, which is what those below it go by.
            whole[name] = whole[parent] @ Matrix.LocRotScale(move, turn, scale)
            if frame < len(made[name][0]):
                if frame and turn.dot(Quaternion(made[name][1][frame - 1][[3, 0, 1, 2]])) < 0:
                    turn.negate()
                for value, new in zip(made[name], (move, (turn.x, turn.y, turn.z, turn.w), scale)):
                    value[frame] = new
    return made


def repose(numbers, animation, bones, above, rest):
    """The same for an animation, which has a key in every frame for each bone."""
    samplers = animation["samplers"]
    channels = {(channel["target"].get("node"), channel["target"]["path"]): channel for channel in animation["channels"]}
    places = {}
    for name, index in bones.items():
        moving = [channels.get((index, part)) for part in PARTS]
        values = [
            numbers.read(samplers[channel["sampler"]]["output"]) if channel else still
            for channel, still in zip(moving, rest[name])
        ]
        count = max(map(len, values))
        places[name] = [value if len(value) == count else np.repeat(value[:1], count, 0) for value in values]
    for name, values in below(above, places).items():
        for part, value in zip(PARTS, values):
            if channel := channels.get((bones[name], part)):
                old = samplers[channel["sampler"]]
                times = numbers.read(old["input"])
                if np.ptp(value, axis=0).max() < 1e-6 and len(value) > 2:
                    times, value = times[[0, -1]], value[[0, -1]]
                channel["sampler"] = len(samplers)
                samplers.append({**old, "input": numbers.add(times), "output": numbers.add(value)})
    animation["samplers"] = used(samplers, [(channel, "sampler") for channel in animation["channels"]])


def used(things, places):
    """Those of the things that are named somewhere, and the new numbers written there."""
    kept = sorted({holder[key] for holder, key in places})
    for holder, key in places:
        holder[key] = kept.index(holder[key])
    return [things[index] for index in kept]


class Numbers:
    """The binary part of a .glb, as the accessors in its JSON name what is in it."""

    SIZES = {"SCALAR": 1, "VEC3": 3, "VEC4": 4}

    def __init__(self, gltf, blob):
        self.gltf = gltf
        self.views = gltf.setdefault("bufferViews", [])
        self.accessors = gltf.setdefault("accessors", [])
        starts = [view.get("byteOffset", 0) for view in self.views]
        self.parts = [blob[start : start + view["byteLength"]] for start, view in zip(starts, self.views)]
        # What was added, to the number of its accessor.
        self.added = {}

    def read(self, index):
        accessor = self.accessors[index]
        size, start = self.SIZES[accessor["type"]], accessor.get("byteOffset", 0)
        return np.frombuffer(self.parts[accessor["bufferView"]], "<f4", accessor["count"] * size, start).reshape(-1, size)

    def add(self, values):
        """The accessor of some numbers, the same one for the same numbers."""
        kind = next(kind for kind, size in self.SIZES.items() if size == values.shape[1])
        part = values.astype("<f4").tobytes()
        if (kind, part) not in self.added:
            made = {"bufferView": len(self.views), "componentType": 5126, "count": len(values), "type": kind}
            # Of times, glTF demands them.
            bounds = {"min": values.min(0).tolist(), "max": values.max(0).tolist()} if kind == "SCALAR" else {}
            self.added[kind, part] = len(self.accessors)
            self.accessors.append(made | bounds)
            self.views.append({"buffer": 0})
            self.parts.append(part)
        return self.added[kind, part]

    def gather(self):
        """The binary part anew, without what nothing uses any more."""
        gltf = self.gltf
        shapes = [shape for mesh in gltf.get("meshes", []) for shape in mesh["primitives"]]
        lists = [of for shape in shapes for of in (shape["attributes"], *shape.get("targets", []))]
        places = [(of, name) for of in lists for name in of]
        places += [(shape, "indices") for shape in shapes if "indices" in shape]
        places += [(skin, "inverseBindMatrices") for skin in gltf.get("skins", [])]
        samplers = [sampler for animation in gltf.get("animations", []) for sampler in animation["samplers"]]
        places += [(sampler, end) for sampler in samplers for end in ("input", "output")]
        accessors = used(self.accessors, places)
        in_views = [*accessors, *gltf.get("images", [])]
        in_views += [accessor["sparse"][part] for accessor in accessors if "sparse" in accessor for part in ("indices", "values")]
        kept = used(list(zip(self.views, self.parts)), [(of, "bufferView") for of in in_views if "bufferView" in of])
        blob = bytearray()
        for view, part in kept:
            view["byteOffset"], view["byteLength"] = len(blob), len(part)
            blob += part + bytes(-len(part) % 4)
        for name, things in (("accessors", accessors), ("bufferViews", [view for view, _ in kept])):
            gltf[name] = things
            if not things:
                del gltf[name]
        if blob:
            gltf["buffers"][0]["byteLength"] = len(blob)
        return bytes(blob)
