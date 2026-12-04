import json
import os
import socket
import sys
from pathlib import Path


workspace = Path(sys.argv[1])
position = json.loads((workspace / ".struo/resolution.json").read_text())["position"]
(address,) = Path(os.environ["XDG_RUNTIME_DIR"]).rglob("*.sock")
output = workspace / ".struo/out/summary"


def snapshot():
    request = {"command": "barrier", "since": position}
    with socket.socket(socket.AF_UNIX) as connection:
        connection.settimeout(10)
        connection.connect(str(address))
        connection.sendall(json.dumps(request).encode() + b"\n")
        with connection.makefile() as response:
            return json.load(response)["snapshot"]


if len(sys.argv) > 2 and sys.argv[2] == "--fence":
    snapshot()
    sys.exit(0)


# Fence each batch so the watcher sees journal eviction, not a dropped-event rescan.
assert snapshot()["source_changes"] == [], "source journal is not complete before generating outputs"
for batch in range(20):
    for index in range(batch * 1_000, (batch + 1) * 1_000):
        (output / f"generated-{index}").touch()
    result = snapshot()
    assert result["position"]["instance_id"] == position["instance_id"], result
    assert result["source_changes"] == [], result["source_changes"]
    if result["output_changes"] is None:
        break
else:
    raise SystemExit("output history was not evicted")
