_JS_RESOLUTION_FIELDS = ["dependencies", "devDependencies", "optionalDependencies"]
_JS_RESOLUTION_LIMIT = 10000

def _js_relative(from_dir, to_path):
    source = [part for part in from_dir.split("/") if part]
    target = [part for part in to_path.split("/") if part]
    common = 0
    for index in range(min(len(source), len(target))):
        if source[index] != target[index]:
            break
        common = index + 1
    return "/".join([".."] * (len(source) - common) + target[common:]) or "."

def _js_split_name(spec):
    index = spec.find("@", 1)
    if index < 0:
        return (spec, "")
    return (spec[:index], spec[index + 1:])

def _js_resolution_conflict(code, message):
    return {"status": "conflict", "code": code, "message": message}

def _js_resolution_edges(manifest, metadata, workspaces, member, prior, dev):
    deps = {}
    fields = {}
    missing = {}
    for field in _JS_RESOLUTION_FIELDS:
        if field == "devDependencies" and not dev:
            continue
        for alias, spec in sorted((manifest.get(field) or {}).items()):
            if alias in deps and field == "devDependencies":
                continue
            name = alias
            range = str(spec)
            if range.startswith("workspace:"):
                range = range[len("workspace:"):]
                if "@" in range:
                    name, range = _js_split_name(range)
                target = workspaces.get(name)
                if target == None or range not in ["*", "^", "~"] and _js_version_in_range(target[1], range) != True:
                    return _js_resolution_conflict("javascript.workspace_range", "Workspace dependency `" + alias + "@" + str(spec) + "` has no matching member.")
                deps[alias] = "link:" + _js_relative(member, target[0])
            else:
                if range.startswith("npm:"):
                    name, range = _js_split_name(range[len("npm:"):])
                    range = range or "latest"
                if ":" in range or "/" in range:
                    return _js_resolution_conflict("javascript.unsupported_source", "Resolution does not support `" + alias + "@" + str(spec) + "`.")
                if name not in metadata:
                    missing[name] = True
                    continue
                old = (prior.get(field) or {}).get(alias) or {}
                pinned = old.get("version", "") if type(old) == "dict" and old.get("specifier") == str(spec) else old if type(old) == "string" else ""
                pinned = pinned.split("(")[0].removeprefix(name + "@")
                version = javascript_select_version(metadata[name], range, locked = pinned)
                if version == None:
                    return _js_resolution_conflict("javascript.version_conflict", "No version of `" + name + "` satisfies `" + range + "`.")
                deps[alias] = name + "@" + version
            fields[alias] = field
    return {"deps": deps, "fields": fields, "missing": missing}

def _js_resolution_package(key, metadata):
    name, version = _js_split_name(key)
    return metadata[name]["versions"][version]

def _js_pnpm_prior_children(key, manifest, snapshots):
    prior = None
    for identity, snapshot in sorted(snapshots.items()):
        if identity != key and not identity.startswith(key + "("):
            continue
        candidate = {}
        for field in ["dependencies", "optionalDependencies"]:
            pins = {alias: snapshot[field][alias] for alias in (manifest.get(field) or {}) if alias in (snapshot.get(field) or {})}
            if pins:
                candidate[field] = pins
        if prior != None and prior != candidate:
            return _js_resolution_conflict("javascript.contextual_pins", "Existing contexts of `" + key + "` retain different child pins; this solver cannot merge them.")
        prior = candidate
    return prior or {}

def _js_pnpm_context(key, environment, nodes, peer_names):
    node = nodes[key]
    bindings = {}
    for peer in sorted(peer_names[key]):
        provider = environment.get(peer) or node["deps"].get(peer)
        spec = (node["manifest"].get("peerDependencies") or {}).get(peer)
        optional = ((node["manifest"].get("peerDependenciesMeta") or {}).get(peer) or {}).get("optional")
        if not provider:
            if spec and not optional:
                return _js_resolution_conflict("javascript.peer_missing", "Peer `" + peer + "` of `" + key + "` has no settled provider.")
            continue
        if provider.startswith("link:"):
            return _js_resolution_conflict("javascript.peer_workspace", "Workspace peer providers need contextual workspace metadata.")
        _, version = _js_split_name(provider)
        if spec and _js_version_in_range(version, str(spec)) != True:
            return _js_resolution_conflict("javascript.peer_conflict", "Peer `" + peer + "@" + str(spec) + "` of `" + key + "` conflicts with `" + provider + "`.")
        if peer_names[provider]:
            return _js_resolution_conflict("javascript.peer_context", "Peer provider `" + provider + "` itself requires contextual peer resolution.")
        bindings[peer] = provider
    if len(peer_names[key]) > 1 and any([_js_split_name(provider)[0] != peer for peer, provider in bindings.items()]):
        return _js_resolution_conflict("javascript.peer_context", "Multiple peer names with aliased providers need contextual identities this solver cannot publish independently.")
    suffix = "".join(["(" + provider + ")" for provider in sorted({provider: True for provider in bindings.values()})])
    return {"key": key + suffix, "bindings": bindings}

