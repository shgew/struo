_GRADLE_LOCK_HEADER = "# This is a Gradle generated file for dependency locking.\n# Manual edits can break the build and are not advised.\n# This file is expected to be part of source control.\n"

_GRADLE_LOCK_REPAIR = "Run the native Gradle tasks that consume the required configurations with `--write-locks --write-verification-metadata sha256`, for example `./gradlew build --write-locks --write-verification-metadata sha256`, with `dependencyLocking { lockAllConfigurations() }` in the build. A dependencies report alone may not fetch the JARs needed for verification metadata"

def _gradle_lockfile_entries(source, path):
    modules = {}
    configurations = {}
    for raw in source.replace("\r", "").split("\n"):
        line = raw.strip()
        if not line or line.startswith("#"):
            continue
        if "=" not in line:
            _diagnostic_fail("gradle_lockfile_invalid", "lockfile", path + ": line `" + line + "` is not `group:name:version=configurations`", _GRADLE_LOCK_REPAIR)
        coordinates, names = line.split("=", 1)
        names = [name.strip() for name in names.split(",") if name.strip()]
        for name in names:
            configurations.setdefault(name, [])
        if coordinates == "empty":
            continue
        parts = coordinates.split(":")
        if len(parts) != 3 or not all(parts):
            _diagnostic_fail("gradle_lockfile_invalid", "lockfile", path + ": `" + coordinates + "` is not `group:name:version`", _GRADLE_LOCK_REPAIR)
        key = coordinates
        module = modules.setdefault(key, {"group": parts[0], "name": parts[1], "version": parts[2], "configurations": []})
        for name in names:
            if name not in module["configurations"]:
                module["configurations"].append(name)
            if key not in configurations[name]:
                configurations[name].append(key)
    return modules, configurations

def _gradle_lock_field_valid(value):
    return type(value) == "string" and value and not any([character in value for character in ["=", ",", "\n", "\r"]])

def _gradle_lock_previous_configurations(previous):
    configurations = {}
    for line in previous.replace("\r\n", "\n").replace("\r", "\n").split("\n"):
        if not line or line.startswith("#"):
            continue
        fields = line.split("=")
        if len(fields) != 2 or (fields[0] != "empty" and not fields[1]):
            _diagnostic_fail("gradle_lock_state_invalid", "lockfile", "Malformed previous lock row `" + line + "`", "Repair the native lockfile before updating it")
        coordinate, names = fields
        names = names.rstrip(",")
        if not names:
            continue
        for name in names.split(","):
            coordinates = configurations.setdefault(name, [])
            if coordinate != "empty" and coordinate not in coordinates:
                coordinates.append(coordinate)
    return configurations

def gradle_lockfile_encode(previous, updates):
    configurations = _gradle_lock_previous_configurations(previous) if previous != None else {}
    for name, coordinates in updates.items():
        if not _gradle_lock_field_valid(name):
            _diagnostic_fail("gradle_lock_state_invalid", "configurations", "Invalid lock configuration `" + str(name) + "`", "Use a configuration name without lockfile delimiters")
        if coordinates == None:
            configurations.pop(name, None)
        else:
            configurations[name] = coordinates
    for name, coordinates in configurations.items():
        if not _gradle_lock_field_valid(name):
            _diagnostic_fail("gradle_lock_state_invalid", "configurations", "Invalid lock configuration `" + str(name) + "`", "Use a configuration name without lockfile delimiters")
        if type(coordinates) != "list":
            _diagnostic_fail("gradle_lock_state_invalid", "configurations", "Lock configuration `" + name + "` is not a list", "Supply settled coordinates, an empty list, or None for deletion")
        selected = {}
        for coordinate in coordinates:
            parts = coordinate.split(":") if type(coordinate) == "string" else []
            if not _gradle_lock_field_valid(coordinate) or len(parts) != 3 or not all(parts) or coordinate.startswith("#"):
                _diagnostic_fail("gradle_lock_state_invalid", "configurations", "Invalid locked coordinate `" + str(coordinate) + "`", "Use a settled group:name:version without lockfile delimiters")
            module = parts[0] + ":" + parts[1]
            if module in selected and selected[module] != coordinate:
                _diagnostic_fail("gradle_lock_state_invalid", "configurations", "Configuration `" + name + "` has multiple selected versions of `" + module + "`", "Converge version selection before encoding lock state")
            selected[module] = coordinate
        configurations[name] = sorted(selected.values())
    if not configurations:
        return None
    dependencies = {}
    empty = []
    for name, coordinates in configurations.items():
        if not coordinates:
            empty.append(name)
        for coordinate in coordinates:
            dependencies.setdefault(coordinate, []).append(name)
    lines = [coordinate + "=" + ",".join(sorted(dependencies[coordinate])) for coordinate in sorted(dependencies)]
    lines.append("empty=" + ",".join(sorted(empty)))
    return _GRADLE_LOCK_HEADER + "\n".join(lines) + "\n"
