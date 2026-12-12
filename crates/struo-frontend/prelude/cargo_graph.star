def _cargo_graph_name(ctx, value):
    return ctx["label"]["name"] + "_resolve_" + content_sha256(_json_encode(value))[:24]

def _cargo_graph_input(ctx, name):
    for producer, outputs in ctx["inputs"].items():
        if producer.split("/")[-1] == name:
            if len(outputs) != 1:
                fail("Cargo source producer must declare exactly one output")
            return outputs[0]
    fail("missing declared Cargo producer `" + name + "`")

def _cargo_registry_body(ctx, producer):
    files = _cargo_graph_input(ctx, producer)["files"]
    if "cached-index" in files:
        return files["cached-index"]
    return files["body"] if json_decode(files["response.json"])["status"] == "found" else None

_CARGO_SPARSE_CRATES_IO = "https://index.crates.io/"
_CARGO_SPARSE_CACHE_DIRS = ["index.crates.io-1949cf8c6b5b557f", "index.crates.io-6f17d22bba15001f"]

def _cargo_cache_root():
    if host_env("STRUO_CARGO_CACHE") != "1" or host_os() == "windows":
        return ""
    home = host_env("HOME")
    cargo_home = host_env("CARGO_HOME") or (home + "/.cargo" if home else "")
    return cargo_home.rstrip("/") + "/registry" if cargo_home.startswith("/") else ""

def _cargo_cache_index(root, path, name, pins):
    for cache in _CARGO_SPARSE_CACHE_DIRS:
        file = root + "/index/" + cache + "/.cache/" + path
        if not host_file_exists(file):
            continue
        text = host_file_read(file, optional = True, capture_errors = True)["value"]
        if text == None or len(text) > 8 * 1024 * 1024 or not text.startswith("\x03\x02\x00\x00\x00"):
            continue
        # Cargo's sparse cache v3 stores a validator followed by NUL-delimited version/JSON pairs.
        fields = text[5:].split("\x00", 131074)
        if len(fields) % 2 != 0 or fields[-1] != "" or len(fields) >= 131074:
            continue
        rows = {}
        for i in range(1, len(fields) - 1, 2):
            version = fields[i]
            if version not in pins:
                continue
            row = fields[i + 1]
            entry = json_decode(row, capture_errors = True)["value"] if len(row) <= 16384 and "\n" not in row else None
            if version in rows or type(entry) != "dict" or entry.get("vers") != version or entry.get("cksum") != pins[version]:
                rows = {}
                break
            rows[version] = row
        if len(rows) == len(pins):
            body = "\n".join(rows.values())
            if len(body) > 128 * 1024:
                continue
            packages = _cargo_registry_packages(body, _CARGO_CRATES_IO_SOURCES[0], name, max_work = 2000000, compact = True, versions = sorted(pins))
            checksums = {package["version"]: package["checksum"] for package in _cargo_registry_candidates(packages)}
            if checksums == pins:
                return body
    return None

def _cargo_registry_metadata_impl(ctx):
    if ctx["attr"].get("directory") != None:
        return _cargo_directory_metadata_impl(ctx)
    url = ctx["attr"]["url"]
    cache = ctx["attr"].get("cache_root")
    pins = ctx["attr"].get("cache_pins")
    if cache and pins:
        name = url.rsplit("/", 1)[-1]
        body = _cargo_cache_index(cache, _cargo_graph_index_path(name), name, pins)
        if body != None:
            write_path(declare_output("cached-index"), body)
            return {}
    options = {"git_revision": ctx["attr"]["git_revision"]} if ctx["attr"].get("git_revision") != None else {}
    if ctx["attr"].get("git_object_prefix", False):
        options["git_object_prefix"] = True
    # A fetch may buffer a sixteenth of its reservation, so this keeps the
    # 8 MiB bound while admitting twice as many index fetches as the default.
    fetch_response(url = ctx["attr"]["url"], destination = declare_output("response"), trust_identity = "cargo-registry-v1", refresh_identity = ctx["attr"].get("refresh") or "retained-v1", max_bytes = 8 * 1024 * 1024, memory_bytes = _CARGO_INDEX_FETCH_MEMORY, allow_not_found = not ctx["attr"]["url"].startswith("git+"), **options)
    return {}

_CARGO_INDEX_FETCH_MEMORY = 128 * 1024 * 1024

# A registry archive streams to disk while it is hashed and unpacked; its
# reservation bounds the archive's entry metadata, a quarter of it, which
# fits 32768 entries. The default estimate admitted only a few dozen
# downloads at once.
_CARGO_ARCHIVE_DOWNLOAD_MEMORY = 64 * 1024 * 1024

def _cargo_source_impl(ctx):
    output = declare_output("source")
    if ctx["attr"].get("directory") != None:
        return _cargo_directory_source_impl(ctx, output)
    if ctx["attr"].get("revision"):
        git_acquire(url = ctx["attr"]["url"], revision = ctx["attr"]["revision"], destination = output, submodules = "recursive")
    else:
        download(urls = ctx["attr"].get("cache_urls", []) + [ctx["attr"]["url"]], destination = output, integrity = {"sha256": ctx["attr"]["checksum"]}, extract = "tar.gz", strip_components = 1, memory_bytes = _CARGO_ARCHIVE_DOWNLOAD_MEMORY)
    if ctx["attr"].get("_materialize_before_dependent_analysis", False):
        return {"source_root": output, "materialize_before_dependent_analysis": True}
    return {"source_root": output}

cargo_registry_metadata = target_kind(
    docs = "Bounded registry metadata observation used by Cargo graph resolution.",
    attrs = [attr("url", "string", required = True, configurable = False), attr("directory", "string", docs = "Workspace-relative Cargo directory source, instead of a registry URL.", configurable = False), attr("package_name", "string", docs = "Package name requested from a directory source.", configurable = False), attr("refresh", "string", default = "retained-v1", configurable = False), attr("git_revision", "string", docs = "Cargo-admissible historical Git expression, resolved to an exact commit before source acquisition.", configurable = False), attr("git_object_prefix", "bool", default = "false", docs = "Resolve a hexadecimal revision base as a unique object prefix without reference-name fallback.", configurable = False), attr("cache_root", "string", configurable = False), attr("cache_pins", "map<string, string>", configurable = False)],
    providers = ["cargo_registry_metadata"],
    capabilities = [capability("build", [])],
    examples = [example("cargo-registry-package", name = "Cargo registry package graph", use_when = "Observe registry metadata and acquire a checksum-pinned crate before compiling its consumer.")],
    impl = _cargo_registry_metadata_impl,
)

