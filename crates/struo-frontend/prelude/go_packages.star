def _go_package_vendor(root, package, work):
    manifest = work or root + "/" + _go_native_join(package, "go.mod")
    _go_native_relative(root, manifest, "Go workspace manifest" if work else "Go module manifest")
    state = _go_state_parse(host_file_read(manifest), manifest, mode = "workspace" if work else "module")
    if "go" not in state["_seen"] or _go_language_key(state["go"]) < _go_language_key("1.14"):
        return ""
    vendor = _parent_dir(manifest) + "/vendor"
    if not host_path_exists(vendor) or host_file_exists(vendor):
        return ""
    _go_native_relative(root, vendor + "/modules.txt", "Go vendor manifest")
    content = host_file_read(vendor + "/modules.txt") if host_file_exists(vendor + "/modules.txt") else ""
    first = content[:512].split("\n", 1)[0]
    workspace_vendor = first.startswith("## ") and "workspace" in [part.strip() for part in first[3:].split(";")]
    if workspace_vendor != bool(work):
        return ""
    return _go_native_relative(root, vendor, "Go vendor directory")

def _go_graph_workspace_seed(ctx):
    package = ctx["label"]["package"]
    if [part for part in package.split("/") if part.startswith("_") or part.startswith(".")]:
        return {"targets": [], "roots": [], "attrs": {"_default_test_roots": []}}
    root = workspace_root()
    attrs = dict(ctx.get("attrs") or {})
    go = attrs.get("go") or host_which("go")
    if not host_env("GOWORK"):
        directory = (root + "/" + package).rstrip("/")
        for _ in range(len(directory.split("/"))):
            candidate = directory + "/go.work"
            if host_file_exists(candidate):
                host_file_sha256(candidate)
                break
            directory = _parent_dir(directory)
    host = _go_configuration_values(go, ["CGO_ENABLED", "GOWORK"], cwd = root + "/" + package)
    work = host.get("GOWORK") or ""
    work = "" if work == "off" else work
    vendor = _go_package_vendor(root, package, work)
    attrs["workspace_file"] = _go_native_from_package(package, _go_native_relative(root, work, "Go workspace file")) if work else ""
    if work:
        state = _go_state_parse(host_file_read(work), work, mode = "workspace")
        state["root"] = _parent_dir(_go_native_relative(root, work, "Go workspace file"))
        state = _go_graph_local_state(state, root)
        members = [_go_resolution_local(state["root"], member) for member in state["uses"]]
        if _go_resolution_local("", package or ".") not in members:
            return {"targets": [], "roots": [], "attrs": {"_default_test_roots": []}}
    seed_ctx = dict(ctx)
    seed_ctx["attrs"] = attrs
    result = _go_graph_seed(seed_ctx, {"cgo": host.get("CGO_ENABLED") == "1", "vendor": vendor})
    result["attrs"] = {"_default_test_roots": [ctx["label"]["name"] + "-ready"]}
    return result

