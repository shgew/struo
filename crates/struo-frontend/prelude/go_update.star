_GO_IMPORT_SCAN = r'''package main

import (
    "bufio"
    "bytes"
    "crypto/sha256"
    "encoding/hex"
    "encoding/json"
    "errors"
    "fmt"
    "go/build/constraint"
    "io"
    "io/fs"
    "os"
    "path/filepath"
    "sort"
    "strconv"
    "strings"
    "unicode/utf8"
)

type module struct {
    Path string
    Directory string
    Main bool
    Workspace *string
    Packages []string
}

type pkg struct {
    Module string `json:"module"`
    Imports []string `json:"imports"`
    TestImports []string `json:"test_imports"`
    Root bool `json:"root"`
    Error string `json:"error,omitempty"`
    imports map[string]bool
    tests map[string]bool
}

type inventory struct {
    Packages map[string][]*pkg `json:"packages"`
    Files map[string]string `json:"files"`
    retained int
    scanned int
}

func (result *inventory) reserve(size int) error {
    result.retained += size
    if result.retained > 8 << 20 { return fmt.Errorf("Go import scan exceeds the retained metadata budget") }
    return nil
}

func possible(expr constraint.Expr, prefer bool) bool {
    switch expr := expr.(type) {
    case *constraint.TagExpr:
        return expr.Tag != "ignore" && prefer
    case *constraint.NotExpr:
        return !possible(expr.X, !prefer)
    case *constraint.AndExpr:
        return possible(expr.X, prefer) && possible(expr.Y, prefer)
    case *constraint.OrExpr:
        return possible(expr.X, prefer) || possible(expr.Y, prefer)
    }
    panic("unexpected build constraint")
}

func shouldBuild(content []byte) bool {
    header, modern, valid := fileHeader(content)
    if !valid { return false }
    if modern != nil {
        expr, err := constraint.Parse(string(modern))
        return err == nil && possible(expr, true)
    }
    for len(header) > 0 {
        line := header
        if i := bytes.IndexByte(header, '\n'); i >= 0 { line, header = header[:i], header[i+1:] } else { header = nil }
        line = bytes.TrimSpace(line)
        if bytes.HasPrefix(line, []byte("//")) && bytes.Contains(line, []byte("+build")) && constraint.IsPlusBuild(string(line)) {
            expr, err := constraint.Parse(string(line))
            if err == nil && !possible(expr, true) { return false }
        }
    }
    return true
}

func boundedRead(path string, limit int64) ([]byte, error) {
    file, err := os.Open(path)
    if err != nil { return nil, err }
    defer file.Close()
    data, err := io.ReadAll(io.LimitReader(file, limit + 1))
    if err == nil && int64(len(data)) > limit {
        err = fmt.Errorf("Go import scan file exceeds %d bytes: %s", limit, path)
    }
    return data, err
}

func keys(values map[string]bool) []string {
    out := make([]string, 0, len(values))
    for value := range values { out = append(out, value) }
    sort.Strings(out)
    return out
}

func scan(mod module, result *inventory) error {
    root, err := filepath.EvalSymlinks(mod.Directory)
    if err != nil { return err }
    mod.Directory = root
    packages := map[string]*pkg{}
    recordFor := func(directory string) (*pkg, error) {
        relative, err := filepath.Rel(mod.Directory, directory)
        if err != nil { return nil, err }
        imported, isRoot := mod.Path, mod.Main
        if relative != "." {
            imported += "/" + filepath.ToSlash(relative)
            for _, part := range strings.Split(filepath.ToSlash(relative), "/") {
                if part == "testdata" || strings.HasPrefix(part, "_") || strings.HasPrefix(part, ".") { isRoot = false }
            }
        }
        if !utf8.ValidString(imported) { return nil, fmt.Errorf("Go import scan cannot represent non-UTF-8 package paths") }
        if record := packages[imported]; record != nil { return record, nil }
        if err := result.reserve(len(imported) + 512); err != nil { return nil, err }
        record := &pkg{Module: mod.Path, Root: isRoot, Imports: []string{}, TestImports: []string{}, imports: map[string]bool{}, tests: map[string]bool{}}
        packages[imported] = record
        result.Packages[imported] = append(result.Packages[imported], record)
        return record, nil
    }
    setError := func(record *pkg, path string, cause string) error {
        relative, err := filepath.Rel(mod.Directory, path)
        if err != nil { return err }
        if len(cause) > 256 { cause = cause[:256] }
        text := filepath.ToSlash(relative) + ": " + cause
        if record.Error == "" {
            if err := result.reserve(len(text)); err != nil { return err }
            record.Error = text
        }
        return nil
    }
    visit := func(path string, entry fs.DirEntry, err error) error {
        if err != nil {
            record, reserveErr := recordFor(path)
            if reserveErr != nil { return reserveErr }
            return setError(record, path, "cannot read Go source directory")
        }
        if entry.IsDir() {
            if path != mod.Directory {
                if (filepath.Dir(path) != mod.Directory && filepath.Base(filepath.Dir(path)) == "vendor") || entry.Name() == "testdata" || strings.HasPrefix(entry.Name(), ".") || strings.HasPrefix(entry.Name(), "_") { return filepath.SkipDir }
                info, err := os.Stat(filepath.Join(path, "go.mod"))
                if err == nil && !info.IsDir() { return filepath.SkipDir }
            }
            return nil
        }
        name := entry.Name()
        if !strings.HasSuffix(name, ".go") || strings.HasPrefix(name, "_") || strings.HasPrefix(name, ".") { return nil }
        if !utf8.ValidString(path) { return fmt.Errorf("Go import scan cannot represent non-UTF-8 source paths") }
        info, err := entry.Info()
        if err == nil && info.Mode() & os.ModeSymlink != 0 {
            info, err = os.Stat(path)
            if err != nil { return nil }
        }
        if err == nil && !info.Mode().IsRegular() { return nil }
        if err != nil || info.Size() > 16 << 20 {
            record, reserveErr := recordFor(filepath.Dir(path))
            if reserveErr != nil { return reserveErr }
            return setError(record, path, "cannot read Go source within the file budget")
        }
        result.scanned++
        if result.scanned > 100000 { return fmt.Errorf("Go import scan exceeds the global source file limit") }
        data, err := boundedRead(path, 16 << 20)
        if err != nil {
            record, reserveErr := recordFor(filepath.Dir(path))
            if reserveErr != nil { return reserveErr }
            return setError(record, path, "cannot read Go source")
        }
        if mod.Workspace != nil {
            relative, err := filepath.Rel(mod.Directory, path)
            if err != nil { return err }
            digest := sha256.Sum256(data)
            key := filepath.ToSlash(filepath.Join(*mod.Workspace, relative))
            if !utf8.ValidString(key) { return fmt.Errorf("Go import scan cannot represent non-UTF-8 source paths") }
            value := hex.EncodeToString(digest[:])
            if old, exists := result.Files[key]; exists {
                if old != value { return fmt.Errorf("Go import scan has conflicting source identities") }
            } else {
                if err := result.reserve(len(key) + 256); err != nil { return err }
                result.Files[key] = value
            }
        }
        var imports []string
        header, readError := readImports(bytes.NewReader(data), &imports)
        if (readError == nil || readError == errImportLimit) && !shouldBuild(header) { return nil }
        record, err := recordFor(filepath.Dir(path))
        if err != nil { return err }
        if readError != nil {
            return setError(record, path, readError.Error())
        }
        for _, imported := range imports {
            value, err := strconv.Unquote(imported)
            if err != nil { continue }
            if !utf8.ValidString(value) { return setError(record, path, "Go import path is not UTF-8") }
            if value == "C" || value == "appengine" || strings.HasPrefix(value, "appengine/") || value == "appengine_internal" || strings.HasPrefix(value, "appengine_internal/") { continue }
            values := record.imports
            if strings.HasSuffix(name, "_test.go") { values = record.tests }
            if !values[value] {
                if err := result.reserve(len(value) + 192); err != nil { return err }
                values[value] = true
            }
        }
        return nil
    }
    if mod.Main {
        if err := filepath.WalkDir(mod.Directory, visit); err != nil { return err }
    }
    for _, imported := range mod.Packages {
        relative := ""
        if imported != mod.Path {
            if !strings.HasPrefix(imported, mod.Path + "/") { continue }
            relative = strings.TrimPrefix(imported, mod.Path + "/")
        }
        for _, part := range strings.Split(relative, "/") {
            if part == "." || part == ".." || strings.Contains(part, "\\") { return fmt.Errorf("invalid requested Go package path") }
        }
        directory := filepath.Join(mod.Directory, filepath.FromSlash(relative))
        nested := false
        for parent := directory; parent != mod.Directory; parent = filepath.Dir(parent) {
            if info, err := os.Stat(filepath.Join(parent, "go.mod")); err == nil && !info.IsDir() { nested = true; break }
        }
        if nested { continue }
        entries, err := os.ReadDir(directory)
        if err != nil {
            if os.IsNotExist(err) { continue }
            record, reserveErr := recordFor(directory)
            if reserveErr != nil { return reserveErr }
            if err := setError(record, directory, "cannot read requested Go package"); err != nil { return err }
            continue
        }
        hasGoFiles := false
        for _, entry := range entries {
            if !entry.IsDir() {
                if strings.HasSuffix(entry.Name(), ".go") {
                    if info, err := os.Stat(filepath.Join(directory, entry.Name())); err == nil && info.Mode().IsRegular() { hasGoFiles = true }
                }
                if err := visit(filepath.Join(directory, entry.Name()), entry, nil); err != nil { return err }
            }
        }
        if hasGoFiles && packages[imported] == nil {
            record, err := recordFor(directory)
            if err != nil { return err }
            record.Root = false
            if err := setError(record, directory, "no Go source files match the build constraints"); err != nil { return err }
        }
    }
    return nil
}

func main() {
    args := os.Args[1:]
    if len(args) > 0 && args[0] == "--" { args = args[1:] }
    if len(args) != 1 { panic("Go import scan requires one JSON input file") }
    data, err := boundedRead(args[0], 1 << 20)
    if err != nil { panic(err) }
    var modules []module
    if err := json.Unmarshal(data, &modules); err != nil { panic(err) }
    if len(modules) > 10000 { panic("Go import scan exceeds the module limit") }
    result := &inventory{Packages: map[string][]*pkg{}, Files: map[string]string{}}
    for _, mod := range modules {
        if err := scan(mod, result); err != nil { panic(err) }
    }
    for _, packages := range result.Packages {
        for _, record := range packages {
            record.Imports, record.TestImports = keys(record.imports), keys(record.tests)
        }
    }
    output, err := json.Marshal(result)
    if err != nil { panic(err) }
    if len(output) > 16 << 20 { panic("Go import scan exceeds the metadata limit") }
    if _, err := os.Stdout.Write(output); err != nil { panic(err) }
}
''' + _GO_IMPORT_READER

