def _go_graph_checksum(records, path, version, required = True):
    selected = ""
    for line in records:
        name, revision, checksum = _go_state_sum_record(line, "Go dependency checksum")
        if name == path and revision == version and checksum.startswith("h1:"):
            if selected and selected != checksum:
                fail("Conflicting Go checksums for " + path + " " + version)
            selected = checksum
    if not selected and required:
        fail("Missing supported Go checksum for " + path + " " + version + "; run go mod download " + path + "@" + version.split("/")[0])
    return path + " " + version + " " + selected + "\n" if selected else ""

def _go_graph_metadata_impl(ctx):
    out = declare_output("module.mod")
    local = ctx["attr"].get("local") or ""
    if local:
        source = _go_native_join(local, "go.mod")
        _go_native_relative(workspace_root(), workspace_root() + "/" + source, "Go local replacement manifest")
        copy_path(source, out)
    else:
        path = ctx["attr"]["module_path"]
        version = ctx["attr"]["version"]
        scratch = ctx["scratch_dir"] + "/metadata"
        manifest = scratch + "/go.mod"
        sums = scratch + "/go.sum"
        write_path(manifest, "module struo.invalid/metadata\n\ngo 1.17\n")
        write_path(sums, "\n".join(ctx["attr"]["checksums"]) + "\n")
        cache = scratch + "/cache"
        cached = cache + "/cache/download/" + _go_escape_module(path) + "/@v/" + _go_escape_module(version) + ".mod"
        toolchain = _go_toolchain(ctx)
        env = _go_download_environment(ctx, toolchain, scratch, cache)
        response = declare_output("module.json")
        run_action(
            argv = [toolchain["go"], "mod", "download", "-json", path + "@" + version] if ctx["attr"]["source_checksum"] else [toolchain["go"], "list", "-mod=mod", "-m", "-json", path + "@" + version],
            cwd = scratch,
            inputs = [manifest, sums],
            outputs = [cached, response],
            stdout = response,
            clean_paths = [cache],
            create_dirs = [cache, scratch + "/home"],
            env = env,
            network = "unrestricted",
            toolchain_identity = toolchain["identity"],
        )
        copy_path(cached, out)
    return {"go_metadata": True, "manifest": out}

def _go_graph_result_impl(ctx):
    out = declare_output("resolution.json")
    write_path(out, ctx["attr"]["resolution"] + "\n")
    proposed = ctx["attr"].get("proposed_files", {})
    if proposed:
        directory = declare_output("proposed")
        prepare_path(directory, kind = "remove")
        for path, text in proposed.items():
            write_path(directory + "/" + path, text)
        guards = json_decode(ctx["attr"]["source_guards"])
        updates = []
        for path, text in proposed.items():
            expected = guards[path]
            if expected == {"kind": "sha256", "digest": content_digest(text, "sha256")}:
                continue
            updates.append({"destination": path, "expected": expected, "change": {"kind": "output", "path": "proposed/" + path, "digest": content_digest(text, "blake3")}})
        write_path(declare_output("transaction.json"), _json_encode({"reads": [{"path": path, "expected": guards[path]} for path in sorted(guards)], "updates": updates}))
    return {"go_resolution": True, "resolution": out}

def _go_graph_request_name(key):
    return "go_metadata_" + _go_safe_name(key)

def _go_graph_promises(args):
    promises = dict((args.get("packages") or {}).get("promises", {}))
    promises[args["result"]] = "go_resolved_graph"
    return promises

def _go_graph_member_versions(state, resolved):
    pending = [(entry["path"], entry["version"]) for entry in state["requires"]]
    versions = {}
    visited = {}
    cursor = 0
    for _ in range(10001):
        if cursor == len(pending):
            return versions
        path, required = pending[cursor]
        cursor += 1
        version = resolved["selected"].get(path)
        if not version:
            continue
        versions[path] = version
        for revision in _unique([required, version]):
            key = _go_resolution_key(path, revision)
            if key not in visited:
                visited[key] = True
                pending.extend([(entry["path"], entry["version"]) for entry in resolved["edges"].get(key, [])])
    fail("Go member requirement proposal exceeds the bounded metadata work limit")

