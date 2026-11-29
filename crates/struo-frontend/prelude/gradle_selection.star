_GRADLE_DEFAULT_REPOSITORIES = [
    "https://repo.maven.apache.org/maven2",
    "https://dl.google.com/dl/android/maven2",
]

def _gradle_verify_metadata(ctx, coordinate, extension, source):
    verification = ctx["_gradle_verification"]
    if verification["verify_metadata"]:
        group, name, version = coordinate.split(":")
        components = verification["components"]
        trusted = ((components.get(group + ":" + name) or {}).get(version) or {}).get(name + "-" + version + extension) or {}
        algorithm, digest = _gradle_integrity(trusted)
        if algorithm != "sha256":
            return {"error": "Consumed module metadata requires a single native SHA-256 trust pin", "code": "gradle_metadata_unverified"}
        if content_sha256(source) != digest:
            return {"error": "Module metadata checksum does not match native verification trust: `" + coordinate + "`", "code": "gradle_metadata_unverified"}
    return {}

def _gradle_selection_metadata(ctx, coordinate):
    paths = ctx["attr"].get("module_metadata") or {}
    path = paths.get(coordinate)
    if path == None:
        return _gradle_pom_metadata(ctx, coordinate)
    if path not in ctx["files"]:
        return {"error": "Missing declared Gradle module metadata for `" + coordinate + "`", "code": "gradle_metadata_missing"}
    source = ctx["files"][path]
    verified = _gradle_verify_metadata(ctx, coordinate, ".module", source)
    if verified.get("error"):
        return verified
    metadata = json_decode(source)
    component = metadata.get("component") or {}
    identity = ":".join([component.get("group", ""), component.get("module", ""), component.get("version", "")])
    if metadata.get("formatVersion") not in ["1.0", "1.1"] or identity != coordinate:
        return {"error": "Metadata `" + path + "` does not identify supported component `" + coordinate + "`", "code": "gradle_metadata_invalid"}
    return {"metadata": metadata, "path": path, "observations": [path]}

def _gradle_selection_requirement(dependency):
    unsupported = [key for key in dependency if key not in ["group", "module", "version", "reason", "attributes", "excludes"]]
    if unsupported:
        _diagnostic_fail("gradle_dependency_rule_unsupported", "module_metadata", "Unsupported dependency fields: " + ", ".join(sorted(unsupported)), "Declare only supported dependencies until these native rules are implemented")
    group = dependency.get("group") or ""
    module = dependency.get("module") or ""
    if not group or not module or any([character in group + module for character in [":", "/", "\\", "\n", "\r"]]):
        _diagnostic_fail("gradle_metadata_invalid", "module_metadata", "Invalid Maven component identity", "Use native group and module names")
    return group + ":" + module, dependency.get("version") or {}

def _gradle_excluded(module, excludes):
    group, name = module.split(":")
    for rule in excludes:
        if any([key not in ["group", "module"] for key in rule]):
            _diagnostic_fail("gradle_dependency_rule_unsupported", "module_metadata", "Unknown exclusion fields", "Use native group/module exclusions")
        if rule.get("group", "*") in ["*", group] and rule.get("module", "*") in ["*", name]:
            return True
    return False

def _gradle_dependency_context(module, dependency, attributes, excludes):
    consumer = dict(attributes)
    consumer.update(dependency.get("attributes") or {})
    rules = excludes + (dependency.get("excludes") or [])
    return {"module": module, "attributes": consumer, "excludes": rules, "key": _json_encode([module, [[key, consumer[key]] for key in sorted(consumer)], sorted({_json_encode(rule): True for rule in rules})])}

def _gradle_enqueue_context(queue, enqueued, context):
    if context["key"] in enqueued:
        return
    if len(queue) >= 10000:
        _diagnostic_fail("gradle_resolution_limit", "requirements", "Resolution exceeds 10000 dependency contexts", "Reduce the selected configuration closure")
    enqueued[context["key"]] = True
    queue.append(context)