def _go_package_state(args, resolved):
    mains = {state["module"]: state for state in args["roots"]}
    vendor = args["packages"].get("vendor") or ""
    if vendor:
        sources = {path: {"path": path, "version": "", "local": state["root"] or "."} for path, state in mains.items()}
        for entry in args["packages"]["vendor_modules"]:
            sources[entry["path"]] = {"path": entry["path"], "version": entry["version"], "local": vendor + "/" + entry["path"], "vendored": True}
    else:
        policies = _go_resolution_policies(args["roots"], args["workspace"], mains)
        sources = {path: _go_resolution_source(path, version, policies, mains, args["workspace"]) for path, version in resolved["selected"].items()}
    module_names = {}
    name_counts = {}
    for path, source in sources.items():
        if source["version"]:
            name = "go_module_" + source["path"].replace("/", "_") + "-" + source["version"]
            module_names[path] = name
            name_counts[name] = name_counts.get(name, 0) + 1
    metadata = {}
    for key, state in args["summaries"].items():
        if key.startswith("local:"):
            continue
        path, version = key.rsplit("@", 1)
        metadata["cache/download/" + _go_escape_module(path) + "/@v/" + _go_escape_module(version) + ".mod"] = state["text"]
    for line in args["checksums"]:
        path, version, checksum = _go_state_sum_record(line, "Go checksum")
        if not version.endswith("/go.mod") and checksum.startswith("h1:"):
            metadata["cache/download/" + _go_escape_module(path) + "/@v/" + _go_escape_module(version) + ".ziphash"] = checksum
    package = args["package"]
    root_state = [state for state in args["roots"] if state["root"] in [package, package or "."]]
    if len(root_state) != 1:
        fail("Go workspace seed must belong to exactly one workspace module")
    return {
        "package": package,
        "module": root_state[0]["module"],
        "work": (args["workspace"] or {}).get("_path", ""),
        "metadata": metadata,
        "pruned_roots": {entry["path"]: True for entry in root_state[0]["requires"]} if not vendor and not args["workspace"] and _go_prunes_graph(root_state[0]) else None,
        "vendor": vendor,
        "vendor_manifest": args["packages"].get("vendor_manifest") or "",
        "selected": resolved["selected"],
        "sources": sources,
        "module_names": {path: name if name_counts[name] == 1 else "go-module-" + content_digest(_json_encode([path, sources[path]["path"], sources[path]["version"]]), "sha256") for path, name in module_names.items()},
        "graph_files": sorted(_unique([_go_native_join(state["root"], "go.mod") for state in args["roots"]] + [_go_native_join(key[6:], "go.mod") for key in args["summaries"] if key.startswith("local:")] + ([args["packages"]["vendor_manifest"]] if args["packages"].get("vendor_manifest") else []))),
        "go": args["go"],
        "toolchain": args["toolchain"],
        "download_policy": args["download_policy"],
        "sum_files": [_go_native_join(state["root"], "go.sum") for state in args["roots"]] + ([(args["workspace"] or {})["_path"] + ".sum"] if args["workspace"] else []),
        "resolution": _json_encode(resolved),
        "result": args["result"],
        "inventory": args["packages"]["inventory"],
        "runtime_reads": args["packages"]["runtime_reads"],
        "cgo_includes": args["packages"]["cgo_includes"],
        "cgo": args["packages"]["cgo"],
    }

def _go_package_probe(name, state, pattern, modules, tests = False):
    return {
        "name": name,
        "kind": "go_package_probe",
        "srcs": [_go_native_from_package(state["package"], path) for path in state["inventory"] if path != state["vendor"]],
        "deps": ["./" + module for module in modules],
        "attrs": {"state": _json_encode(state), "pattern": pattern, "tests": tests, "go": state["go"], "cgo": state["cgo"], "_go_toolchain": state["toolchain"], "_affected_srcs": [_go_native_from_package(state["package"], path) for path in _unique(state["graph_files"] + state["sum_files"] + ([state["work"]] if state["work"] else []))]},
    }

def _go_package_seed(args, resolved):
    state = _go_package_state(args, resolved)
    name = args["result"] + "-packages"
    targets = [_go_package_probe(name, state, "./...", [])]
    for path, source in state["sources"].items():
        if not source["version"]:
            continue
        module_name = _go_package_module_name(state, path)
        if source.get("vendored"):
            files = [file for file in state["inventory"] if file.startswith(source["local"] + "/")]
            targets.append({"name": module_name, "kind": "go_module", "srcs": [_go_native_from_package(state["package"], file) for file in files], "attrs": {
                "module_path": path, "version": source["version"], "_go_locked": True,
                "source_root": _go_native_from_package(state["package"], source["local"]), "_go_source_files": files,
            }})
            continue
        cached = _go_escape_module(source["path"]) + "@" + _go_escape_module(source["version"])
        targets.append({"name": module_name, "kind": "go_module", "attrs": {
            "module_path": path, "version": state["selected"][path],
            "replacement_path": source["path"] if source["path"] != path else "",
            "replacement_version": source["version"] if source["path"] != path or source["version"] != state["selected"][path] else "",
            "_go_locked": True, "_go_sum_files": state["sum_files"], "_go_cache_module": cached,
            "_go_toolchain": state["toolchain"], "_go_download_policy": state["download_policy"],
            "source_root": ".struo/out/" + _go_native_join(state["package"], state["result"][:-6]) + "/gomodcache/" + cached, "go": state["go"],
        }})
    return {
        "targets": targets,
        "deferred": [defer_graph(
            key = name,
            after = ["./" + name],
            implementation = "go_discover_packages",
            promises = _go_graph_promises(args),
            selectors = {prefix: "./" + args["result"] for prefix in ["go_", "go-module-"]},
            args = state,
            read = {"./" + name: ["packages.json"]},
        )],
    }