cargo_source = target_kind(
    docs = "One Cargo source acquired by its native archive checksum or exact Git commit.",
    attrs = [attr("url", "string", required = True, configurable = False), attr("checksum", "string", required = True, configurable = False), attr("directory", "string", docs = "Workspace-relative selected package directory to snapshot for deferred checksum validation.", configurable = False), attr("revision", "string", docs = "Exact Git commit instead of an archive checksum, including recursively pinned Git submodules.", configurable = False), attr("cache_urls", "list<string>", default = "[]", configurable = False), attr("_materialize_before_dependent_analysis", "bool", default = "false", configurable = False)],
    providers = ["cargo_source"],
    capabilities = [capability("build", [])],
    examples = [example("cargo-registry-package", name = "Cargo registry package graph", use_when = "Acquire a checksum-pinned crate as an explicit compiler input.")],
    impl = _cargo_source_impl,
)

def _cargo_graph_definitions_impl(ctx):
    return {}

cargo_graph_definitions = target_kind(
    docs = "Cargo graph definition completion, without compiling declared packages.",
    providers = ["cargo_graph_definitions"],
    capabilities = [capability("build", [])],
    examples = [example("cargo-registry-package", name = "Cargo registry package graph", use_when = "Retain definition completion separately from crate compilation.")],
    impl = _cargo_graph_definitions_impl,
)

# A boundary only demands its crate. Releasing it at the crate's `.rmeta` lets a
# workspace crate start compiling there, as Cargo pipelines it; a consumer that
# needs the full output still waits on its own inputs.
cargo_compile_unit = target_kind(
    docs = "Manifest-ready selected Cargo compile unit, demanded independently of its consumer definition.",
    accepts_ready_dependencies = True,
    deps = [
        dep("deps", ["rust_crate", "rust_proc_macro"], "The exact selected compile unit."),
        dep("readiness_deps", ["cargo_compile_unit"], "Selected Cargo compile units reachable before this compile unit's definition settles.", waits = False),
    ],
    providers = ["cargo_compile_unit"],
    capabilities = [capability("build", [])],
    examples = [example("cargo-registry-package", name = "Cargo registry package graph", use_when = "Make a selected crate build-reachable before its consumer is ready.")],
    impl = _cargo_graph_definitions_impl,
)

def cargo_graph_definitions_complete(ctx):
    return {"targets": [{"name": ctx["args"]["definitions"], "kind": "cargo_graph_definitions"}]}

def _cargo_graph_registry(ctx, source):
    configuration = _cargo_config_document(ctx)
    sources = configuration.get("source") or {}
    name = "crates-io" if source in _CARGO_CRATES_IO_SOURCES else ""
    if not name:
        matches = [name for name, entry in sources.items() if entry.get("registry") and _cargo_registry_source(entry["registry"]) == source]
        if len(matches) > 1:
            fail("Cargo registry identity has multiple configured source entries")
        name = matches[0] if matches else ""
    seen = {}
    for _ in range(len(sources) + 1):
        entry = sources.get(name) or {}
        replacement = entry.get("replace-with")
        if not replacement:
            if "directory" in entry:
                return "directory+" + _cargo_manifest_path(ctx["label"]["package"], entry["directory"])
            unsupported = [selector for selector in ["directory", "local-registry", "git"] if selector in entry]
            if unsupported:
                fail("unsupported Cargo source replacement `" + name + "`: " + ", ".join(unsupported) + "; Cargo graph acquisition currently requires a sparse registry")
            location = entry.get("registry") or ("sparse+https://index.crates.io/" if source in _CARGO_CRATES_IO_SOURCES else source)
            if not location.startswith("sparse+"):
                return "git+" + location.removeprefix("registry+")
            return location.removeprefix("sparse+").rstrip("/") + "/"
        if replacement in seen or replacement not in sources:
            fail("Cargo source replacement is missing or cyclic: `" + replacement + "`")
        seen[replacement] = True
        name = replacement
    fail("Cargo source replacement did not converge")

def _cargo_graph_index_path(name):
    name = name.lower()
    if not name or any([character not in "abcdefghijklmnopqrstuvwxyz0123456789_-" for character in name.elems()]):
        fail("invalid Cargo registry package name `" + name + "`")
    if len(name) <= 2:
        return str(len(name)) + "/" + name
    if len(name) == 3:
        return "3/" + name[0] + "/" + name
    return name[:2] + "/" + name[2:4] + "/" + name

