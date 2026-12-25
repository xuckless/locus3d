#!/usr/bin/env python3
"""Exports a saved .blend with a Blender of its own. As a program, for agents and the cooker:

    python3 job.py tree.blend

The report is one line of JSON on stdout: {"blend": ..., "files": [{"path": "assets/models/tree.glb", "from":
"scene Scene", "state": "written" | "unchanged" | "failed", "warnings": [...], "baked": [...], "error": ...}], "error": ...}. An error is
there only if something failed. Exit code 0: all files are up to date; 1: something failed; 2: wrong arguments.
"""

import json
import os
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
# The most that one export may take.
GB = 10
# The package, by whatever name it is installed, without what an add-on registers.
START = "import sys; sys.path.append(sys.argv[-1]); from {name}.export import main; main()"


class Job:
    """One export that runs."""

    def __init__(self, blend, blender="blender", flags=(), scripts=False):
        self.blend = str(Path(blend).resolve())
        self.out = tempfile.TemporaryFile()
        self.said = tempfile.TemporaryFile()
        command = [
            blender,
            "--quiet",
            "--background",
            # Another person's settings and add-ons would make other files.
            "--factory-startup",
            # Drivers in the file may be Python: only if the person lets them run.
            "--enable-autoexec" if scripts else "--disable-autoexec",
            self.blend,
            "--python-exit-code",
            "1",
            "--python-expr",
            START.format(name=HERE.name),
            "--",
            self.blend,
            *flags,
            str(HERE.parent),
        ]
        # So that a scene that needs too much ends this Blender, and not the person's programs.
        if shutil.which("systemd-run") and Path(os.environ.get("XDG_RUNTIME_DIR", ""), "systemd/private").exists():
            limits = ["-p", f"MemoryMax={GB}G", "-p", "MemorySwapMax=0"]
            command = ["systemd-run", "--user", "--scope", "--quiet", "--collect", "--slice=locus3d.slice", *limits, *command]
        self.process = subprocess.Popen(command, stdin=subprocess.DEVNULL, stdout=self.out, stderr=self.said)

    def report(self):
        """What came of it. Waits for the end."""
        self.process.wait()
        texts = []
        for file in (self.out, self.said):
            file.seek(0)
            texts.append(file.read().decode(errors="replace").strip())
            file.close()
        out, said = texts
        try:
            return json.loads(out.splitlines()[-1])
        except (IndexError, ValueError):
            last = "\n".join(said.splitlines()[-10:])
            error = f"Blender ended with {self.process.returncode}: {last}"
            return {"blend": self.blend, "files": [], "error": error}


def failures(report):
    """Every error of a report, for a person."""
    rows = [f"{row['path']}: {row['error']}" for row in report["files"] if "error" in row]
    return ([report["error"]] if "error" in report else []) + rows


def main(args):
    blender = "blender"
    if args[:1] == ["--blender"] and len(args) > 1:
        blender, args = args[1], args[2:]
    if len(args) != 1 or args[0].startswith("-"):
        print("usage: job.py [--blender <program>] <file.blend>", file=sys.stderr)
        return 2
    try:
        report = Job(args[0], blender).report()
    except OSError as error:
        report = {"blend": args[0], "files": [], "error": f"can't start {blender}: {error}"}
    print(json.dumps(report))
    return 1 if failures(report) else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
