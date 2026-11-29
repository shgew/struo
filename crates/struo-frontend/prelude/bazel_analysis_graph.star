def _bazel_analysis_module_records(selected):
    if selected.get("missing") or not selected.get("modules"):
        fail("Bazel analysis requires a settled selected module graph")
    order = selected["module_order"]
    if not order or order[0] != "<root>" or sorted(order) != sorted(selected["modules"].keys()):
        fail("Bazel analysis requires the complete native module order")
    counts = {}
    for key in order:
        module = selected["modules"][key]
        _bazel_validate_module_name(module["name"], allow_empty = key == "<root>")
        if key != "<root>":
            counts[module["name"]] = counts.get(module["name"], 0) + 1
    records = {}
    for key in order:
        module = selected["modules"][key]
        name = module["name"]
        canonical = ""
        if key != "<root>":
            canonical = name if name in ["bazel_tools", "platforms"] else name + "+" + (key.partition("@")[2] if counts[name] > 1 else "")
        records[key] = dict(module, key = key, canonical_name = canonical)
    return records

def _bazel_selected_analysis_input(selected, repositories, extensions = []):
    module_records = _bazel_analysis_module_records(selected)
    order = selected["module_order"]
    catalog = _bazel_analysis_extension_catalog(selected)
    required = {(key, index): True for entry in catalog for key, index in entry["declarations"]}
    covered = {}
    for projection in extensions:
        for module_key, index in projection.get("declarations", []):
            identity = (module_key, index)
            if identity not in required:
                fail("Bazel analysis projection does not identify an extension or repository declaration")
            if identity in covered:
                fail("Bazel analysis declaration was projected more than once")
            covered[identity] = True
    modules = []
    for key in order:
        module = module_records[key]
        name = module["name"]
        canonical = module["canonical_name"]
        if key != "<root>" and canonical not in repositories:
            fail("Selected Bazel repository has no producer: " + canonical)
        toolchains = []
        platforms = []
        for index, declaration in enumerate(module.get("extensions", [])):
            kind = declaration["kind"]
            if kind == "register_toolchains":
                toolchains.extend(declaration["attrs"]["patterns"])
            elif kind == "register_execution_platforms":
                platforms.extend(declaration["attrs"]["patterns"])
            elif (key, index) in required and (key, index) not in covered:
                fail("Bazel analysis requires a complete extension and repository-rule projection")
        modules.append({
            "key": key, "name": name, "version": module["version"],
            "repo_name": module["repo_name"], "canonical_name": canonical,
            "deps": module["deps"], "dependency_order": module.get("dependency_order", list(module["deps"].keys())), "toolchains": toolchains,
            "execution_platforms": platforms, "flag_aliases": module.get("flag_aliases", {}),
        })
    native_extensions = []
    for projection in extensions:
        _bazel_validate_analysis_extension(projection, catalog)
        tags = [{
            "module_key": tag["module_key"], "tag": tag["tag"], "dev_dependency": tag["dev_dependency"],
            "values_json": _bazel_gson_json(_bazel_encode_repo_attribute(_bazel_ordered_attributes(tag["values"], tag["attribute_order"]))),
        } for tag in projection.get("tags", [])]
        native_extensions.append(dict(projection, tags = tags))
    return {"format": 1, "modules": modules, "extensions": native_extensions, "repositories": repositories}

def _bazel_selected_repository_call(selected, repositories, extensions, canonical_name):
    document = _bazel_selected_analysis_input(selected, repositories, extensions)
    calls = [call for extension in extensions for call in extension.get("calls", []) if extension["unique_name"] + "+" + call["values"]["name"] == canonical_name]
    if len(calls) != 1:
        fail("Bazel repository evaluation requires exactly one declared direct repository call")
    if repositories.get(canonical_name, {}).get("state") != "pending":
        fail("Bazel repository evaluation requires a declared pending producer")
    call = calls[0]
    modules = _bazel_analysis_module_records(selected)
    label = _bazel_analysis_extension_label(call["label"], modules[call["module_key"]], modules)
    document["repository_evaluation"] = {
        "canonical_name": canonical_name, "original_name": call["values"]["name"],
        "declaration_owner": call["module_key"],
        "spec": {"repoRuleId": label + "%" + call["name"], "attributes": _bazel_encode_repo_attribute(call["values"])},
    }
    return document

