def _go_version_key(version):
    if _go_state_canonical_version(version, "Go module version") != version:
        fail("Go module version must be canonical: " + version)
    return _go_state_semver_key(version, "Go module version")

def _go_version_greater(left, right):
    left_key = _go_version_key(left)
    return not right or left_key > _go_version_key(right)

def _go_prunes_graph(state):
    return _go_language_key(state.get("go", "1.16")) >= (1, 17, 0, "", 0)

def _go_resolution_key(path, version):
    return path + "@" + version

def _go_resolution_local(root, path, allow_outside = False):
    if path.startswith("/") or path.startswith("\\") or (len(path) > 1 and path[1] == ":"):
        fail("Local Go replacements must stay workspace-relative: " + path)
    clean = []
    for part in (root + "/" + path).split("/"):
        if part == "..":
            if not clean or clean[-1] == "..":
                if allow_outside:
                    clean.append("..")
                    continue
                fail("Local Go replacement escapes the workspace: " + path)
            clean.pop()
        elif part and part != ".":
            clean.append(part)
    return "/".join(clean) or "."

def _go_resolution_policies(roots, workspace, mains):
    policies = []
    seen = {}
    overrides = {entry["path"]: True for entry in (workspace or {}).get("replacements", [])}
    for state in roots + ([workspace] if workspace else []):
        policy = {}
        for entry in state.get("replacements", []):
            key = entry["path"] + "\x00" + entry["version"]
            source = {"path": entry["replacement_path"], "version": entry["replacement_version"], "local": ""}
            if not source["version"]:
                source["local"] = _go_resolution_local(state.get("root", ""), source["path"], allow_outside = True)
                source["path"] = source["local"]
            if key in policy and policy[key] != source:
                fail("Conflicting Go replacements for " + entry["path"])
            policy[key] = source
            if state == workspace:
                if not entry["version"] and entry["path"] in mains:
                    fail("Go workspace main module cannot have a wildcard workspace replacement: " + entry["path"])
            elif not overrides.get(entry["path"]):
                if key in seen and seen[key] != source:
                    fail("Conflicting Go workspace replacements for " + entry["path"])
                seen[key] = source
        policies.append(policy)
    return policies

def _go_resolution_source(path, version, policies, mains, workspace):
    if path in mains:
        return {"path": path, "version": "", "local": mains[path].get("root") or "."}
    exact = path + "\x00" + version
    wildcard = path + "\x00"
    override = (policies[-1].get(exact) or policies[-1].get(wildcard)) if workspace else None
    if override:
        return override
    selected = None
    for policy in policies:
        source = policy.get(exact) or policy.get(wildcard)
        if source:
            if selected and selected != source:
                fail("Conflicting Go workspace replacements for " + _go_resolution_key(path, version))
            selected = source
    return selected or {"path": path, "version": version, "local": ""}

def _go_resolution_enqueue(pending, admitted, item, limit):
    key = _go_resolution_key(item[0], item[1]) + "\x00" + item[2]
    if key not in admitted:
        if len(admitted) >= limit:
            fail("Go module graph exceeds the bounded metadata work limit")
        admitted[key] = True
        pending.append(item)

def _go_language_key(version):
    return _go_state_language_key(version)

