def _js_bun_spec_policy(spec):
    if spec.startswith("npm:"):
        _, spec = _js_split_name(spec[len("npm:"):])
    spec = spec.removeprefix("workspace:")
    if _js_semver_range(spec) != None and _js_semver_parse(spec) == None and any(["-" in token.split("+", 1)[0] for token in spec.split() if token != "-"]):
        return _js_resolution_conflict("javascript.bun_prerelease_policy", "Bun prerelease ranges require native range ordering not implemented by this updater; exact prereleases and tags are supported.")
    return None

def _js_bun_select(metadata, spec, locked, node_version):
    policy = _js_bun_spec_policy(spec)
    if policy:
        return policy
    versions = metadata.get("versions") or {}
    tags = metadata.get("dist-tags") or {}
    clauses = _js_semver_range(spec)
    if locked and (_js_version_in_range(locked, spec) == True or clauses == None and spec in tags):
        return locked
    if clauses == None:
        return tags.get(spec) if tags.get(spec) in versions else None
    exact = _js_semver_parse(spec)
    if exact != None:
        for version in sorted(versions):
            if _js_semver_parse(version) == exact:
                return version
    latest = tags.get("latest") or ""
    if latest in versions and not versions[latest].get("deprecated") and (not any(clauses) or _js_version_in_range(latest, spec) == True):
        return latest
    selected = None
    for version, manifest in sorted(versions.items()):
        if _js_version_in_range(version, spec) != True:
            continue
        if selected == None or bool(versions[selected].get("deprecated")) and not manifest.get("deprecated") or bool(versions[selected].get("deprecated")) == bool(manifest.get("deprecated")) and _js_semver_compare(_js_semver_parse(version), _js_semver_parse(selected)) > 0:
            selected = version
    return selected

def _js_bun_policy(manifest):
    if any([manifest.get(field) for field in ["overrides", "resolutions", "packageExtensions", "patchedDependencies", "catalog", "catalogs", "trustedDependencies", "peerDependencies", "peerDependenciesMeta", "optionalPeers", "bundleDependencies", "bundledDependencies", "bundled"]]):
        return _js_resolution_conflict("javascript.bun_resolution_policy", "Bun peers, bundles, overrides, catalogs, patches and trusted lifecycle builds are not implemented by this updater.")
    declarations = [manifest.get(field) or {} for field in _JS_RESOLUTION_FIELDS]
    names = {}
    for section in declarations:
        for name, spec in section.items():
            policy = _js_bun_spec_policy(spec)
            if policy:
                return policy
            if name in names:
                return _js_resolution_conflict("javascript.bun_resolution_policy", "Bun dependency-class collisions require explicit native precedence handling.")
            names[name] = True
    return None

def _js_bun_normalize(manifest):
    return manifest

def _js_bun_workspace_binding(workspaces, manifests, owner, alias, spec):
    name = alias
    requested = spec
    if requested.startswith("npm:"):
        name, requested = _js_split_name(requested[len("npm:"):])
        requested = requested or "latest"
    member = workspaces.get(name)
    if member == None:
        return None
    if requested.startswith("workspace:") or requested == "*" or _js_version_in_range(str(manifests[member].get("version") or ""), requested) == True or not owner and _js_semver_range(requested) == None and ":" not in requested and "/" not in requested:
        return member
    return None

def _js_bun_position(key, members):
    parts = key.split("/")
    path = []
    index = 0
    for _ in range(len(parts) + 1):
        if index >= len(parts):
            return "/".join(path)
        name = parts[index]
        index += 1
        if name.startswith("@") and index < len(parts):
            name += "/" + parts[index]
            index += 1
        path.append(members[name] if not path and name in members and index < len(parts) else "node_modules/" + name)
    fail("Bun install path exceeds the component limit")

def _js_bun_key(path, manifests):
    for member in sorted(manifests.keys(), reverse = True):
        if member and path.startswith(member + "/node_modules/"):
            return manifests[member]["name"] + "/" + path[len(member + "/node_modules/"):].replace("/node_modules/", "/")
    return path.removeprefix("node_modules/").replace("/node_modules/", "/")

def javascript_resolve_bun(manifests, metadata, lock = None, active_members = None, registries = None):
    """Resolve Bun text locks using native tuples and stable Node positions."""
    lock = lock or {}
    if lock and lock.get("lockfileVersion") not in [1, 2]:
        return _js_resolution_conflict("javascript.lockfile_version", "Bun updates preserve text lock versions 1 and 2.")
    policy = _js_bun_policy(lock)
    if policy:
        return policy
    members = {manifest["name"]: member for member, manifest in manifests.items() if member and manifest.get("name")}
    for member, manifest in manifests.items():
        policy = _js_bun_policy(manifest)
        if policy:
            return policy
        for field in _JS_RESOLUTION_FIELDS:
            for name, spec in (manifest.get(field) or {}).items():
                if spec.startswith("workspace:"):
                    target = members.get(name)
                    requested = spec[len("workspace:"):]
                    if target == None or requested not in ["*", "^", "~"] and _js_version_in_range(str(manifests[target].get("version") or ""), requested) != True:
                        return _js_resolution_conflict("javascript.workspace_range", "Bun workspace dependency `" + name + "@" + spec + "` has no matching member.")
    prior = {}
    for key, value in (lock.get("packages") or {}).items():
        name, version = _js_split_name(value[0])
        path = _js_bun_position(key, members)
        if version.startswith("workspace:"):
            prior[path] = {"link": True, "resolved": version[len("workspace:"):]}
            continue
        if len(value) != 4 or type(value[2]) != "dict" or _js_semver_parse(version) == None:
            return _js_resolution_conflict("javascript.unsupported_source", "Bun updates require four-field registry archive tuples.")
        entry = dict(value[2])
        entry.update({"name": name, "version": version, "resolved": value[1], "integrity": value[3], "_bun_tuple": value})
        if not entry["resolved"]:
            entry["resolved"] = _js_tarball_url(_js_registry_for(registries or {"": "https://registry.npmjs.org/"}, name), name, version)
        prior[path] = entry
    result = _js_resolve_node_tree(manifests, metadata, {"packages": prior}, active_members, _js_bun_select, _js_bun_policy, _js_bun_normalize, workspace_binding = _js_bun_workspace_binding)
    if result["status"] != "resolved":
        return result
    packages = {}
    workspaces = {}
    for path, entry in result["lock"]["packages"].items():
        if path in manifests:
            original = dict((lock.get("workspaces") or {}).get(path) or {})
            for field in ["name", "version", "bin"] + _JS_RESOLUTION_FIELDS:
                original.pop(field, None)
                if manifests[path].get(field):
                    original[field] = manifests[path][field]
            workspaces[path] = original
        elif entry.get("link"):
            name = manifests[entry["resolved"]]["name"]
            packages[_js_bun_key(path, manifests)] = [name + "@workspace:" + entry["resolved"]]
        else:
            key = _js_bun_key(path, manifests)
            info = {field: value for field, value in entry.items() if field not in ["name", "version", "resolved", "integrity", "_bun_tuple"]}
            packages[key] = entry.get("_bun_tuple") or [(entry.get("name") or path.split("node_modules/")[-1]) + "@" + entry["version"], entry["resolved"], info, entry["integrity"]]
    output = dict(lock)
    output.update({"lockfileVersion": lock.get("lockfileVersion", 2), "configVersion": lock.get("configVersion", 1), "workspaces": workspaces, "packages": packages})
    return {"status": "resolved", "lock": output, "lockfile": _json_encode(output) + "\n", "members": {member: manifests[member] for member in result["members"]}}