def _go_package_cache(ctx, state):
    if state.get("vendor"):
        return "", []
    cache = declare_output("gomodcache")
    inputs = []
    for path, text in state["metadata"].items():
        destination = cache + "/" + path
        write_path(destination, text)
        inputs.append(destination)
    for module in ctx["deps"]:
        if module.get("go_module"):
            source = state["sources"][module["module_path"]]
            if source["version"]:
                destination = cache + "/" + _go_escape_module(source["path"]) + "@" + _go_escape_module(source["version"])
                copy_path(module["sources"][0], destination)
                inputs.append(destination)
                manifest = "cache/download/" + _go_escape_module(source["path"]) + "/@v/" + _go_escape_module(source["version"]) + ".mod"
                if manifest not in state["metadata"]:
                    destination = cache + "/" + manifest
                    copy_path(module["manifest"], destination)
                    inputs.append(destination)
    return cache, inputs

def _go_package_probe_impl(ctx):
    if ctx["attr"].get("all_tags"):
        return _go_update_probe_impl(ctx)
    state = json_decode(ctx["attr"]["state"])
    cache, metadata = _go_package_cache(ctx, state)
    out = declare_output("packages.json")
    scratch = ctx["scratch_dir"] + "/list"
    module = {"module_cache": cache, "workspace_file": state["work"], "inputs": metadata, "root": state["package"], "manifest": _go_native_join(state["package"], "go.mod"), "vendor_manifest": state["vendor_manifest"], "sum_files": state["sum_files"]}
    env = _go_action_env(ctx, module, scratch)
    go = _go_toolchain(ctx)
    argv = [go["go"], "list", "-mod=vendor" if state["vendor"] else "-mod=readonly", "-e", "-json=" + _go_list_fields()]
    if ctx["attr"]["pattern"] != "./...":
        argv.append("-deps")
    if ctx["attr"]["tests"]:
        argv.append("-test")
    argv.append(ctx["attr"]["pattern"])
    run_action(
        argv = argv,
        cwd = state["package"] or ".",
        env = env,
        inputs = _unique(state["inventory"] + metadata),
        outputs = [out],
        stdout = out,
        clean_paths = [scratch],
        create_dirs = ([cache] if cache else []) + [_GO_SHARED_BUILD_CACHE, scratch + "/tmp", scratch + "/home"],
        toolchain_identity = go["identity"],
    )
    return {"go_metadata": True}

def _go_package_records(ctx):
    records = []
    for outputs in ctx["inputs"].values():
        for tree in outputs:
            if "packages.json" in tree["files"]:
                records.extend(_go_native_objects(tree["files"]["packages.json"]))
    return records

def _go_package_relative(state, entry):
    imported = entry["ImportPath"].split(" ")[0]
    return imported[len(state["module"]) + 1:] if imported != state["module"] else "."

def _go_package_names(state, listed):
    names = {}
    used = {"go_dependencies": True}
    for entry in sorted(listed, key = lambda entry: entry["ImportPath"]):
        relative = _go_package_relative(state, entry)
        base = "go_" + _go_native_base_name(state["module"], relative).replace(":", "_").replace("\\", "_")
        name = base
        for suffix in range(2, len(listed) + 3):
            if name not in used and name + "_test" not in used:
                break
            name = base + "_" + str(suffix)
        used[name] = True
        used[name + "_test"] = True
        names[entry["ImportPath"]] = name
    return names