def _bazel_selected_extension_repository(selected, repositories, extensions, evaluated, canonical_name):
    if evaluated.get("format") != 1:
        fail("Invalid Bazel extension result")
    matches = [entry for entry in extensions if entry["unique_name"] == evaluated.get("unique_name") and not entry.get("calls")]
    if len(matches) != 1:
        fail("Bazel extension result requires one declared regular extension")
    extension = matches[0]
    specs = evaluated["generatedRepoSpecs"]
    encoded = evaluated["repositorySpecsJson"]
    if sorted(specs.keys()) != sorted(encoded.keys()) or any([type(value) != "string" or json_decode(value) != specs[name] for name, value in encoded.items()]):
        fail("Bazel extension result has inconsistent specification encodings")
    names = {}
    for name in sorted(specs.keys()):
        _bazel_analysis_repository_name(name)
        names[extension["unique_name"] + "+" + name] = name
    if names != evaluated["canonicalRepositories"] or canonical_name not in names:
        fail("Bazel extension result has inconsistent canonical repositories")
    for name in names:
        if name not in repositories:
            fail("Generated Bazel repository has no producer: " + name)
    if repositories[canonical_name]["state"] != "pending":
        fail("Bazel repository evaluation requires a declared pending producer")
    projections = [dict(entry, repositories = sorted(specs.keys())) if entry["unique_name"] == extension["unique_name"] else entry for entry in extensions]
    document = _bazel_selected_analysis_input(selected, repositories, projections)
    document["repository_evaluation"] = {"canonical_name": canonical_name, "spec_json": encoded[names[canonical_name]]}
    return document

def _bazel_selected_analysis_metadata(selected):
    if selected.get("missing") or not selected.get("modules"):
        fail("Bazel analysis requires a settled selected module graph")
    modules = selected["modules"]
    repositories = {}
    versions = {}
    for key, module in modules.items():
        _bazel_validate_module_name(module["name"], allow_empty = key == "<root>")
        if key == "<root>":
            continue
        name = module["name"]
        version = _bazel_version(module["version"])
        if not version and name != "bazel_tools":
            fail("Bazel selected analysis cannot preserve an empty declared version for " + name)
        versions.setdefault(name, []).append(version)
    for key, module in modules.items():
        if key == "<root>":
            continue
        name = module["name"]
        version = module["version"]
        repositories[key] = name if name in ["bazel_tools", "platforms"] else name + "+" + (version if len(versions[name]) > 1 else "")
    files = {"registry/bazel_registry.json": _json_encode({"module_base_path": "../metadata"})}
    for key, module in modules.items():
        if module.get("extensions"):
            fail("Bazel selected analysis metadata requires resolved extension and repository-rule projections")
        lines = ["module(name = " + repr(module["name"]) + ", version = " + repr(module["version"]) + ", repo_name = " + repr(module["repo_name"]) + ")"]
        for alias, child in module["deps"].items():
            dependency = modules[child]
            if dependency["name"] == "bazel_tools":
                if alias != "bazel_tools":
                    fail("Bazel selected analysis cannot alias the built-in bazel_tools module")
                continue
            lines.append("bazel_dep(name = " + repr(dependency["name"]) + ", version = " + repr(dependency["version"]) + ", repo_name = " + repr(alias) + ")")
        if key == "<root>":
            for name in sorted(versions.keys()):
                selected_versions = sorted(versions[name], key = _bazel_version_key)
                if len(selected_versions) > 1:
                    lines.append("multiple_version_override(module_name = " + repr(name) + ", versions = " + repr(selected_versions) + ")")
                elif selected_versions == [""]:
                    lines.append("local_path_override(module_name = " + repr(name) + ", path = " + repr("../metadata/" + repositories[name + "@"]) + ")")
            path = "workspace/MODULE.bazel"
        else:
            version = module["version"]
            repository = repositories[key]
            files["metadata/" + repository + "/MODULE.bazel"] = "\n".join(lines) + "\n"
            if not version:
                continue
            path = "registry/modules/" + module["name"] + "/" + version + "/MODULE.bazel"
            files[path.rpartition("/")[0] + "/source.json"] = _json_encode({"type": "local_path", "path": repository})
        files[path] = "\n".join(lines) + "\n"
    return {"files": files, "repositories": repositories}