def _cargo_graph_round(args):
    original = args["ctx"]
    seen = args["seen"]
    packages = args["packages"] + _cargo_registry_candidates(args.get("registry_packages", []))
    available = {}
    for key in seen:
        source, name = json_decode(key)
        available[(None if source.startswith("git+") else name, source)] = True
    answer = _cargo_graph_solve(args, packages, metadata_available = available)
    if args.get("pinned") != None and (answer["status"] not in ["resolved", "needs_metadata"] or (answer["status"] == "resolved" and answer["selection"]["backtracked"])):
        return _cargo_graph_widen(args)
    if answer["status"] not in ["resolved", "needs_metadata"]:
        fail(answer["diagnostic"]["message"])
    if answer["status"] == "resolved":
        return _cargo_graph_acquire(dict(args, packages = packages, registry_packages = []), answer)
    request = answer["request"]
    source = request["source"]
    if source.startswith("git+"):
        key = _json_encode([source, "git"])
        requests = {key: dict(request, git = True, key = key)}
    else:
        requests = {}
        for name in [""] + [item["name"] for item in answer["requests"]]:
            key = _json_encode([source, name])
            if key not in seen:
                requests[key] = {"source": source, "name": name}

        # A lockfile names the packages a selection reaches, so their indexes
        # are observed together instead of one dependency level per round.
        ahead = {}
        for key in args.get("pinned") or {}:
            if key not in seen and key not in requests:
                pinned_source, pinned_name = json_decode(key)
                if pinned_source == source:
                    ahead[key] = {"source": source, "name": pinned_name}
        if len(seen) + len(requests) + len(ahead) <= 512:
            requests.update(ahead)
    if len(seen) + len(requests) > 512:
        fail("Cargo registry discovery exceeds 512 metadata observations")
    for key in sorted(requests):
        request = requests[key]
        repository = request["source"] if request.get("git", False) else _cargo_graph_registry(original, request["source"])
        if repository.startswith("directory+"):
            return _cargo_directory_round(args, answer["request"], repository.removeprefix("directory+"))
        if repository.startswith("git+"):
            return _cargo_git_round(args, dict(request, key = key), repository)
    targets = []
    read = {}
    pending = []
    cache_root = original.get("_cargo_cache_root")
    cache_pins = {}
    if cache_root and args.get("pinned") != None:
        for package in args["locked"]:
            if package["source"] in _CARGO_CRATES_IO_SOURCES and package["checksum"]:
                cache_pins.setdefault(package["name"], {})[package["version"]] = package["checksum"]
    for key in sorted(requests):
        request = requests[key]
        name = _cargo_graph_name(original, ["index", request["source"], request["name"]])
        base = _cargo_graph_registry(original, request["source"])
        path = _cargo_graph_index_path(request["name"]) if request["name"] else "config.json"
        attrs = {"url": base + path, "refresh": _rust_attr(original, "metadata_refresh", "retained-v1")}
        pins = cache_pins.get(request["name"])
        cached = base == _CARGO_SPARSE_CRATES_IO and request["source"] in _CARGO_CRATES_IO_SOURCES and bool(pins)
        targets.append({"name": name, "kind": "cargo_registry_metadata", "attrs": dict(attrs, cache_root = cache_root, cache_pins = pins) if cached else attrs})
        read["./" + name] = ["body", "response.json", "cached-index"] if cached else ["body", "response.json"]
        pending.append(dict(request, producer = name, uncached = attrs) if cached else dict(request, producer = name))
        seen[key] = True
    next_args = dict(args, pending = pending, round = args["round"] + 1)
    deferred = []
    if args["round"] == 0 and args.get("pinned") != None and args.get("publication") == None:
        next_args["source_sets"] = {consumer["name"]: {"build": _cargo_graph_name(original, ["sources", consumer["name"], "build"]), "test": _cargo_graph_name(original, ["sources", consumer["name"]])} for consumer in args["consumers"]}
        deferred.append(_cargo_locked_sources_request(next_args, read))
    deferred.append(defer_graph(key = _cargo_graph_name(original, ["metadata", args["round"]]), after = sorted(read), read = read, implementation = "cargo_graph_metadata", promises = args["promises"], build_deps = _cargo_graph_committed(next_args), args = next_args))
    return {"targets": targets, "deferred": deferred}

# Each promised target of a workspace package demands the locked sources of
# its scope, so those sources are acquired while selection is still being
# solved: libraries and binaries the sources `cargo build` reaches, tests and
# examples every source the package reaches. Every continuation and final
# definition keeps the edge.
def _cargo_graph_committed(args):
    sets = args.get("source_sets")
    if sets == None:
        return {}
    return {name: ["./" + sets[consumer["name"]]["test" if name in consumer["tests"] else "build"]] for consumer in args["consumers"] for name in consumer["promises"]}

def _cargo_graph_source_target(ctx, registry, package):
    url = registry["dl"]
    if "{" not in url:
        url = url.rstrip("/") + "/{crate}/{version}/download"
    prefix = _cargo_graph_index_path(package["name"]).rsplit("/", 1)[0]
    for field, value in [("crate", package["name"]), ("version", package["version"]), ("sha256-checksum", package["checksum"]), ("prefix", prefix), ("lowerprefix", prefix.lower())]:
        url = url.replace("{" + field + "}", value)
    if "{" in url or "}" in url:
        fail("unsupported Cargo registry download placeholder")
    attrs = {"url": url, "checksum": package["checksum"]}
    if ctx.get("_cargo_materialize_sources") or (ctx.get("attr") or {}).get("build_script_sources"):
        attrs["_materialize_before_dependent_analysis"] = True
    cache_root = ctx.get("_cargo_cache_root")
    if cache_root and package["source"] in _CARGO_CRATES_IO_SOURCES and url.startswith("https://static.crates.io/"):
        root_url = "file://" + cache_root.replace("%", "%25").replace("#", "%23").replace("?", "%3F").replace("\\", "%5C")
        archive = package["name"] + "-" + package["version"] + ".crate"
        attrs["cache_urls"] = [root_url + "/cache/" + directory + "/" + archive for directory in _CARGO_SPARSE_CACHE_DIRS]
    return {"name": _cargo_graph_name(ctx, ["source", list(_cargo_solver_identity(package)), package["checksum"]]), "kind": "cargo_source", "attrs": attrs}

def cargo_graph_metadata(ctx):
    args = ctx["args"]
    pinned = args.get("pinned")
    for request in args["pending"]:
        text = _cargo_registry_body(ctx, request["producer"])
        if text == None:
            if not request["name"]:
                fail("Cargo registry configuration was not found")
            continue
        if request["name"]:
            versions = pinned.get(_json_encode([request["source"], request["name"]])) if pinned != None else None
            args["registry_packages"].extend(_cargo_registry_packages(text, request["source"], request["name"], max_work = 2000000, compact = True, versions = versions))
        else:
            args["registries"][request["source"]] = json_decode(text)
    args["observed"] = args.get("observed", []) + args["pending"]
    return _cargo_graph_round(args)

def _cargo_graph_solve(args, packages, metadata_available = None):
    # Registry observation already validates requirements, even for versions never tried by the solver.
    return _cargo_resolve_manifest_graph(packages, args["roots"], locked = args["locked"], resolver = args["resolver"], host = args["host"], target = args["target"], dev_units = True, incompatible_rust_versions = args["rust_policy"], rustc_version = args["rustc_version"], max_work = 4000000, metadata_available = metadata_available, validated_registry = True)

# Re-activates compile contexts over an already-settled version selection once
# archive manifests reveal `proc_macro` targets, without repeating version selection.
def _cargo_graph_contexts(args, packages, include_dev = True):
    selection = args.get("selection")
    if selection == None:
        return _cargo_graph_solve(args, packages)
    budget = [4000000]
    prepared = _cargo_selection_packages(packages, budget)
    if prepared == None:
        fail("Cargo manifest adaptation exhausted its work budget")
    sliced = bool(args.get("sliced", False))
    build_units = _cargo_compile_contexts(prepared, selection, args["roots"], args["resolver"], args["host"], args["target"], False, budget, sliced = sliced)
    if build_units == None:
        fail("Cargo context activation exhausted its work budget")
    if include_dev:
        units = _cargo_compile_contexts(prepared, selection, args["roots"], args["resolver"], args["host"], args["target"], True, budget, sliced = sliced)
        if units == None:
            fail("Cargo context activation exhausted its work budget")
    else:
        units = build_units
    return {"status": "resolved", "packages": prepared, "selection": selection, "units": units, "build_units": build_units}

