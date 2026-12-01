_BAZEL_VERSION_ALPHANUMERIC = "0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ"

def _bazel_validate_module_name(name, allow_empty = False):
    if name == "" and allow_empty:
        return
    letters = "abcdefghijklmnopqrstuvwxyz"
    digits = "0123456789"
    if type(name) != "string" or not name or name[0] not in letters or name[-1] not in letters + digits or any([c not in letters + digits + "._-" for c in name.elems()]):
        fail("Invalid Bazel module name: " + str(name))

def _bazel_version_identifier(value):
    if not value:
        fail("Invalid Bazel module version: empty identifier")
    if all([c in "0123456789" for c in value.elems()]):
        number = value.lstrip("0") or "0"
        if len(number) > 20 or (len(number) == 20 and number > "18446744073709551615"):
            fail("Invalid Bazel module version: numeric segment exceeds uint64")
        return (0, len(number), number, value)
    return (1, 0, "", value)

def _bazel_version(version):
    if not version:
        return ""
    parts = version.split("+")
    if len(parts) > 2 or (len(parts) == 2 and (not parts[1] or any([c not in _BAZEL_VERSION_ALPHANUMERIC + ".-" for c in parts[1].elems()]))):
        fail("Invalid Bazel module version: " + version)
    release, dash, prerelease = parts[0].partition("-")
    if not release or any([c not in _BAZEL_VERSION_ALPHANUMERIC + "." for c in release.elems()]):
        fail("Invalid Bazel module version: " + version)
    if dash and (not prerelease or any([c not in _BAZEL_VERSION_ALPHANUMERIC + ".-" for c in prerelease.elems()])):
        fail("Invalid Bazel module version: " + version)
    for segment in release.split(".") + (prerelease.split(".") if dash else []):
        _bazel_version_identifier(segment)
    return parts[0]

def _bazel_version_key(version):
    version = _bazel_version(version)
    release, dash, prerelease = version.partition("-")
    return (not version, [_bazel_version_identifier(p) for p in release.split(".")] if version else [], not dash, [_bazel_version_identifier(p) for p in prerelease.split(".")] if dash else [])

def _bazel_module_from_calls(calls, is_root = False, ignore_dev = False, bazel_version = "9.3.3"):
    result = {"name": "", "version": "", "compatibility_level": 0, "deps": [], "overrides": {}, "extensions": []}
    declared = False
    non_module = False
    repo_names = {}
    ignored_usages = {}
    version_parts = bazel_version.split(".")
    ignore_levels = int(version_parts[0]) > 9 or (int(version_parts[0]) == 9 and int(version_parts[1]) >= 1)
    for call in calls:
        kind = call["kind"]
        attrs = dict(call["attrs"])
        if kind == "module":
            if declared:
                fail("MODULE.bazel contains more than one module() declaration")
            if non_module:
                fail("MODULE.bazel module() must precede other declarations")
            declared = True
            result.update({key: attrs[key] for key in ["name", "version", "compatibility_level", "repo_name", "bazel_compatibility"] if key in attrs})
            result["version"] = _bazel_version(result["version"])
            if ignore_levels:
                result["compatibility_level"] = 0
            own_repo = attrs.get("repo_name") or result["name"]
            if own_repo:
                repo_names[own_repo] = True
        elif kind == "bazel_dep":
            non_module = True
            name = attrs["name"]
            repo_name = attrs.get("repo_name", name)
            if repo_name == "":
                repo_name = name
            if repo_name != None and repo_name in repo_names:
                fail("Duplicate Bazel dependency repository name: " + repo_name)
            if repo_name != None:
                repo_names[repo_name] = True
            if attrs.get("dev_dependency") and (not is_root or ignore_dev):
                continue
            if ignore_levels:
                attrs["max_compatibility_level"] = -1
            result["deps"].append(dict(attrs, name = name, version = _bazel_version(attrs.get("version", "")), repo_name = repo_name))
        elif kind in ["single_version_override", "multiple_version_override", "archive_override", "git_override", "local_path_override"]:
            non_module = True
            if not is_root or ignore_dev:
                continue
            name = attrs["module_name"]
            if name in result["overrides"]:
                fail("Duplicate Bazel override: " + name)
            if "version" in attrs:
                attrs["version"] = _bazel_version(attrs["version"])
            if "versions" in attrs:
                attrs["versions"] = [_bazel_version(v) for v in attrs["versions"]]
                if len(attrs["versions"]) < 2:
                    fail("Bazel multiple_version_override requires at least two versions")
            result["overrides"][name] = dict(attrs, kind = kind)
        elif kind in ["use_extension", "use_repo", "extension_tag", "use_repo_rule", "repository_rule", "register_toolchains", "register_execution_platforms", "inject_repo", "override_repo"]:
            non_module = True
            if kind in ["inject_repo", "override_repo"] and (not is_root or ignore_dev):
                continue
            if kind == "use_extension" and attrs.get("dev_dependency") and (not is_root or ignore_dev) and "usage" in attrs:
                ignored_usages[attrs["usage"]] = True
            if attrs.get("usage") in ignored_usages:
                continue
            if not attrs.get("dev_dependency") or (is_root and not ignore_dev):
                if kind == "use_extension" and attrs.get("isolate") and not attrs.get("exported_name"):
                    fail("Bazel isolated extension usage must be assigned to a top-level variable")
                result["extensions"].append(dict(call))
        else:
            fail("Unsupported MODULE.bazel declaration: " + kind)
    if result["name"] in result["overrides"]:
        fail("Invalid Bazel override for the root module")
    result["reserved_repo_names"] = list(repo_names.keys())
    return result

