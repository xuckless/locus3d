"""The bridge from outside: python3 -m unittest discover blender/tests. Every Blender here has settings of its own."""

import json
import os
import struct
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
PACKAGE = HERE.parent
JOB = PACKAGE / "locus_blender" / "job.py"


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


class Bridge(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)
        self.project = self.root / "game"
        for part in ("game/assets", "game/art", "blender", "runtime"):
            (self.root / part).mkdir(parents=True)
        self.env = os.environ | {
            "BLENDER_USER_RESOURCES": str(self.root / "blender"),
            "XDG_RUNTIME_DIR": str(self.root / "runtime"),
        }

    def blender(self, script, *args):
        command = ["blender", "-q", "-b", "--factory-startup", "--python-exit-code", "1", "--python", HERE / script]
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

    def test_everything_comes_through(self):
        code, report = self.job(self.make("everything"))
        self.assertEqual((code, report["files"][0]["warnings"]), (0, []))
        gltf, _ = read(self.project / "assets/models/everything.glb")
        nodes = {node["name"]: node for node in gltf["nodes"]}
        names = {index: node["name"] for index, node in enumerate(gltf["nodes"])}
        below = {
            node["name"]: sorted(names[child] for child in node["children"])
            for node in gltf["nodes"]
            if "children" in node
        }
        crate = nodes["Crate"]
        solid = {"Of": {"Cuboid": {"size": [2, 6, 4]}}}
        half = round(0.5**0.5, 5)
        rows = [
            ("names", set(nodes), {"Crate", "Lid", "Round", "Rig", "Lower", "Upper", "Body"}),
            ("parents", below, {"Crate": ["Lid"], "Rig": ["Body", "Lower"], "Lower": ["Upper"]}),
            # Blender's Z is up in the engine, its Y goes away from the viewer.
            ("metres and axes", crate["translation"], [1, 3, -2]),
            ("scale", crate["scale"], [1, 3, 2]),
            ("rotation", [round(part, 5) for part in crate["rotation"]], [0, half, 0, half]),
            ("size", bounds(gltf, "Crate"), ([-1, -1, -1], [1, 1, 1])),
            ("custom properties", (crate["extras"]["hit_points"], crate["extras"]["loot"]["gold"]), (5, 3)),
            ("components", crate["extras"]["locus"], {"RigidBody": "Dynamic", "Solid": solid}),
            ("a script", nodes["Round"]["extras"]["locus"], {"Script": {"file": "scripts/coin.ts"}}),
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
            "can't be applied to shape keys",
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


if __name__ == "__main__":
    unittest.main()
