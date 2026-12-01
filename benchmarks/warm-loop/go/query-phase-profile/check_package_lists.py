#!/usr/bin/env python3
import argparse
import json
import os
import shutil
import subprocess
import tempfile
from pathlib import Path

FIELDS = (
    "ImportPath,Name,Dir,Standard,DepOnly,ForTest,Module,Error,DepsErrors,"
    "GoFiles,CgoFiles,CFiles,CXXFiles,MFiles,HFiles,FFiles,SFiles,SwigFiles,"
    "SwigCXXFiles,SysoFiles,TestGoFiles,XTestGoFiles,EmbedFiles,TestEmbedFiles,"
    "XTestEmbedFiles,TestImports,XTestImports,Imports,IgnoredOtherFiles,"
    "CgoCFLAGS,CgoCPPFLAGS,CgoCXXFLAGS,CgoFFLAGS"
)


def require(condition, description):
    if not condition:
        raise ValueError(description)


def records(stream):
    decode = json.JSONDecoder().raw_decode
    result = {}
    while stream := stream.lstrip():
        entry, end = decode(stream)
        path = entry["ImportPath"]
        require(path not in result, f"duplicate import path: {path}")
        result[path] = entry
        stream = stream[end:]
    return result


def project(union, roots):
    closure = roots | {dep for path in roots for dep in union[path].get("Deps", [])}
    result = {path: dict(union[path]) for path in closure}
    for path, record in result.items():
        if path in roots:
            record.pop("DepOnly", None)
        else:
            record["DepOnly"] = True
    return result


def main(output, root):
    files = {
        "go.mod": "module example.test/p\n\ngo 1.24\n",
        "vendor/modules.txt": "",
        "lib/lib.go": "package lib\nconst Value = 1\n",
        "lib/extra.go": "//go:build extra\n\npackage lib\nconst Extra = 2\n",
        "lib/internal_test.go": 'package lib\nimport "testing"\nfunc TestInternal(t *testing.T) {}\n',
        "lib/external_test.go": 'package lib_test\nimport "testing"\nfunc TestExternal(t *testing.T) {}\n',
    }
    healthy_main = 'package main\nimport _ "example.test/p/lib"\nfunc main() {}\n'
    for name in ("a", "b"):
        files[f"{name}/main.go"] = healthy_main
    for name, text in files.items():
        path = root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)

    env = dict(os.environ, GOENV="off", GOWORK="off", GOFLAGS="", GOTOOLCHAIN="local",
               CGO_ENABLED="0", GOPROXY="off")
    for key in ("GOOS", "GOARCH", "GOEXPERIMENT", "GOROOT"):
        env.pop(key, None)
    go = shutil.which("go")
    require(go is not None, "Go not found on PATH")
    version = subprocess.check_output([go, "version"], cwd=root, env=env, text=True).strip()
    require(version.split()[2] == "go1.27.3", "expected pinned Go 1.27.3, got " + version)
    commands = {}

    def run(name, pattern, *flags, deps=True):
        fields = FIELDS + ",Deps" if deps else FIELDS
        argv = [go, "list", "-mod=vendor", "-e", "-json=" + fields, *flags]
        argv += ["-deps", pattern] if deps else [pattern]
        commands[name] = argv
        result = subprocess.run(argv, cwd=root, env=env, capture_output=True, text=True, check=True)
        (output / f"{name}.json").write_text(result.stdout)
        (output / f"{name}.stderr").write_text(result.stderr)
        return records(result.stdout)

    a, b, lib = ("example.test/p/" + name for name in ("a", "b", "lib"))
    test_roots = {lib, lib + ".test", lib + " [" + lib + ".test]", lib + "_test [" + lib + ".test]"}
    seed = run("seed", "./...", deps=False)
    results = {}
    for name, pattern, flags in [("plain", "./a", []), ("tag", "./a", ["-tags=extra"]),
                                 ("test", "./lib", ["-test"])]:
        narrow = run(name + "-narrow", pattern, *flags)
        union = run(name + "-union", "./...", *flags)
        require(not any(r.get("Error") or r.get("DepsErrors") for r in union.values()), name)
        require(project(union, test_roots if name == "test" else {a}) == narrow, name)
        require(not union[lib].get("DepOnly"), "union must mark lib as a root")
        require(bool(narrow[lib].get("DepOnly")) == (name != "test"), "narrow lib membership")
        if name == "plain":
            union_seed = {path: {key: value for key, value in record.items() if key != "Deps"}
                          for path, record in union.items() if not record.get("DepOnly")}
            require(seed == union_seed, "plain seed records differ")
        if name == "tag":
            require("extra.go" in narrow[lib]["GoFiles"], "build tag did not select extra.go")
        if name == "test":
            require({path for path, record in narrow.items() if not record.get("DepOnly")} == test_roots,
                    "internal and external test variants must be present")
        results[name] = {"projected_records": len(narrow), "union_records": len(union)}

    profile = root / "a/default.pgo"
    profile.touch()
    narrow = run("pgo-narrow", "./a")
    union = run("pgo-union", "./...")
    narrow_deps = narrow[a]["Deps"]
    union_deps = union[a]["Deps"]
    require(lib in narrow_deps and lib + " [" + a + "]" in union_deps, "PGO package ID mismatch not observed")
    results["pgo"] = {"narrow_only": sorted(set(narrow_deps) - set(union_deps)),
                      "union_only": sorted(set(union_deps) - set(narrow_deps))}
    profile.unlink()

    missing = "example.invalid/missing"
    broken_main = healthy_main.replace("example.test/p/lib", missing)
    (root / "a/main.go").write_text(broken_main)
    narrow = run("unrelated-missing-narrow", "./b")
    union = run("unrelated-missing-union", "./...")
    require(missing in union and missing not in narrow, "expected error in unrelated root only")
    require(project(union, {b}) == narrow, "unrelated error changed the selected closure")
    (root / "b/main.go").write_text(broken_main)
    narrow = run("shared-missing-narrow", "./b")
    union = run("shared-missing-union", "./...")
    require(narrow[missing]["Error"]["ImportStack"] == [b], "wrong narrow import stack")
    require(union[missing]["Error"]["ImportStack"] == [a], "wrong union import stack")
    require(narrow[missing]["Error"]["Pos"].startswith("b/main.go:"), "wrong narrow source position")
    require(union[missing]["Error"]["Pos"].startswith("a/main.go:"), "wrong union source position")
    results["shared_missing"] = {"narrow": narrow[missing]["Error"], "union": union[missing]["Error"]}
    results["go"] = version
    results["commands"] = commands
    (output / "differential.json").write_text(json.dumps(results, indent=2) + "\n")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description="Test narrow versus multi-root Go list semantics.")
    parser.add_argument("output", type=Path)
    output = parser.parse_args().output
    output.mkdir(parents=True)
    with tempfile.TemporaryDirectory() as temp:
        main(output, Path(temp))