def _gradle_selection_roots(ctx, requirements):
    roots = []
    constraints = []
    observations = []
    catalog = None
    for requirement in requirements:
        if type(requirement) == "dict":
            if "constraint" in requirement:
                if type(requirement["constraint"]) != "bool":
                    _diagnostic_fail("gradle_requirement_invalid", "requirements", "The constraint marker must be a boolean", "Use constraint = true for a group/module/version constraint record")
                dependency = {key: value for key, value in requirement.items() if key != "constraint"}
                if requirement["constraint"]:
                    if any([key not in ["group", "module", "version", "reason"] for key in dependency]):
                        _diagnostic_fail("gradle_dependency_rule_unsupported", "requirements", "Constraint attributes, exclusions and catalog aliases are not supported", "Declare an unattributed group/module/version constraint record")
                    constraints.append(dependency)
                    continue
                requirement = dependency
            if "library" not in requirement and "bundle" not in requirement:
                roots.append(requirement)
                continue
            if len(requirement) != 1:
                _diagnostic_fail("gradle_requirement_invalid", "requirements", "A catalog reference contains exactly one library or bundle alias", "Use {library: alias} or {bundle: alias}")
            if catalog == None:
                path = ctx["attr"].get("catalog") or "gradle/libs.versions.toml"
                if path not in ctx["files"]:
                    _diagnostic_fail("gradle_catalog_missing", "catalog", "Catalog `" + path + "` is not among declared inputs", "Declare the native catalog in srcs")
                catalog = toml_decode(ctx["files"][path])
                observations.append(path)
            if "library" in requirement:
                roots.append(_gradle_catalog_requirement(catalog, requirement["library"]))
            else:
                alias = requirement["bundle"]
                bundles = catalog.get("bundles") or {}
                if alias not in bundles:
                    _diagnostic_fail("gradle_catalog_bundle_missing", "requirements", "Version catalog has no bundle `" + alias + "`; available bundles: " + ", ".join(sorted(bundles)), "Choose an existing bundle alias")
                roots.extend([_gradle_catalog_requirement(catalog, library) for library in bundles[alias]])
            continue
        if type(requirement) != "string":
            _diagnostic_fail("gradle_requirement_invalid", "requirements", "A requirement must be a native coordinate or dependency record", "Use group:name:version, a group/module/version record or a catalog reference")
        parts = requirement.split(":")
        if len(parts) != 3 or not all(parts):
            _diagnostic_fail("gradle_requirement_invalid", "requirements", "Requirement `" + requirement + "` is not group:name:version", "Declare exact native Maven coordinates")
        roots.append({"group": parts[0], "module": parts[1], "version": {"requires": parts[2]}})
    return {"roots": roots, "constraints": constraints, "observations": observations}

def _gradle_selection_closure(ctx, roots, selected, attributes):
    requests = {}
    order = []
    variants = {}
    observations = []
    problems = []
    queue = []
    enqueued = {}
    visited = {}
    metadata = {}
    for root in roots:
        module, version = _gradle_selection_requirement(root)
        requests.setdefault(module, []).append(version)
        if module not in order:
            order.append(module)
        _gradle_enqueue_context(queue, enqueued, _gradle_dependency_context(module, root, attributes, []))
    index = 0
    for _ in range(10000):
        if index >= len(queue):
            break
        context = queue[index]
        index += 1
        module = context["module"]
        if not selected.get(module) or context["key"] in visited:
            continue
        visited[context["key"]] = True
        coordinate = module + ":" + selected[module]
        if coordinate not in metadata:
            path = (ctx["attr"].get("module_metadata") or {}).get(coordinate) or (ctx["attr"].get("pom_metadata") or {}).get(coordinate)
            if path:
                observations.append(path)
            metadata[coordinate] = _gradle_selection_metadata(ctx, coordinate)
        loaded = metadata[coordinate]
        observations.extend(loaded.get("observations") or [])
        if loaded.get("error"):
            problems.append(loaded)
            continue
        chosen = _gradle_selection_variant(loaded["metadata"], context["attributes"])
        if chosen.get("error"):
            problems.append(chosen)
            continue
        variant = chosen["variant"]
        combined = variants.setdefault(module, {"name": variant["name"], "names": [], "files": []})
        if variant["name"] not in combined["names"]:
            combined["names"].append(variant["name"])
        for file in variant.get("files") or []:
            if file not in combined["files"]:
                combined["files"].append(file)
        for dependency in variant.get("dependencies", []):
            child, version = _gradle_selection_requirement(dependency)
            if _gradle_excluded(child, context["excludes"]):
                continue
            requests.setdefault(child, []).append(version)
            if child not in order:
                order.append(child)
            _gradle_enqueue_context(queue, enqueued, _gradle_dependency_context(child, dependency, attributes, context["excludes"]))
        for constraint in variant.get("dependencyConstraints", []):
            child, version = _gradle_selection_requirement(constraint)
            if _gradle_excluded(child, context["excludes"]):
                continue
            requests.setdefault(child, []).append(version)
    if index < len(queue):
        _diagnostic_fail("gradle_resolution_limit", "requirements", "Resolution exceeds 10000 dependency contexts", "Reduce the selected configuration closure")
    return {"requests": requests, "order": order, "variants": variants, "observations": observations, "problems": problems}

