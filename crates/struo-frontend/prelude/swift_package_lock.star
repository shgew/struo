def _swiftpm_lock_json(value, depth = 0):
    indent = "  " * depth
    child_indent = indent + "  "
    if type(value) == "dict":
        if not value:
            return "{}"
        return "{\n" + ",\n".join([child_indent + _json_string(key) + " : " + _swiftpm_lock_json(value[key], depth + 1) for key in sorted(value)]) + "\n" + indent + "}"
    if type(value) == "list":
        if not value:
            return "[\n" + indent + "]"
        return "[\n" + ",\n".join([child_indent + _swiftpm_lock_json(item, depth + 1) for item in value]) + "\n" + indent + "]"
    return _json_encode(value)

def _swiftpm_lock_pin(pin, previous, schema):
    for key in ["identity", "kind", "location", "lock_location", "version", "branch", "revision", "originalLocation", "package_name", "raw_identity"]:
        if key in pin and pin[key] != None and type(pin[key]) != "string":
            fail("Package.resolved pin field `" + key + "` must be a string")
    location = pin.get("lock_location") or pin.get("location") or ""
    kind = pin.get("kind") or ("localSourceControl" if location.startswith("/") else "remoteSourceControl")
    if kind not in ["localSourceControl", "remoteSourceControl", "registry"]:
        fail("cannot write Package.resolved pin of kind `" + kind + "`")
    if kind == "localSourceControl" and not location.startswith("/"):
        fail("local source-control Package.resolved locations must be absolute")
    if pin.get("version") and _swiftpm_parse_version(pin["version"]) == None:
        fail("invalid Package.resolved version `" + pin["version"] + "`")
    if schema == 1 and kind == "registry":
        fail("registry dependencies require Package.resolved schema version 2 or 3")
    if not pin.get("version") and (kind == "registry" or not pin.get("revision")):
        fail("Package.resolved pin `" + pin["identity"] + "` has no immutable state")
    if kind != "registry" and not pin.get("revision"):
        fail("source-control pin `" + pin["identity"] + "` has no revision")
    if pin.get("version") and pin.get("branch"):
        fail("Package.resolved pin cannot select both a version and a branch")
    old_location = previous.get("repositoryURL") if schema == 1 else previous.get("location")
    if kind != "localSourceControl" and old_location and _swiftpm_canonical_location(old_location) == _swiftpm_canonical_location(location):
        location = old_location
    record = dict(previous)
    state = {key: value for key, value in (previous.get("state") or {}).items() if key not in ["version", "branch", "revision"]}
    if schema == 1:
        record["package"] = pin.get("package_name") or previous.get("package") or pin.get("raw_identity") or pin["identity"]
        record["repositoryURL"] = location
        state.update({key: pin.get(key) or None for key in ["version", "branch", "revision"]})
    else:
        record.update({"identity": pin["identity"].lower(), "kind": kind, "location": "" if kind == "registry" else location})
        for key in ["version", "branch", "revision"]:
            if pin.get(key):
                state[key] = pin[key]
        if "originalLocation" in pin:
            record["originalLocation"] = pin["originalLocation"]
    record["state"] = state
    return record

def _swiftpm_lock_update(pins, previous = None, tools_version = "6.0.0", origin_hash = None, mirrors = {}):
    if origin_hash != None and type(origin_hash) != "string":
        fail("Package.resolved origin hash must be a string")
    pins = [pin for pin in pins if not pin.get("path")]
    if not pins:
        return {"state": "absent"}
    old = json_decode(previous) if previous != None else None
    prior = {}
    if old != None:
        for pin, record in zip(_swiftpm_resolved_pins(old, mirrors = mirrors), _swiftpm_resolved_raw_pins(old)):
            prior[pin["identity"]] = record
    selected = {}
    for pin in pins:
        identity = pin["identity"].lower()
        if identity in selected:
            fail("Package.resolved contains duplicate identity `" + identity + "`")
        selected[identity] = dict(pin, identity = identity)
        record = prior.get(identity) or {}
        original = record.get("repositoryURL") if old != None and old["version"] == 1 else record.get("location")
        if original and mirrors.get(original) == pin.get("location") and not pin.get("lock_location"):
            selected[identity]["lock_location"] = original
        elif not pin.get("lock_location"):
            originals = sorted([original for original, effective in mirrors.items() if effective == pin.get("location")])
            if originals:
                selected[identity]["lock_location"] = originals[0]
    if old != None and sorted(selected) == sorted(prior):
        if all([_swiftpm_lock_pin(selected[identity], prior[identity], old["version"]) == prior[identity] for identity in sorted(selected)]):
            return {"state": "file", "contents": previous}
    tools = _swiftpm_parse_version(tools_version)
    if tools == None:
        fail("invalid Swift tools version `" + tools_version + "`")
    schema = 3 if tools["core"] > [5, 9, 0] else (2 if tools["core"] >= [5, 6, 0] else 1)
    same_schema = old != None and old["version"] == schema
    records = [_swiftpm_lock_pin(selected[identity], prior.get(identity) or {} if same_schema else {}, schema) for identity in sorted(selected)]
    document = dict(old) if same_schema else {}
    document["version"] = schema
    if schema == 1:
        document["object"] = dict(document.get("object") or {}, pins = records)
    else:
        document["pins"] = records
    if schema == 3:
        if origin_hash != None:
            document["originHash"] = origin_hash
        elif "originHash" in document:
            document.pop("originHash")
    return {"state": "file", "contents": _swiftpm_lock_json(document) + "\n"}
