# Cargo.lock as per-package graph facts: every locked package with the exact
# packages it depends on, and how to fetch its source pinned by the lock alone.
# Reading the lock this way needs no network and no Cargo process, so the graph
# can schedule each package's fetch and compile as its own node.

_CARGO_CRATES_IO_SOURCES = [
    "registry+https://github.com/rust-lang/crates.io-index",
    "sparse+https://index.crates.io/",
    "sparse+https://index.crates.io",
]

_CARGO_HEX = "0123456789abcdef"

def _cargo_lock_is_hex(value, lengths):
    return len(value) in lengths and all([character in _CARGO_HEX for character in value.elems()])

def _cargo_lock_reference_source(source, version):
    if source.startswith("git+"):
        source = source.partition("#")[0]
        if version < 3 and source.endswith("?branch=master"):
            source = source.removesuffix("?branch=master")
    return source

def _cargo_lock_reference_matches(package, reference, version):
    if package["name"] != reference["name"]:
        return False
    if reference["version"] and package["version"] != reference["version"]:
        return False
    return not reference["source"] or _cargo_lock_reference_source(package["source"], version) == _cargo_lock_reference_source(reference["source"], version)

# Cargo writes the shortest reference that is unambiguous within the lock:
# `name`, `name version`, or `name version (source)`. Version 1 lockfiles
# always write the full form.
def _cargo_lock_reference(value):
    name, _, rest = value.partition(" ")
    version, _, source = rest.partition(" ")
    if source:
        source = source.removeprefix("(").removesuffix(")")
    return {"name": name, "version": version, "source": source}

def _cargo_lock_lookup(value, by_name, version):
    reference = _cargo_lock_reference(value)
    matches = [candidate for candidate in by_name.get(reference["name"], []) if _cargo_lock_reference_matches(candidate, reference, version)]
    if not reference["version"] and len(_unique([p["version"] for p in matches])) > 1:
        fail("Cargo.lock dependency `" + value + "` matches " + str(len(matches)) + " packages with ambiguous versions; regenerate the lockfile with `cargo generate-lockfile`")
    if not reference["source"]:
        paths = [candidate for candidate in matches if not candidate["source"]]
        if paths:
            matches = paths
    if len(matches) != 1:
        fail("Cargo.lock dependency `" + value + "` matches " + ("no package" if not matches else str(len(matches)) + " packages") + "; regenerate the lockfile with `cargo generate-lockfile`")
    return matches[0]

def _cargo_lock_replacement(package, by_name, version, package_count):
    seen = {}
    for _ in range(package_count + 1):
        replacement = package.get("replace")
        if not replacement:
            return package
        identity = _cargo_key([package["name"], package["version"], package["source"]])
        if identity in seen:
            fail("Cargo.lock replacement cycle at `" + package["name"] + "`")
        seen[identity] = True
        package = _cargo_lock_lookup(replacement, by_name, version)
    fail("Cargo.lock replacement chain is too long")

def _cargo_lock_format(lock, original = None):
    if "version" in lock:
        return lock["version"]
    entries = ([lock["root"]] if lock.get("root") else []) + (lock.get("package") or [])
    paths = {(p["name"], p["version"]): True for p in entries if not p.get("source")}
    for package in entries:
        if "checksum" in package:
            return 2
        for value in (package.get("dependencies") or []) + ([package["replace"]] if package.get("replace") else []):
            reference = _cargo_lock_reference(value)
            if not reference["version"] or (not reference["source"] and (reference["name"], reference["version"]) not in paths):
                return 2
    return 2 if original != None and len(entries) == 1 and original.endswith("\n") and not original.endswith("\n\n") else 1

