def _js_semver_parse(text, partial = False):
    text = text.strip().removeprefix("v")
    build = text.split("+")
    if len(build) > 2:
        return None
    if len(build) == 2 and not _js_semver_identifiers(build[1], False):
        return None
    pieces = build[0].split("-", 1)
    pre = pieces[1].split(".") if len(pieces) == 2 else []
    if pre and not _js_semver_identifiers(pieces[1], True):
        return None
    parts = pieces[0].split(".")
    if len(parts) > 3:
        return None
    main = []
    wildcard = False
    for part in parts:
        if not part and text:
            return None
        if partial and part in ["", "*", "x", "X"]:
            wildcard = True
            continue
        if wildcard or not part.isdigit() or len(part) > 1 and part.startswith("0"):
            return None
        value = int(part)
        if value > 9007199254740991:
            return None
        main.append(value)
    if not partial and len(main) != 3 or pre and len(main) != 3:
        return None
    return {"main": main + [0] * (3 - len(main)), "length": len(main), "pre": pre}

def _js_semver_identifiers(text, prerelease):
    for identifier in text.split("."):
        if not identifier or any([char not in "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz-" for char in identifier.elems()]):
            return False
        if prerelease and identifier.isdigit() and len(identifier) > 1 and identifier.startswith("0"):
            return False
    return True

def _js_semver_compare(left, right):
    if left["main"] != right["main"]:
        return 1 if left["main"] > right["main"] else -1
    a = left["pre"]
    b = right["pre"]
    if not a or not b:
        return 0 if not a and not b else 1 if not a else -1
    for index in range(min(len(a), len(b))):
        if a[index] == b[index]:
            continue
        an = a[index].isdigit()
        bn = b[index].isdigit()
        if an != bn:
            return -1 if an else 1
        if an and len(a[index]) != len(b[index]):
            return 1 if len(a[index]) > len(b[index]) else -1
        return 1 if a[index] > b[index] else -1
    return 0 if len(a) == len(b) else 1 if len(a) > len(b) else -1

def _js_semver_boundary(main, pre = []):
    return {"main": main, "pre": pre}

def _js_semver_clause(token):
    if token.startswith("~>"):
        token = "~" + token[2:]
    operator = ""
    for candidate in [">=", "<=", ">", "<", "=", "^", "~"]:
        if token.startswith(candidate):
            operator = candidate
            token = token[len(candidate):]
            break
    if operator in ["^", "~"]:
        token = token.removeprefix("=")
    version = _js_semver_parse(token, partial = True)
    if version == None:
        return None
    main = version["main"]
    length = version["length"]
    if length == 0:
        return [("<", _js_semver_boundary([0, 0, 0], ["0"]))] if operator in ["<", ">"] else []
    upper = list(main)
    index = length - 1
    if operator == "~":
        index = min(index, 1)
    elif operator == "^":
        for i in range(length):
            index = i
            if main[i]:
                break
    upper[index] += 1
    for i in range(index + 1, 3):
        upper[i] = 0
    if operator in ["^", "~"] or operator in ["", "="] and length < 3:
        return [(">=", version), ("<", _js_semver_boundary(upper, ["0"]))]
    if length < 3:
        if operator == ">":
            return [(">=", _js_semver_boundary(upper))]
        if operator == "<=":
            return [("<", _js_semver_boundary(upper, ["0"]))]
        if operator == "<":
            return [("<", _js_semver_boundary(main, ["0"]))]
    return [(operator or "=", version)]

def _js_semver_range(spec):
    alternatives = []
    for alternative in spec.split("||"):
        tokens = alternative.split()
        if len(tokens) == 3 and tokens[1] == "-":
            tokens = [">=" + tokens[0], "<=" + tokens[2]]
        combined = []
        pending = ""
        for token in tokens:
            if token in [">=", "<=", ">", "<", "=", "^", "~"] and not pending:
                pending = token
            else:
                combined.append(pending + token)
                pending = ""
        if pending:
            return None
        clauses = []
        for token in combined:
            clause = _js_semver_clause(token)
            if clause == None:
                return None
            clauses.extend(clause)
        alternatives.append(clauses)
    return alternatives

def _js_semver_satisfies(version, alternatives):
    for clauses in alternatives:
        accepted = True
        prerelease_allowed = not version["pre"]
        for operator, boundary in clauses:
            order = _js_semver_compare(version, boundary)
            accepted = accepted and {"=": order == 0, ">": order > 0, ">=": order >= 0, "<": order < 0, "<=": order <= 0}[operator]
            if boundary["pre"] and boundary["main"] == version["main"]:
                prerelease_allowed = True
        if accepted and prerelease_allowed:
            return True
    return False

def _js_version_in_range(version, spec):
    parsed = _js_semver_parse(version)
    alternatives = _js_semver_range(spec)
    if parsed == None or alternatives == None:
        return None
    return _js_semver_satisfies(parsed, alternatives)

def javascript_select_version(metadata, spec, locked = ""):
    versions = metadata.get("versions") or {}
    tags = metadata.get("dist-tags") or {}
    if ":" in spec or "/" in spec:
        return None
    alternatives = _js_semver_range(spec)
    if locked in versions and (alternatives == None and spec in tags or _js_version_in_range(locked, spec) == True):
        return locked
    if alternatives == None:
        tagged = tags.get(spec)
        if tagged in versions and _js_semver_parse(tagged) != None:
            return tagged
        if spec != "latest":
            return None
        alternatives = [[]]
    latest = tags.get("latest") or ""
    if latest in versions and _js_semver_parse(latest) != None and (spec.strip() == "*" or _js_version_in_range(latest, spec) == True):
        return latest
    selected = None
    selected_version = None
    deprecated = True
    for key in sorted(versions.keys()):
        version = _js_semver_parse(key)
        if version == None or not _js_semver_satisfies(version, alternatives):
            continue
        candidate_deprecated = bool(versions[key].get("deprecated"))
        if selected == None or deprecated and not candidate_deprecated or deprecated == candidate_deprecated and _js_semver_compare(version, selected_version) > 0:
            selected = key
            selected_version = version
            deprecated = candidate_deprecated
    return selected