# While a lockfile pins a registry package, only the pinned versions of its
# index are read. A selection that takes the first candidate of every request
# is the one the complete index gives, because pinned versions are tried
# first. Any other outcome reads every observed index again in full, so a
# stale lockfile resolves as it does without the shortcut.
def _cargo_graph_pinned(locked):
    pinned = {}
    for package in locked:
        source = package.get("source") or ""
        if source.startswith(("registry+", "sparse+")):
            pinned.setdefault(_json_encode([source, package["name"]]), []).append(package["version"])
    return pinned if pinned else None

def _cargo_graph_widen(args):
    observed = args.get("observed", [])
    targets = []
    pending = []
    for request in observed:
        if "uncached" in request:
            # A local observation contains only locked versions, never the full candidate set.
            name = _cargo_graph_name(args["ctx"], ["index-full", request["source"], request["name"]])
            targets.append({"name": name, "kind": "cargo_registry_metadata", "attrs": request["uncached"]})
            pending.append(dict(request, producer = name))
        else:
            pending.append(request)
    next_args = dict(args, pinned = None, registry_packages = [], observed = [], pending = pending, round = args["round"] + 1)
    if not observed:
        return _cargo_graph_round(next_args)
    read = {"./" + request["producer"]: ["body", "response.json"] for request in pending}
    return {"targets": targets, "deferred": [defer_graph(key = _cargo_graph_name(args["ctx"], ["metadata", args["round"]]), after = sorted(read), read = read, implementation = "cargo_graph_metadata", promises = args["promises"], build_deps = _cargo_graph_committed(args), args = next_args)]}

# `cargo build` resolves a package's libraries and binaries without its
# development dependencies, so its definitions read only the archives of
# packages reached through normal and build edges. Tests and examples read
# every archive their package reaches. Edges are the selected version graph's,
# which keep every platform and optional dependency, so a scope's closure never
# misses a package that decides its definitions. Only packages a scope reaches
# from `members` take part in its feature resolution, so only they are parents.
def _cargo_graph_scope_edges(selection, prepared, members, budget):
    edges = {"test": {}, "build": {}}
    for package in selection:
        identity = _cargo_solver_identity(package)
        dependencies = prepared[identity]["dependencies"]
        edges["test"][identity] = [tuple(edge["package"]) for edge in package["dependency_edges"]]
        edges["build"][identity] = [tuple(edge["package"]) for edge in package["dependency_edges"] if dependencies[edge["slot"]].get("cargo_kind") != "dev"]
    parents = {}
    for scope, scoped in edges.items():
        reached = _graph_closure(members, scoped, budget)
        parents[scope] = {}
        for parent, children in scoped.items():
            if parent in reached:
                for child in children:
                    parents[scope].setdefault(child, []).append(parent)
    return edges, parents

# A consumer's library and binary promises lower in the build scope with the
# `-host` variants `cargo build` compiles. Its tests, examples, `-dev`
# variants and any `-host` variant only tests compile lower in the test scope.
def _cargo_graph_scoped_promises(consumer, package, host_units, variants, split_host, dev_variants):
    identity = tuple(consumer["identity"])
    examples = _cargo_example_names([package])
    plain = {name: kind for name, kind in consumer["promises"].items() if kind != "rust_test" and name not in examples}
    hosts = {}
    library = _cargo_workspace_name(package["name"])
    for scope in ["build", "test"]:
        hosts[scope] = {}
        if (identity, "host") in host_units[scope] and (split_host or identity in variants[scope]) and not package.get("proc_macro", False):
            for name, kind in plain.items():
                if kind == "rust_library":
                    hosts[scope][library + "-host" + name.removeprefix(library)] = "rust_library"
    build = dict(plain)
    build.update(hosts["build"])
    test = {name: kind for name, kind in consumer["promises"].items() if name not in plain}
    if consumer["name"] and identity in dev_variants:
        for name, kind in list(plain.items()) + list(hosts["test"].items()):
            test[name + "-dev"] = kind
    else:
        for name, kind in hosts["test"].items():
            if name not in build:
                test[name] = kind
    return {"build": build, "test": test}

