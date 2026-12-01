_GRADLE_VERIFICATION_NAMESPACE = "https://schema.gradle.org/dependency-verification"

def _gradle_verification_node(name, attributes = {}, children = [], text = ""):
    return {"name": name, "attributes": dict(attributes), "children": list(children), "text": text}

def _gradle_verification_escape(value):
    return value.replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;").replace("\"", "&quot;").replace("\t", "&#x9;").replace("\n", "&#xA;").replace("\r", "&#xD;")

def _gradle_verification_xml(root):
    stack = [(root, False)]
    parts = ["<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n"]
    for _ in range(100000):
        if not stack:
            source = "".join(parts) + "\n"
            xml_decode(source)
            return source
        node, closing = stack.pop()
        name = node["name"]
        if closing:
            parts.append("</" + name + ">")
            continue
        if node["children"] and node["text"].strip():
            _diagnostic_fail("gradle_verification_unsupported", "verification_metadata", "Mixed XML content cannot be rewritten without changing its order", "Keep native element-only verification metadata")
        attributes = "".join([" " + key + "=\"" + _gradle_verification_escape(value) + "\"" for key, value in sorted(node["attributes"].items())])
        parts.append("<" + name + attributes + ">")
        parts.extend(["<!--" + comment + "-->" for comment in node.get("comments") or []])
        if not node["children"]:
            parts.append(_gradle_verification_escape(node["text"]))
        stack.append((node, True))
        stack.extend([(child, False) for child in reversed(node["children"])])
    _diagnostic_fail("gradle_verification_limit", "verification_metadata", "Verification document exceeds the rewrite node budget", "Reduce the verification document")

def gradle_verification_metadata_encode(previous, additions):
    if previous != None:
        _gradle_verification_metadata(previous)
    if not additions:
        return previous
    if len(additions) > 1024:
        _diagnostic_fail("gradle_verification_limit", "verification_additions", "Too many explicit trust additions", "Split reviewed trust updates into bounded proposals")
    root = xml_decode(previous, preserve_comments = True) if previous != None else _gradle_verification_node("verification-metadata", {"xmlns": _GRADLE_VERIFICATION_NAMESPACE}, [
        _gradle_verification_node("configuration", children = [
            _gradle_verification_node("verify-metadata", text = "true"),
            _gradle_verification_node("verify-signatures", text = "false"),
        ]),
        _gradle_verification_node("components"),
    ])
    if root["name"] != "verification-metadata":
        _diagnostic_fail("gradle_verification_metadata_invalid", "verification_metadata", "Expected a native verification-metadata root", "Repair the native document")
    containers = [child for child in root["children"] if child["name"] == "components"]
    if len(containers) != 1:
        _diagnostic_fail("gradle_verification_metadata_invalid", "verification_metadata", "Expected one components element", "Repair the native verification document")
    container = containers[0]
    components = {}
    for node in container["children"]:
        if node["name"] != "component":
            continue
        key = ":".join([node["attributes"].get(name, "") for name in ["group", "name", "version"]])
        if key in components:
            _diagnostic_fail("gradle_verification_conflict", "verification_metadata", "Duplicate native component `" + key + "`", "Consolidate duplicate component declarations before updating")
        components[key] = node
    changed = False
    count = 0
    for coordinate, files in sorted(additions.items()):
        fields = coordinate.split(":")
        if len(fields) != 3 or not all(fields) or not _gradle_lock_field_valid(coordinate) or len(coordinate) > 4096 or type(files) != "dict":
            _diagnostic_fail("gradle_verification_invalid", "verification_additions", "Invalid trust coordinate `" + coordinate + "`", "Use full group:name:version coordinates and artifact maps")
        if coordinate not in components:
            components[coordinate] = _gradle_verification_node("component", dict(zip(["group", "name", "version"], fields)))
            container["children"].append(components[coordinate])
        component = components[coordinate]
        for filename, checksums in sorted(files.items()):
            count += 1
            digest = checksums.get("sha256") if type(checksums) == "dict" else None
            if count > 16384 or not filename or len(filename) > 4096 or "/" in filename or "\\" in filename or type(digest) != "string" or len(checksums) != 1 or len(digest) != 64 or any([ch not in "0123456789abcdef" for ch in digest.lower().elems()]):
                _diagnostic_fail("gradle_verification_invalid", "verification_additions", "Trust additions require artifact filenames and one explicit SHA-256 pin", "Provide reviewed SHA-256 values, never hashes enrolled from downloads")
            matches = [node for node in component["children"] if node["name"] == "artifact" and node["attributes"].get("name") == filename]
            if len(matches) > 1:
                _diagnostic_fail("gradle_verification_conflict", "verification_metadata", "Duplicate artifact `" + filename + "`", "Consolidate duplicate artifact declarations before updating")
            artifact = matches[0] if matches else _gradle_verification_node("artifact", {"name": filename})
            existing = [node for node in artifact["children"] if node["name"] == "sha256"]
            if existing:
                if len(existing) != 1 or existing[0]["attributes"].get("value", "") != digest.lower() or existing[0]["children"]:
                    _diagnostic_fail("gradle_verification_conflict", "verification_additions", "An existing checksum for `" + coordinate + "/" + filename + "` cannot be replaced", "Investigate checksum changes and edit native trust explicitly")
                continue
            if not matches:
                component["children"].append(artifact)
            artifact["children"].append(_gradle_verification_node("sha256", {"value": digest.lower(), "origin": "Explicit Struo trust addition"}))
            changed = True
    return _gradle_verification_xml(root) if changed else previous

def _gradle_verification_selection(ctx):
    attrs = ctx["attr"]
    additions = attrs.get("verification_additions") or {}
    if not additions:
        return ctx
    if not attrs.get("lock_proposal") or attrs.get("lock_mode") != "update":
        _diagnostic_fail("gradle_verification_invalid", "verification_additions", "Trust additions require an explicit update proposal", "Choose update mode and lock_proposal")
    path = attrs.get("verification_metadata") or "gradle/verification-metadata.xml"
    previous = ctx["files"].get(path)
    if previous == None and host_path_exists(workspace_root() + "/" + (ctx["label"]["package"] + "/" if ctx["label"]["package"] else "") + path):
        _diagnostic_fail("gradle_verification_metadata_missing", "srcs", "Existing verification state must be declared before updating trust", "Add `" + path + "` to srcs")
    selection = dict(ctx)
    selection["files"] = dict(ctx["files"])
    selection["files"][path] = gradle_verification_metadata_encode(previous, additions)
    return selection