def go_discover_packages(ctx):
    state = dict(ctx["args"])
    listed = [entry for entry in _go_package_records(ctx) if (entry.get("Module") or {}).get("Path") == state["module"] and not entry.get("DepOnly")]
    names = _go_package_names(state, listed)
    state["names"] = names
    targets = []
    deferred = []
    builds = []
    tests = []
    for entry in listed:
        name = names[entry["ImportPath"]]
        relative = _go_package_relative(state, entry)
        # Deferred declarations need package identity and relative file lists, not Go's host paths.
        fields = _GO_LIST_FILE_FIELDS + ["ImportPath", "Name", "Imports", "TestImports", "XTestImports", "TestGoFiles", "XTestGoFiles", "EmbedFiles", "TestEmbedFiles", "XTestEmbedFiles"]
        entry = {field: entry[field] for field in fields if field in entry}
        for test in [False, True]:
            if test and not (entry.get("TestGoFiles") or entry.get("XTestGoFiles")):
                continue
            if not test and not _go_native_files(entry, _GO_LIST_FILE_FIELDS):
                continue
            own = dict(state)
            own.update({"name": name + "_test" if test else name, "entry": entry, "relative": relative, "test": test, "modules": [], "round": 0})
            if test:
                tests.append(own["name"])
            else:
                builds.append(own["name"])
            result = _go_package_round(own, [entry], initial = True)
            targets.extend(result["targets"])
            deferred.extend(result.get("deferred", []))
    targets.append({"name": state["result"], "kind": "go_resolved_graph", "deps": ["./" + name for name in builds], "attrs": {"resolution": state["resolution"], "_default_test_roots": tests}})
    return {"targets": targets, "deferred": deferred}

def _go_package_module_name(state, path):
    return state["module_names"][path]

def _go_package_internal_name(state, suffix):
    return "go-package-" + content_sha256(_json_encode([state["result"], state["name"]])) + "-" + suffix

def _go_package_round(state, records, initial = False):
    needed = {path: True for path in state["modules"]}
    imports = []
    for entry in records:
        imports.extend(entry.get("Imports") or [])
        if initial and state["test"]:
            imports.extend((entry.get("TestImports") or []) + (entry.get("XTestImports") or []))
    for imported in imports:
        for path, source in state["sources"].items():
            if (imported == path or imported.startswith(path + "/")) and source["version"]:
                roots = state.get("pruned_roots")
                if roots != None and path not in roots:
                    # The native loader first looks only in root requirements.
                    # An unsigned transitive prefix does not necessarily supply
                    # the package. Leave any necessary fallback to go list.
                    hash = "cache/download/" + _go_escape_module(source["path"]) + "/@v/" + _go_escape_module(source["version"]) + ".ziphash"
                    if hash not in state["metadata"]:
                        continue
                needed[path] = True
    next_state = dict(state)
    next_state["modules"] = sorted(needed.keys())
    # A vendored probe already sees all vendor files. Newly discovered module
    # edges change the consumer graph but do not add inputs to another probe.
    if not initial and (state["vendor"] or len(needed) == len(state["modules"])):
        errors = _go_native_load_errors(records)
        if errors:
            _diagnostic_fail("go_package_load_failed", None, "Offline fixed-selection Go package loading failed: " + "; ".join(errors[:10]), "Fix the native module files or package sources, then retry.")
        for entry in records:
            module = entry.get("Module") or {}
            if module.get("Path") in state["selected"] and (module.get("Version") or "") != state["selected"][module["Path"]]:
                fail("Go package evaluation disagrees with settled selection for " + module["Path"])
        return {"targets": _go_package_lower(next_state, records)}
    next_state["round"] += 1
    name = _go_package_internal_name(state, "imports-" + str(next_state["round"]))
    module_names = [_go_package_module_name(state, path) for path in next_state["modules"]]
    probe = _go_package_probe(name, state, "." if state["relative"] == "." else "./" + state["relative"], module_names, state["test"])
    return {
        "targets": [probe],
        "deferred": [defer_graph(key = name, after = ["./" + name], implementation = "go_resolve_packages", promises = {state["name"]: "go_test" if state["test"] else ("go_binary" if state["entry"].get("Name") == "main" else "go_library")}, args = next_state, read = {"./" + name: ["packages.json"]})],
    }