def _bazel_module_dep_key(dep, root):
    if dep["name"] == root["name"]:
        return "<root>"
    override = root["overrides"].get(dep["name"], {})
    version = dep["version"]
    if override.get("kind") in ["archive_override", "git_override", "local_path_override"]:
        version = ""
    elif override.get("kind") == "single_version_override" and override.get("version"):
        version = override["version"]
    return dep["name"] + "@" + version

def _bazel_discover_round(root, available, known_names):
    graph = {"<root>": root}
    frontier = ["<root>"]
    missing = {}
    # Each pass consumes a previously unseen metadata record, never an archive.
    for _ in range(len(available) + 2):
        next_frontier = []
        for key in frontier:
            for dep in graph[key]["deps"]:
                if dep["repo_name"] == None and dep["name"] not in known_names:
                    continue
                child = _bazel_module_dep_key(dep, root)
                if child in graph:
                    continue
                if child not in available:
                    missing[child] = True
                    continue
                module = available[child]
                if module["name"] != dep["name"]:
                    fail("Bazel module name does not match requested dependency: " + child)
                if child != dep["name"] + "@" and _bazel_version(module["version"]) != child.partition("@")[2]:
                    fail("Bazel module version does not match requested dependency: " + child)
                graph[child] = module
                next_frontier.append(child)
        frontier = next_frontier
        if not frontier:
            break
    return {"graph": graph, "missing": sorted(missing.keys())}

def _bazel_discover_modules(root, available):
    names = {root["name"]: True}
    for _ in range(len(available) + 2):
        result = _bazel_discover_round(root, available, names)
        if result["missing"]:
            return result
        expanded = {module["name"]: True for module in result["graph"].values()}
        if expanded == names:
            graph = {}
            for key, module in result["graph"].items():
                graph[key] = dict(module, deps = [d for d in module["deps"] if d["repo_name"] != None or _bazel_module_dep_key(d, root) in result["graph"]])
            return {"graph": graph, "missing": []}
        names = expanded
    fail("Bazel module discovery did not converge")

def _bazel_selection_group(module, key, root, graph):
    name = module["name"]
    level = module["compatibility_level"]
    override = root["overrides"].get(name, {})
    allowed = override.get("versions") if override.get("kind") == "multiple_version_override" else None
    target = ""
    if allowed != None:
        for version in allowed:
            allowed_key = name + "@" + version
            if allowed_key not in graph:
                fail("Bazel multiple_version_override version absent from discovered graph: " + allowed_key)
            if graph[allowed_key]["compatibility_level"] == level and _bazel_version_key(version) >= _bazel_version_key(module["version"]):
                if not target or _bazel_version_key(version) < _bazel_version_key(target):
                    target = version
    return (name, level, target)

