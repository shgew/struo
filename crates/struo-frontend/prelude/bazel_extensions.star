_BAZEL_EXTENSION_PREAMBLE = '''
_struo_metadata_values = []

def _struo_attribute(kind, default = None, mandatory = False, values = [], **kwargs):
    if kwargs:
        fail("Unsupported extension attribute options: " + str(kwargs.keys()))
    return {"type": kind, "default": default, "mandatory": mandatory, "values": values}

def _struo_string(default = "", **kwargs):
    return _struo_attribute("string", default = default, **kwargs)

def _struo_bool(default = False, **kwargs):
    return _struo_attribute("bool", default = default, **kwargs)

def _struo_int(default = 0, **kwargs):
    return _struo_attribute("int", default = default, **kwargs)

def _struo_string_list(default = [], **kwargs):
    return _struo_attribute("string_list", default = default, **kwargs)

def _struo_string_dict(default = {}, **kwargs):
    return _struo_attribute("string_dict", default = default, **kwargs)

attr = struct(string = _struo_string, bool = _struo_bool, int = _struo_int, string_list = _struo_string_list, string_dict = _struo_string_dict)

def tag_class(attrs = {}, doc = ""):
    return struct(attrs = attrs)

def module_extension(implementation, tag_classes = {}, doc = "", environ = [], os_dependent = False, arch_dependent = False, **kwargs):
    if kwargs:
        fail("Unsupported module_extension options: " + str(kwargs.keys()))
    return struct(implementation = implementation, tag_classes = tag_classes, environ = environ, os_dependent = os_dependent, arch_dependent = arch_dependent)

def _struo_repo_name(name):
    alphanumeric = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789"
    if type(name) != "string" or not name or name[0] not in alphanumeric or any([c not in alphanumeric + "_.-" for c in name.elems()]):
        fail("Invalid Bazel repository name: " + str(name))

def _struo_http(rule, attrs):
    _struo_repo_name(attrs.get("name"))
    kinds = {"name": "string", "url": "string", "urls": "list", "sha256": "string", "integrity": "string", "canonical_id": "string"}
    if rule == "http_archive":
        kinds.update({"strip_prefix": "string", "type": "string"})
    elif rule == "http_file":
        kinds.update({"downloaded_file_path": "string", "executable": "bool"})
    else:
        kinds["downloaded_file_name"] = "string"
    normalized = {}
    for name, value in attrs.items():
        if name not in kinds:
            fail("Unsupported Bazel HTTP repository attribute: " + name)
        if value == None:
            continue
        if type(value) != kinds[name] or (name == "urls" and any([type(url) != "string" for url in value])):
            fail("Invalid Bazel HTTP repository attribute: " + name)
        normalized[name] = value
    record_intent({"repoRuleId": "@@bazel_tools//tools/build_defs/repo:http.bzl%" + rule, "attributes": normalized})

def _struo_extension_metadata(root_module_direct_deps = None, root_module_direct_dev_deps = None, reproducible = False, facts = {}):
    if type(reproducible) != "bool" or type(facts) != "dict" or any([type(key) != "string" for key in facts]):
        fail("Invalid Bazel extension metadata types")
    regular = root_module_direct_deps
    dev = root_module_direct_dev_deps
    if regular == "all" or dev == "all":
        if not ((regular == "all" and dev == []) or (dev == "all" and regular == [])):
            fail("Bazel extension metadata all requires the other dependency list to be empty")
    elif regular != None or dev != None:
        if type(regular) not in ["list", "tuple"] or type(dev) not in ["list", "tuple"]:
            fail("Bazel extension metadata dependency lists must both be specified")
        seen = {}
        for name in list(regular) + list(dev):
            _struo_repo_name(name)
            if name in seen:
                fail("Duplicate Bazel extension metadata dependency: " + name)
            seen[name] = True
    metadata = opaque_record({})
    _struo_metadata_values.append((metadata, {"root_module_direct_deps": list(regular) if type(regular) in ["list", "tuple"] else regular, "root_module_direct_dev_deps": list(dev) if type(dev) in ["list", "tuple"] else dev, "reproducible": reproducible, "facts": _struo_normalize_facts(facts)}))
    return metadata

def _struo_metadata(result):
    if result == None:
        return None
    for metadata, values in _struo_metadata_values:
        if metadata == result:
            return values
    fail("Bazel extension implementation must return extension_metadata or None")

def _struo_normalize_facts(value, remaining_depth = 7):
    if remaining_depth < 0:
        fail("Bazel facts cannot be nested more than 7 levels deep")
    kind = type(value)
    if value == None or kind in ["string", "bool", "int", "float"]:
        return value
    if kind in ["list", "tuple"]:
        return [_struo_normalize_facts(item, remaining_depth - 1) for item in value]
    if kind == "dict":
        if any([type(key) != "string" for key in value]):
            fail("Bazel facts keys must be strings")
        return {key: _struo_normalize_facts(value[key], remaining_depth - 1) for key in sorted(value.keys())}
    fail("Unsupported Bazel facts type: " + kind)
'''

_BAZEL_HTTP_EXTENSION_SHIM = '''
def http_archive(**attrs):
    _struo_http("http_archive", attrs)

def http_file(**attrs):
    _struo_http("http_file", attrs)

def http_jar(**attrs):
    _struo_http("http_jar", attrs)
'''

