def _bazel_analysis_extension_label(label, owner, modules):
    repository = owner["canonical_name"]
    if label.startswith("@@"):
        repository, separator, path = label[2:].partition("//")
        if not separator or repository not in [module["canonical_name"] for module in modules.values()]:
            fail("Bazel analysis extension label does not match a selected module")
    elif label.startswith("@//"):
        if owner["canonical_name"]:
            fail("Bazel analysis extension label @// is visible only from the root module; use @@// for canonical main")
        repository = ""
        path = label[3:]
    elif label.startswith("@"):
        alias, separator, path = label[1:].partition("//")
        if not separator:
            fail("Bazel analysis extension label requires an explicit package")
        if alias != owner["repo_name"]:
            key = owner["deps"].get(alias)
            if key == None:
                fail("Bazel analysis extension label requires a selected module alias")
            repository = modules[key]["canonical_name"]
    elif label.startswith("//"):
        path = label[2:]
    elif label.startswith(":"):
        path = label
    else:
        fail("Bazel analysis extension label requires an explicit package and target")
    if ":" not in path:
        fail("Bazel analysis extension label shorthand is not implemented")
    return "@@" + repository + "//" + path

def _bazel_analysis_repository_name(name):
    if type(name) != "string" or not name or name[0] not in _BAZEL_VERSION_ALPHANUMERIC or any([c not in _BAZEL_VERSION_ALPHANUMERIC + "_.-" for c in name.elems()]):
        fail("Invalid Bazel repository name: " + str(name))

def _bazel_analysis_declaration_label(label, owner, is_root):
    if label.startswith("@@"):
        return label[1:]
    if label.startswith("@") and not (is_root and label.startswith("@//")):
        return label
    path = label[1:] if label.startswith("@//") else label
    return "@" + owner["repo_name"] + (path if path.startswith("//") else "//" + path)

def _bazel_analysis_detach(value):
    if type(value) == "dict":
        return {key: _bazel_analysis_detach(item) for key, item in value.items()}
    if type(value) == "list":
        return [_bazel_analysis_detach(item) for item in value]
    if type(value) == "tuple":
        return tuple([_bazel_analysis_detach(item) for item in value])
    return value

