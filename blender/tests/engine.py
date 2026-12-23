"""Stands in for an engine: answers `types` with what a real one said (types.json), after some news. Started in a project."""

import json
import os
import socket
from pathlib import Path

path = Path(os.environ["XDG_RUNTIME_DIR"], "locus3d", f"{os.getpid()}.sock")
path.parent.mkdir(exist_ok=True)
types = json.loads(Path(__file__).with_name("types.json").read_text())
listener = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
listener.bind(str(path))
listener.listen()
print("ready", flush=True)
while True:
    client, _ = listener.accept()
    with client:
        for line in client.makefile("rb"):
            request = json.loads(line)
            is_known = request["command"] == {"do": "types"}
            result = {"Ok": {"is": "types", "value": types}} if is_known else {"Err": {"error": "no_history"}}
            news = {"news": {"event": "log", "value": {"level": "info", "from": "test", "text": "hello"}}}
            for message in (news, {"answer": {"number": request["number"], "result": result}}):
                client.sendall(json.dumps(message).encode() + b"\n")