_BAZEL_EXTENSION_CONTEXT = '''
def _struo_module(record):
    return struct(name = record["name"], version = record["version"], is_root = record["is_root"], tags = struct(**{name: [opaque_record(attrs) for attrs in tags] for name, tags in record["tags"].items()}))

struo_ctx = struct(modules = [_struo_module(record) for record in struo_modules], facts = opaque_lookup(_struo_normalize_facts(struo_facts)))
'''

def _bazel_extension_sources(source, loads):
    modules = dict(loads)
    modules["struo_extension"] = source
    for label in ["@bazel_tools//tools/build_defs/repo:http.bzl", "@@bazel_tools//tools/build_defs/repo:http.bzl"]:
        modules[label] = _BAZEL_HTTP_EXTENSION_SHIM
    return modules

def _bazel_extension_schema(source, symbol, loads = {}, load_aliases = {}):
    if not symbol or any([c not in _BAZEL_VERSION_ALPHANUMERIC + "_" for c in symbol.elems()]) or symbol[0] in "0123456789":
        fail("Invalid Bazel extension symbol: " + symbol)
    result = evaluate_starlark(
        'load("struo_extension", struo_extension = ' + _json_string(symbol) + ')\nstruo_schema = {name: tag.attrs for name, tag in struo_extension.tag_classes.items()}\nstruo_policy = {"environ": struo_extension.environ, "os_dependent": struo_extension.os_dependent, "arch_dependent": struo_extension.arch_dependent}',
        bindings = {},
        exports = ["struo_schema", "struo_policy"],
        modules = _bazel_extension_sources(source, loads),
        load_aliases = load_aliases,
        module_preamble = _BAZEL_EXTENSION_PREAMBLE,
        recording = True,
    )
    if result["records"]:
        fail("Bazel repository rules must be called from an extension implementation")
    return {"tags": result["exports"]["struo_schema"], "policy": result["exports"]["struo_policy"]}

def _bazel_extension_tag_values(schema, values):
    values = {name: value for name, value in values.items() if value != None}
    unknown = [name for name in values.keys() if name not in schema]
    if unknown:
        fail("Unknown Bazel extension tag attributes: " + str(unknown))
    result = {}
    for name, spec in schema.items():
        if spec["mandatory"] and name not in values:
            fail("Missing mandatory Bazel extension tag attribute: " + name)
        value = values.get(name, spec["default"])
        kind = spec["type"]
        if kind == "bool" and type(value) == "int" and value in [0, 1]:
            value = bool(value)
        valid = type(value) == kind
        if kind == "int":
            valid = valid and value >= -2147483648 and value <= 2147483647
        elif kind == "string_list":
            valid = type(value) in ["list", "tuple"] and all([type(item) == "string" for item in value])
            value = list(value) if valid else value
        elif kind == "string_dict":
            valid = type(value) == "dict" and all([type(k) == "string" and type(v) == "string" for k, v in value.items()])
        if not valid or (spec["values"] and value not in spec["values"]):
            fail("Invalid Bazel extension tag attribute: " + name)
        result[name] = value
    return result

def _bazel_evaluate_extension(source, symbol, modules, loads = {}, facts = {}, load_aliases = {}):
    if type(facts) != "dict":
        fail("Bazel facts must be a dictionary")
    contract = _bazel_extension_schema(source, symbol, loads, load_aliases)
    policy = contract["policy"]
    if policy["environ"] or policy["os_dependent"] or policy["arch_dependent"]:
        fail("Bazel extension requires declared environment or platform evaluation inputs")
    normalized = []
    for module in modules:
        tags = {}
        for name, schema in contract["tags"].items():
            tags[name] = [_bazel_extension_tag_values(schema, values) for values in module["tags"].get(name, [])]
        if any([name not in tags for name in module["tags"].keys()]):
            fail("Unknown Bazel extension tag class")
        normalized.append(dict(module, tags = tags))
    sources = _bazel_extension_sources(source, loads)
    sources["struo_context"] = "struo_modules = " + repr(normalized) + "\nstruo_facts = " + repr(facts) + "\n" + _BAZEL_EXTENSION_CONTEXT
    result = evaluate_starlark(
        'load("struo_extension", struo_extension = ' + _json_string(symbol) + ')\nload("struo_context", struo_frozen_context = "struo_ctx")\nstruo_ctx = struct(modules = struo_frozen_context.modules, facts = struo_frozen_context.facts, extension_metadata = _struo_extension_metadata)\nstruo_result = struo_extension.implementation(struo_ctx)\nstruo_metadata = _struo_metadata(struo_result)',
        bindings = {},
        preamble = _BAZEL_EXTENSION_PREAMBLE,
        exports = ["struo_metadata"],
        modules = sources,
        load_aliases = load_aliases,
        module_preamble = _BAZEL_EXTENSION_PREAMBLE,
        recording = True,
    )
    repositories = {}
    for record in result["records"]:
        attrs = record["attributes"]
        name = attrs.get("name")
        if not name or name in repositories:
            fail("Invalid or duplicate Bazel extension repository name: " + str(name))
        repositories[name] = dict(record, attributes = {key: _bazel_encode_repo_attribute(value) for key, value in attrs.items() if key != "name"})
    return {"repositories": repositories, "metadata": result["exports"]["struo_metadata"]}