def _js_pnpm_lock_ref(alias, key):
    return key.removeprefix(alias + "@")

def _js_pnpm_encode(lock):
    lines = []
    stack = [(0, key, lock[key]) for key in reversed(sorted(lock.keys()))]
    for _ in range(_JS_RESOLUTION_LIMIT * 100):
        if not stack:
            return "\n".join(lines) + "\n"
        indent, key, value = stack.pop()
        prefix = " " * indent + _json_string(key) + ":"
        if type(value) == "dict" and value:
            lines.append(prefix)
            stack.extend([(indent + 2, child, value[child]) for child in reversed(sorted(value.keys()))])
        else:
            lines.append(prefix + " " + _json_encode(value))
    fail("JavaScript lock encoding exceeds the bounded entry limit")

def javascript_resolve_pnpm(manifests, metadata, lock = None):
    """Pure metadata round: request packages, report conflicts, or return a v9 lock."""
    lock = lock or {}
    if lock and str(lock.get("lockfileVersion")) not in ["9", "9.0"]:
        return _js_resolution_conflict("javascript.lockfile_version", "Resolution supports pnpm lockfile version 9.")
    if "" not in manifests:
        return _js_resolution_conflict("javascript.workspace_root", "Resolution requires the root manifest at the empty member path.")
    if len(manifests) > _JS_RESOLUTION_LIMIT or len(metadata) > _JS_RESOLUTION_LIMIT:
        return _js_resolution_conflict("javascript.resolution_limit", "Resolution metadata exceeds the package limit.")
    root = manifests[""]
    config = root.get("pnpm") or {}
    settings = lock.get("settings") or {}
    if any([config.get(key) or lock.get(key) for key in ["overrides", "patchedDependencies", "catalogs", "packageExtensions", "pnpmfileChecksum", "packageExtensionsChecksum"]]) or settings.get("autoInstallPeers", True) != True or settings.get("excludeLinksFromLockfile") or settings.get("injectWorkspacePackages") or config.get("injectWorkspacePackages") or config.get("resolvePeersFromWorkspaceRoot", True) != True:
        return _js_resolution_conflict("javascript.resolution_configuration", "Overrides, patches, catalogs, hooks, package extensions and nondefault peer/workspace-link policies are not implemented by this solver.")
    workspaces = {}
    for member, manifest in sorted(manifests.items()):
        name = manifest.get("name")
        if name:
            if name in workspaces:
                return _js_resolution_conflict("javascript.workspace_duplicate", "Multiple workspace members use `" + name + "`.")
            workspaces[name] = (member, str(manifest.get("version") or ""))
    importers = {}
    nodes = {}
    missing = {}
    pending = []
    for member, manifest in sorted(manifests.items()):
        result = _js_resolution_edges(manifest, metadata, workspaces, member, (lock.get("importers") or {}).get(member or ".") or {}, True)
        if result.get("status"):
            return result
        importers[member] = result
        missing.update(result["missing"])
        pending.extend([ref for ref in result["deps"].values() if not ref.startswith("link:")])
    for index in range(_JS_RESOLUTION_LIMIT):
        if index >= len(pending):
            break
        key = pending[index]
        if key in nodes:
            continue
        manifest = _js_resolution_package(key, metadata)
        dist = manifest.get("dist") or {}
        if not dist.get("integrity") or not dist.get("tarball"):
            return _js_resolution_conflict("javascript.integrity_missing", "Package `" + key + "` has no pinned archive URL and integrity.")
        prior_integrity = (((lock.get("packages") or {}).get(key) or {}).get("resolution") or {}).get("integrity")
        if prior_integrity and prior_integrity != dist["integrity"]:
            return _js_resolution_conflict("javascript.integrity_changed", "Registry metadata changed the immutable integrity pin of `" + key + "`.")
        prior = _js_pnpm_prior_children(key, manifest, lock.get("snapshots") or {})
        if prior.get("status"):
            return prior
        result = _js_resolution_edges(manifest, metadata, workspaces, "", prior, False)
        if result.get("status"):
            return result
        missing.update(result["missing"])
        nodes[key] = {"manifest": manifest, "deps": result["deps"], "fields": result["fields"]}
        pending.extend([ref for ref in result["deps"].values() if not ref.startswith("link:") and ref not in nodes])
    if len(pending) > _JS_RESOLUTION_LIMIT:
        return _js_resolution_conflict("javascript.resolution_limit", "Resolution exceeds the package limit.")
    if missing:
        return {"status": "metadata", "packages": sorted(missing.keys())}
    peers = {key: {peer: True for peer in (node["manifest"].get("peerDependencies") or {})} for key, node in nodes.items()}
    for _ in range(len(nodes) + 1):
        changed = False
        for key, node in sorted(nodes.items()):
            for child in node["deps"].values():
                for peer in peers.get(child) or {}:
                    if peer not in node["deps"] and peer not in peers[key]:
                        peers[key][peer] = True
                        changed = True
        if not changed:
            break
    packages = {}
    snapshots = {}
    required_instances = {}
    instance_bindings = {}
    instances = []
    final_importers = {}
    for member, importer in sorted(importers.items()):
        environment = dict(importers[""]["deps"])
        environment.update(importer["deps"])
        record = dict((lock.get("importers") or {}).get(member or ".") or {})
        for field in _JS_RESOLUTION_FIELDS:
            record.pop(field, None)
        for alias, key in sorted(importer["deps"].items()):
            field = importer["fields"][alias]
            if key.startswith("link:"):
                reference = key
            else:
                context = _js_pnpm_context(key, environment, nodes, peers)
                if context.get("status"):
                    return context
                reference = _js_pnpm_lock_ref(alias, context["key"])
                instances.append((key, environment, context, field != "optionalDependencies"))
            if field not in record:
                record[field] = {}
            record[field][alias] = {"specifier": str(manifests[member][field][alias]), "version": reference}
        final_importers[member or "."] = record
    for index in range(_JS_RESOLUTION_LIMIT):
        if index >= len(instances):
            break
        key, environment, context, required = instances[index]
        identity = context["key"]
        if identity in instance_bindings and instance_bindings[identity] != context["bindings"]:
            return _js_resolution_conflict("javascript.peer_context", "Peer alias bindings cannot share the same snapshot identity.")
        instance_bindings[identity] = context["bindings"]
        if identity in snapshots and (required_instances[identity] or not required):
            continue
        required_instances[identity] = required
        node = nodes[key]
        manifest = node["manifest"]
        package = dict((lock.get("packages") or {}).get(key) or {})
        for field in ["engines", "os", "cpu", "libc", "peerDependencies", "peerDependenciesMeta", "deprecated", "hasBin"]:
            package.pop(field, None)
            if manifest.get(field):
                package[field] = manifest[field]
        if manifest.get("bin"):
            package["hasBin"] = True
        if not (package.get("resolution") or {}).get("integrity"):
            package["resolution"] = {"integrity": manifest["dist"]["integrity"], "tarball": manifest["dist"]["tarball"]}
        packages[key] = package
        snapshot = dict((lock.get("snapshots") or {}).get(identity) or {})
        for field in ["dependencies", "optionalDependencies", "transitivePeerDependencies", "optional"]:
            snapshot.pop(field, None)
        transitive = sorted([peer for peer in context["bindings"] if peer not in (manifest.get("peerDependencies") or {})])
        if transitive:
            snapshot["transitivePeerDependencies"] = transitive
        snapshots[context["key"]] = snapshot
        child_environment = dict(environment)
        child_environment[_js_split_name(key)[0]] = key
        child_environment.update(node["deps"])
        child_environment.update(context["bindings"])
        edges = dict(node["deps"])
        edges.update(context["bindings"])
        for alias, child in sorted(edges.items()):
            if child.startswith("link:"):
                return _js_resolution_conflict("javascript.workspace_source", "Registry packages cannot resolve workspace protocol dependencies.")
            child_context = _js_pnpm_context(child, child_environment, nodes, peers)
            if child_context.get("status"):
                return child_context
            field = node["fields"].get(alias) or "dependencies"
            if field not in snapshot:
                snapshot[field] = {}
            snapshot[field][alias] = _js_pnpm_lock_ref(alias, child_context["key"])
            instances.append((child, child_environment, child_context, required and field != "optionalDependencies"))
    if len(instances) > _JS_RESOLUTION_LIMIT:
        return _js_resolution_conflict("javascript.resolution_limit", "Resolution exceeds the contextual instance limit.")
    for identity, snapshot in snapshots.items():
        if not required_instances[identity]:
            snapshot["optional"] = True
    result = dict(lock)
    result["lockfileVersion"] = lock.get("lockfileVersion") or "9.0"
    settings = dict(lock.get("settings") or {})
    settings.setdefault("autoInstallPeers", True)
    settings.setdefault("excludeLinksFromLockfile", False)
    result.update({"settings": settings, "importers": final_importers, "packages": packages, "snapshots": snapshots})
    return {"status": "resolved", "lock": result, "lockfile": _js_pnpm_encode(result)}