def _bazel_walk_selected(root, graph, resolutions, include_nodeps = False):
    selected = {}
    names = {}
    frontier = ["<root>"]
    seen = {"<root>": True}
    for _ in range(len(graph) + 1):
        next_frontier = []
        for key in frontier:
            module = graph[key]
            name = module["name"]
            override = root["overrides"].get(name, {})
            if key != "<root>" and override.get("kind") != "multiple_version_override" and name in names:
                return {"error": "Bazel dependency selected at different compatibility levels: " + name}
            if override.get("kind") == "multiple_version_override" and module["version"] not in override["versions"]:
                return {"error": "Bazel dependency exceeds allowed multiple-version override: " + key}
            names[name] = key
            deps = {}
            keys = {}
            for dep in module["deps"]:
                if dep["repo_name"] == None and not include_nodeps:
                    continue
                original = _bazel_module_dep_key(dep, root)
                spec = (original, dep.get("max_compatibility_level", -1))
                child = resolutions[spec]
                if dep["repo_name"] != None and child in keys:
                    return {"error": "Bazel dependency resolves twice under different repository names: " + child}
                if dep["repo_name"] != None:
                    keys[child] = True
                    deps[dep["repo_name"]] = child
                if child not in seen:
                    seen[child] = True
                    next_frontier.append(child)
            selected[key] = {"name": name, "version": module["version"], "repo_name": module.get("repo_name") or name, "compatibility_level": module["compatibility_level"], "deps": deps, "dependency_order": list(deps.keys()), "extensions": module["extensions"], "reserved_repo_names": module.get("reserved_repo_names", [])}
        frontier = next_frontier
        if not frontier:
            break
    return {"modules": selected, "module_order": list(selected.keys()), "missing": []}

def _bazel_select_modules(root, available):
    discovery = _bazel_discover_modules(root, available)
    if discovery["missing"]:
        return {"modules": {}, "missing": discovery["missing"]}
    graph = discovery["graph"]
    names = {module["name"]: True for module in graph.values()}
    for name, override in root["overrides"].items():
        if name not in names:
            fail("Bazel root module specifies an override on nonexistent module: " + name)
        if override["kind"] == "multiple_version_override":
            for version in override["versions"]:
                if name + "@" + version not in graph:
                    fail("Bazel multiple_version_override version absent from discovered graph: " + name + "@" + version)
    groups = {}
    for key, module in graph.items():
        group = _bazel_selection_group(module, key, root, graph)
        prior = groups.get(group)
        if prior == None or _bazel_version_key(module["version"]) > _bazel_version_key(graph[prior]["version"]):
            groups[group] = key
    strategies = [{}]
    specs = {}
    for module in graph.values():
        for dep in module["deps"]:
            original = _bazel_module_dep_key(dep, root)
            maximum = dep.get("max_compatibility_level", -1)
            spec = (original, maximum)
            if spec in specs:
                continue
            specs[spec] = True
            if original == "<root>":
                choices = ["<root>"]
            else:
                requested = graph[original]
                minimum = requested["compatibility_level"]
                maximum = minimum if maximum < 0 else maximum
                by_level = {}
                for (name, level, allowed), key in groups.items():
                    if name == dep["name"] and minimum <= level and level <= maximum and _bazel_version_key(allowed) >= _bazel_version_key(requested["version"]):
                        prior = by_level.get(level)
                        if prior == None or _bazel_version_key(graph[key]["version"]) < _bazel_version_key(graph[prior]["version"]):
                            by_level[level] = key
                choices = [by_level[level] for level in sorted(by_level.keys())]
            if not choices:
                fail("Bazel dependency has no valid compatibility selection: " + original)
            if len(strategies) * len(choices) > 4096:
                fail("Bazel compatibility selection exceeds 4096 strategies")
            strategies = [dict(list(strategy.items()) + [(spec, choice)]) for strategy in strategies for choice in choices]
    first_error = None
    for strategy in strategies:
        result = _bazel_walk_selected(root, graph, strategy, include_nodeps = True)
        if "error" not in result:
            return _bazel_walk_selected(root, graph, strategy)
        if first_error == None:
            first_error = result["error"]
    fail(first_error)