def _go_update_observe(args):
    directories = {state["root"]: True for state in args["roots"]}
    for path in args["packages"]["inventory"]:
        directory = _parent_dir(path)
        for _ in range(len(path.split("/"))):
            directories[directory] = True
            if not directory:
                break
            directory = _parent_dir(directory)
        if path.endswith(".go") or path.endswith("/go.mod") or path == "go.mod":
            args["source_guards"][path] = {"kind": "sha256", "digest": host_file_sha256(workspace_root() + "/" + path)}
    excluded = [".git", ".struo", ".xdg-cache"]
    pending = sorted(directories)
    observed = {}
    cursor = 0
    for _ in range(10001):
        if cursor == len(pending):
            args["source_directories"] = [observed[path] for path in sorted(observed)]
            return
        path = pending[cursor]
        cursor += 1
        entries = [name for name in host_read_dir(workspace_root() + "/" + path) if name not in excluded]
        observed[path] = {"path": path, "entries": entries, "exclude": excluded}
        for name in entries:
            child = _go_native_join(path, name)
            absolute = workspace_root() + "/" + child
            if child not in directories and not host_symlink_target(absolute) and host_path_exists(absolute) and not host_file_exists(absolute):
                directories[child] = True
                pending.append(child)
    fail("Go tidy exceeds the bounded source directory limit")

