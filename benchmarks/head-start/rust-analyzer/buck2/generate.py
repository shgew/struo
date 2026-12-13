#!/usr/bin/env python3
"""Write Buck2 rules for rust-analyzer's workspace crates from `cargo metadata`.

`reindeer buckify` writes //third-party for the registry crates; this adds a
BUCK file per workspace crate in the rust-analyzer binary's closure, with the
features Cargo resolved for linux x86-64, and the Buck2 project files.

usage: generate.py CHECKOUT METADATA_JSON
"""
import json
import re
import shutil
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
root = Path(sys.argv[1]).resolve()
meta = json.loads(Path(sys.argv[2]).read_text())
packages = {p["id"]: p for p in meta["packages"]}
nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
members = set(meta["workspace_members"])
ws_root = Path(meta["workspace_root"])
# Reindeer emits one public alias per top-level package name, and two aliases
# when workspace crates use two semver lanes of one package. Workspace crates
# reference the lane targets directly, so drop the aliases and publish those.
third_party_file = root / "third-party" / "BUCK"
third_party = re.sub(r'alias\(\n    name = "[^"]+",\n    actual = ":[^"]+",\n    visibility = \["PUBLIC"\],\n\)\n\n', "", third_party_file.read_text())
third_party = third_party.replace("    visibility = [],\n", '    visibility = ["PUBLIC"],\n')
third_party_file.write_text(third_party)
rules = set(re.findall(r'\n    name = "([^"]+)",', third_party))


def deps_of(pid, kinds=(None,)):
    for dep in nodes[pid]["deps"]:
        if any(k["kind"] in kinds for k in dep["dep_kinds"]):
            yield dep


def target(pkg, *kinds):
    return next((t for t in pkg["targets"] if t["kind"][0] in kinds), None)


def lib_name(pid):
    return target(packages[pid], "lib", "proc-macro", "rlib")["name"].replace("-", "_")


binary = next(p for p in meta["packages"] if p["name"] == "rust-analyzer" and p["id"] in members)
closure, stack = set(), [binary["id"]]
while stack:
    pid = stack.pop()
    if pid not in closure:
        closure.add(pid)
        stack.extend(d["pkg"] for d in deps_of(pid, (None, "build")))


def rel(pkg):
    return Path(pkg["manifest_path"]).parent.relative_to(ws_root).as_posix()


def label(pid):
    pkg = packages[pid]
    if pid in members:
        return f"//{rel(pkg)}:{lib_name(pid)}"
    major, minor, patch = re.match(r"(\d+)\.(\d+)\.(\d+)", pkg["version"]).groups()
    lane = major if major != "0" else f"0.{minor}" if minor != "0" else f"0.0.{patch}"
    name = f"{pkg['name']}-{lane}"
    if name not in rules:
        sys.exit(f"//third-party has no rule {name}")
    return f"//third-party:{name}"


def env(pkg, crate):
    major, minor, patch = pkg["version"].split("-")[0].split(".")
    return {
        "CARGO_CRATE_NAME": crate,
        "CARGO_MANIFEST_DIR": rel(pkg),
        "CARGO_PKG_AUTHORS": ":".join(pkg["authors"]),
        "CARGO_PKG_DESCRIPTION": pkg.get("description") or "",
        "CARGO_PKG_NAME": pkg["name"],
        "CARGO_PKG_REPOSITORY": pkg.get("repository") or "",
        "CARGO_PKG_VERSION": pkg["version"],
        "CARGO_PKG_VERSION_MAJOR": major,
        "CARGO_PKG_VERSION_MINOR": minor,
        "CARGO_PKG_VERSION_PATCH": patch,
        "CARGO_PKG_VERSION_PRE": "",
    }


