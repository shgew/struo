_GRADLE_VERSION_QUALIFIERS = {"dev": -1, "rc": 1, "snapshot": 2, "final": 3, "ga": 4, "release": 5, "sp": 6}

def _gradle_version_parts(version):
    parts = []
    part = ""
    digit = False
    for character in version.elems():
        numeric = character in "0123456789"
        if character in ".-_+":
            parts.append(part)
            part = ""
        else:
            if part and numeric != digit:
                parts.append(part)
                part = ""
            part += character
        digit = numeric
    if part:
        parts.append(part)
    return parts

def _gradle_version_number(part):
    if not part or any([character not in "0123456789" for character in part.elems()]):
        return None
    value = int(part)
    return value if value <= 9223372036854775807 else None

def _gradle_version_compare(left, right):
    a = _gradle_version_parts(left)
    b = _gradle_version_parts(right)
    for index in range(min(len(a), len(b))):
        if a[index] == b[index]:
            continue
        x = _gradle_version_number(a[index])
        y = _gradle_version_number(b[index])
        if x != None or y != None:
            if x == y:
                continue
            return 1 if y == None or (x != None and x > y) else -1
        x = _GRADLE_VERSION_QUALIFIERS.get(a[index].lower())
        y = _GRADLE_VERSION_QUALIFIERS.get(b[index].lower())
        if x != None or y != None:
            x = x if x != None else 0
            y = y if y != None else 0
            return 0 if x == y else (1 if x > y else -1)
        return 1 if a[index] > b[index] else -1
    if len(a) > len(b):
        return 1 if _gradle_version_number(a[len(b)]) != None else -1
    if len(b) > len(a):
        return -1 if _gradle_version_number(b[len(a)]) != None else 1
    return 0

def _gradle_exact_version(value):
    if not value or any([character in value for character in ["[", "]", "(", ")", ",", "+", "!!"]]) or value.startswith("latest."):
        _diagnostic_fail("gradle_selector_unsupported", "requirements", "Version selector `" + value + "` needs dynamic/range selection", "Use an exact version until repository version discovery is supported")
    return value

def _gradle_base_version(version):
    digit = False
    start = 0
    boundary = 0
    for index in range(len(version)):
        character = version[index]
        numeric = character in "0123456789"
        if character in ".-_+":
            if character != "." and boundary == 0:
                boundary = index
            start = index + 1
            digit = False
        else:
            if index > start and numeric != digit and boundary == 0:
                boundary = index
            digit = numeric
    return version[:boundary] if boundary else version

def _gradle_conflict_matches(choices):
    base = None
    matches = []
    for candidate in choices:
        candidate_base = _gradle_base_version(candidate)
        if base == None or _gradle_version_compare(candidate_base, base) > 0:
            base = candidate_base
            matches = [candidate]
        elif candidate_base == base and candidate not in matches:
            matches.append(candidate)
    return matches

def _gradle_conflict_winner(choices, statuses):
    ordered = []
    for candidate in _gradle_conflict_matches(choices):
        index = len(ordered)
        for position in range(len(ordered)):
            if _gradle_version_compare(candidate, ordered[position]) > 0:
                index = position
                break
        ordered.insert(index, candidate)
    for candidate in ordered:
        if candidate == _gradle_base_version(candidate) or statuses.get(candidate, "integration") == "release":
            return candidate
    return ordered[0]

def _gradle_choose_version(module, requests, previous, statuses = {}):
    required = []
    strict = []
    preferred = []
    rejected = []
    for request in requests:
        unknown = [key for key in request if key not in ["requires", "strictly", "prefers", "rejects"]]
        if unknown:
            _diagnostic_fail("gradle_selector_unsupported", "requirements", "Unsupported version requirements: " + ", ".join(sorted(unknown)), "Use supported exact rich-version fields")
        if request.get("strictly"):
            strict.append(_gradle_exact_version(request["strictly"]))
        elif request.get("requires"):
            required.append(_gradle_exact_version(request["requires"]))
        if request.get("prefers"):
            preferred.append(_gradle_exact_version(request["prefers"]))
        rejected.extend([_gradle_exact_version(version) for version in request.get("rejects", [])])
    candidates = strict + required
    choices = candidates or [candidate for candidate in preferred if candidate not in rejected]
    if not choices:
        return {"version": previous or (candidates[0] if candidates else ""), "error": "No version of `" + module + "` satisfies all exact constraints"}
    if candidates:
        choice = _gradle_conflict_winner(choices, statuses)
    else:
        choice = choices[0]
        for candidate in choices[1:]:
            if _gradle_version_compare(candidate, choice) > 0:
                choice = candidate
    if choice in rejected or any([choice != version for version in strict]):
        return {"version": choice, "error": "No version of `" + module + "` satisfies all exact constraints"}
    return {"version": choice, "error": ""}