def _cargo_graph_consumer_lowering(args, answer):
    selection = answer["selection"]["packages"]
    selection_by_id = {_cargo_solver_identity(package): package for package in selection}
    packages_by_id = {_cargo_solver_identity(package): package for package in args["packages"]}
    acquisitions_by_id = {tuple(item["identity"]): item for item in args["acquisitions"]}
    prepared = {_cargo_solver_identity(package): package for package in answer["packages"]}
    budget = [4000000]
    edges, parents = _cargo_graph_scope_edges(selection, prepared, [tuple(consumer["identity"]) for consumer in args["consumers"]], budget)
    consumers = []
    selected_units = {(tuple(unit["package"]), unit["context"]): unit for unit in answer["units"]}
    built_units = {(tuple(unit["package"]), unit["context"]): unit for unit in answer["build_units"]}
    host_units = {"test": selected_units, "build": built_units}
    variants = {"test": _cargo_host_variants(selected_units, budget), "build": _cargo_host_variants(built_units, budget)}
    dev_variants = _cargo_dev_variants(answer["packages"], answer["build_units"], answer["units"])
    committed = _cargo_graph_committed(args)
    active_ids = {tuple(unit["package"]): True for unit in answer["units"]}
    active_external = [packages_by_id[identity] for identity in sorted(active_ids) if identity in packages_by_id and not packages_by_id[identity].get("workspace_member", False)]
    duplicate_counts = {key: count for key, count in _cargo_duplicate_counts(active_external, {}).items() if count > 1}
    for consumer in args["consumers"]:
        identity = tuple(consumer["identity"])
        package = packages_by_id[identity]
        scoped = _cargo_graph_scoped_promises(consumer, package, host_units, variants, args["split_host"], dev_variants)
        for scope in ["build", "test"]:
            if scoped[scope]:
                consumers.append(dict(consumer, promises = scoped[scope], scope = scope))
    boundaries = {}
    for unit in answer["build_units"]:
        identity = tuple(unit["package"])
        if identity[2].startswith("path+"):
            continue
        context = unit["context"]
        ready = _cargo_graph_name(args["ctx"], ["compile", list(identity)] + ([context] if context != "target" else []))
        boundaries[(identity, context, "build")] = "./" + ready
        consumers.append({"identity": list(identity), "name": "", "promises": {ready: "cargo_compile_unit"}, "ready": ready, "unit_context": context, "scope": "build"})
    scoped_units = {"test": selected_units, "build": built_units}
    all_sources = _rust_attr(args["ctx"], "build_script_sources", {})
    parts = []
    completed = []

    def unit_demands(identity, context, scope, allow_build, allow_dev, self_ready = None):
        unit = scoped_units[scope].get((identity, context))
        if unit == None:
            return []
        refs = []
        for edge in unit.get("dependencies", []):
            dependency = prepared[identity]["dependencies"][edge["slot"]]
            kind = dependency.get("cargo_kind")
            if kind == "build" and not allow_build:
                continue
            if kind == "dev" and not allow_dev:
                continue
            child = tuple(edge["package"])
            boundary = boundaries.get((child, edge["context"], scope))
            if boundary == None and scope == "test" and child not in dev_variants:
                boundary = boundaries.get((child, edge["context"], "build"))
            if boundary != None and boundary != self_ready:
                refs.append(boundary)
        return sorted(_unique(refs))

    for consumer in consumers:
        scope = consumer["scope"]
        identity = tuple(consumer["identity"])
        descendants = _graph_closure([identity], edges[scope], budget)
        # Incoming contexts and shared features depend on every ancestor of the emitted closure.
        required = _graph_closure(descendants, parents[scope], budget)
        if all_sources:
            acquisitions = args["acquisitions"]
        else:
            acquisitions = [acquisitions_by_id[req] for req in sorted(required) if req in acquisitions_by_id]
        read = {"./" + item["producer"]: ["Cargo.toml"] + ([".cargo-checksum.json"] if prepared[tuple(item["identity"])].get("_graph_directory") else []) for item in acquisitions}
        source = identity[2]
        if source.startswith("path+"):
            source = "path+" + _cargo_workspace_relative_root(args["ctx"], source.removeprefix("path+"))
        unit_context = consumer.get("unit_context", "target")
        gate_extra = [scope] if consumer["name"] and scope == "build" else ([unit_context] if unit_context != "target" else [])
        gate = _cargo_graph_name(args["ctx"], ["lower", [identity[0], identity[1], source]] + gate_extra)
        completed.append(gate)
        promises = dict(consumer["promises"])
        promises[gate] = "cargo_graph_definitions"
        demands_by_name = {}
        build_deps = {}
        if "ready" in consumer:
            refs = unit_demands(identity, unit_context, scope, True, False, "./" + consumer["ready"])
            if refs:
                demands_by_name[consumer["ready"]] = refs
                build_deps[consumer["ready"]] = refs
        else:
            has_build_script = _cargo_build_script_target(prepared[identity]) != None
            is_proc_macro = prepared[identity].get("proc_macro", False)
            target_demands = unit_demands(identity, "host" if is_proc_macro else "target", scope, has_build_script, scope == "test")
            host_demands = unit_demands(identity, "host", scope, has_build_script, False)
            for name in consumer["promises"]:
                is_host = name.endswith("-host") or name.endswith("-host-dev")
                refs = host_demands if is_host else target_demands
                if refs:
                    demands_by_name[name] = refs
                all_refs = refs + committed.get(name, [])
                if all_refs:
                    build_deps[name] = all_refs
        parts.append({"read": read, "promises": promises, "build_deps": build_deps, "record": {"emit": [list(identity) for identity in sorted(descendants)], "consumer": consumer["name"], "scope": scope, "gate": gate, "ready": consumer.get("ready"), "unit_identity": consumer["identity"], "unit_context": unit_context, "demands": demands_by_name, "acquisitions": acquisitions, "required": required, "promises": consumer["promises"]}})
    # Each part waits only on the archives its own slice reads. Parts that wait
    # on the same archives share one lowering, which solves the graph once and
    # emits each of their slices.
    def name(records):
        gates = sorted([record["gate"] for record in records])
        return gates[0] if len(gates) == 1 else _cargo_graph_name(args["ctx"], ["lower", gates])

    # A build settles the definitions of its libraries and binaries, and of
    # every test part that reads only archives those already read, without
    # downloading what only tests need. Tests settle the rest, and only a fully
    # settled graph replays for read-only queries.
    built = {producer: True for part in parts if part["record"]["scope"] == "build" for producer in part["read"]}
    settled = [part["record"]["gate"] for part in parts if part["record"]["scope"] == "build" or all([producer in built for producer in part["read"]])]
    build_definitions = args["definitions"] if len(settled) == len(parts) else _cargo_graph_name(args["ctx"], ["definitions", "build"])

    raw_files = args["ctx"].get("files") or {}
    manifest_text = raw_files.get(_rust_attr(args["ctx"], "manifest", "Cargo.toml"))
    manifest_profile = (toml_decode(manifest_text).get("profile") or {}) if manifest_text != None else {}
    config_files = {path: raw_files[path] for path in _CARGO_CONFIG_PATHS if path in raw_files}
    lowering_ctx = {key: value for key, value in args["ctx"].items() if key not in ("files", "_cargo_cache_root")}
    lowering_ctx["files"] = config_files
    lowering_ctx["_cargo_manifest_profile"] = manifest_profile
    local = args.get("local")
    lowering_local = {
        "root": local["root"],
        "manifest_inputs": local["manifest_inputs"],
        "default_members": local["default_members"],
    } if local != None else None
    external_local = {
        "root": local["root"],
        "manifest_inputs": [],
        "default_members": [],
    } if local != None else None

    def lowering_args(records):
        needs_test = any([record["scope"] != "build" for record in records])
        acquisitions = {item["producer"]: item for record in records for item in record["acquisitions"]}
        group_committed = {target_name: committed[target_name] for record in records for target_name in record["promises"] if target_name in committed}
        if all_sources:
            group_packages = args["packages"]
            group_selection = answer["selection"]
            group_roots = args.get("roots") or []
            group_duplicate_counts = duplicate_counts
            group_dev_variants = [list(identity) for identity in sorted(dev_variants)] if needs_test else []
            slice_local = lowering_local
        else:
            group_required = {}
            for record in records:
                for req in record["required"]:
                    group_required[req] = True
            sorted_required = sorted(group_required)
            group_packages = [packages_by_id[req] for req in sorted_required if req in packages_by_id]
            group_selection = {"packages": [selection_by_id[req] for req in sorted_required if req in selection_by_id]}
            root_keys = {(req[0], req[2]): True for req in sorted_required}
            group_roots = [root for root in (args.get("roots") or []) if (root["name"], root["source"]) in root_keys]
            group_names = {pkg["name"]: True for pkg in group_packages}
            group_duplicate_counts = {crate_name: duplicate_counts[crate_name] for crate_name in sorted(group_names) if crate_name in duplicate_counts}
            group_dev_variants = [list(identity) for identity in sorted(dev_variants) if identity in group_required] if needs_test else []
            has_members = any([pkg.get("workspace_member", False) for pkg in group_packages])
            slice_local = lowering_local if has_members else external_local
        return {
            "ctx": lowering_ctx,
            "local": slice_local,
            "packages": group_packages,
            "selection": group_selection,
            "roots": group_roots,
            "resolver": args.get("resolver"),
            "host": args.get("host"),
            "target": args.get("target"),
            "split_host": args["split_host"],
            "definitions": args["definitions"],
            "build_definitions": build_definitions,
            "duplicate_counts": group_duplicate_counts,
            "sliced": not all_sources,
            "committed": group_committed,
            "dev_variants": group_dev_variants,
            "acquisitions": [acquisitions[producer] for producer in sorted(acquisitions)],
            "lowerings": [{field: value for field, value in record.items() if field not in ("acquisitions", "required", "promises")} for record in records],
        }

    deferred = _defer_graph_parts(parts, "cargo_graph_lower", name, lowering_args)
    joins = {args["definitions"]: completed}
    if build_definitions != args["definitions"]:
        joins[build_definitions] = settled
    for join, gates in sorted(joins.items()):
        deferred.append(defer_graph(key = join, after = sorted(["./" + gate for gate in gates]), implementation = "cargo_graph_definitions_complete", promises = {join: "cargo_graph_definitions"}, args = {"definitions": join}))
    return deferred

