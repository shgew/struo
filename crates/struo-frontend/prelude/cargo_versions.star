_CARGO_VERSION_DIGITS = "0123456789"
_CARGO_VERSION_LETTERS = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ"

def _cargo_parse_error(message, allow_invalid):
    if not allow_invalid:
        fail(message)
    return None

def _cargo_version_identifiers(text, prerelease, allow_invalid = False):
    parts = text.split(".")
    for part in parts:
        if not part or not all([c in _CARGO_VERSION_DIGITS + _CARGO_VERSION_LETTERS + "-" for c in part.elems()]):
            return _cargo_parse_error("invalid Cargo version identifier `" + text + "`", allow_invalid)
        if prerelease and all([c in _CARGO_VERSION_DIGITS for c in part.elems()]) and len(part) > 1 and part.startswith("0"):
            return _cargo_parse_error("invalid Cargo version identifier `" + text + "`: leading zero", allow_invalid)
    return parts

def _cargo_version_precedence(pre):
    return (1, []) if not pre else (0, [(0, len(p), p) if all([c in _CARGO_VERSION_DIGITS for c in p.elems()]) else (1, 0, p) for p in pre])

def _cargo_version_parse(text, partial = False, allow_invalid = False):
    core, plus, build = text.partition("+")
    build = _cargo_version_identifiers(build, False, allow_invalid) if plus else []
    core, dash, pre = core.partition("-")
    pre = _cargo_version_identifiers(pre, True, allow_invalid) if dash else []
    if build == None or pre == None:
        return None
    parts = core.split(".")
    if len(parts) > 3 or (not partial and len(parts) != 3):
        return _cargo_parse_error("invalid Cargo version `" + text + "`", allow_invalid)
    numbers = []
    for part in parts:
        if partial and part in ["*", "x", "X"] and numbers:
            numbers.append(None)
        elif not part or not all([c in _CARGO_VERSION_DIGITS for c in part.elems()]) or (len(part) > 1 and part.startswith("0")) or None in numbers:
            return _cargo_parse_error("invalid Cargo version `" + text + "`", allow_invalid)
        else:
            if len(part) > 20 or (len(part) == 20 and part > "18446744073709551615"):
                return _cargo_parse_error("invalid Cargo version `" + text + "`: numeric overflow", allow_invalid)
            numbers.append(int(part))
    if (plus or dash) and (len(numbers) != 3 or None in numbers):
        return _cargo_parse_error("invalid Cargo version `" + text + "`: identifiers require a patch version", allow_invalid)
    numbers += [None] * (3 - len(numbers))
    return {"numbers": numbers, "pre": pre, "build": build}

def _cargo_version_build_key(build):
    out = []
    for part in build:
        if all([c in _CARGO_VERSION_DIGITS for c in part.elems()]):
            digits = part.lstrip("0")
            out.append((0, len(digits), digits, len(part)))
        else:
            out.append((1, 0, part, 0))
    return out

def _cargo_version_key(version):
    return (version["numbers"], _cargo_version_precedence(version["pre"]), _cargo_version_build_key(version["build"]))

def _cargo_version_requirement(text, allow_invalid = False):
    text = text.strip(" ")
    if text in ["*", "x", "X"]:
        return []
    parts = text.split(",")
    if len(parts) > 32:
        return _cargo_parse_error("Cargo version requirement has more than 32 comparators", allow_invalid)
    out = []
    for part in parts:
        part = part.strip(" ")
        op = "^"
        explicit = False
        for prefix in [">=", "<=", ">", "<", "=", "~", "^"]:
            if part.startswith(prefix):
                op = prefix
                part = part[len(prefix):].lstrip(" ")
                explicit = True
                break
        version = _cargo_version_parse(part, partial = True, allow_invalid = allow_invalid)
        if version == None:
            return None
        if not explicit and any([p in ["*", "x", "X"] for p in part.split(".")]):
            op = "="
        out.append((op, version))
    return out

def _cargo_version_comparator_matches(op, wanted, version):
    a = version["numbers"]
    b = wanted["numbers"]
    pre = _cargo_version_precedence(version["pre"])
    wanted_pre = _cargo_version_precedence(wanted["pre"])
    exact = all([b[i] == None or a[i] == b[i] for i in range(3)]) and pre == wanted_pre
    if op == "=":
        return exact
    if op in [">", ">=", "<", "<="]:
        comparison = 0
        for i in range(3):
            if b[i] == None:
                break
            if a[i] != b[i]:
                comparison = 1 if a[i] > b[i] else -1
                break
            if i == 2 and pre != wanted_pre:
                comparison = 1 if pre > wanted_pre else -1
        return (exact and op in [">=", "<="]) or (comparison > 0 if op in [">", ">="] else comparison < 0)
    if a[0] != b[0]:
        return False
    if op == "~":
        return (b[1] == None or a[1] == b[1]) and ((b[2] != None and a[2] > b[2]) or ((b[2] == None or a[2] == b[2]) and pre >= wanted_pre))
    if b[1] == None:
        return True
    if b[2] == None:
        return a[1] >= b[1] if b[0] > 0 else a[1] == b[1]
    if b[0] > 0:
        return a[1] > b[1] or (a[1] == b[1] and (a[2] > b[2] or (a[2] == b[2] and pre >= wanted_pre)))
    return a[1] == b[1] and ((a[2] > b[2] and b[1] > 0) or (a[2] == b[2] and pre >= wanted_pre))

def _cargo_version_matches(comparators, version):
    if not all([_cargo_version_comparator_matches(op, wanted, version) for op, wanted in comparators]):
        return False
    return not version["pre"] or any([wanted["pre"] and wanted["numbers"] == version["numbers"] for _, wanted in comparators])

def _cargo_version_compatibility(version):
    major, minor, patch = version["numbers"]
    return (major,) if major else ((0, minor) if minor else (0, 0, patch))

def _cargo_rust_version(text, compiler = False, allow_invalid = False):
    text = text.strip()
    version = _cargo_version_parse(text, partial = True, allow_invalid = allow_invalid)
    if version == None:
        return None
    if any([part in ["*", "x", "X"] for part in text.split(".")]) or (not compiler and (version["pre"] or version["build"])):
        return _cargo_parse_error("invalid Cargo rust-version `" + text + "`", allow_invalid)
    return version
