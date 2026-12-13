#!/usr/bin/env python3
"""Write rules_rust BUILD files for rust-analyzer's binary from `cargo metadata`.

External crates come from crate_universe with the project's Cargo.lock.
Workspace crates in the binary's closure get rust_library/rust_proc_macro
targets with the features Cargo resolved for linux x86-64; the remaining
workspace members only export their manifests for crate_universe.

usage: generate.py CHECKOUT METADATA_JSON
"""
import json
import os
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
root = Path(sys.argv[1]).resolve()
meta = json.loads(Path(sys.argv[2]).read_text())
packages = {p["id"]: p for p in meta["packages"]}
nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
members = set(meta["workspace_members"])
ws_root = Path(meta["workspace_root"])


def deps_of(pid, kinds=(None,)):
    for dep in nodes[pid]["deps"]:
        if any(k["kind"] in kinds for k in dep["dep_kinds"]):
            yield dep


def target(pkg, *kinds):
    return next((t for t in pkg["targets"] if t["kind"][0] in kinds), None)


binary = next(p for p in meta["packages"] if p["name"] == "rust-analyzer" and p["id"] in members)
closure, stack = set(), [binary["id"]]
while stack:
    pid = stack.pop()
    if pid in closure:
        continue
    closure.add(pid)
    stack.extend(d["pkg"] for d in deps_of(pid, (None, "build")))


def rel(pkg):
    return Path(pkg["manifest_path"]).parent.relative_to(ws_root).as_posix()


def lib_label(pid):
    pkg = packages[pid]
    lib = target(pkg, "lib", "proc-macro", "rlib")
    if pid in members:
        return f"//{rel(pkg)}:{lib['name'].replace('-', '_')}"
    return f"@crates//:{pkg['name']}-{pkg['version']}"


def is_proc_macro(pid):
    return target(packages[pid], "proc-macro") is not None


def q(items):
    return "[" + ", ".join(json.dumps(i) for i in sorted(set(items))) + "]"


def crate_attrs(pid, extra_deps=()):
    deps, macros, aliases = list(extra_deps), [], {}
    for dep in deps_of(pid):
        label = lib_label(dep["pkg"])
        (macros if is_proc_macro(dep["pkg"]) else deps).append(label)
        lib = target(packages[dep["pkg"]], "lib", "proc-macro", "rlib")["name"].replace("-", "_")
        if dep["name"] != lib:
            aliases[label] = dep["name"]
    pkg = packages[pid]
    lines = [
        f'    edition = "{pkg["edition"]}",',
        f'    version = "{pkg["version"]}",',
        f"    crate_features = {q(nodes[pid]['features'])},",
        f"    deps = {q(deps)},",
        f"    proc_macro_deps = {q(macros)},",
        '    compile_data = glob(["**"], exclude = ["**/*.rs", "BUILD.bazel", "test_data/**", "tests/**"]),',
        '    visibility = ["//visibility:public"],',
    ]
    if aliases:
        lines.insert(4, f"    aliases = {json.dumps(aliases, sort_keys=True)},")
    return lines


def write(path, text):
    path.write_text(text)


for pid in members:
    pkg = packages[pid]
    directory = root / rel(pkg)
    body = ['exports_files(["Cargo.toml"])', ""]
    if pid in closure:
        body.insert(0, 'load("@rules_rust//rust:defs.bzl", "rust_binary", "rust_library", "rust_proc_macro")')
        body.insert(1, 'load("@rules_rust//cargo:defs.bzl", "cargo_build_script")')
        base = Path(pkg["manifest_path"]).parent
        lib = target(pkg, "lib", "proc-macro")
        name = lib["name"].replace("-", "_")
        extra = []
        script = target(pkg, "custom-build")
        if script:
            body += [
                "cargo_build_script(",
                '    name = "build_script",',
                f'    srcs = ["{Path(script["src_path"]).relative_to(base).as_posix()}"],',
                f'    edition = "{pkg["edition"]}",',
                f'    version = "{pkg["version"]}",',
                f'    crate_name = "build_script_build",',
                ")",
                "",
            ]
            extra.append(":build_script")
        rule = "rust_proc_macro" if lib["kind"][0] == "proc-macro" else "rust_library"
        body += [
            f"{rule}(",
            f'    name = "{name}",',
            f'    crate_name = "{name}",',
            f'    crate_root = "{Path(lib["src_path"]).relative_to(base).as_posix()}",',
            '    srcs = glob(["src/**/*.rs"]),',
            *crate_attrs(pid, extra),
            ")",
            "",
        ]
        for bin_target in (t for t in pkg["targets"] if t["kind"][0] == "bin" and pid == binary["id"]):
            body += [
                "rust_binary(",
                f'    name = "{bin_target["name"]}",',
                f'    crate_name = "{bin_target["name"].replace("-", "_")}",',
                f'    crate_root = "{Path(bin_target["src_path"]).relative_to(base).as_posix()}",',
                '    srcs = glob(["src/**/*.rs"]),',
                *crate_attrs(pid, extra + [f":{name}"]),
                ")",
                "",
            ]
    write(directory / "BUILD.bazel", "\n".join(body))

manifests = sorted(f"//{rel(packages[pid])}:Cargo.toml".replace("//.:", "//:") for pid in members)
write(root / "BUILD.bazel", 'exports_files(["Cargo.toml", "Cargo.lock"])\n\nalias(name = "rust-analyzer", actual = "//crates/rust-analyzer:rust-analyzer")\n')
opt3 = json.loads((HERE / "opt-level-3.json").read_text())
annotations = "".join(
    f'crate.annotation(crate = "{name}", rustc_flags = ["-Copt-level=3"])\n' for name in opt3
)
write(root / "MODULE.bazel", (HERE / "MODULE.bazel.in").read_text()
      .replace("@MANIFESTS@", ",\n        ".join(json.dumps(m) for m in ["//:Cargo.toml", *manifests]))
      .replace("@ANNOTATIONS@", annotations))
write(root / ".bazelrc", (HERE / "bazelrc").read_text())
write(root / ".bazelversion", (HERE / "bazelversion").read_text())
print(f"{len(closure)} packages, {len([p for p in closure if p in members])} workspace crates")