def _go_graph_round(args):
    args = dict(args)
    reconciled = False
    for _ in range(10001):
        resolved = _go_resolve_versions(args["roots"], args["summaries"], args["workspace"])
        if not args.get("propose_updates") or not resolved["settled"]:
            reconciled = True
            break
        roots = []
        changed = False
        for state in args["roots"]:
            versions = _go_graph_member_versions(state, resolved) if args["workspace"] else {path: version for path, version in resolved["selected"].items() if version}
            text = _go_state_require_versions(state, versions, indirect = True)
            changed = changed or text != state["text"]
            updated = _go_state_parse(text, state["_path"], mode = "module")
            updated["root"] = state["root"]
            roots.append(_go_graph_local_state(updated, workspace_root()))
        if not changed:
            reconciled = True
            break
        args["roots"] = roots
    if not reconciled:
        fail("Go requirement proposal exceeds the bounded metadata work limit")
    source_requests = {}
    if resolved["settled"] and args.get("propose_updates"):
        for key, source in resolved["sources"].items():
            path, version = key.rsplit("@", 1)
            if version == resolved["selected"].get(path) and source["version"] and not _go_graph_checksum(args["checksums"], source["path"], source["version"], required = False):
                source_requests[_go_resolution_key(source["path"], source["version"])] = source
    if resolved["settled"] and not source_requests:
        if not args["workspace"] and _go_prunes_graph(args["roots"][0]):
            for entry in args["roots"][0]["requires"]:
                selected = resolved["selected"][entry["path"]]
                if selected and selected != entry["version"]:
                    _diagnostic_fail("go_requirements_need_update", None, "Go requirements need updating before resolving a pruned graph: " + entry["path"] + " selects " + selected, "Run go mod tidy to update go.mod and go.sum, then retry.")
        if args.get("packages") != None:
            return _go_package_seed(args, resolved)
        proposed = dict(args.get("native_files") or {}) if args.get("propose_updates") else {}
        if proposed:
            for state in args["roots"]:
                proposed[state["_path"]] = state["text"]
            sum_path = args["workspace"]["_path"] + ".sum" if args["workspace"] else _go_native_join(args["roots"][0]["root"], "go.sum")
            sums = _go_state_update_sums(proposed.get(sum_path, ""), args.get("acquired_checksums", []))
            if sums:
                proposed[sum_path] = sums
        return {"targets": [{"name": args["result"], "kind": "go_resolved_graph", "attrs": {"resolution": _json_encode(resolved), "proposed_files": proposed, "source_guards": _json_encode(args["source_guards"])}}]}
    targets = []
    after = []
    read = {}
    pending = {}
    for key, source in (source_requests or resolved["requests"]).items():
        name = args["result"] + "-" + _go_graph_request_name(key) + ("-source-sum" if source_requests else "")
        target = "./" + name
        attrs = {
            "module_path": source["path"],
            "version": source["version"],
            "local": source["local"],
            "checksums": [line.strip() for line in [_go_graph_checksum(args["checksums"], source["path"], source["version"] + suffix, required = not args.get("propose_updates") and suffix == "/go.mod") for suffix in ["", "/go.mod"]] if line] if source["version"] else [],
            "source_checksum": bool(source_requests),
            "go": args["go"],
            "_go_toolchain": args["toolchain"],
            "_go_download_policy": args["download_policy"],
        }
        targets.append({"name": name, "kind": "go_module_metadata", "srcs": [_go_native_from_package(args["package"], _go_native_join(source["local"], "go.mod"))] if source["local"] else [], "attrs": attrs})
        after.append(target)
        read[target] = ["module.mod", "module.json"] if source["version"] else ["module.mod"]
        pending[name] = key
    next_args = dict(args)
    next_args["pending"] = pending
    next_args["round"] += 1
    return {
        "targets": targets,
        "deferred": [defer_graph(
            key = args["result"] + "-round-" + str(next_args["round"]),
            after = after,
            implementation = "go_resolve_graph",
            promises = _go_graph_promises(args),
            selectors = {prefix: "./" + args["result"] for prefix in ["go_", "go-module-"]} if args.get("packages") != None else {},
            args = next_args,
            read = read,
        )],
    }

