# Loads and analyzes Bazel packages without the Bazel binary. Each BUILD and
# .bzl file is a supplied module keyed by its canonical label, such as
# `@@//pkg:BUILD` or `@@rules_x+//x:defs.bzl`; the Bazel build API from
# bazel_engine_api.star is the shared `api` module.

def _bazel_engine_limits(files):
    # Scale heap reservation with graph size while staying bounded within the
    # analysis resource pool so concurrent analyses run smoothly.
    total_bytes = 0
    for src in files.values():
        total_bytes += len(src)
    heap = 256 << 20
    if len(files) > 200 or total_bytes > (4 << 20):
        heap = 512 << 20
    if len(files) > 1000 or total_bytes > (16 << 20):
        heap = 1024 << 20
    return {"source_bytes": 64 << 20, "modules": 16384, "heap_bytes": heap, "ticks": 20000000000, "json_bytes": 256 << 20}

def _bazel_engine_split(module):
    rest = module[2:]
    index = rest.find("//")
    repo = rest[:index]
    rest = rest[index + 2:]
    colon = rest.find(":")
    return (repo, rest[:colon], rest[colon + 1:])

def _bazel_engine_load_target(literal, module, repos):
    repo, package, _ = _bazel_engine_split(module)
    text = literal
    if text.startswith("@@"):
        index = text.find("//")
        target_repo = text[2:index]
        text = text[index:]
    elif text.startswith("@"):
        index = text.find("//")
        if index < 0:
            fail("Invalid Bazel load label `" + literal + "` in " + module)
        apparent = text[1:index]
        rec = repos.get(repo, {})
        mapping = rec.get("mapping", {})
        if apparent in mapping:
            target_repo = mapping[apparent]
        elif rec.get("fallback") != None and apparent in repos.get(rec["fallback"], {}).get("mapping", {}):
            target_repo = repos[rec["fallback"]]["mapping"][apparent]
        else:
            fail("Bazel load `" + literal + "` in " + module + " names repository @" + apparent + ", which is not visible from " + ("the main repository" if repo == "" else "@@" + repo) + "; visible repositories: " + ", ".join(sorted(mapping.keys())[:12]))
        text = text[index:]
    else:
        target_repo = repo
    if text.startswith("//"):
        rest = text[2:]
        colon = rest.find(":")
        if colon < 0:
            fail("Bazel load label `" + literal + "` in " + module + " must name a file, such as `//" + rest + ":defs.bzl`")
        target_package = rest[:colon]
        name = rest[colon + 1:]
    elif text.startswith(":"):
        target_package = package
        name = text[1:]
    else:
        fail("Bazel load label `" + literal + "` in " + module + " must start with `//`, `@` or `:`")
    if not name.endswith(".bzl"):
        fail("Bazel load `" + literal + "` in " + module + " must name a .bzl file")
    return "@@" + target_repo + "//" + target_package + ":" + name

def _bazel_engine_aliases(files, repos, missing):
    aliases = {}
    for module, source in files.items():
        edges = {}
        for literal in starlark_loads(source, keyword_only_arguments = True, top_level_statements = True):
            target = _bazel_engine_load_target(literal, module, repos)
            if target not in files:
                missing[target] = True
            edges[literal] = target
        if edges:
            aliases[module] = edges
    return aliases

def _bazel_engine_evaluate(files, packages, repos, config, requests = None, workspace_name = "_main", repo_defaults = None, registered_toolchains = None, include_graph = False, scope_packages = None):
    """Evaluates BUILD files for `packages` and analyzes `requests`.

    `files` maps canonical module labels to BUILD and .bzl sources. `packages`
    maps `@@repo//pkg` to `{"files": [...], "subpackages": [...]}`, paths
    relative to the package. `repos` maps canonical repository names to
    `{"mapping": {apparent: canonical}}`. Without `requests`, every rule in
    the evaluated packages is analyzed. When loaded rules reference packages
    that were not supplied, the result is `{"missing_packages": [...]}`
    instead; when files load unsupplied .bzl files, it is
    `{"missing_modules": [...]}`. The caller supplies them and evaluates again.
    """
    builds = sorted([module for module in files if module.endswith(":BUILD") or module.endswith(":BUILD.bazel")])
    loads = "\n".join(["load(" + repr(module) + ", struo_loaded_" + str(index) + " = \"struo_loaded\")" for index, module in enumerate(builds)])
    if include_graph:
        root = loads + "\nstruo_missing = struo_engine.closure(struo_scope_packages)\nif struo_missing:\n    struo_result = {\"missing_packages\": struo_missing}\nelse:\n    struo_req = struo_requests if struo_requests != None else struo_engine.rules(struo_scope_packages)\n    struo_a = struo_engine.analyze(struo_req)\n    struo_result = dict(struo_a)\n    struo_result[\"graph\"] = struo_engine.graph()\n"
    else:
        root = loads + "\nstruo_missing = struo_engine.closure(struo_scope_packages)\nstruo_result = {\"missing_packages\": struo_missing} if struo_missing else struo_engine.analyze(struo_requests if struo_requests != None else struo_engine.rules(struo_scope_packages))\n"
    missing = {}
    aliases = _bazel_engine_aliases(files, repos, missing)
    if missing:
        return {"missing_modules": sorted(missing.keys())}
    engine = {
        "phase": "analysis",
        "repos": repos,
        "packages": packages,
        "config": config,
        "workspace_name": workspace_name,
        "repo_defaults": repo_defaults or {},
        "registered_toolchains": registered_toolchains or [],
    }
    result = evaluate_starlark(
        root,
        bindings = {"_struo_engine": engine, "struo_requests": requests, "struo_scope_packages": scope_packages},
        exports = ["struo_result"],
        modules = files,
        load_aliases = aliases,
        module_preamble = "struo_loaded = True\n",
        api = BAZEL_ENGINE_API,
        limits = _bazel_engine_limits(files),
        recording = True,
        keyword_only_arguments = True,
        top_level_statements = True,
    )
    return result["exports"]["struo_result"]
