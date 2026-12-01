def _gradle_pom_xml(source):
    root = xml_decode(source, preserve_comments = True)
    if root["name"] not in ["project", "model"]:
        _diagnostic_fail("gradle_pom_invalid", "pom_metadata", "POM must have one project root", "Repair the native POM")
    return root

def _gradle_pom_redirect(root):
    return any([marker in comment for comment in root["comments"] for marker in ["do-not-remove: published-with-gradle-metadata", "do_not_remove: published-with-gradle-metadata"]])

def _gradle_pom_child(node, name):
    for child in node.get("children", []):
        if child["name"] == name:
            return child
    return {"children": []}

def _gradle_pom_text(node, name, default = ""):
    return _gradle_pom_child(node, name).get("text", default).strip()

def _gradle_pom_expand(value, properties):
    work = 0
    for _ in range(128):
        if len(value) > 65536:
            _diagnostic_fail("gradle_pom_limit", "pom_metadata", "Expanded POM value exceeds 64 KiB", "Reduce the property expansion")
        if "${" not in value:
            return value
        previous = value
        for key, replacement in properties.items():
            token = "${" + key + "}"
            work += len(value) + len(token)
            if work > 1048576:
                _diagnostic_fail("gradle_pom_limit", "pom_metadata", "POM property expansion exceeds its work budget", "Reduce the property expansion")
            occurrences = value.count(token)
            if not occurrences:
                continue
            if len(value) + occurrences * (len(replacement) - len(token)) > 65536:
                _diagnostic_fail("gradle_pom_limit", "pom_metadata", "Expanded POM value exceeds 64 KiB", "Reduce the property expansion")
            value = value.replace(token, replacement)
        if previous == value:
            _diagnostic_fail("gradle_pom_property_unresolved", "pom_metadata", "POM property cannot resolve in `" + value + "`", "Declare the property in the POM or its parent")
    _diagnostic_fail("gradle_pom_limit", "pom_metadata", "POM property expansion did not converge", "Remove cyclic property definitions")

def _gradle_pom_dependency(node, properties):
    result = {name: _gradle_pom_expand(_gradle_pom_text(node, name), properties) for name in ["groupId", "artifactId", "version", "scope", "type", "classifier"]}
    result["type"] = result["type"] or "jar"
    result["optional"] = _gradle_pom_text(node, "optional").lower() == "true"
    result["excludes"] = []
    for entry in _gradle_pom_child(node, "exclusions")["children"]:
        if entry["name"] == "exclusion" and any([child["name"] in ["groupId", "artifactId"] for child in entry["children"]]):
            result["excludes"].append({"group": _gradle_pom_expand(_gradle_pom_text(entry, "groupId", "*"), properties), "module": _gradle_pom_expand(_gradle_pom_text(entry, "artifactId", "*"), properties)})
    if not result["groupId"] or not result["artifactId"]:
        _diagnostic_fail("gradle_pom_invalid", "pom_metadata", "POM dependency requires groupId and artifactId", "Repair the native dependency declaration")
    return result

def _gradle_pom_dependency_key(dependency):
    return _json_encode([dependency[name] for name in ["groupId", "artifactId", "type", "classifier"]])

def _gradle_pom_dependencies(node, properties):
    return [_gradle_pom_dependency(child, properties) for child in _gradle_pom_child(node, "dependencies")["children"] if child["name"] == "dependency"]