def _go_resolve_versions(roots, summaries, workspace = None, limit = 10000):
    mains = {state["module"]: state for state in roots}
    if len(mains) != len(roots):
        fail("Duplicate Go workspace module paths")
    policies = _go_resolution_policies(roots, workspace, mains)
    language = (workspace or roots[0]).get("go", "1.16")
    excluded = {}
    for state in roots:
        for entry in state.get("excludes", []):
            excluded[_go_resolution_key(entry["path"], entry["version"])] = True
    selected = {path: "" for path in mains}
    edges = {}
    loaded = {}
    modes = {}
    admitted = {}
    pending = []
    requests = {}
    sources = {}
    workspace_paths = {path: True for path in mains} if workspace else {}
    for state in roots:
        key = _go_resolution_key(state["module"], "")
        edges[key] = state["requires"]
        if workspace:
            _go_resolution_enqueue(pending, admitted, (state["module"], "", "workspace"), limit)
        else:
            mode = "pruned" if _go_prunes_graph(state) else "unpruned"
            for entry in state["requires"]:
                if excluded.get(_go_resolution_key(entry["path"], entry["version"])):
                    fail("Go root requires an excluded version: " + _go_resolution_key(entry["path"], entry["version"]) + "; update go.mod explicitly")
                _go_resolution_enqueue(pending, admitted, (entry["path"], entry["version"], mode), limit)
                if entry["path"] not in mains and _go_version_greater(entry["version"], selected.get(entry["path"], "")):
                    selected[entry["path"]] = entry["version"]
    finished = False
    cursor = 0
    for _ in range(limit + 1):
        if cursor == len(pending):
            if not workspace:
                finished = True
                break
            # Workspace mode revisits upgraded versions reached from members.
            for path in sorted(workspace_paths.keys()):
                version = selected[path]
                key = _go_resolution_key(path, version)
                if not modes.get(key + "\x00workspace"):
                    _go_resolution_enqueue(pending, admitted, (path, version, "workspace"), limit)
                else:
                    for entry in edges.get(key, []):
                        chosen = selected.get(entry["path"], "")
                        if chosen and _go_version_greater(chosen, entry["version"]) and not modes.get(_go_resolution_key(entry["path"], chosen) + "\x00workspace"):
                            _go_resolution_enqueue(pending, admitted, (entry["path"], chosen, "workspace"), limit)
            if cursor == len(pending):
                finished = True
                break
        path, version, mode = pending[cursor]
        cursor += 1
        key = _go_resolution_key(path, version)
        mode_key = key + "\x00" + mode
        if modes.get(mode_key):
            continue
        modes[mode_key] = True
        source = _go_resolution_source(path, version, policies, mains, workspace)
        if source["local"]:
            _go_resolution_local("", source["local"])
        source_key = "local:" + source["local"] if source["local"] else _go_resolution_key(source["path"], source["version"])
        summary = mains.get(path) or summaries.get(source_key)
        if summary == None:
            requests[source_key] = source
            continue
        sources[key] = source
        loaded[key] = summary
        if source["version"] and summary["module"] not in [path, source["path"]]:
            fail("Go module manifest identity mismatch for " + key + ": " + summary["module"])
        required_go = summary.get("go", "1.16")
        if _go_language_key(required_go) >= (1, 21, -1) and _go_language_key(required_go) > _go_language_key(language):
            fail("Go language version " + required_go + " required by " + key + " exceeds root/workspace " + language + "; update the native Go directive explicitly")
        requirements = [entry for entry in summary["requires"] if not excluded.get(_go_resolution_key(entry["path"], entry["version"]))]
        edges[key] = requirements
        next_mode = "unpruned" if mode == "unpruned" or not _go_prunes_graph(summary) else "pruned"
        if mode == "workspace":
            workspace_paths[path] = True
        for entry in requirements:
            if entry["path"] not in mains and _go_version_greater(entry["version"], selected.get(entry["path"], "")):
                selected[entry["path"]] = entry["version"]
            if mode != "pruned" or next_mode == "unpruned":
                _go_resolution_enqueue(pending, admitted, (entry["path"], entry["version"], next_mode), limit)
    if not finished:
        fail("Go module graph exceeds the bounded metadata work limit")
    return {
        "selected": {path: selected[path] for path in sorted(selected.keys())},
        "requests": {key: requests[key] for key in sorted(requests.keys())},
        "edges": {key: edges[key] for key in sorted(edges.keys())},
        "loaded": sorted(loaded.keys()),
        "sources": sources,
        "settled": not requests,
        "go": language,
    }
