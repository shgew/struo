def _js_npm_normalize(manifest):
    normalized = dict(manifest)
    regular = manifest.get("dependencies") or {}
    optional = manifest.get("optionalDependencies") or {}
    normalized["devDependencies"] = {name: spec for name, spec in (manifest.get("devDependencies") or {}).items() if name not in regular and name not in optional}
    return normalized

def _js_npm_policy(manifest):
    if any([manifest.get(field) for field in ["overrides", "acceptDependencies", "devEngines", "peerDependencies", "peerDependenciesMeta", "bundleDependencies", "bundledDependencies", "inBundle"]]):
        return _js_resolution_conflict("javascript.npm_resolution_policy", "npm overrides, acceptance/development-engine policies, peer placement and bundled packages are not implemented by this updater.")
    return None

def _js_npm_engine_ok(manifest, node_version):
    engine = (manifest.get("engines") or {}).get("node")
    return not engine or _js_version_in_range(node_version, str(engine)) == True

def _js_npm_select(metadata, spec, locked, node_version):
    versions = metadata.get("versions") or {}
    tags = metadata.get("dist-tags") or {}
    if not node_version and any([(item.get("engines") or {}).get("node") for item in versions.values()]):
        return _js_resolution_conflict("javascript.node_version", "npm engine-aware selection requires `node_version`.")
    alternatives = _js_semver_range(spec)
    if locked and (_js_version_in_range(locked, spec) == True or alternatives == None and spec in tags):
        return locked
    if alternatives == None:
        return tags.get(spec) if tags.get(spec) in versions else None
    if _js_semver_parse(spec) != None:
        for version in sorted(versions.keys()):
            if _js_semver_parse(version) == _js_semver_parse(spec):
                return version
    latest = tags.get("latest") or ""
    if latest in versions and (spec.strip() == "*" or _js_version_in_range(latest, spec) == True) and not versions[latest].get("deprecated") and _js_npm_engine_ok(versions[latest], node_version):
        return latest
    selected = None
    rank = None
    for version, manifest in sorted(versions.items()):
        if _js_version_in_range(version, spec) != True:
            continue
        engine = _js_npm_engine_ok(manifest, node_version)
        current = (not manifest.get("deprecated") and engine, engine, not bool(manifest.get("deprecated")))
        if selected == None or current > rank or current == rank and _js_semver_compare(_js_semver_parse(version), _js_semver_parse(selected)) > 0:
            selected = version
            rank = current
    return selected

def javascript_resolve_npm(manifests, metadata, lock = None, active_members = None, node_version = ""):
    """Resolve a native v3 tree without global hoisting or source mutation."""
    lock = lock or {}
    if lock and lock.get("lockfileVersion") != 3:
        return _js_resolution_conflict("javascript.lockfile_version", "npm updates currently preserve lockfile version 3; use frozen mode for version 2.")
    return _js_resolve_node_tree(manifests, metadata, lock, active_members, _js_npm_select, _js_npm_policy, _js_npm_normalize, node_version)