def rule(kind, name, pid, crate, crate_root, extra_deps=(), script=False):
    pkg = packages[pid]
    deps, named = list(extra_deps), {}
    seen = {}
    for dep in deps_of(pid):
        dep_label = label(dep["pkg"])
        if dep["name"] != lib_name(dep["pkg"]):
            named[dep["name"]] = dep_label
        else:
            deps.append(dep_label)
        previous = seen.setdefault(packages[dep["pkg"]]["name"], dep["pkg"])
        if previous != dep["pkg"]:
            sys.exit(f"{pkg['name']} depends on two versions of {packages[dep['pkg']]['name']}")
    variables = env(pkg, crate)
    flags = []
    if script:
        variables["OUT_DIR"] = "$(location :build-script-run[out_dir])"
        flags.append("@$(location :build-script-run[rustc_flags])")
    lines = [
        f"{kind}(",
        f'    name = "{name}",',
        '    srcs = glob(["src/**/*.rs"]),',
        f'    crate = "{crate}",',
        f'    crate_root = "{crate_root}",',
        f'    edition = "{pkg["edition"]}",',
        f"    env = {json.dumps(variables, sort_keys=True)},",
        f"    features = {json.dumps(sorted(nodes[pid]['features']))},",
        f"    deps = {json.dumps(sorted(set(deps)))},",
        f"    named_deps = {json.dumps(named, sort_keys=True)},",
        f"    rustc_flags = {json.dumps(flags)},",
        '    visibility = ["PUBLIC"],',
    ]
    if target(pkg, "proc-macro") and kind == "cargo.rust_library":
        lines.append("    proc_macro = True,")
    return lines + [")", ""]


for pid in closure & members:
    pkg = packages[pid]
    base = Path(pkg["manifest_path"]).parent
    lib = target(pkg, "lib", "proc-macro")
    name = lib_name(pid)
    body = [
        'load("@prelude//rust:cargo_buildscript.bzl", "buildscript_run")',
        'load("@prelude//rust:cargo_package.bzl", "cargo")',
        "",
    ]
    script = target(pkg, "custom-build")
    if script:
        script_env = env(pkg, "build_script_build")
        body += [
            "cargo.rust_binary(",
            '    name = "build-script-build",',
            f'    srcs = ["{Path(script["src_path"]).relative_to(base).as_posix()}"],',
            '    crate = "build_script_build",',
            f'    crate_root = "{Path(script["src_path"]).relative_to(base).as_posix()}",',
            f'    edition = "{pkg["edition"]}",',
            f"    env = {json.dumps(script_env, sort_keys=True)},",
            ")",
            "",
            "buildscript_run(",
            '    name = "build-script-run",',
            f'    package_name = "{pkg["name"]}",',
            '    buildscript_rule = ":build-script-build",',
            f'    version = "{pkg["version"]}",',
            f"    features = {json.dumps(sorted(nodes[pid]['features']))},",
            ")",
            "",
        ]
    lib_root = Path(lib["src_path"]).relative_to(base).as_posix()
    body += rule("cargo.rust_library", name, pid, name, lib_root, script=bool(script))
    if pid == binary["id"]:
        for bin_target in (t for t in pkg["targets"] if t["kind"][0] == "bin"):
            crate = bin_target["name"].replace("-", "_")
            crate_root = Path(bin_target["src_path"]).relative_to(base).as_posix()
            body += rule("cargo.rust_binary", bin_target["name"], pid, crate, crate_root, [f":{name}"], bool(script))
    (root / rel(pkg) / "BUCK").write_text("\n".join(body))

for name in (".buckconfig", ".buckroot"):
    shutil.copyfile(HERE / name.lstrip("."), root / name)
(root / "toolchains").mkdir(exist_ok=True)
shutil.copyfile(HERE / "toolchains.BUCK", root / "toolchains" / "BUCK")
shutil.copytree(HERE / "platforms", root / "platforms", dirs_exist_ok=True)
(root / "BUCK").write_text('alias(name = "rust-analyzer", actual = "//crates/rust-analyzer:rust-analyzer", visibility = ["PUBLIC"])\n')
print(f"{len(closure)} packages, {len(closure & members)} workspace crates")