def _bazel_analysis_extension_catalog(selected):
    modules = _bazel_analysis_module_records(selected)
    catalog = {}
    proxies = {}
    for key, module in modules.items():
        local_names = {name: True for name in module["deps"]}
        local_names.update({name: True for name in module.get("reserved_repo_names", [])})
        if module["repo_name"]:
            local_names[module["repo_name"]] = True
        imported = {}
        for index, call in enumerate(module.get("extensions", [])):
            kind = call["kind"]
            attrs = call["attrs"]
            if kind in ["register_toolchains", "register_execution_platforms"]:
                continue
            if kind in ["use_extension", "use_repo_rule", "repository_rule"]:
                if kind == "use_extension":
                    label = _bazel_analysis_extension_label(attrs["extension_bzl_file"], module, modules)
                    name = attrs["extension_name"]
                    isolation = (key, attrs["exported_name"]) if attrs.get("isolate") else None
                else:
                    label = "@@" + module["canonical_name"] + "//:MODULE.bazel"
                    name = attrs["repo_rule_bzl_file"] + " " + attrs["repo_rule_name"]
                    isolation = None
                identity = (label, name, isolation)
                entry = catalog.setdefault(identity, {"label": label, "name": name, "declarations": [], "usages": [], "tags": [], "calls": [], "repositories": [], "overrides": {}})
                if isolation != None:
                    entry["isolation"] = {"module_key": key, "exported_name": isolation[1]}
                if kind == "use_extension":
                    proxy = {"module_key": key, "imports": {}, "dev_dependency": attrs.get("dev_dependency", False), "declaration_label": _bazel_analysis_declaration_label(attrs["extension_bzl_file"], module, key == "<root>")}
                    entry["usages"].append(proxy)
                    proxies[(key, attrs["usage"])] = (entry, proxy, identity)
                elif kind == "repository_rule":
                    values = _bazel_analysis_detach(_bazel_ordered_attributes(attrs["values"], attrs["attribute_order"]))
                    name = values.get("name")
                    _bazel_analysis_repository_name(name)
                    if name in local_names:
                        fail("Duplicate Bazel repository alias: " + name)
                    local_names[name] = True
                    values.pop("dev_dependency", None)
                    entry["repositories"].append(name)
                    entry["usages"].append({"module_key": key, "imports": {name: name}, "dev_dependency": attrs.get("dev_dependency", False)})
                    entry["calls"].append({"module_key": key, "label": attrs["repo_rule_bzl_file"], "name": attrs["repo_rule_name"], "values": values})
            elif kind in ["use_repo", "extension_tag"]:
                proxy_key = (key, attrs["usage"])
                if proxy_key not in proxies:
                    fail("Bazel extension declaration has no owning usage")
                entry, proxy, identity = proxies[proxy_key]
                if kind == "extension_tag":
                    entry["tags"].append(dict(_bazel_analysis_detach(attrs), module_key = key, dev_dependency = proxy["dev_dependency"]))
                else:
                    imports = [[name, name] for name in attrs["imports"]] + [[alias, name] for alias, name in attrs["renamed"].items()]
                    for alias, name in imports:
                        _bazel_analysis_repository_name(alias)
                        _bazel_analysis_repository_name(name)
                        if alias in local_names or (identity, name) in imported:
                            fail("Duplicate Bazel repository alias or extension import: " + alias)
                        local_names[alias] = True
                        imported[(identity, name)] = True
                        proxy["imports"][alias] = name
            else:
                fail("Bazel analysis repository overrides and injections are not implemented")
            entry["declarations"].append([key, index])
    entries = [entry for entry in catalog.values() if entry["usages"]]
    used_names = {}
    for entry in entries:
        owner = entry["label"][2:].partition("//")[0]
        symbol = entry["name"].rpartition(" ")[2]
        for attempt in range(1, len(entries) + 2):
            suffix = "" if attempt == 1 else str(attempt)
            isolation = entry.get("isolation")
            if isolation == None:
                candidate = owner + "+" + symbol + suffix
            else:
                key = isolation["module_key"]
                name, _, version = key.partition("@") if key != "<root>" else ("", "", "")
                candidate = owner + "+_" + symbol + suffix + "+" + name + "+" + version + "+" + isolation["exported_name"]
            if candidate not in used_names:
                entry["unique_name"] = candidate
                used_names[candidate] = True
                break
    return entries

def _bazel_validate_analysis_extension(projection, catalog):
    entries = [entry for entry in catalog if entry["declarations"] == projection["declarations"]]
    if len(entries) != 1:
        fail("Bazel analysis projection does not match its complete declaration group")
    expected = entries[0]
    for field in ["label", "name", "unique_name", "isolation", "overrides"]:
        if projection.get(field) != expected.get(field):
            fail("Bazel analysis projection does not match its declared " + field)
    for field in ["calls", "tags"]:
        if projection.get(field, []) != expected[field]:
            fail("Bazel analysis projection does not match its declared " + field)
    actual = [{"module_key": usage["module_key"], "imports": usage["imports"], "dev_dependency": usage.get("dev_dependency", False)} for usage in projection["usages"]]
    expected_usages = [{key: value for key, value in usage.items() if key != "declaration_label"} for usage in expected["usages"]]
    if actual != expected_usages:
        fail("Bazel analysis projection does not match its declared imports and usage owners")
    if [usage.get("declaration_label") for usage in projection["usages"]] != [usage.get("declaration_label") for usage in expected["usages"]]:
        fail("Bazel analysis projection does not match its declared usage labels")
    if expected["calls"] and projection["repositories"] != expected["repositories"]:
        fail("Bazel analysis projection does not match its direct repository names")