def go_resolve_graph(ctx):
    args = dict(ctx["args"])
    args["source_guards"] = dict(args["source_guards"])
    summaries = dict(args["summaries"])
    acquired = list(args.get("acquired_checksums", []))
    for producer, outputs in ctx["inputs"].items():
        name = producer.split("/")[-1]
        key = args["pending"].get(name)
        if key == None:
            fail("Unexpected Go metadata producer: " + producer)
        manifests = [tree["files"]["module.mod"] for tree in outputs if "module.mod" in tree["files"]]
        if len(manifests) != 1:
            fail("Go metadata producer must emit exactly one module.mod: " + producer)
        if not key.startswith("local:") and len([tree for tree in outputs if "module.json" in tree["files"]]) != 1:
            fail("Go metadata producer must emit exactly one module.json: " + producer)
        if key.startswith("local:"):
            path = _go_native_join(key[6:], "go.mod")
            expected = {"kind": "sha256", "digest": content_digest(manifests[0], "sha256")}
            if path in args["source_guards"] and args["source_guards"][path] != expected:
                _diagnostic_fail("go_inputs_changed", None, path + " changed during Go resolution", "Retry resolution against a stable set of native manifests.")
            args["source_guards"][path] = expected
        summaries[key] = _go_state_parse(manifests[0], key, mode = "dependency")
        for tree in outputs:
            if "module.json" not in tree["files"]:
                continue
            response = json_decode(tree["files"]["module.json"])
            path, version = key.rsplit("@", 1)
            if response.get("Path") != path or response.get("Version") != version or response.get("Error"):
                fail("Go exact-version acquisition returned a different module: " + key)
            for field, suffix in [("Sum", ""), ("GoModSum", "/go.mod")]:
                if response.get(field):
                    acquired.append(path + " " + version + suffix + " " + response[field])
    args["summaries"] = summaries
    args["acquired_checksums"] = _unique(acquired)
    args["checksums"] = _go_state_update_sums("", args["checksums"] + args["acquired_checksums"]).split("\n")[:-1]
    return _go_graph_round(args)

def _go_graph_local_state(state, root):
    uses = []
    for path in state["uses"]:
        if path.startswith("/"):
            normalized = "/" + _go_resolution_local("", path[1:])
            path = _go_native_from_package(state["root"], _go_native_relative(root, normalized, "Go workspace member")) or "."
        uses.append(path)
    state["uses"] = uses
    for entry in state["replacements"]:
        path = entry["replacement_path"]
        if not entry["replacement_version"] and path.startswith("/"):
            absolute = _go_resolution_local("", path[1:], allow_outside = True)
            relative = _go_native_from_package(root[1:], absolute)
            entry["replacement_path"] = _go_native_from_package(state["root"], relative) or "."
    return state

def _go_graph_native_read(ctx, path, guards, optional = False):
    root = workspace_root()
    _go_native_relative(root, root + "/" + path, "Go native input")
    relative = _go_native_from_package(ctx["label"]["package"], path)
    text = (ctx.get("files") or {}).get(relative)
    if text == None:
        if optional and not host_file_exists(root + "/" + path):
            guards[path] = {"kind": "absent"}
            return None
        text = host_file_read(root + "/" + path)
    guards[path] = {"kind": "sha256", "digest": content_digest(text, "sha256")}
    return text