def _js_resolve_node_tree(manifests, metadata, lock, active_members, select, policy_check, normalize, node_version = "", workspace_binding = None):
    if "" not in manifests:
        return _js_resolution_conflict("javascript.workspace_root", "Resolution requires the root manifest.")
    if len(manifests) > _JS_RESOLUTION_LIMIT or len(metadata) > _JS_RESOLUTION_LIMIT:
        return _js_resolution_conflict("javascript.resolution_limit", "Resolution metadata exceeds the package limit.")
    workspaces = {}
    for member, manifest in sorted(manifests.items()):
        if member and manifest.get("name"):
            name = manifest["name"]
            if name in workspaces:
                return _js_resolution_conflict("javascript.workspace_duplicate", "Multiple workspace members use `" + name + "`.")
            workspaces[name] = member
    previous = lock.get("packages") or {}
    prior_positions = {path: path for path in previous}
    packages = {}
    positions = {}
    members = {member: manifests[member] for member in active_members} if active_members != None else dict(manifests)
    pending = [(member, manifest, True) for member, manifest in sorted(members.items())]
    for name, member in sorted(workspaces.items()):
        path = "node_modules/" + name
        packages[path] = {"resolved": member, "link": True}
        positions[path] = path
    seen = {}
    missing = {}
    for index in range(_JS_RESOLUTION_LIMIT):
        if index >= len(pending):
            break
        owner, manifest, dev = pending[index]
        if owner in seen:
            continue
        seen[owner] = True
        policy = policy_check(manifest)
        if policy:
            return policy
        manifest = normalize(manifest)
        if dev:
            entry = dict(previous.get(owner) or {})
            for field in ["name", "version", "workspaces"] + _JS_RESOLUTION_FIELDS:
                entry.pop(field, None)
                if manifest.get(field):
                    entry[field] = manifest[field]
            packages[owner] = entry
        dependencies = _js_declared(manifest, _JS_RESOLUTION_FIELDS if dev else ["dependencies", "optionalDependencies"])
        for alias, spec in sorted(dependencies.items()):
            member = workspaces.get(alias)
            if workspace_binding != None:
                member = workspace_binding(workspaces, manifests, owner, alias, spec)
            elif member != None and _js_version_in_range(str(manifests[member].get("version") or ""), spec) != True:
                member = None
            if member != None:
                if workspace_binding != None or alias != manifests[member].get("name"):
                    path = _js_join(owner, "node_modules/" + alias)
                    link = {"resolved": member, "link": True}
                    if path in packages and packages[path] != link:
                        return _js_resolution_conflict("javascript.workspace_placement", "Workspace alias conflicts with an existing package at `" + path + "`.")
                    packages[path] = link
                    positions[path] = path
                if member not in members:
                    members[member] = manifests[member]
                    pending.append((member, manifests[member], True))
                continue
            if alias in workspaces and not owner:
                return _js_resolution_conflict("javascript.workspace_range", "A root dependency cannot replace workspace `" + alias + "` with an incompatible registry version.")
            name, requested = (alias, spec)
            if requested.startswith("npm:"):
                name, requested = _js_split_name(requested[len("npm:"):])
                requested = requested or "latest"
            if ":" in requested or "/" in requested:
                return _js_resolution_conflict("javascript.unsupported_source", "Registry resolution does not support `" + alias + "@" + spec + "`.")
            if name not in metadata:
                missing[name] = True
                continue
            packument = metadata[name]
            if packument.get("policyRestrictions") or packument.get("stagedVersions"):
                return _js_resolution_conflict("javascript.npm_resolution_policy", "npm registry policy restrictions and staged releases require an explicit selection policy.")
            old_path = _js_node_resolve({"positions": prior_positions}, owner, alias)
            prior = (previous.get(old_path) or {}) if old_path else {}
            if prior.get("link") or (prior.get("name") or alias) != name:
                prior = {}
            version = select(packument, requested, prior.get("version") or "", node_version)
            if type(version) == "dict":
                return version
            if version == None:
                return _js_resolution_conflict("javascript.version_conflict", "No version of `" + name + "` satisfies `" + requested + "`.")
            if version not in (packument.get("versions") or {}):
                return _js_resolution_conflict("javascript.locked_metadata_missing", "Retained registry pin `" + name + "@" + version + "` is absent from registry metadata.")
            selected = packument["versions"][version]
            policy = policy_check(selected)
            if policy:
                return policy
            existing_path = _js_node_resolve({"positions": positions}, owner, alias)
            existing = (packages.get(existing_path) or {}) if existing_path else {}
            retain_position = prior.get("version") == version and old_path not in packages
            if not retain_position and existing.get("version") == version and (existing.get("name") or alias) == name:
                continue
            path = old_path if retain_position else _js_join(owner, "node_modules/" + alias)
            retained = prior.get("version") == version
            entry = dict(prior) if retained else {field: selected[field] for field in ["dependencies", "optionalDependencies", "engines", "os", "cpu", "libc", "license", "bin", "deprecated", "hasInstallScript"] if selected.get(field)}
            if not retained and any([(selected.get("scripts") or {}).get(hook) for hook in ["preinstall", "install", "postinstall"]]):
                entry["hasInstallScript"] = True
            entry["version"] = version
            if name != alias:
                entry["name"] = name
            dist = selected.get("dist") or {}
            entry["resolved"] = entry.get("resolved") or dist.get("tarball") or ""
            entry["integrity"] = entry.get("integrity") or dist.get("integrity") or ""
            if not entry["resolved"].startswith("http") or not entry["integrity"]:
                return _js_resolution_conflict("javascript.registry_integrity", "Registry packages require HTTP(S) archives with integrity.")
            if path in packages and packages[path] != entry:
                return _js_resolution_conflict("javascript.npm_placement", "Dependency instances require incompatible choices at `" + path + "`.")
            for flag in ["optional", "dev", "devOptional"]:
                entry.pop(flag, None)
            packages[path] = entry
            positions[path] = path
            pending.append((path, entry, False))
    if len(pending) > _JS_RESOLUTION_LIMIT:
        return _js_resolution_conflict("javascript.resolution_limit", "Registry resolution exceeds the package limit.")
    if missing:
        return {"status": "metadata", "packages": sorted(missing.keys())}
    result = dict(lock)
    result.update({"lockfileVersion": 3, "requires": True, "packages": packages})
    for field in ["name", "version"]:
        result.pop(field, None)
        if manifests[""].get(field):
            result[field] = manifests[""][field]
    return {"status": "resolved", "lock": result, "members": members, "lockfile": _json_encode(result) + "\n"}