def _go_update_seed(args, resolved):
    mains = {state["module"]: state for state in args["roots"]}
    policies = _go_resolution_policies(args["roots"], args["workspace"], mains)
    sources = {path: _go_resolution_source(path, version, policies, mains, args["workspace"]) for path, version in resolved["selected"].items()}
    name = args["result"] + "-imports-" + str(args["round"])
    targets = []
    modules = []
    dependencies = []
    known = dict(args.get("update_modules", {}))
    for path, source in sources.items():
        requested = [imported for imported, candidates in args.get("update_candidates", {}).items() if path in candidates]
        if path not in mains and not requested:
            continue
        module = {"Path": path, "Main": path in mains, "Packages": requested}
        if source["local"]:
            module["Directory"] = source["local"]
            module["Workspace"] = source["local"]
        else:
            module_name = args["result"] + "-tidy-module-" + content_digest(_json_encode([path, resolved["selected"][path], source]), "sha256")
            cached = _go_escape_module(source["path"]) + "@" + _go_escape_module(source["version"])
            module["Producer"] = module_name
            dependencies.append("./" + module_name)
            if module_name not in known:
                known[module_name] = True
                targets.append({"name": module_name, "kind": "go_module", "attrs": {
                "module_path": path, "version": resolved["selected"][path],
                "replacement_path": source["path"] if source["path"] != path else "",
                "replacement_version": source["version"] if source["version"] != resolved["selected"][path] else "",
                "source_root": ".struo/out/" + _go_native_join(args["package"], module_name) + "/" + cached,
                "_go_locked": True, "_go_cache_module": cached, "_go_sum_files": [],
                "_go_checksums": [_go_graph_checksum(args["checksums"], source["path"], source["version"] + suffix).strip() for suffix in ["", "/go.mod"]],
                "_go_toolchain": args["toolchain"], "_go_download_policy": args["download_policy"], "go": args["go"],
                }})
        modules.append(module)
    targets.append({"name": name, "kind": "go_package_probe", "srcs": [_go_native_from_package(args["package"], path) for path in args["packages"]["inventory"]], "deps": dependencies, "attrs": {
        "all_tags": True, "pattern": "./...", "state": _json_encode(modules), "go": args["go"], "_go_toolchain": args["toolchain"],
    }})
    state = dict(args)
    state["update_modules"] = known
    state["update_resolution"] = resolved
    state["update_sources"] = sources
    return {"targets": targets, "deferred": [defer_graph(key = name, after = ["./" + name], implementation = "go_tidy_imports", promises = _go_graph_promises(args), args = state, read = {"./" + name: ["packages.json"]})]}