def _gradle_select_configuration(ctx, requirements, attributes, locked):
    declarations = _gradle_selection_roots(ctx, requirements)
    roots = declarations["roots"]
    constraints = {}
    for constraint in declarations["constraints"]:
        module, version = _gradle_selection_requirement(constraint)
        constraints.setdefault(module, []).append(version)
    selected = {}
    observations = {path: True for path in declarations["observations"]}
    seen = []
    for _ in range(1024):
        closure = _gradle_selection_closure(ctx, roots, selected, attributes)
        pending = [problem for problem in closure["problems"] if problem.get("coordinate")]
        for path in closure["observations"]:
            observations[path] = True
        next_selected = {}
        conflicts = []
        for module in closure["order"]:
            requests = list(closure["requests"][module]) + constraints.get(module, [])
            if module in locked:
                requests.append({"strictly": locked[module]})
            candidates = _gradle_conflict_matches([request.get("strictly") or request["requires"] for request in requests if request.get("strictly") or request.get("requires")])
            statuses = {}
            if len(candidates) > 1:
                for version in candidates:
                    loaded = _gradle_selection_metadata(ctx, module + ":" + version)
                    if loaded.get("error"):
                        if ctx.get("_gradle_acquiring") and loaded.get("coordinate"):
                            pending.append(loaded)
                            continue
                        _diagnostic_fail(loaded["code"], "module_metadata", loaded["error"], "Declare trusted metadata for every conflict candidate")
                    for path in loaded.get("observations") or [loaded["path"]]:
                        observations[path] = True
                    statuses[version] = (loaded["metadata"]["component"].get("attributes") or {}).get("org.gradle.status", "integration")
            choice = _gradle_choose_version(module, requests, selected.get(module), statuses)
            next_selected[module] = choice["version"]
            if choice["error"]:
                conflicts.append(choice["error"])
        if ctx.get("_gradle_acquiring") and pending:
            return {"pending": pending}
        if next_selected == selected:
            if conflicts:
                _diagnostic_fail("gradle_version_conflict", "requirements", "; ".join(conflicts), "Align the declared requirements, constraints and lock state")
            if closure["problems"]:
                problem = closure["problems"][0]
                _diagnostic_fail(problem["code"], "module_metadata", problem["error"], "Declare compatible metadata for the selected component")
            closure["selected"] = selected
            closure["observations"] = sorted(observations)
            return closure
        if next_selected in seen:
            _diagnostic_fail("gradle_resolution_cycle_unsupported", "requirements", "Selection repeats an earlier state; conflict history for this cyclic graph is not supported", "Resolve this configuration with native Gradle until conflict-history semantics are implemented")
        seen.append(dict(selected))
        selected = next_selected
    _diagnostic_fail("gradle_resolution_limit", "requirements", "Selection did not converge within 1024 rounds", "Inspect conflicting or cyclic version requirements")