def _cargo_graph_acquire(args, answer):
    if args.get("publication") != None:
        return _cargo_graph_lock_output(args, answer)
    selected = {_cargo_solver_identity(package): True for package in answer["selection"]["packages"]}
    packages = [_cargo_registry_unpack(package) for package in args["packages"] if _cargo_solver_identity(package) in selected]
    targets = []
    acquisitions = []
    units = {tuple(unit["package"]): True for unit in answer["units"]}
    locked = {_cargo_solver_identity(package): package for package in args["locked"]}
    for package in packages:
        if package.get("workspace_member", False) or package["source"].startswith("path+"):
            continue
        if package["source"].startswith("git+"):
            continue
        pin = locked.get(_cargo_solver_identity(package))
        if pin != None and pin.get("checksum") != None and pin["checksum"] != package["checksum"]:
            fail("Cargo registry checksum disagrees with Cargo.lock for `" + package["name"] + "@" + package["version"] + "`")
        if _cargo_solver_identity(package) not in units:
            continue
        name = _cargo_graph_name(args["ctx"], ["source", list(_cargo_solver_identity(package)), package["checksum"]])
        if package.get("_graph_directory"):
            targets.append({"name": name, "kind": "cargo_source", "attrs": {"url": "", "directory": package["_graph_directory"], "checksum": package["checksum"]}})
            acquisitions.append({"producer": name, "identity": list(_cargo_solver_identity(package))})
            continue
        targets.append(_cargo_graph_source_target(args["ctx"], args["registries"][package["source"]], package))
        acquisitions.append({"producer": name, "identity": list(_cargo_solver_identity(package))})
    args = dict(args, packages = packages, selection = answer["selection"], acquisitions = acquisitions, pinned = None, observed = [], pending = [])
    return {"targets": targets, "deferred": _cargo_graph_consumer_lowering(args, answer)}