def go_resolve_packages(ctx):
    return _go_package_round(ctx["args"], _go_package_records(ctx))

def _go_package_dependencies_impl(ctx):
    state = json_decode(ctx["attr"]["state"])
    cache, metadata = _go_package_cache(ctx, state)
    manifests = state["graph_files"] + state["sum_files"] + ([state["work"]] if state["work"] else [])
    manifests = [path for path in manifests if path in state["inventory"]]
    return {"go_dependency_set": True, "module_root": state["package"], "manifest": _go_native_join(state["package"], "go.mod"), "sum_files": state["sum_files"], "workspace_file": state["work"], "module_cache": cache, "vendor_dir": state["vendor"], "vendor_manifest": state["vendor_manifest"], "transitive_sources": manifests + metadata + ctx["attr"]["local_sources"]}

def _go_package_headers(state, entry, directory):
    native_dir = entry.get("Dir") or ""
    if not native_dir:
        return []
    root = native_dir[:-len(directory)].rstrip("/") if directory and directory != "." else native_dir
    out = []
    for source in entry.get("CgoFiles") or []:
        out.extend(state["cgo_includes"].get(_go_native_join(directory, source), []))
    for include in _go_native_include_dirs(entry):
        if include != native_dir and include.startswith(root + "/"):
            path = _go_resolution_local("", include[len(root) + 1:]).rstrip("/") + "/"
            out.extend(glob([_go_native_from_package(state["package"], path) + "/**/*"]))
    return _unique(out)