def _go_graph_seed(ctx, packages = None):
    attrs = ctx.get("attrs") or {}
    package = ctx["label"]["package"]
    root = workspace_root()
    manifest = _go_resolution_local(package, attrs.get("manifest") or "go.mod")
    work_path = _go_resolution_local(package, attrs["workspace_file"]) if attrs.get("workspace_file") else ""
    _go_native_relative(root, root + "/" + manifest, "Go module manifest")
    if work_path:
        _go_native_relative(root, root + "/" + work_path, "Go workspace manifest")
    guards = {}
    if attrs.get("propose_updates"):
        preimages = ctx.get("configuration_preimages")
        if preimages == None:
            fail("Go source proposals require original parsed configuration preimages")
        guards = {path: {"kind": "sha256", "digest": digest} if digest != None else {"kind": "absent"} for path, digest in preimages.items()}
    work = _go_state_parse(_go_graph_native_read(ctx, work_path, guards), work_path, mode = "workspace") if work_path else None
    roots = []
    sum_files = []
    if work:
        work["root"] = _parent_dir(work_path)
        work = _go_graph_local_state(work, root)
        sum_files.append(work_path + ".sum")
        for member in work["uses"]:
            path = _go_resolution_local(work["root"], member)
            _go_native_relative(root, root + "/" + _go_native_join(path, "go.mod"), "Go workspace member manifest")
            member_path = _go_native_join(path, "go.mod")
            member_manifest = _go_state_parse(_go_graph_native_read(ctx, member_path, guards), member_path, mode = "module")
            member_manifest["root"] = path
            roots.append(_go_graph_local_state(member_manifest, root))
            sum_files.append(_go_native_join(path, "go.sum"))
    else:
        state = _go_state_parse(_go_graph_native_read(ctx, manifest, guards), manifest, mode = "module")
        state["root"] = _parent_dir(manifest)
        roots.append(_go_graph_local_state(state, root))
        sum_files.append(_go_native_join(state["root"], "go.sum"))
    native_files = {state["_path"]: state["text"] for state in roots} if attrs.get("propose_updates") else {}
    if native_files and work:
        native_files[work_path] = work["text"]
    records = []
    for path in sum_files:
        _go_native_relative(root, root + "/" + path, "Go checksum file")
        content = _go_graph_native_read(ctx, path, guards, optional = True)
        if content != None:
            records.extend([line for line in content.split("\n") if line.strip()])
            if attrs.get("propose_updates"):
                native_files[path] = content
    tool_ctx = {"label": ctx["label"], "attr": attrs}
    toolchain = _go_toolchain(tool_ctx)
    toolchain["identity"] += "\x00" + host_file_sha256(toolchain["go"])
    download_policy = _go_download_policy(tool_ctx, toolchain)
    if packages != None:
        packages = dict(packages)
        local_roots = {state["root"]: True for state in roots}
        vendor = packages.get("vendor") or ""
        if vendor:
            local_roots[vendor] = True
            vendor_manifest = vendor + "/modules.txt"
            packages["vendor_manifest"] = vendor_manifest if host_file_exists(root + "/" + vendor_manifest) else ""
            if packages["vendor_manifest"]:
                _go_native_relative(root, root + "/" + vendor_manifest, "Go vendor manifest")
            packages["vendor_modules"] = _go_vendor_modules(host_file_read(root + "/" + vendor_manifest)) if packages["vendor_manifest"] else []
        policies = [] if vendor else _go_resolution_policies(roots, work, {state["module"]: state for state in roots})
        for policy in policies:
            for source in policy.values():
                path = source["local"]
                if path and not path.startswith("../") and host_path_exists(root + "/" + path):
                    _go_native_relative(root, root + "/" + path, "Go local replacement")
                    local_roots[path] = True
        inventory = []
        for path in local_roots:
            relative = _go_native_from_package(package, path)
            inventory.extend(glob([_go_native_join(relative or ".", "**/*")], exclude = [_go_native_join(relative or ".", name) for name in [".git/**", ".struo/**", ".xdg-cache/**"]]))
        if work_path:
            inventory.extend([path for path in [work_path, work_path + ".sum"] if host_file_exists(root + "/" + path)])
        packages["inventory"] = sorted(_unique(inventory))
        runtime_reads = {}
        cgo_includes = {}
        for path in packages["inventory"]:
            if not path.endswith(".go") or not host_file_exists(root + "/" + path):
                continue
            source = {path: host_file_read(root + "/" + path)}
            directory = _parent_dir(path) or "."
            reads = _go_native_relative_reads(source, [path], directory)
            if reads:
                runtime_reads[path] = reads
            includes = _go_native_cgo_includes(source, [path], directory)
            if includes:
                cgo_includes[path] = includes
        packages["runtime_reads"] = runtime_reads
        packages["cgo_includes"] = cgo_includes
    args = {
        "roots": roots,
        "workspace": work,
        "summaries": {},
        "checksums": records,
        "go": attrs.get("go") or "",
        "round": 0,
        "result": ctx["label"]["name"] + "-ready",
        "package": package,
        "packages": packages,
        "propose_updates": attrs.get("propose_updates") or False,
        "native_files": native_files,
        "source_guards": guards,
        "toolchain": toolchain,
        "download_policy": download_policy,
    }
    if packages != None and packages.get("vendor"):
        selected = {state["module"]: "" for state in roots}
        mains = dict(selected)
        for entry in [entry for state in roots for entry in state["requires"]] + packages["vendor_modules"]:
            path = entry["path"]
            if path not in mains and entry["version"] and _go_version_greater(entry["version"], selected.get(path, "")):
                selected[path] = entry["version"]
        result = _go_package_seed(args, {"selected": selected, "settled": True, "vendor": packages["vendor"]})
    else:
        result = _go_graph_round(args)
    result["roots"] = ["./" + ctx["label"]["name"] + "-ready"]
    return result