def cargo_graph_lower(ctx):
    args = ctx["args"]
    acquired = {}
    for acquisition in args["acquisitions"]:
        acquired[tuple(acquisition["identity"])] = (_cargo_graph_input(ctx, acquisition["producer"]), acquisition["producer"])
    packages = []
    producers = {_cargo_solver_identity(package): package["_graph_producer"] for package in args["packages"] if package.get("_graph_producer")}
    for package in args["packages"]:
        source = acquired.get(_cargo_solver_identity(package))
        if source != None:
            output, producer = source
            if package.get("_graph_directory"):
                _cargo_directory_validate(output, package)
            document = toml_decode(output["files"]["Cargo.toml"])
            root = _workspace_absolute(output["output"])
            registries = {name: value["index"] for name, value in (_cargo_config_document(args["ctx"]).get("registries") or {}).items() if value.get("index")}
            readmes = [name for name in _CARGO_DEFAULT_READMES if name in output["entries"] and host_file_exists(root + "/" + name)]
            manifest = _cargo_manifest_package(document, root, registries = registries, files = readmes)
            if manifest["name"] != package["name"] or manifest["version"] != package["version"]:
                fail("Cargo archive manifest disagrees with its selected registry identity")
            targets = _cargo_manifest_targets(manifest, document, output["entries"])
            package = dict(manifest, source = package["source"], dependencies = package["dependencies"], features = package["features"], checksum = package["checksum"], targets = targets, proc_macro = any(["proc-macro" in target["kind"] for target in targets]), _graph_source_root = output["output"])
            producers[_cargo_solver_identity(package)] = producer
        packages.append(package)
    lowerings = args.get("lowerings")
    if lowerings == None and args.get("emit") != None:
        lowerings = [{field: args.get(field) for field in ["emit", "consumer", "gate", "ready", "unit_identity", "demands"]}]
    needs_test = lowerings == None or any([lowering.get("scope") != "build" for lowering in lowerings])
    answer = _cargo_graph_contexts(args, packages, include_dev = needs_test)
    active = {tuple(unit["package"]): True for unit in answer["units"]}
    packages = [package for package in packages if _cargo_solver_identity(package) in active]
    ids = {_cargo_solver_identity(package): _json_encode(list(_cargo_solver_identity(package))) for package in packages}
    units = {(tuple(unit["package"]), unit["context"]): unit for unit in answer["units"]}
    built = {(tuple(unit["package"]), unit["context"]): unit for unit in answer["build_units"]}
    members = [ids[_cargo_solver_identity(package)] for package in packages if package.get("workspace_member", False)]
    explicit_duplicates = args.get("duplicate_counts")

    # A scope names host variants from its own units: `cargo build` compiles a
    # package twice only when its build units differ by context, whatever
    # tests add, so build definitions never wait on test-only archives.
    def scoped_metadata(scoped_units):
        variants = _cargo_host_variants(scoped_units, [4000000])
        metadata = {"packages": [dict(package, id = ids[_cargo_solver_identity(package)], source = None if package["source"].startswith("path+") else package["source"], _graph_host_source_root = _cargo_package_root(package) if package["source"].startswith("path+") else "", _graph_share_host = not args["split_host"] and _cargo_solver_identity(package) not in variants, _graph_member_host = (args["split_host"] or _cargo_solver_identity(package) in variants) and (_cargo_solver_identity(package), "host") in scoped_units and not package.get("proc_macro", False)) for package in packages], "_struo_workspace_inputs": args["local"]["manifest_inputs"], "workspace_root": args["local"]["root"], "workspace_members": members, "workspace_default_members": [ids[_cargo_solver_identity(package)] for package in packages if package.get("workspace_member", False) and _parent_dir(package["manifest_path"]) in args["local"]["default_members"]], "resolve": {"nodes": _cargo_local_nodes(answer["packages"], scoped_units, ids, "target")}}
        if explicit_duplicates != None:
            metadata["_struo_duplicate_counts"] = explicit_duplicates
        return metadata, dict(metadata, resolve = {"nodes": _cargo_local_nodes(answer["packages"], scoped_units, ids, "host")}), args["split_host"] or bool(variants)

    build_metadata, build_host_metadata, build_split_host = scoped_metadata(built)
    if needs_test:
        metadata, host_metadata, split_host = scoped_metadata(units)
    else:
        metadata, host_metadata, split_host = build_metadata, build_host_metadata, build_split_host
    duplicate_counts = explicit_duplicates if explicit_duplicates != None else _cargo_duplicate_counts(metadata["packages"], {member: True for member in members})
    # Every lowering names the same `-dev` variants as the plan that promised
    # them. Re-solving here sees only the archives this lowering acquired, such
    # as which registry packages are procedural macros, so it can disagree.
    dev_variants = _cargo_dev_variant_keys(metadata["packages"], {ids[tuple(identity)]: True for identity in args["dev_variants"] if tuple(identity) in ids}, _rust_target(args["ctx"]), duplicate_counts) if needs_test else {}
    original = args["ctx"]
    emit_package_ids = None
    if lowerings != None:
        emit_package_ids = {}
        for lowering in lowerings:
            emitted_ids = {ids[tuple(identity)]: True for identity in lowering["emit"] if tuple(identity) in ids}
            lowering["_emitted_ids"] = emitted_ids
            for package in metadata["packages"]:
                if (package["id"] in emitted_ids and package["id"] not in members) or (package["id"] in members and package["name"] == lowering["consumer"]):
                    emit_package_ids[package["id"]] = True
    def emit(metadata, host_metadata, split_host, emit_package_ids):
        resolution = _cargo_metadata_resolution(dict(original, attrs = dict(original["attrs"], split_host_variants = split_host)), metadata, host_metadata, emit_package_ids = emit_package_ids)
        return _cargo_workspace_emit(original, dict(resolution, metadata = metadata, host_metadata = host_metadata, split_host = split_host, emit_package_ids = emit_package_ids))["targets"]

    build_ids = {ids[identity]: True for identity, _ in built if identity in ids}

    # Libraries, binaries and the packages they reach take their definitions
    # from the graph `cargo build` selects, in every lowering, so a lowering
    # that also emits tests defines them exactly as a build-only one does.
    # Tests, examples and `-dev` variants come from the graph `cargo test`
    # selects.
    examples = _cargo_example_names(metadata["packages"])
    targets = [target for target in emit(build_metadata, build_host_metadata, build_split_host, {package_id: True for package_id in (build_ids if emit_package_ids == None else emit_package_ids) if package_id in build_ids}) if target["kind"] != "rust_test" and target["name"] not in examples]
    build_names = {target["name"]: True for target in targets}
    if needs_test:
        targets.extend([target for target in _cargo_dev_variant_targets([], emit(metadata, host_metadata, split_host, emit_package_ids), dev_variants, examples) if target["name"] not in build_names])
    # Cargo requires a build script of every package that declares `links`.
    linked = {(_cargo_workspace_name(package["name"]) if package["id"] in members else _cargo_target_name(package, duplicate_counts, _rust_target(original))): True for package in metadata["packages"] if package.get("links")}
    by_name = {_cargo_target_name(package, duplicate_counts, _rust_target(original)): producers.get(_cargo_solver_identity(package)) for package in metadata["packages"] if package.get("source") != None}
    for target in targets:
        producer = by_name.get(target["name"].removesuffix("-dev").removesuffix("-host"))
        if producer:
            target.setdefault("dependencies", {})["source_deps"] = ["./" + producer]
    if lowerings == None:
        return {"targets": _cargo_split_build_scripts(targets, linked)}
    committed = args["committed"] if "committed" in args else _cargo_graph_committed(args)
    package_names = {package["id"]: _cargo_target_name(package, duplicate_counts, _rust_target(original)) for package in metadata["packages"]}
    by_consumer = {}
    for lowering in lowerings:
        by_consumer.setdefault(lowering["consumer"], []).append(lowering)
    selected = {}
    for lowering in lowerings:
        for package_id in lowering["_emitted_ids"]:
            if package_id not in members:
                selected[package_names[package_id]] = True
    emitted = []
    emitted_names = {}
    for target in targets:
        package = target["attrs"].get("cargo_package")
        scope = "build" if target["name"] in build_names else "test"
        # A lowering emits a workspace package's targets only in the scopes it
        # was asked for; records from before scopes existed own both.
        owners = [lowering for lowering in by_consumer.get(package) or [] if lowering.get("scope", scope) == scope] if package != None else None
        if not owners and (package != None or target["name"].removesuffix("-dev").removesuffix("-host") not in selected):
            continue
        if owners:
            target.setdefault("dependencies", {})["resolution_deps"] = ["./" + (args.get("build_definitions", args["definitions"]) if scope == "build" else args["definitions"])]
            if target["name"] in committed:
                target["dependencies"]["acquisition_deps"] = committed[target["name"]]
            for lowering in owners:
                if target["name"] in lowering["demands"]:
                    target["dependencies"]["readiness_deps"] = lowering["demands"][target["name"]]
        emitted.append(target)
        emitted_names[target["name"]] = True
    targets = emitted
    for lowering in lowerings:
        targets.append({"name": lowering["gate"], "kind": "cargo_graph_definitions"})
        if lowering.get("ready") != None:
            unit_id = tuple(lowering["unit_identity"])
            unit_context = lowering.get("unit_context", "target")
            scoped = built if lowering.get("scope", "build") == "build" else units
            base = package_names[ids[unit_id]]
            host_only = (unit_id, "target") not in scoped and (unit_id, "host") in scoped
            name = (base + "-host") if (unit_context == "host" or host_only) and (base + "-host") in emitted_names else base
            if name not in emitted_names:
                fail("Cargo manifest-ready boundary has no selected compile unit")
            unit_target = {"name": lowering["ready"], "kind": "cargo_compile_unit", "deps": ["./" + name]}
            if lowering["ready"] in lowering["demands"]:
                unit_target["dependencies"] = {"readiness_deps": lowering["demands"][lowering["ready"]]}
            targets.append(unit_target)
    return {"targets": _cargo_split_build_scripts(targets, linked)}

