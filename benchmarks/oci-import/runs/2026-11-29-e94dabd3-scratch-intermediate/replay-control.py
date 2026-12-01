import gzip
import hashlib
import io
import json
import shutil
import sys
from pathlib import Path

sys.path.insert(0, str(Path.cwd() / "benchmarks/oci-import"))
from run import build, image, validate, write_tar

root = Path(sys.argv[1])
root.mkdir()
raw = root / "raw"
raw.mkdir()
layer_tar = io.BytesIO()
write_tar(layer_tar, {"payload.bin": hashlib.shake_256(b"scratch-control").digest(1 << 20)})
layer_bytes = layer_tar.getvalue()
layer = gzip.compress(layer_bytes, compresslevel=1, mtime=0)
diff_id = hashlib.sha256(layer_bytes).hexdigest()
archives = set()

for mode, binary in zip(("baseline", "candidate"), map(Path, sys.argv[2:]), strict=True):
    state = root / mode
    workspace = state / "workspace"
    workspace.mkdir(parents=True)
    (state / "home").mkdir()
    (workspace / "struo.toml").write_text(
        '[[target]]\nname = "image"\nkind = "oci_import"\n[target.attrs]\narchive = "input.tar"\n'
    )
    expected = image(workspace / "input.tar", layer, diff_id, 0, True)
    _, seed = build(binary, state, raw, f"{mode}-seed")
    assert seed == ["image:oci-import", "image:oci-import-archive", "image:oci-import-layout"], seed
    archive = validate(workspace, expected)
    archives.add(archive)
    scratch = workspace / ".struo/tmp/analysis/image/import"
    outputs = workspace / ".struo/out"
    assert scratch.is_dir(), scratch
    shutil.rmtree(scratch)
    shutil.rmtree(outputs)
    _, restore = build(binary, state, raw, f"{mode}-all-hit")
    assert not restore, restore
    assert scratch.exists() == (mode == "baseline"), (mode, scratch.exists())
    assert validate(workspace, expected) == archive

    seed_log = [json.loads(line)["fields"] for line in (raw / f"{mode}-seed.log").read_text().splitlines()]
    digest, = [f["action_digest"] for f in seed_log if f.get("message") == "completed cacheable declared graph action" and f.get("identifier") == "image:oci-import-layout"]
    entry = state / "cache/struo/cas/actions" / digest[:2] / (digest[2:] + ".json")
    entry.unlink()
    shutil.rmtree(scratch, ignore_errors=True)
    shutil.rmtree(outputs)
    shutil.rmtree(workspace / ".struo/target-outcomes", ignore_errors=True)
    _, downstream = build(binary, state, raw, f"{mode}-copy-miss")
    assert downstream == ["image:oci-import-layout"], (mode, downstream)
    assert scratch.is_dir(), scratch
    assert validate(workspace, expected) == archive
    print(mode, "all-hit restored public outputs; scratch restored:", mode == "baseline",
          "; downstream miss rebuilt only the layout; archive", archive)

assert len(archives) == 1, archives