go_module_metadata = target_kind(
    docs = "Resolver-owned authenticated metadata for one explicitly selected Go module version or local replacement.",
    attrs = [
        attr("module_path", "string", required = True),
        attr("version", "string", default = "\"\""),
        attr("local", "string", default = "\"\""),
        attr("checksums", "list<string>", default = "[]"),
        attr("source_checksum", "bool", default = "false"),
        attr("go", "string"),
        attr("_go_toolchain", "map<string,string>", default = "{}"),
        attr("_go_download_policy", "map<string,string>", default = "{}"),
    ],
    providers = ["go_metadata"],
    capabilities = [capability("build", ["default"])],
    tools = [_GO_TOOL],
    impl = _go_graph_metadata_impl,
)

go_resolved_graph = target_kind(
    docs = "Resolver-owned settled Go module graph. Provisional version choices never produce this target.",
    attrs = [attr("resolution", "string", required = True), attr("proposed_files", "map<string,string>", default = "{}"), attr("source_guards", "string", default = "\"{}\""), attr("_default_test_roots", "list<string>", default = "[]")],
    deps = [dep("deps", ["go_package"])],
    providers = ["go_resolution"],
    capabilities = [capability("build", ["default"])],
    impl = _go_graph_result_impl,
)

go_module_resolution = target_kind(
    docs = "Resolve native Go module manifests through Starlark MVS and typed deferred metadata actions, without native graph selection.",
    attrs = [
        attr("manifest", "string", default = "\"go.mod\""),
        attr("workspace_file", "string"),
        attr("go", "string"),
        attr("propose_updates", "bool", default = "false", docs = "Emit native module/workspace requirement and checksum proposals, plus an explicitly applicable source transaction. Native requests acquire and verify exact versions; Starlark owns selection. Builds never apply source changes."),
    ],
    deps = [dep("deps", ["go_resolution"])],
    providers = ["go_resolution"],
    capabilities = [capability("build", [])],
    resolver = _go_graph_seed,
    impl = _go_workspace_impl,
)