def _cargo_graph_resolver(ctx, publish = False):
    if not _rust_attr(ctx, "metadata_refresh", "retained-v1").strip():
        _diagnostic_fail("cargo.metadata_refresh", "metadata_refresh", "Cargo metadata_refresh must not be blank", "Set a nonblank observation identity, such as retained-v1 or refresh-v2.")
    if _rust_attr(ctx, "metadata_file", "") or _rust_attr(ctx, "vendor_dir", ""):
        return None
    local = _cargo_local_packages(ctx, _package_relative(ctx, _rust_attr(ctx, "manifest", "Cargo.toml")), external = True)
    # Builds apply `[patch]`; lockfile proposals cannot record it yet.
    if local == None or (publish and local["document"].get("patch")):
        fail("Cargo graph patch/replace resolution is not implemented; native resolution will not be invoked")
    packages = local["packages"]
    if not publish and not any([dependency.get("source") and not dependency["source"].startswith("path+") for package in packages for dependency in package["dependencies"] if dependency.get("kind") != "dev" or package["workspace_member"]]):
        return None
    roots = _cargo_local_roots(ctx, local)
    ids = {_cargo_solver_identity(package): _json_encode(list(_cargo_solver_identity(package))) for package in packages}
    prepared = _cargo_selection_packages(packages, [1000000])
    nodes = [{"id": ids[_cargo_solver_identity(package)], "deps": [], "features": _cargo_feature_closure(package, roots[index]["features"], default_features = roots[index]["default_features"])["features"]} for index, package in enumerate([package for package in prepared if package.get("workspace_member", False)])]
    metadata = {"packages": [dict(package, id = ids[_cargo_solver_identity(package)], source = None) for package in packages], "_struo_workspace_inputs": local["manifest_inputs"], "workspace_root": local["root"], "workspace_members": [ids[_cargo_solver_identity(package)] for package in packages if package["workspace_member"]], "resolve": {"nodes": nodes}}
    probe = host_which("rustc")
    sysroot = host_cached_command([probe, "--print", "sysroot"], inputs = []).strip()
    rustc = sysroot + "/bin/" + _host_exe("rustc")
    version = host_cached_command([rustc, "--version", "--verbose"], inputs = [])
    host_triple = _rust_host_triple_from_version(version)
    if not publish:
        ctx = dict(ctx, _cargo_rustc = [rustc, host_triple])
        ctx = dict(ctx, _cargo_shared_attrs = _cargo_shared_attrs(ctx))
    seed = {"targets": [{"name": ctx["label"]["name"] + "_proposal", "kind": "cargo_lock_output", "attrs": {}}], "roots": ["./" + ctx["label"]["name"] + "_proposal"], "attrs": {}} if publish else _cargo_workspace_emit(ctx, {"metadata": metadata, "specs": [], "split_host": False})
    host = _cargo_local_platform(rustc, host_triple)
    document = local["document"]
    resolver = (document.get("workspace") or {}).get("resolver", document.get("package", {}).get("resolver"))
    if resolver == None:
        root_package = [package for package in packages if _parent_dir(package["manifest_path"]) == local["root"]]
        edition = root_package[0]["edition"] if root_package else "2015"
        resolver = "3" if edition == "2024" else ("2" if edition == "2021" else "1")
    lock = (ctx.get("files") or {}).get(_rust_attr(ctx, "lockfile", "Cargo.lock"))
    args = {"ctx": ctx, "local": local, "packages": packages, "roots": roots, "resolver": resolver, "host": host, "target": host if not _rust_target(ctx) or _rust_target(ctx) == host_triple else _cargo_local_platform(rustc, _rust_target(ctx)), "split_host": _cargo_requires_host_variants(ctx, _rust_target(ctx), host_triple), "rustc_version": version.split(" ")[1], "rust_policy": (_cargo_config_document(ctx).get("resolver") or {}).get("incompatible-rust-versions"), "locked": _cargo_lock_packages(toml_decode(lock), retain_replacements = True) if lock != None else [], "seen": {}, "registries": {}, "round": 0, "promises": {target["name"]: target["kind"] for target in seed["targets"]}}
    args["registry_packages"] = []
    args["consumers"] = []
    for package in packages:
        if package["workspace_member"]:
            promises = {target["name"]: target["kind"] for target in seed["targets"] if target["attrs"].get("cargo_package") == package["name"]}
            examples = _cargo_example_names([package])
            args["consumers"].append({"identity": list(_cargo_solver_identity(package)), "name": package["name"], "promises": promises, "tests": sorted([name for name, kind in promises.items() if kind == "rust_test" or name in examples])})
    args["definitions"] = _cargo_graph_name(ctx, ["definitions"])
    if publish:
        policy = _rust_attr(ctx, "update", "retained")
        if policy not in ["retained", "all"]:
            fail("Cargo lock update must be `retained` or `all`")
        args["publication"] = _cargo_lock_snapshot(ctx, local, lock)
        args["publication_locked"] = args["locked"]
        if policy == "all":
            args["locked"] = []
    else:
        args["pinned"] = _cargo_graph_pinned(args["locked"])
        if args["pinned"] and _rust_attr(ctx, "metadata_refresh", "retained-v1") == "retained-v1":
            args["ctx"] = dict(ctx, _cargo_cache_root = _cargo_cache_root())
    result = _cargo_graph_round(args)
    result["roots"] = seed["roots"]
    result["attrs"] = seed["attrs"]
    return result