def _go_update_probe_impl(ctx):
    modules = json_decode(ctx["attr"]["state"])
    inputs = list(ctx["srcs"])
    producers = {module["label_id"].split("/")[-1]: module for module in ctx["deps"]}
    for module in modules:
        if module.get("Producer"):
            source = producers[module.pop("Producer")]["sources"][0]
            inputs.append(source)
            module["Directory"] = source
        else:
            module["Directory"] = module["Directory"] or "."
    scratch = ctx["scratch_dir"] + "/imports"
    program = scratch + "/main.go"
    config = scratch + "/modules.json"
    write_path(program, _GO_IMPORT_SCAN)
    write_path(config, _json_encode(modules))
    go = _go_toolchain(ctx)
    out = declare_output("packages.json")
    run_action(
        argv = [go["go"], "run", program, "--", config],
        inputs = inputs + [program, config], outputs = [out], stdout = out,
        cwd = ".", create_dirs = [scratch + "/home", scratch + "/tmp"],
        env = {"GO111MODULE": "off", "GOWORK": "off", "GOENV": "off", "GOTOOLCHAIN": "local", "GOROOT": go["goroot"], "GOPROXY": "off", "GOSUMDB": "off", "GOCACHE": execution_path(_GO_SHARED_BUILD_CACHE), "HOME": execution_path(scratch + "/home"), "TMPDIR": execution_path(scratch + "/tmp")},
        resources = {"memory_bytes": 250 * 1024 * 1024}, toolchain_identity = go["identity"], timeout_ms = 300000,
    )
    return {"go_metadata": True, "packages": out}