def _cargo_lock_packages(lock, retain_replacements = False):
    if "version" in lock and lock["version"] not in [3, 4]:
        fail("unsupported Cargo.lock version `" + str(lock["version"]) + "`; use a lockfile supported by this Struo version")
    version = lock.get("version", 1)
    packages = []
    identities = {}
    entries = ([lock["root"]] if lock.get("root") else []) + (lock.get("package") or [])
    for entry in entries:
        package = {
            "name": entry.get("name") or "",
            "version": entry.get("version") or "",
            "source": entry.get("source") or "",
            "checksum": entry.get("checksum"),
            "references": entry.get("dependencies") or [],
            "replace": entry.get("replace"),
        }
        identity = _cargo_key([package["name"], package["version"], package["source"]])
        if identity in identities:
            fail("Cargo.lock package `" + package["name"] + "` " + package["version"] + " is specified twice")
        identities[identity] = True
        packages.append(package)
    by_name = {}
    for package in packages:
        by_name.setdefault(package["name"], []).append(package)
    for key, checksum in (lock.get("metadata") or {}).items():
        if key.startswith("checksum "):
            reference = _cargo_lock_reference(key.removeprefix("checksum "))
            matches = [p for p in by_name.get(reference["name"], []) if _cargo_lock_reference_matches(p, reference, version)]
            if len(matches) == 1 and matches[0]["checksum"] == None:
                matches[0]["checksum"] = None if checksum == "<none>" else checksum
    if _cargo_lock_format(lock) >= 2 and any([k.startswith("checksum ") for k in (lock.get("metadata") or {})]):
        for package in packages:
            package["checksum"] = None
    active = packages if retain_replacements else [package for package in packages if not package["replace"]]
    flattened = not retain_replacements and len(active) != len(packages)
    counts = _cargo_duplicate_counts(active)
    for package in active:
        package["id"] = package["name"] + "-" + package["version"]
        if counts[_cargo_key([package["name"], package["version"]])] > 1:
            package["id"] += "-" + (content_sha256(package["source"]) if package["source"] else "path")
    out = []
    for package in active:
        dependencies = []
        references = []
        for value in package.pop("references"):
            dependency = _cargo_lock_lookup(value, by_name, version)
            if not retain_replacements:
                dependency = _cargo_lock_replacement(dependency, by_name, version, len(packages))
            dependencies.append(dependency["id"])
            references.append([dependency["id"], _cargo_lock_reference(value)])
        package["dependencies"] = sorted(_unique(dependencies))
        package["lock_references"] = references
        if flattened:
            package["lock_replacements_flattened"] = True
        replacement = package.pop("replace")
        if retain_replacements and replacement:
            if dependencies:
                fail("Cargo.lock replaced package `" + package["name"] + "` cannot also declare dependencies")
            package["replace"] = _cargo_lock_lookup(replacement, by_name, version)["id"]
        out.append(package)
    return sorted(out, key = lambda package: package["id"])

# A lock entry's source pinned by content alone. Workspace and path packages
# are already sources and return None. So do alternate registries: their
# download URL lives in the registry's index configuration, not in the lock,
# and the native resolver keeps fetching them.
def _cargo_lock_fetch(package):
    source = package["source"]
    if not source:
        return None
    if source.startswith("git+"):
        location, _, commit = source.removeprefix("git+").partition("#")
        if not _cargo_lock_is_hex(commit, [40, 64]):
            fail("Cargo.lock git package `" + package["id"] + "` has no locked commit in `" + source + "`; regenerate the lockfile with `cargo update -p " + package["name"] + "`")
        return {"kind": "git", "url": location.partition("?")[0], "commit": commit, "submodules": True}
    if source not in _CARGO_CRATES_IO_SOURCES:
        return None
    checksum = package["checksum"] or ""
    if not _cargo_lock_is_hex(checksum, [64]):
        fail("Cargo.lock registry package `" + package["id"] + "` has no checksum; regenerate the lockfile with `cargo generate-lockfile`")
    return {
        "kind": "download",
        "urls": ["https://static.crates.io/crates/" + package["name"] + "/" + package["version"] + "/download"],
        "integrity": {"sha256": checksum},
        "extract": "tar.gz",
        "strip_components": 1,
    }
