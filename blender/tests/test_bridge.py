"""The bridge from outside: python3 -m unittest discover blender/tests. Every Blender here has settings of its own."""

import json
import math
import os
import struct
import subprocess
import sys
import tempfile
import time
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
PACKAGE = HERE.parent
JOB = PACKAGE / "locus_blender" / "job.py"
ENGINE = Path(os.environ.get("LOCUS_ENGINE", PACKAGE.parent / "target/debug/locus-engine"))
sys.path.append(str(PACKAGE / "locus_blender"))
import project as projects  # noqa: E402  Without the add-on around it, which needs bpy.


def read(path):
    """The JSON of a .glb and its binary part."""
    data = path.read_bytes()
    magic, version, length, size = struct.unpack_from("<4sIII", data)
    assert (magic, version, length) == (b"glTF", 2, len(data)), "a whole file"
    return json.loads(data[20 : 20 + size]), data[28 + size :]


def bounds(gltf, name):
    """The least and the greatest corner of a mesh."""
    mesh = next(mesh for mesh in gltf["meshes"] if mesh["name"] == name)
    position = gltf["accessors"][mesh["primitives"][0]["attributes"]["POSITION"]]
    return position["min"], position["max"]


def places(entities):
    """Where entities are in the world, by name: turned, scaled and moved by all that they are below."""
    of = {entity["id"]: entity for entity in entities}

    def out(entity, point):
        if entity is None:
            return point
        transform = entity["components"]["Transform"]
        x, y, z, w = transform["rotation"]
        a, b, c = (part * scale for part, scale in zip(point, transform["scale"]))
        # Of a quaternion q and a point p, q p q'.
        s, t, u = 2 * (y * c - z * b), 2 * (z * a - x * c), 2 * (x * b - y * a)
        turned = (a + w * s + y * u - z * t, b + w * t + z * s - x * u, c + w * u + x * t - y * s)
        return out(of.get(entity["parent"]), [part + move for part, move in zip(turned, transform["translation"])])

    return {entity["name"]: out(entity, (0, 0, 0)) for entity in entities}