def _go_package_lower(state, records):
    entry = state["entry"]
    relative = state["relative"]
    name = state["name"]
    tests = state["test"]
    fields = ["TestGoFiles", "XTestGoFiles"] if tests else _GO_LIST_FILE_FIELDS
    embeds = (entry.get("TestEmbedFiles") or []) + (entry.get("XTestEmbedFiles") or []) if tests else entry.get("EmbedFiles") or []
    files = [_go_native_join(relative, path) for path in _go_native_files(entry, fields) + embeds]
    directory = state["package"] if relative == "." else _go_native_join(state["package"], relative)
    own_record = [record for record in records if record["ImportPath"] == entry["ImportPath"]]
    native_root = ""
    if own_record:
        files.extend([_go_native_from_package(state["package"], path) for path in _go_package_headers(state, own_record[0], directory)])
        native_dir = own_record[0].get("Dir") or ""
        native_root = native_dir[:-len(directory)].rstrip("/") if directory and directory != "." else native_dir
    local = []
    for record in records:
        module = record.get("Module") or {}
        path = module.get("Path") or ""
        source = state["sources"].get(path)
        imported = record["ImportPath"].split(" ")[0]
        hidden_local = path == state["module"] and imported not in state["names"] and (not own_record or record.get("Dir") != own_record[0].get("Dir"))
        if source and source["local"] and (path != state["module"] or hidden_local):
            suffix = record["ImportPath"].split(" ")[0][len(path):].lstrip("/")
            local_dir = _go_native_join(source["local"], suffix) if suffix else source["local"]
            local.extend([_go_native_join(local_dir, path) for path in _go_native_files(record, _GO_LIST_FILE_FIELDS + ["EmbedFiles"])])
            local.extend(_go_package_headers(state, record, local_dir))
            if not source.get("vendored"):
                local.append(_go_native_join(source["local"], "go.mod"))
        elif state["vendor"] and not path and native_root:
            native_dir = record.get("Dir") or ""
            if native_dir.startswith(native_root + "/" + state["vendor"] + "/"):
                local_dir = _go_resolution_local("", native_dir[len(native_root) + 1:])
                local.extend([_go_native_join(local_dir, path) for path in _go_native_files(record, _GO_LIST_FILE_FIELDS + ["EmbedFiles"])])
                local.extend(_go_package_headers(state, record, local_dir))
    dependencies = _go_package_internal_name(state, "dependencies")
    common = {"package": "." if relative == "." else "./" + relative, "importpath": entry["ImportPath"], "mod_mode": "vendor" if state["vendor"] else "readonly", "cgo": state["cgo"], "go": state["go"]}
    common["_go_toolchain"] = state["toolchain"]
    if embeds:
        common["embedsrcs"] = [_go_native_join(relative, path) for path in embeds]
    deps = ["./" + dependencies]
    for record in records:
        if own_record and record.get("Dir") == own_record[0].get("Dir"):
            continue
        imported = record["ImportPath"].split(" ")[0]
        imported_name = state["names"].get(imported)
        if imported_name and imported_name != state["names"][entry["ImportPath"]]:
            deps.append("./" + imported_name)
    target = {"name": name, "kind": "go_test" if tests else ("go_binary" if entry.get("Name") == "main" else "go_library"), "srcs": files, "deps": _unique(deps), "attrs": common}
    if tests:
        directory = state["package"] if relative == "." else _go_native_join(state["package"], relative)
        prefix = directory.rstrip("/") + "/" if directory else ""
        testdata = [_go_native_from_package(state["package"], path) for path in state["inventory"] if path.startswith(prefix + "testdata/")]
        inside = "" if relative == "." else relative + "/"
        excluded = [inside + "**/*.go", inside + "**/.*", inside + "**/.*/**"]
        package_dirs = [_go_package_relative(state, {"ImportPath": imported}) for imported in state["names"]]
        for child in package_dirs + list(_go_native_nested_roots(state["package"]).keys()):
            if child != relative and child.startswith(inside):
                excluded.append(child + "/**")
        if relative == ".":
            excluded.append("vendor/**")
        common["data"] = [_go_native_from_package(state["package"], path) for path in glob([inside + "**/*"], exclude = excluded)] + testdata
        for source in _go_native_files(entry, ["TestGoFiles", "XTestGoFiles"]):
            common["data"].extend([_go_native_from_package(state["package"], path) for path in state["runtime_reads"].get(_go_native_join(directory, source), [])])
        common["_affected_mentions"] = [_go_native_join(relative, "*.go")]
        target["srcs"].extend(testdata)
        if _go_native_files(entry, _GO_LIST_FILE_FIELDS):
            target["dependencies"] = {"target_under_test": ["./" + state["names"][entry["ImportPath"]]]}
    return [{"name": dependencies, "kind": "go_package_dependencies", "srcs": [_go_native_from_package(state["package"], path) for path in _unique(local + state["graph_files"])], "deps": ["./" + _go_package_module_name(state, path) for path in state["modules"]], "attrs": {"state": _json_encode(state), "local_sources": sorted(_unique(local))}}, target]

go_package_probe = target_kind(
    docs = "Resolver-owned offline package evaluation against a settled Go module selection.",
    attrs = [attr("state", "string", required = True), attr("pattern", "string", required = True), attr("tests", "bool", default = "false"), attr("all_tags", "bool", default = "false", docs = "Resolver-owned import inventory mode for update proposals. Scans main roots and explicitly requested package directories under native AnyTags rules, without native version selection."), attr("go", "string"), attr("cgo", "bool", default = "false"), attr("_go_toolchain", "map<string,string>", default = "{}"), attr("_affected_srcs", "list<string>", default = "[]", docs = "Resolver-owned manifest inputs for conservative graph-wide test selection. Generated package targets own precise source, embed and runtime-data selection.")],
    deps = [dep("deps", ["go_module"])],
    providers = ["go_metadata"],
    capabilities = [capability("build", ["default"])],
    tools = [_GO_TOOL],
    examples = _GO_GRAPH_EXAMPLES,
    impl = _go_package_probe_impl,
)

go_package_dependencies = target_kind(
    docs = "Resolver-owned consumer-scoped native-layout module cache, assembled from authenticated graph outputs.",
    attrs = [attr("state", "string", required = True), attr("local_sources", "list<string>", default = "[]")],
    deps = [dep("deps", ["go_module"])],
    providers = ["go_dependency_set"],
    capabilities = [capability("build", ["default"])],
    examples = _GO_GRAPH_EXAMPLES,
    impl = _go_package_dependencies_impl,
)