def _go_update_closure(args, inventory):
    packages = inventory["packages"]
    main = args["roots"][0]["module"]
    pending = [(path, True) for path, records in packages.items() if any([record["root"] for record in records])]
    visited = {}
    all_modules = {}
    loaded = {}
    direct = {}
    requests = {}
    loads = {}
    manifests = {}
    cursor = 0
    for _ in range(100001):
        if cursor == len(pending):
            return {"all": all_modules, "loaded": loaded, "direct": direct, "packages": sorted(visited), "requests": {path: requests[path] for path in sorted(requests)}, "loads": loads, "manifests": manifests, "in_all": sorted([path for path in visited if visited[path]])}
        imported, in_all = pending[cursor]
        cursor += 1
        if imported in visited and (visited[imported] or not in_all):
            continue
        candidates = [path for path in args["update_sources"] if imported == path or imported.startswith(path + "/")]
        roots = [path for path in candidates if path == main or path in args["update_roots"]]
        requested = args.get("update_candidates", {}).get(imported)
        if requested == None and roots:
            requested = roots
        records = [record for record in packages.get(imported, []) if record["module"] in (requested if requested != None else candidates)]
        if candidates and imported not in args.get("update_candidates", {}) and (not records or any([path != main for path in (roots or candidates)])):
            requests[imported] = roots or candidates
            continue
        if not records and roots != candidates and requested == roots:
            requests[imported] = candidates
            continue
        if not records:
            parts = imported.split("/")
            if imported and all([part and part not in [".", ".."] for part in parts]) and not any([c in imported for c in ["\\", " ", "\t", "\n"]]) and "." not in parts[0] and host_path_exists(args["toolchain"]["goroot"] + "/src/" + imported):
                continue
            _diagnostic_fail("go_import_unresolved", "operation", "Go tidy cannot find a package provider for " + imported, "Declare its module requirement or replacement; import-driven version discovery is not implemented.")
        if len(records) != 1:
            _diagnostic_fail("go_import_ambiguous", "operation", "Go tidy found multiple package providers for " + imported, "Remove overlapping module requirements or add an unambiguous replacement.")
        record = records[0]
        if record.get("error"):
            _diagnostic_fail("go_import_scan", "operation", record["error"], "Repair the imported Go package and retry.")
        module = record["module"]
        if module != main and not in_all:
            source = args["update_sources"][module]
            key = "local:" + source["local"] if source["local"] else _go_resolution_key(source["path"], source["version"])
            summary = args["summaries"].get(key)
            if summary == None:
                manifests[module] = True
                continue
            if source["version"] and summary["module"] not in [module, source["path"]]:
                fail("Go module manifest identity mismatch for " + key)
            if _go_language_key(summary["go"]) >= (1, 21, -1) and _go_language_key(summary["go"]) > _go_language_key(args["roots"][0]["go"]):
                fail("Go language version " + summary["go"] + " required by " + key + " exceeds root; update the native Go directive explicitly")
        if module != main and in_all and _go_resolution_key(module, args["update_resolution"]["selected"][module]) not in args["update_resolution"]["loaded"]:
            loads[module] = args["update_resolution"]["selected"][module]
            continue
        visited[imported] = in_all
        if module != main:
            loaded[module] = args["update_resolution"]["selected"][module]
            if in_all:
                all_modules[module] = loaded[module]
        imports = [(path, in_all) for path in record["imports"]]
        if in_all:
            imports.extend([(path, module == main) for path in record["test_imports"]])
        for path, all_import in imports:
            if module == main:
                for provider in packages.get(path, []):
                    if provider["module"] != main:
                        direct[provider["module"]] = True
            if len(pending) >= 100000:
                fail("Go tidy exceeds the bounded import work limit")
            pending.append((path, all_import))
    fail("Go tidy exceeds the bounded import work limit")