class Bridge(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)
        self.project = self.root / "game"
        for part in ("game/assets", "game/art", "blender", "runtime", "temporary"):
            (self.root / part).mkdir(parents=True)
        # The engine builds and starts nothing of a project that nobody has allowed.
        trusted = self.root / "data/locus3d/trusted.json"
        trusted.parent.mkdir(parents=True)
        trusted.write_text(json.dumps([str(self.root.resolve())]))
        self.env = os.environ | {
            "BLENDER_USER_RESOURCES": str(self.root / "blender"),
            "XDG_RUNTIME_DIR": str(self.root / "runtime"),
            "XDG_DATA_HOME": str(self.root / "data"),
            # Where Blender puts the files of its session.
            "TMPDIR": str(self.root / "temporary"),
        }

    def blender(self, script, *args, blend=None):
        opened = [blend] if blend else []
        command = ["blender", "-q", "-b", "--factory-startup", *opened, "--python-exit-code", "1", "--python", HERE / script]
        done = subprocess.run([*command, "--", *args], env=self.env, capture_output=True, text=True)
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)

    def make(self, case):
        blend = self.project / "art" / f"{case}.blend"
        self.blender("make.py", case, blend, PACKAGE)
        return blend

    def job(self, *args):
        done = subprocess.run([sys.executable, JOB, *args], env=self.env, capture_output=True, text=True)
        return done.returncode, json.loads(done.stdout) if done.stdout else None

    def engine(self):
        engine = subprocess.Popen(
            [sys.executable, HERE / "engine.py"], cwd=self.project, env=self.env, stdout=subprocess.PIPE, text=True
        )
        self.addCleanup(engine.stdout.close)
        self.addCleanup(engine.wait)
        self.addCleanup(engine.kill)
        self.assertEqual(engine.stdout.readline(), "ready\n")

    def real_engine(self):
        """How to give it a command, and its log."""
        log = self.root / "engine.log"
        with log.open("w") as out:
            engine = subprocess.Popen([ENGINE, "--headless"], cwd=self.project, env=self.env, stdout=out, stderr=out)
        self.addCleanup(engine.wait)
        self.addCleanup(engine.kill)
        socket = self.root / "runtime/locus3d" / f"{engine.pid}.sock"
        while not socket.exists():
            self.assertIsNone(engine.poll(), log.read_text())
            time.sleep(0.05)

        def do(what, **arguments):
            return projects.ask(socket, {"do": what, **arguments}, 60)

        return do, log

    def test_everything_comes_through(self):
        code, report = self.job(self.make("everything"))
        self.assertEqual((code, [row["warnings"] for row in report["files"]]), (0, [[]]), report)
        gltf, blob = read(self.project / "assets/models/everything.glb")
        nodes = {node["name"]: node for node in gltf["nodes"]}
        names = {index: node["name"] for index, node in enumerate(gltf["nodes"])}
        below = {
            node["name"]: sorted(names[child] for child in node["children"])
            for node in gltf["nodes"]
            if "children" in node
        }
        crate = nodes["Crate"]
        flag, tuft = (gltf["meshes"][nodes[name]["mesh"]]["primitives"][0] for name in ("Flag", "Tuft"))

        def numbers(part, name):
            about = gltf["accessors"][part["attributes"][name]]
            start = gltf["bufferViews"][about["bufferView"]].get("byteOffset", 0) + about.get("byteOffset", 0)
            count = about["count"] * {"SCALAR": 1, "VEC3": 3}[about["type"]]
            return struct.unpack_from(f"<{count}f", blob, start)

        pins = numbers(flag, "_PIN")
        solid = {"Of": {"Cuboid": {"size": [2, 6, 4]}}}
        half = round(0.5**0.5, 5)
        rows = [
            ("names", set(nodes), {"Crate", "Lid", "Round", "Flag", "Rig", "Lower", "Upper", "Body", "Tuft"}),
            ("parents", below, {"Crate": ["Lid"], "Rig": ["Body", "Lower", "Tuft"], "Lower": ["Upper"]}),
            # As glTF has them: Blender's Z is up, and its front, -Y, is +Z. The engine turns the whole to its own front, -Z.
            ("metres and axes", crate["translation"], [1, 3, -2]),
            ("scale", crate["scale"], [1, 3, 2]),
            ("rotation", [round(part, 5) for part in crate["rotation"]], [0, half, 0, half]),
            ("size", bounds(gltf, "Crate"), ([-1, -1, -1], [1, 1, 1])),
            ("custom properties", (crate["extras"]["hit_points"], crate["extras"]["loot"]["gold"]), (5, 3)),
            ("components", crate["extras"]["locus"], {"RigidBody": "Dynamic", "Solid": solid}),
            ("a script", nodes["Round"]["extras"]["locus"], {"Script": {"file": "scripts/coin.ts"}}),
            ("a cloth", nodes["Flag"]["extras"]["locus"], {"Cloth": {}, "Mass": 1}),
            ("and what it hangs by", (set(pins), sum(pins)), ({0.0, 0.5}, 0.25 * len(pins))),
            ("hair", nodes["Tuft"]["extras"]["locus"], {"Hair": {"width": 0.002}}),
            ("is lines", (tuft["mode"], gltf["accessors"][tuft["indices"]]["count"]), (1, 10)),
            ("each from its root", [round(number, 3) for number in numbers(tuft, "POSITION")[1::3]], [1, 1.1, 1.2, 1.3, 1.4, 1.5, 1.6]),
            ("on the bones of its surface", (nodes["Tuft"]["skin"], "JOINTS_0" in tuft["attributes"]), (nodes["Body"]["skin"], True)),
            ("in its colour", gltf["materials"][tuft["material"]]["pbrMetallicRoughness"]["baseColorFactor"], [1, 0, 0, 1]),
            ("on a bone", list(nodes["Upper"]["extras"]["locus"]), ["Solid"]),
            ("bones", [names[joint] for joint in gltf["skins"][0]["joints"]], ["Lower", "Upper"]),
            ("actions", sorted(action["name"] for action in gltf["animations"]), ["Walk", "Wave"]),
            ("shape keys", gltf["meshes"][nodes["Body"]["mesh"]]["extras"]["targetNames"], ["Smile"]),
            ("modifiers", bounds(gltf, "Round")[1][0] < 0.99, True),
            ("nothing of the add-on", "extras" in gltf["scenes"][0], False),
        ]
        for what, found, expected in rows:
            with self.subTest(what):
                self.assertEqual(found, expected)

    def test_a_control_rig_comes_as_its_deform_bones(self):
        code, report = self.job(self.make("character"))
        self.assertEqual(code, 0, report)
        self.assertEqual([line.split(":")[0] for line in report["files"][0]["warnings"]], ["metarig"])
        self.assertEqual(report["files"][0]["baked"], ["Shirt on Body: Base Color"])
        gltf, blob = read(self.project / "assets/models/character.glb")
        nodes = gltf["nodes"]
        names = [node["name"] for node in nodes]
        above = {names[child]: node["name"] for node in nodes for child in node.get("children", [])}
        joints = {names[joint] for skin in gltf["skins"] for joint in skin["joints"]}
        animations = {animation["name"]: animation for animation in gltf["animations"]}

        def times(name):
            inputs = [gltf["accessors"][sampler["input"]] for sampler in animations[name]["samplers"]]
            return min(input["min"][0] for input in inputs), max(input["max"][0] for input in inputs)

        def moved(name, path):
            return {names[of["node"]] for of in (channel["target"] for channel in animations[name]["channels"]) if of["path"] == path}

        rows = [
            ("only bones that deform", {name[:4] for name in joints}, {"DEF-"}),
            ("all of them", len(joints), 35),
            ("nothing else", set(names) - joints, {"rig", "Body"}),
            ("in one piece", [name for name in joints if above[name] == "rig"], ["DEF-spine"]),
            ("by what lies there", (above["DEF-thigh.L"], above["DEF-upper_arm.R"]), ("DEF-spine", "DEF-shoulder.R")),
            ("each from its first frame", (times("Walk"), times("Wave")), ((0, 1), (0, 1.25))),
            ("motion of the controls", (moved("Walk", "rotation"), moved("Wave", "rotation")), (joints, joints)),
            ("shape keys of an action not in use", moved("Walk", "weights"), {"Body"}),
            ("none where none are keyed", moved("Wave", "weights"), set()),
            ("a bone of a ragdoll", sorted(nodes[names.index("DEF-thigh.L")]["extras"]["locus"]), ["Joint", "Mass", "RigidBody", "Solid"]),
            ("a hinge", nodes[names.index("DEF-shin.R")]["extras"]["locus"], {"Joint": {"min": [0, 0, 0], "max": [140, 0, 0]}}),
            ("joints only where there are limits", sum("Joint" in node.get("extras", {}).get("locus", {}) for node in nodes), 4),
            ("nothing left over", gltf["buffers"][0]["byteLength"], len(blob)),
        ]
        for what, found, expected in rows:
            with self.subTest(what):
                self.assertEqual(found, expected)

    def test_what_gltf_can_not_say_is_baked(self):
        blend = self.make("materials")
        code, report = self.job(blend)
        row = report["files"][0]
        self.assertEqual(code, 0, report)
        channels = "Base Color, Roughness, Normal"
        self.assertEqual(row["baked"], [f"Rough.001 on Rock: {channels}", f"Rough on Stone: {channels}"])
        self.assertEqual([line.split(":")[0] for line in row["warnings"]], ["Rough", "Toon"])
        gltf, blob = read(self.project / "assets/models/materials.glb")
        materials = {material["name"]: material for material in gltf["materials"]}
        meshes = {mesh["name"]: mesh["primitives"] for mesh in gltf["meshes"]}
        maps = {
            name: {attribute for shape in shapes for attribute in shape["attributes"] if attribute.startswith("TEXCOORD")}
            for name, shapes in meshes.items()
        }

        def picture(look):
            """The colours in it, and its size."""
            image = gltf["images"][gltf["textures"][look["index"]]["source"]]
            view = gltf["bufferViews"][image["bufferView"]]
            path = self.root / "picture.png"
            path.write_bytes(blob[view["byteOffset"] :][: view["byteLength"]])
            self.blender("colours.py", path, self.root / "colours.json")
            return json.loads((self.root / "colours.json").read_text())

        rough = materials["Rough"]
        colours, bumps = picture(rough["pbrMetallicRoughness"]["baseColorTexture"]), picture(rough["normalTexture"])
        rows = [
            ("what glTF can say stays", set(materials["Plain"]["pbrMetallicRoughness"]), {"baseColorTexture", "metallicFactor", "roughnessFactor"}),
            ("numbers stay numbers", rough["pbrMetallicRoughness"]["metallicFactor"], 0.25),
            ("the size that was asked for", colours["size"], [64, 64]),
            ("red above and green below", {"ff0000", "00ff00"} <= set(colours["most"]), True),
            ("bumps", len(bumps["most"]) > 2, True),
            ("one map each", set.union(*maps.values()), {"TEXCOORD_0"}),
            ("which is the picture's", rough["normalTexture"].get("texCoord", 0), 0),
        ]
        for what, found, expected in rows:
            with self.subTest(what):
                self.assertEqual(found, expected)
        _, report = self.job(blend)
        self.assertEqual(report["files"][0]["state"], "unchanged")

    def test_a_character_of_a_studio(self):
        code, report = self.job(self.make("studio"))
        self.assertEqual(code, 0, report)
        row = report["files"][0]
        gltf, _ = read(self.project / "assets/models/studio.glb")
        nodes = {node["name"]: node for node in gltf["nodes"]}
        materials = {material["name"]: material for material in gltf["materials"]}
        meshes = {mesh["name"]: mesh for mesh in gltf["meshes"]}
        targets = [gltf["accessors"][target["POSITION"]] for target in meshes["Lashes"]["primitives"][0]["targets"]]
        above = {gltf["nodes"][child]["name"]: name for name, node in nodes.items() for child in node.get("children", ())}
        moved = {animation["name"]: {channel["target"]["path"] for channel in animation["channels"]} for animation in gltf["animations"]}
        rows = [
            ("both halves, with a shape key", bounds(gltf, "Lashes"), ([-2.5, -0.5, -0.5], [2.5, 0.5, 0.5])),
            ("which moves both", [(target["min"], target["max"]) for target in targets], [([0, -1, 0], [0, -1, 0])]),
            ("by its name", meshes["Lashes"]["extras"]["targetNames"], ["Blink"]),
            ("and its action", moved.get("Wink"), {"weights"}),
            ("a driver of a shape key", [round(weight, 4) for weight in meshes["Lid"]["weights"]], [0.5]),
            ("an action with a lost bone", "translation" in moved.get("Sneer", ()), True),
            ("a leg in one piece", [above.get(bone) for bone in ("Foot", "Shin", "Pocket", "Thigh")], ["Shin", "Thigh", "Thigh", "Leg"]),
            ("nothing that is off", "Spare" in nodes, False),
            ("glass is nearly clear", round(materials["Cornea"]["pbrMetallicRoughness"]["baseColorFactor"][3], 3), 0.1),
            ("partly clear", materials["Veil"]["pbrMetallicRoughness"]["baseColorFactor"][3], 0.25),
            ("both blend", {materials[name].get("alphaMode") for name in ("Cornea", "Veil")}, {"BLEND"}),
            ("one of two outputs", materials["Hair"]["pbrMetallicRoughness"]["baseColorFactor"], [1, 0, 0, 1]),
            ("no strands without a direction", "KHR_materials_anisotropy" in materials["Hair"].get("extensions", {}), False),
            ("tiles become one picture", row["baked"], ["Skin on Skin: Base Color"]),
            ("on the only map", {name for name in meshes["Skin"]["primitives"][0]["attributes"] if name[:3] == "TEX"}, {"TEXCOORD_0"}),
        ]
        for what, found, expected in rows:
            with self.subTest(what):
                self.assertEqual(found, expected)

    def test_which_files_come_of_a_blend(self):
        rows = [
            ("plain", {"plain": {"Thing"}}),
            ("assets", {"Tree": {"Trunk", "Leaf"}, "Rock _1": {"Rock"}}),
            ("two_scenes", {"two_scenes-Day": {"First"}, "two_scenes-Night": {"Second"}}),
        ]
        for case, files in rows:
            with self.subTest(case):
                blend = self.make(case)
                models = self.project / "assets/models"
                _, report = self.job(blend)
                made = [self.project / row["path"] for row in report["files"]]
                self.assertEqual({path.stem for path in made}, set(files), report)
                for path in made:
                    names = {node["name"] for node in read(path)[0]["nodes"]}
                    self.assertEqual(names, files[path.stem])

                # The same content is not written again, whatever else was saved.
                times = [path.stat().st_mtime_ns for path in made]
                _, report = self.job(blend)
                self.assertEqual({row["state"] for row in report["files"]}, {"unchanged"})
                self.assertEqual([path.stat().st_mtime_ns for path in made], times)
                made[0].write_bytes(b"old")
                _, report = self.job(blend)
                self.assertEqual(report["files"][0]["state"], "written")
                self.assertEqual(list(models.glob("*.new")) + list(self.project.glob(".locus/*")), [])

    def test_what_is_broken_is_said(self):
        rows = [
            ("nothing", "there is nothing in it"),
            ("same_names", "rename one"),
            ("outside", "not inside assets/"),
            ("lost_project", "is not there"),
            ("bad_components", "Thing: its components are not JSON"),
        ]
        for case, reason in rows:
            with self.subTest(case):
                code, report = self.job(self.make(case))
                said = [report.get("error", ""), *(row.get("error", "") for row in report["files"])]
                self.assertEqual((code, any(reason in text for text in said)), (1, True), report)
                self.assertEqual(list(self.root.rglob("*.glb")), [])
        with self.subTest("no project"):
            blend = self.make("plain").rename(self.root / "plain.blend")
            code, report = self.job(blend)
            self.assertEqual((code, "in no project" in report["error"]), (1, True), report)
        with self.subTest("a full disk or a lock"):
            blend = self.make("plain")
            (self.project / "assets").chmod(0o500)
            code, report = self.job(blend)
            (self.project / "assets").chmod(0o700)
            self.assertEqual((code, report["files"][0]["state"]), (1, "failed"), report)
        with self.subTest("no .blend"):
            broken = self.project / "art/broken.blend"
            for text in (b"no blend", None):
                broken.write_bytes(text) if text else broken.unlink()
                code, report = self.job(broken)
                self.assertEqual((code, bool(report["error"])), (1, True), report)
        with self.subTest("no Blender"):
            code, report = self.job("--blender", "/nowhere/blender", self.project / "art/plain.blend")
            self.assertEqual((code, "can't start" in report["error"]), (1, True), report)
        with self.subTest("wrong arguments"):
            self.assertEqual(self.job(), (2, None))

    def test_the_odd_goes_out_with_a_warning(self):
        blend = self.make("odd")
        self.engine()
        code, report = self.job(blend)
        warnings = "\n".join(report["files"][0]["warnings"])
        self.assertEqual((code, report["files"][0]["state"]), (0, "written"))
        for part in (
            "unit scale is 0.01",
            "lost.png is missing",
            "shape keys come out of them with different vertices",
            "no component 'RigidBdy'; close to it: RigidBody",
            "Lens.fov must be a number",
            "Solid must be one of AsSeen, Of",
            "Name comes from the object itself",
        ):
            with self.subTest(part):
                self.assertIn(part, warnings)

    def test_the_addon(self):
        self.engine()
        self.blender("addon.py", self.project, PACKAGE)

    @unittest.skipUnless(ENGINE.is_file(), "needs an engine: cargo build -p locus-engine, or LOCUS_ENGINE")
    def test_the_engine_has_every_bone_where_blender_has_it(self):
        blend, poses = self.make("character"), self.root / "poses.json"
        self.job(blend)
        self.blender("poses.py", poses, blend=blend)
        do, _ = self.real_engine()
        do("new_scene")
        hero = do("spawn", components={"Model": "models/character.glb"})
        self.assertEqual([action["name"] for action in do("animations", id=hero)], ["Walk", "Wave"])
        worst = (0,)
        for name, frames in json.loads(poses.read_text()).items():
            do("insert", id=hero, components={"Animation": {"name": name}})
            do("pause")
            tick = 0
            for frame, bones in frames.items():
                # 60 ticks for 24 frames; the first tick shows the first frame.
                now = int(frame) * 60 // 24 + 1
                do("step", ticks=now - tick)
                tick = now
                there = places(do("query", fetch=["Transform"]))
                for bone, (x, y, z) in bones.items():
                    # The front, -Y in Blender, is -Z in the engine.
                    worst = max(worst, (math.dist(there[bone], (-x, z, y)), bone, name, frame))
            do("stop")
        print(f"\nthe largest difference is {worst[0] * 1000:.3f} mm: {worst[1:]}", file=sys.stderr)
        self.assertLess(worst[0], 0.0002, worst)

    @unittest.skipUnless(ENGINE.is_file(), "needs an engine: cargo build -p locus-engine, or LOCUS_ENGINE")
    def test_what_moves_in_blender_moves_in_the_engine(self):
        self.real_engine()
        self.blender("live.py", self.project, PACKAGE)

    @unittest.skipUnless(ENGINE.is_file(), "needs an engine: cargo build -p locus-engine, or LOCUS_ENGINE")
    def test_a_walk_gets_on_by_its_root_and_tells_its_steps(self):
        _, report = self.job(self.make("strider"))
        self.assertEqual(report["files"][0]["state"], "written", report)
        stride = read(self.project / "assets/models/strider.glb")[0]["animations"][0]
        self.assertEqual(
            stride["extras"]["locus"], {"events": [{"name": "footstep", "seconds": 0}, {"name": "footstep", "seconds": 0.5}]}
        )
        script = self.project / "scripts/ear.ts"
        script.parent.mkdir()
        script.write_text(
            'import { get, set, type Id } from "locus";\n'
            "export function tick(): void {}\n"
            'export function step(self: Id): void { set(self, "Name", get(self, "Name") + "."); }\n'
        )
        do, _ = self.real_engine()
        do("new_scene")
        ear = do("spawn", components={"Name": "Ear", "Script": {"file": "scripts/ear.ts"}})
        animation = {"name": "Stride", "root_motion": "Entity"}
        hears = [{"signal": "footstep", "target": ear, "function": "step"}]
        hero = do("spawn", components={"Model": "models/strider.glb", "Animation": animation, "Connections": hears})
        do("pause")
        do("step", ticks=1)
        begins = places(do("query", fetch=["Transform"]))
        do("step", ticks=120)
        now = do("query", fetch=["Transform"])
        there = places(now)
        self.assertLess(math.dist(there["root"], (0, 0, -2.4)), 0.001, there["root"])
        # After two whole rounds it stands as at the beginning, and further on.
        hips = [part - gone for part, gone in zip(there["DEF-spine"], (0, 0, -2.4))]
        self.assertLess(math.dist(hips, begins["DEF-spine"]), 0.001)
        entity = next(entity for entity in now if entity["id"] == hero)["components"]["Transform"]["translation"]
        self.assertLess(math.dist(entity, (0, 0, -2.4)), 0.001, entity)
        self.assertEqual(do("get", id=ear)["name"], "Ear.....")

    @unittest.skipUnless(ENGINE.is_file(), "needs an engine: cargo build -p locus-engine, or LOCUS_ENGINE")
    def test_a_save_shows_in_the_running_engine(self):
        blend = self.make("yard")
        model = self.project / "assets/models/yard.glb"
        do, log = self.real_engine()

        def save(change):
            self.blender("save.py", blend, PACKAGE, change)

        def ids():
            return {entity["name"]: entity["id"] for entity in do("query")}

        def picture():
            path = self.root / "picture.png"
            do("screenshot", path=str(path), **{"from": {"eye": [0, 6, 14], "at": [0, 2, 0]}})
            return path.read_bytes()

        def top_at(x, z):
            """What is highest at a place, and how high."""
            hit = do("cast", **{"from": [x, 50, z]}, direction=[0, -1, 0])
            return hit["id"], round(hit["point"][1], 2)

        save("pass")
        do("new_scene")
        do("spawn", components={"DirectionalLight": {}})
        yard = do("spawn", components={"Name": "Yard", "Model": "models/yard.glb"})
        self.assertEqual(set(ids()), {None, "Yard", "Scene", "Ground", "Crate"})
        crate, ground = ids()["Crate"], ids()["Ground"]
        # In Blender it stands 3 to the front and 2 to the right as one looks at it from there. So it does in the engine.
        self.assertEqual(top_at(-2, -3), (crate, 4.5))
        self.assertEqual([wave["name"] for wave in do("animations", id=yard)], ["Wave"])

        with self.subTest("a second save"):
            before = picture()
            save("of['Crate'].location.z = 6")
            self.assertEqual(do("get", id=crate)["components"]["Transform"]["translation"], [2, 6, 3])
            self.assertEqual(top_at(-2, -3), (crate, 6.5))
            self.assertNotEqual(picture(), before)

        with self.subTest("a save while the game runs"):
            do("pause")
            save("of['Ground'].location.z -= 1")
            self.assertEqual(top_at(6, 0), (ground, -1))
            do("step", ticks=300)
            self.assertEqual(top_at(-2, -3), (crate, 0))
            do("stop")

        with self.subTest("a broken file"):
            scene, whole = do("query", fetch=["Transform"]), model.read_bytes()
            model.write_bytes(whole[:-100])
            before = picture()
            for _ in range(5):
                self.assertEqual(do("query", fetch=["Transform"]), scene)
            self.assertEqual(log.read_text().count("yard.glb stays as it was"), 1)
            model.write_bytes(whole)
            self.assertEqual(do("query", fetch=["Transform"]), scene)
            self.assertEqual(picture(), before)

        with self.subTest("a rename"):
            do("set", id=crate, component="Transform", path="translation.x", value=5)
            world = self.project / "world.bsn"
            do("save", path=str(world))
            save("of['Crate'].name = 'Box'")
            self.assertEqual(set(ids()), {None, "Yard", "Scene", "Ground", "Box"})
            self.assertEqual(log.read_text().count(f"no longer has the entity {crate}"), 1)
            self.assertIn(str(crate), world.read_text())
            save("of['Box'].name = 'Crate'")
            do("open", path=str(world))
            self.assertEqual(do("get", id=crate)["components"]["Transform"]["translation"], [5, 6, 3])
        do("quit")


if __name__ == "__main__":
    unittest.main()
