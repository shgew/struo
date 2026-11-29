_GRADLE_JAVA_ATTRIBUTE_ORDER = [
    "org.gradle.category",
    "org.gradle.usage",
    "org.gradle.jvm.version",
    "org.gradle.libraryelements",
    "org.gradle.dependency.bundling",
    "org.gradle.jvm.environment",
]

def _gradle_attribute_compatible(name, requested, produced):
    if requested == produced:
        return True
    if name == "org.gradle.jvm.version":
        return type(requested) == "int" and type(produced) == "int" and produced <= requested
    if name == "org.gradle.jvm.environment":
        return True
    if name == "org.gradle.usage":
        return produced in {"java-api": ["java-api-jars", "java-runtime-jars", "java-runtime"], "java-runtime": ["java-runtime-jars"]}.get(requested, [])
    if name == "org.gradle.libraryelements":
        return requested in ["classes", "resources", "classes+resources"] and produced == "jar"
    if name == "org.gradle.dependency.bundling":
        return produced in {"external": ["embedded", "shadowed"], "embedded": ["shadowed"]}.get(requested, [])
    return False

def _gradle_attribute_preference(name, requested, values):
    if name == "org.gradle.jvm.version":
        if all([type(value) == "int" for value in values]):
            return max(values)
        return None
    if name == "org.gradle.usage":
        order = {"java-api": ["java-api-jars", "java-api", "java-runtime-jars", "java-runtime"], "java-runtime": ["java-runtime-jars", "java-runtime"]}.get(requested)
        if requested == None:
            order = ["java-runtime-jars", "java-runtime"]
        if order != None:
            for value in order:
                if value in values:
                    return value
    if requested in values:
        return requested
    if name == "org.gradle.category" and requested == None:
        for value in ["library", "platform"]:
            if value in values:
                return value
    if name == "org.gradle.libraryelements" and requested == None and "jar" in values:
        return "jar"
    if name == "org.gradle.dependency.bundling":
        order = ["external", "embedded"] if requested == None else (["embedded"] if requested == "external" else [])
        for value in order:
            if value in values:
                return value
    if name == "org.gradle.jvm.environment" and "standard-jvm" in values:
        return "standard-jvm"
    return None

def _gradle_variant_disambiguate(candidates, name, requested, values):
    if not values:
        return candidates
    preferred = _gradle_attribute_preference(name, requested, values)
    if preferred == None:
        return candidates
    return [variant for variant in candidates if (variant.get("attributes") or {}).get(name) == preferred]

def _gradle_variant_values(candidates, name):
    return {variant["attributes"][name]: True for variant in candidates if name in (variant.get("attributes") or {})}.keys()

def _gradle_matching_variants(variants, attributes):
    compatible = []
    best = None
    best_keys = []
    for variant in variants:
        produced = variant.get("attributes") or {}
        if not all([_gradle_attribute_compatible(name, value, produced[name]) for name, value in attributes.items() if name in produced]):
            continue
        compatible.append(variant)
        keys = [name for name in attributes if name in produced]
        if best == None or len(keys) > len(best_keys):
            best = variant
            best_keys = keys
    if len(compatible) <= 1:
        return compatible
    others = [variant for variant in compatible if variant != best]
    if all([len([name for name in attributes if name in (variant.get("attributes") or {})]) < len(best_keys) and all([name in best_keys for name in attributes if name in (variant.get("attributes") or {})]) for variant in others]):
        return [best]
    remaining = list(compatible)
    ordered = [name for name in _GRADLE_JAVA_ATTRIBUTE_ORDER if name in attributes]
    requested = ordered + sorted([name for name in attributes if name not in ordered])
    for name in requested:
        values = _gradle_variant_values(compatible, name)
        if len(values) > 1:
            remaining = _gradle_variant_disambiguate(remaining, name, attributes[name], values)
        if not remaining:
            return compatible
        if len(remaining) == 1 and name in ordered:
            return remaining
    if len(remaining) <= 1:
        return remaining
    extra = {name: True for variant in variants for name in (variant.get("attributes") or {}) if name not in attributes}
    ordered_extra = [name for name in _GRADLE_JAVA_ATTRIBUTE_ORDER if name in extra] + sorted([name for name in extra if name not in _GRADLE_JAVA_ATTRIBUTE_ORDER])
    for name in ordered_extra:
        remaining = _gradle_variant_disambiguate(remaining, name, None, _gradle_variant_values(remaining, name))
        if not remaining:
            return compatible
        if len(remaining) == 1:
            return remaining
    if attributes:
        for name in ordered_extra:
            if any([name not in (variant.get("attributes") or {}) for variant in variants]):
                remaining = [variant for variant in remaining if name not in (variant.get("attributes") or {})]
    return remaining if remaining else compatible

def _gradle_selection_variant(metadata, attributes):
    if "org.gradle.plugin.api-version" in attributes or any(["org.gradle.plugin.api-version" in (variant.get("attributes") or {}) for variant in metadata.get("variants", [])]):
        return {"error": "Gradle plugin API version compatibility and disambiguation are unsupported", "code": "gradle_attribute_unsupported"}
    candidates = _gradle_matching_variants(metadata.get("variants", []), attributes)
    if len(candidates) != 1:
        return {"error": "Expected one matching variant; matched: " + ", ".join([variant["name"] for variant in candidates]), "code": "gradle_variant_ambiguous"}
    variant = candidates[0]
    unsupported = [key for key in variant if key not in ["name", "attributes", "dependencies", "dependencyConstraints", "files", "capabilities"]]
    if unsupported:
        return {"error": "Unsupported selected variant fields: " + ", ".join(sorted(unsupported)), "code": "gradle_variant_unsupported"}
    component = metadata["component"]
    for capability in variant.get("capabilities", []):
        if capability.get("group") != component["group"] or capability.get("name") != component["module"] or capability.get("version") != component["version"]:
            return {"error": "Non-default capabilities require capability conflict resolution", "code": "gradle_capability_unsupported"}
    return {"variant": variant}