def go_tidy_imports(ctx):
    args = dict(ctx["args"])
    inventories = [json_decode(tree["files"]["packages.json"]) for trees in ctx["inputs"].values() for tree in trees if "packages.json" in tree["files"]]
    if len(inventories) != 1:
        fail("Go tidy requires exactly one import inventory")
    inventory = inventories[0]
    for path, digest in inventory["files"].items():
        relative = _go_native_relative(workspace_root(), path, "Go scanned source") if path.startswith("/") else path
        expected = args["source_guards"].get(relative)
        if expected and expected != {"kind": "sha256", "digest": digest}:
            _diagnostic_fail("go_inputs_changed", "operation", relative + " changed during Go tidy", "Retry against stable native manifests and source files.")
    closure = _go_update_closure(args, inventory)
    if closure["requests"] or closure["loads"] or closure["manifests"]:
        requested = dict(args.get("update_candidates", {}))
        requested.update(closure["requests"])
        args["update_candidates"] = requested
        args["update_manifests"] = sorted(_unique(args.get("update_manifests", []) + list(closure["manifests"])))
        if closure["loads"]:
            state = args.get("update_loader_roots", args["roots"])[0]
            updated = _go_state_parse(_go_state_require_versions(state, closure["loads"], indirect = True), state["_path"], mode = "module")
            updated["root"] = state["root"]
            args["update_loader_roots"] = [_go_graph_local_state(updated, workspace_root())]
        args["round"] += 1
        if args["round"] > 100:
            fail("Go tidy exceeds the bounded import discovery round limit")
        return _go_graph_round(args)
    state = args["roots"][0]
    versions = dict(closure["all"])
    final = None
    frontier = closure["in_all"]
    queued = {path: True for path in frontier}
    for _ in range(len(closure["packages"]) + 1):
        candidate = _go_state_parse(_go_state_set_requirements(state, versions, closure["direct"]), state["_path"], mode = "module")
        candidate["root"] = state["root"]
        candidate = _go_graph_local_state(candidate, workspace_root())
        final = _go_resolve_versions([candidate], args["summaries"])
        if not final["settled"]:
            break
        if not frontier:
            break
        following = []
        for imported in frontier:
            record = inventory["packages"][imported][0]
            path = record["module"]
            if path in closure["loaded"] and _go_version_greater(closure["loaded"][path], final["selected"].get(path, "")):
                versions[path] = closure["loaded"][path]
            dependencies = record["imports"] + (record["test_imports"] if imported in closure["in_all"] else [])
            for dependency in dependencies:
                if dependency in closure["packages"] and dependency not in queued:
                    queued[dependency] = True
                    following.append(dependency)
        frontier = following
    if candidate["text"] != state["text"] or not final["settled"]:
        args["roots"] = [candidate]
        args.pop("update_loader_roots", None)
        args["update_roots"] = [entry["path"] for entry in candidate["requires"]]
        args["update_candidates"] = {}
        args["round"] += 1
        if args["round"] > 100:
            fail("Go tidy exceeds the bounded resolution round limit")
        return _go_graph_round(args)
    keep = {}
    for key in final["loaded"]:
        source = final["sources"].get(key)
        if source and source["version"]:
            keep[_go_resolution_key(source["path"], source["version"] + "/go.mod")] = True
    for imported in closure["packages"]:
        for path, source in args["update_sources"].items():
            if source["version"] and (imported == path or imported.startswith(path + "/")):
                for suffix in ["", "/go.mod"]:
                    keep[_go_resolution_key(source["path"], source["version"] + suffix)] = True
    records = []
    for line in args["checksums"]:
        path, version, _ = _go_state_sum_record(line, "Go tidy checksum")
        if _go_resolution_key(path, version) in keep:
            records.append(line)
    proposed = dict(args["native_files"])
    proposed[state["_path"]] = state["text"]
    sum_path = _go_native_join(state["root"], "go.sum")
    sums = _go_state_update_sums("", records)
    if sums or sum_path in proposed:
        proposed[sum_path] = sums
    return {"targets": [{"name": args["result"], "kind": "go_resolved_graph", "attrs": {"resolution": _json_encode(final), "proposed_files": proposed, "source_guards": _json_encode(args["source_guards"]), "source_directories": _json_encode(args["source_directories"])}}]}