def _gradle_selection_verification(ctx):
    path = ctx["attr"].get("verification_metadata") or "gradle/verification-metadata.xml"
    if path in ctx["files"]:
        return _gradle_verification_metadata(ctx["files"][path])
    if any([_gradle_selection_roots(ctx, requirements)["roots"] for requirements in ctx["attr"]["requirements"].values()]):
        _diagnostic_fail("gradle_verification_metadata_missing", "verification_metadata", "Selection requires native artifact trust metadata", _GRADLE_LOCK_REPAIR)
    return {"components": {}, "verify_metadata": True}

def _gradle_selection_resolver(ctx):
    ctx = dict(ctx)
    attrs = ctx["attr"]
    for override in ["libraries", "artifacts", "artifact_urls"]:
        if attrs.get(override):
            _diagnostic_fail("gradle_selection_override_unsupported", override, "`" + override + "` belongs to locked artifact import, not metadata selection", "Declare native requirements and selected artifact identities in module metadata")
    requirements = attrs["requirements"]
    verification_path = attrs.get("verification_metadata") or "gradle/verification-metadata.xml"
    ctx["_gradle_verification"] = _gradle_selection_verification(ctx)
    verification = ctx["_gradle_verification"]["components"]
    lockfile_path = attrs.get("lockfile") or "gradle.lockfile"
    lock_mode = attrs.get("lock_mode") or "locked"
    if lock_mode not in ["locked", "update"]:
        _diagnostic_fail("gradle_lock_mode_invalid", "lock_mode", "Unknown lock mode `" + lock_mode + "`", "Use locked or update")
    if lock_mode == "locked" and lockfile_path not in ctx["files"]:
        _diagnostic_fail("gradle_lockfile_missing", "lockfile", "Locked selection requires the native lockfile", "Declare the lockfile in srcs or explicitly select update mode")
    locks = _gradle_lockfile_entries(ctx["files"].get(lockfile_path) or "", lockfile_path)[1] if lock_mode == "locked" else {}
    owner = ctx["label"]["name"]
    configurations = attrs.get("configurations") or sorted(requirements)
    repositories = [repository.rstrip("/") for repository in attrs.get("repositories", _GRADLE_DEFAULT_REPOSITORIES)] if not ctx.get("_gradle_acquiring") else []
    targets = {}
    classpaths = []
    for configuration in configurations:
        if configuration not in requirements:
            _diagnostic_fail("gradle_configuration_missing", "configurations", "No requirements for `" + configuration + "`", "Declare requirements for the selected configuration")
        locked = {}
        if lock_mode == "locked":
            if configuration not in locks:
                _diagnostic_fail("gradle_configuration_unlocked", "lockfile", "Configuration `" + configuration + "` has no lock state", "Generate its native lock state or select update mode")
            for coordinate in locks[configuration]:
                parts = coordinate.split(":")
                module = parts[0] + ":" + parts[1]
                if module in locked and locked[module] != parts[2]:
                    _diagnostic_fail("gradle_lock_state_invalid", "lockfile", "Configuration locks multiple versions of `" + module + "`", "Repair the native lock state")
                locked[module] = parts[2]
        attributes = (attrs.get("configuration_attributes") or {}).get(configuration)
        if not attributes:
            _diagnostic_fail("gradle_configuration_attributes_missing", "configuration_attributes", "Selection requires explicit attributes for `" + configuration + "`", "Declare native consumer attributes, including org.gradle.usage")
        closure = _gradle_select_configuration(ctx, requirements[configuration], attributes, locked)
        if closure.get("pending"):
            return closure
        if lock_mode == "locked" and sorted(locked) != sorted(closure["selected"]):
            _diagnostic_fail("gradle_lockfile_stale", "lockfile", "Locked components differ from the selected closure for `" + configuration + "`", "Update the native lock state explicitly")
        affected = _unique(([verification_path] if verification_path in ctx["files"] else []) + ([lockfile_path] if lockfile_path in ctx["files"] else []) + sorted(closure["observations"]) + ctx.get("_gradle_declaration_inputs", []))
        deps = []
        for module in closure["order"]:
            version = closure["selected"][module]
            coordinate = module + ":" + version
            group, name = module.split(":")
            variant = closure["variants"][module]
            files = variant.get("files") or []
            if len(files) > 1:
                _diagnostic_fail("gradle_variant_unsupported", "module_metadata", "Multiple files in selected variant `" + variant["name"] + "`", "Use a supported single-JAR variant")
            file = files[0] if files else {}
            filename = file.get("name") or ""
            url = file.get("url") or ""
            if files and (type(filename) != "string" or not filename or type(url) != "string" or not url):
                _diagnostic_fail("gradle_metadata_invalid", "module_metadata", "A native artifact entry requires nonempty name and url strings", "Repair the native module metadata")
            if filename and (not (filename.endswith(".jar") or filename.endswith(".aar")) or "/" in filename or "\\" in filename):
                _diagnostic_fail("gradle_artifact_unsupported", "module_metadata", "Selected artifact `" + filename + "` is not a JAR or AAR filename", "Use supported JAR or AAR variants")
            if filename.endswith(".aar") and ctx.get("_gradle_java_compilation"):
                _diagnostic_fail("gradle_compile_artifact_unsupported", "module_metadata", "Native Java compilation does not extract classes from `" + filename + "`", "Use a JVM JAR variant or an explicit Android graph with AAR transformations")
            if filename and (not url or "/" in url or "\\" in url or "?" in url or "#" in url):
                _diagnostic_fail("gradle_artifact_url_unsupported", "module_metadata", "Selected artifact URL `" + url + "` requires repository-relative URL resolution", "Use a filename-relative artifact URL")
            trusted = ((verification.get(module) or {}).get(version) or {}).get(filename) or {}
            algorithm, digest = _gradle_integrity(trusted) if filename else ("", "")
            if filename and not digest:
                _diagnostic_fail("gradle_artifact_unverified", "verification_metadata", "No trusted checksum for `" + coordinate + "/" + filename + "`", _GRADLE_LOCK_REPAIR)
            if algorithm in file and file[algorithm].lower() != digest:
                _diagnostic_fail("gradle_metadata_integrity_conflict", "module_metadata", "Artifact metadata conflicts with native verification trust", "Investigate repository metadata before updating trust")
            identity = _json_encode([coordinate, sorted(variant["names"]), filename])
            prefix = owner + ".configuration." + configuration if ctx.get("_gradle_acquiring") else owner
            target_name = prefix + ".module-" + content_sha256(identity)
            deps.append("./" + target_name)
            artifact_attrs = {"group": group, "module": name, "version": version, "file": filename, "integrity": {algorithm: digest} if filename else {}, "urls": [repository + "/" + group.replace(".", "/") + "/" + name + "/" + version + "/" + url for repository in repositories] if filename else [], "_affected_srcs": affected}
            if ctx.get("_gradle_acquiring") and filename:
                artifact_attrs["urls"] = [ctx["_gradle_repository_origins"][coordinate] + url]
            if target_name in targets:
                artifact_attrs["_affected_srcs"] = sorted({path: True for path in targets[target_name]["attrs"]["_affected_srcs"] + affected})
            targets[target_name] = {"name": target_name, "kind": "maven_artifact", "attrs": artifact_attrs}
        classpaths.append({"name": owner + ".configuration." + configuration, "kind": "gradle_classpath", "deps": deps, "attrs": {"configuration": configuration, "_selected_coordinates": sorted([module + ":" + version for module, version in closure["selected"].items()]), "_affected_srcs": affected}})
    ordered_targets = sorted(targets.values(), key = _gradle_selection_target_order)
    return {"targets": ordered_targets + classpaths, "roots": [target["name"] for target in classpaths]}

def _gradle_selection_target_order(target):
    attrs = target["attrs"]
    return attrs["group"] + ":" + attrs["module"] + ":" + attrs["version"] + "/" + attrs["file"]
