def _go_state_error(where, message):
    fail(where + ": " + message)

def _go_state_digits(value):
    return bool(value) and all([c in "0123456789" for c in value.elems()])

def _go_state_number_key(value):
    return (len(value), value)

def _go_state_parse_semver(version):
    if not version.startswith("v"):
        return (None, "invalid module version " + repr(version))
    build = version[1:].split("+")
    if len(build) > 2 or (len(build) == 2 and not build[1]):
        return (None, "invalid module version " + repr(version))
    pieces = build[0].split("-", 1)
    numbers = pieces[0].split(".")
    if len(numbers) > 3 or not all([_go_state_digits(n) and (n == "0" or not n.startswith("0")) for n in numbers]):
        return (None, "invalid module version " + repr(version))
    if (len(pieces) == 2 or len(build) == 2) and len(numbers) != 3:
        return (None, "version suffix needs major.minor.patch")
    if len(build) == 2:
        for identifier in build[1].split("."):
            if not identifier or not all([c in "0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ-" for c in identifier.elems()]):
                return (None, "invalid version build metadata")
    prerelease = []
    if len(pieces) == 2:
        for identifier in pieces[1].split("."):
            if not identifier or not all([c in "0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ-" for c in identifier.elems()]):
                return (None, "invalid version prerelease")
            numeric = _go_state_digits(identifier)
            if numeric and len(identifier) > 1 and identifier.startswith("0"):
                return (None, "invalid numeric prerelease")
            prerelease.append((0, len(identifier), identifier) if numeric else (1, 0, identifier))
    numbers = numbers + ["0"] * (3 - len(numbers))
    return ((_go_state_number_key(numbers[0]), _go_state_number_key(numbers[1]), _go_state_number_key(numbers[2]), 0 if len(pieces) == 2 else 1, prerelease), None)

def _go_state_semver_key(version, where):
    key, error = _go_state_parse_semver(version)
    if error:
        _go_state_error(where, error)
    return key

def _go_state_go_version(value):
    end = len(value)
    for i in range(len(value)):
        if value[i] in "abcdefghijklmnopqrstuvwxyz":
            end = i
            break
    suffix = value[end:]
    if suffix:
        digits = len(suffix)
        for i in range(len(suffix)):
            if suffix[i] not in "abcdefghijklmnopqrstuvwxyz":
                digits = i
                break
        if not _go_state_digits(suffix[digits:]):
            return False
    parts = value[:end].split(".")
    return len(parts) in [2, 3] and (not suffix or len(parts) == 2) and parts[0] != "0" and all([_go_state_digits(p) and (p == "0" or not p.startswith("0")) for p in parts])

def _go_state_language_key(value):
    if not _go_state_go_version(value):
        _go_state_error("go directive", "Unsupported Go language version: " + value)
    suffix_start = len(value)
    for i in range(len(value)):
        if value[i] in "abcdefghijklmnopqrstuvwxyz":
            suffix_start = i
            break
    parts = value[:suffix_start].split(".")
    major, minor = int(parts[0]), int(parts[1])
    suffix = value[suffix_start:]
    kind = ""
    pre = 0
    if suffix:
        for i in range(len(suffix)):
            if suffix[i] in "0123456789":
                kind, pre = suffix[:i], int(suffix[i:])
                break
    patch = int(parts[2]) if len(parts) == 3 else (-1 if suffix or minor >= 21 else 0)
    return (major, minor, patch, kind, pre)

def _go_state_canonical_version(version, where):
    _go_state_semver_key(version, where)
    core = version.split("+", 1)[0].split("-", 1)
    numbers = core[0].split(".")
    canonical = ".".join(numbers + ["0"] * (3 - len(numbers)))
    if len(core) == 2:
        canonical += "-" + core[1]
    return canonical + ("+incompatible" if version.endswith("+incompatible") else "")

def _go_state_path_major(path, where):
    suffix = ""
    if path.startswith("gopkg.in/"):
        clean = path[:-9] if path.endswith("-unstable") else path
        parts = clean.rsplit(".v", 1)
        if len(parts) != 2 or not _go_state_digits(parts[1]) or (parts[1] != "0" and parts[1].startswith("0")):
            _go_state_error(where, "invalid gopkg.in major suffix: " + path)
        suffix = parts[1]
    else:
        last = path.split("/")[-1]
        if "/" in path and last.startswith("v") and last[1:] and all([c in "0123456789." for c in last[1:].elems()]):
            suffix = last[1:]
            if not _go_state_digits(suffix) or suffix.startswith("0") or suffix == "1":
                _go_state_error(where, "invalid module major suffix: " + path)
    return suffix

def _go_state_matches_path_major(path, version, where):
    suffix = _go_state_path_major(path, where)
    if path.startswith("gopkg.in/") and suffix == "1" and version.startswith("v0.0.0-"):
        return True
    major = version[1:].split(".")[0]
    return (not suffix or major == suffix) and (bool(suffix) or major in ["0", "1"] or version.endswith("+incompatible"))

def _go_state_check_path_major(path, version, where):
    if not _go_state_matches_path_major(path, version, where):
        _go_state_error(where, "module path major does not match version: " + path + " " + version)

def _go_state_lax_go_version(raw):
    value = raw[1:] if raw.startswith("v") else raw
    parts = value.split(".", 1)
    if len(parts) != 2 or not _go_state_digits(parts[0]) or parts[0].startswith("0"):
        return ""
    end = 0
    for c in parts[1].elems():
        if c not in "0123456789":
            break
        end += 1
    minor = parts[1][:end]
    if not minor or end == len(parts[1]) or (len(minor) > 1 and minor.startswith("0")):
        return ""
    return parts[0] + "." + minor

def _go_state_unquote(raw, where):
    if not raw.startswith('"'):
        if any([c in raw for c in ['"', "'", "`"]]):
            _go_state_error(where, "invalid quote in token")
        return raw
    out = []
    skip = 0
    body = raw[1:-1]
    escapes = {"a": "\a", "b": "\b", "f": "\f", "n": "\n", "r": "\r", "t": "\t", "v": "\v", "\\": "\\", '"': '"'}
    for i in range(len(body)):
        if i < skip:
            continue
        c = body[i]
        if c != "\\":
            if ord(c) < 32:
                _go_state_error(where, "control character in quoted string")
            out.append(c)
            continue
        if i + 1 == len(body):
            _go_state_error(where, "incomplete escape")
        escape = body[i + 1]
        if escape in escapes:
            out.append(escapes[escape])
            skip = i + 2
            continue
        count = {"x": 2, "u": 4, "U": 8}.get(escape, 3 if escape in "01234567" else 0)
        start = i + 1 if escape in "01234567" else i + 2
        digits = body[start:start + count]
        alphabet = "01234567" if escape in "01234567" else "0123456789abcdef"
        if not count or len(digits) != count or not all([d.lower() in alphabet for d in digits.elems()]):
            _go_state_error(where, "invalid quoted escape")
        number = int(digits, 8 if escape in "01234567" else 16)
        if number > 1114111 or (number >= 55296 and number <= 57343) or (escape in "01234567" and number > 255):
            _go_state_error(where, "invalid quoted code point")
        if escape in "01234567x":
            out.append(number)
        else:
            out.append(_go_state_codepoint(number))
        skip = start + count
    return _go_state_join_escapes(out, where)

def _go_state_join_escapes(pieces, where):
    out = []
    remaining = 0
    number = 0
    minimum = 0
    for piece in pieces:
        if type(piece) == "string":
            if remaining:
                _go_state_error(where, "invalid UTF-8 byte escape")
            out.append(piece)
        elif remaining:
            if piece < 128 or piece > 191:
                _go_state_error(where, "invalid UTF-8 byte escape")
            number = number * 64 + piece - 128
            remaining -= 1
            if not remaining:
                if number < minimum or number > 1114111 or (number >= 55296 and number <= 57343):
                    _go_state_error(where, "invalid UTF-8 byte escape")
                out.append(_go_state_codepoint(number))
        elif piece < 128:
            out.append(_go_state_codepoint(piece))
        elif piece >= 194 and piece <= 244:
            remaining = 1 if piece < 224 else (2 if piece < 240 else 3)
            number = piece % (32 if remaining == 1 else (16 if remaining == 2 else 8))
            minimum = 128 if remaining == 1 else (2048 if remaining == 2 else 65536)
        else:
            _go_state_error(where, "invalid UTF-8 byte escape")
    if remaining:
        _go_state_error(where, "incomplete UTF-8 byte escape")
    return "".join(out)

def _go_state_codepoint(number):
    if number <= 65535:
        return json_decode('"\\u' + _go_state_hex4(number) + '"')
    number -= 65536
    return json_decode('"\\u' + _go_state_hex4(55296 + number // 1024) + "\\u" + _go_state_hex4(56320 + number % 1024) + '"')

def _go_state_hex4(number):
    alphabet = "0123456789abcdef"
    return "".join([alphabet[(number // divisor) % 16] for divisor in [4096, 256, 16, 1]])

def _go_state_tokens(line, where):
    tokens = []
    start = -1
    quote = False
    escaped = False
    comment = ""
    for i in range(len(line)):
        c = line[i]
        if quote:
            if escaped:
                escaped = False
            elif c == "\\":
                escaped = True
            elif c == '"':
                quote = False
                if i + 1 < len(line) and line[i + 1] not in " \t\r()" and line[i + 1:i + 3] != "//":
                    _go_state_error(where, "unexpected character after quoted token")
            continue
        if line[i:i + 2] == "//":
            if start >= 0:
                tokens.append((line[start:i], start, i))
            comment = line[i + 2:]
            start = -1
            break
        if c in " \t\r":
            if start >= 0:
                tokens.append((line[start:i], start, i))
                start = -1
        elif c in "()":
            if start >= 0:
                tokens.append((line[start:i], start, i))
                start = -1
            tokens.append((c, i, i + 1))
        else:
            if start < 0:
                start = i
            if c == '"':
                if i != start:
                    _go_state_error(where, "quote must start a token")
                quote = True
    if quote:
        _go_state_error(where, "unterminated quoted string")
    if start >= 0:
        tokens.append((line[start:], start, len(line)))
    return tokens, comment

def _go_state_local(path):
    return path in [".", ".."] or path.startswith("./") or path.startswith("../") or path.startswith("/") or path.startswith("\\") or (len(path) >= 3 and path[1:3] in [":/", ":\\"])

def _go_state_directive(state, directive, tokens, comment, offset, where):
    if state["_mode"] == "dependency" and directive not in ["module", "go", "require"]:
        return
    args = [_go_state_unquote(t[0], where) for t in tokens]
    if not args or any([not arg or arg in ["(", ")", "=>"] for arg in args if directive != "replace"]):
        _go_state_error(where, "malformed " + directive + " directive")
    if directive in ["module", "go", "toolchain", "use"]:
        if len(args) != 1:
            _go_state_error(where, directive + " expects one argument")
        if directive == "use":
            state["uses"].append(args[0])
        else:
            if directive in state["_seen"]:
                _go_state_error(where, "duplicate " + directive + " directive")
            if directive == "go" and (tokens[0][0].startswith('"') or not _go_state_go_version(args[0])):
                normalized = _go_state_lax_go_version(tokens[0][0]) if state["_mode"] == "dependency" else ""
                if not normalized:
                    _go_state_error(where, "invalid Go version")
                args[0] = normalized
            if directive == "toolchain" and (tokens[0][0].startswith('"') or (args[0] not in ["default", "go1"] and not args[0].startswith("go1."))):
                _go_state_error(where, "invalid toolchain name")
            state["_seen"][directive] = True
            state[directive] = args[0]
    elif directive in ["require", "exclude"]:
        if len(args) != 2:
            _go_state_error(where, directive + " expects path and version")
        args[1] = _go_state_canonical_version(args[1], where)
        _go_state_check_path_major(args[0], args[1], where)
        record = {"path": args[0], "version": args[1]}
        if directive == "require":
            words = comment.strip().split()
            record["indirect"] = (len(words) == 1 and words[0] == "indirect") or (len(words) > 1 and words[0] == "indirect;")
            state["requires"].append(record)
            state["_require_spans"].append([args[0], args[1], offset + tokens[1][1], offset + tokens[1][2]])
            end = state["text"].find("\n", offset)
            state["_require_lines"].append([record, offset, end + 1 if end >= 0 else len(state["text"]), comment, bool(state["text"][offset:offset + tokens[0][1]].strip())])
        else:
            state["excludes"].append(record)
    elif directive == "replace":
        arrow = 1 if len(args) > 1 and args[1] == "=>" else 2
        if len(args) not in [arrow + 2, arrow + 3] or args[arrow] != "=>" or any([not a or a in ["(", ")", "=>"] for a in args[:arrow] + args[arrow + 1:]]):
            _go_state_error(where, "replace expects path [version] => path [version]")
        old_version = args[1] if arrow == 2 else ""
        new_path = args[arrow + 1]
        new_version = args[arrow + 2] if len(args) == arrow + 3 else ""
        _go_state_path_major(args[0], where)
        if old_version:
            old_version = _go_state_canonical_version(old_version, where)
            _go_state_check_path_major(args[0], old_version, where)
        if new_version:
            new_version = _go_state_canonical_version(new_version, where)
        if bool(new_version) == _go_state_local(new_path):
            _go_state_error(where, "replacement needs a version for a module path, and no version for a directory")
        state["replacements"].append({"path": args[0], "version": old_version, "replacement_path": new_path, "replacement_version": new_version})

def _go_state_parse(text, path, mode = "preserve"):
    state = {"module": "", "go": "1.16", "toolchain": "", "requires": [], "excludes": [], "replacements": [], "uses": [], "text": text, "_path": path, "_mode": mode, "_seen": {}, "_require_spans": [], "_require_lines": []}
    supported = ["module", "go", "toolchain", "require", "exclude", "replace", "use"]
    block = ""
    offset = 0
    for index, line in enumerate(text.split("\n")):
        where = path + ":" + str(index + 1)
        stripped = line.strip()
        head = stripped.split()[0] if stripped else ""
        verb = head.split("(")[0].split("//")[0]
        if not block and stripped and not stripped.startswith("//"):
            allowed = ["go", "toolchain", "use", "replace", "godebug"] if mode == "workspace" else ["module", "go", "toolchain", "require", "exclude", "replace", "retract", "godebug", "tool", "ignore"]
            if mode in ["module", "workspace"] and verb not in allowed:
                _go_state_error(where, "unsupported " + mode + " directive: " + verb)
        if not block and head not in supported and head.split("(")[0].split("//")[0] not in supported:
            if not stripped.startswith("//") and stripped.split("//", 1)[0].rstrip().endswith("("):
                block = "_opaque"
            offset += len(line) + 1
            continue
        if block == "_opaque":
            if stripped.split("//", 1)[0].strip() == ")":
                block = ""
            offset += len(line) + 1
            continue
        tokens, comment = _go_state_tokens(line, where)
        if not tokens:
            offset += len(line) + 1
            continue
        if block:
            if tokens[0][0] == ")":
                if len(tokens) != 1:
                    _go_state_error(where, "unexpected tokens after block close")
                block = ""
            else:
                _go_state_directive(state, block, tokens, comment, offset, where)
        else:
            directive = tokens[0][0]
            args = tokens[1:]
            if args and args[0][0] == "(":
                if directive == "go" or (directive == "toolchain" and mode != "dependency"):
                    _go_state_error(where, directive + " cannot be a block")
                if len(args) == 2 and args[1][0] == ")":
                    pass
                elif len(args) == 1:
                    block = directive
                else:
                    _go_state_error(where, "unexpected tokens after block open")
            else:
                _go_state_directive(state, directive, args, comment, offset, where)
        offset += len(line) + 1
    if block:
        _go_state_error(path + ":" + str(len(text.split("\n"))), "unterminated " + block + " block")
    return state

def _go_state_quote(value):
    if not value or "//" in value or any([c in " \t\r\n()\"'`" or ord(c) < 32 for c in value.elems()]):
        return _json_string(value)
    return value

def _go_state_require_versions(state, versions, indirect = False):
    text = state["text"]
    where = state["_path"] + ":1"
    versions = dict(versions)
    for path, version in list(versions.items()):
        if type(path) != "string" or not path or type(version) != "string" or not version:
            _go_state_error(where, "require updates need nonempty path and version; removal is not implicit")
        versions[path] = _go_state_canonical_version(version, where)
        _go_state_check_path_major(path, versions[path], where)
    out = []
    cursor = 0
    seen = {}
    for path, old_version, start, end in state["_require_spans"]:
        seen[path] = True
        if path in versions and versions[path] != old_version:
            out.append(text[cursor:start])
            version = versions[path]
            out.append(_json_string(version) if text[start:end].startswith('"') else version)
            cursor = end
    out.append(text[cursor:])
    result = "".join(out)
    newline = "\r\n" if "\r\n" in text else "\n"
    for path in sorted(versions):
        if path not in seen:
            if result and not result.endswith("\n"):
                result += newline
            result += "require " + _go_state_quote(path) + " " + versions[path] + (" // indirect" if indirect else "") + newline
    return result

def _go_state_set_requirements(state, versions, direct):
    text = state["text"]
    newline = "\r\n" if "\r\n" in text else "\n"
    out = []
    cursor = 0
    seen = {}
    for entry, start, end, comment, standalone in state["_require_lines"]:
        out.append(text[cursor:start])
        cursor = end
        path = entry["path"]
        if path not in versions or path in seen:
            continue
        seen[path] = True
        if versions[path] == entry["version"] and entry["indirect"] == (path not in direct):
            out.append(text[start:end])
            continue
        comment = comment.strip()
        if comment == "indirect":
            comment = ""
        elif comment.startswith("indirect;"):
            comment = comment[len("indirect;"):].strip()
        if path not in direct:
            comment = "indirect" + ("; " + comment if comment else "")
        out.append(("require " if standalone else "\t") + _go_state_quote(path) + " " + versions[path] + (" // " + comment if comment else "") + newline)
    out.append(text[cursor:])
    result = "".join(out)
    missing = {path: version for path, version in versions.items() if path not in seen}
    for path in sorted(missing):
        if result and not result.endswith("\n"):
            result += newline
        result += "require " + _go_state_quote(path) + " " + missing[path] + (" // indirect" if path not in direct else "") + newline
    return result

def _go_state_sum_record(line, where):
    fields = line.split()
    if len(fields) != 3:
        _go_state_error(where, "checksum record needs three fields")
    path, version, checksum = fields
    version_parts = version.split("/", 1)
    _go_state_semver_key(version_parts[0], where)
    if len(version_parts) == 2 and version_parts[1] != "go.mod":
        _go_state_error(where, "invalid checksum version suffix")
    if checksum.startswith("h1:"):
        digest = checksum[3:]
        if len(digest) != 44 or digest[-1:] != "=" or digest[-2] not in "AEIMQUYcgkosw048" or not all([c in "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/" for c in digest[:-1].elems()]):
            _go_state_error(where, "corrupt h1 checksum")
    elif ":" not in checksum or not checksum.split(":", 1)[0] or not checksum.split(":", 1)[1]:
        _go_state_error(where, "invalid checksum algorithm record")
    return (path, version, checksum)

def _go_state_sum_sort_key(record):
    path, version, checksum = record
    pieces = version.split("/", 1)
    return (path, _go_state_semver_key(pieces[0], "go.sum"), pieces[1] if len(pieces) == 2 else "", checksum)

def _go_state_update_sums(text, records):
    existing = {}
    supported = {}
    for index, line in enumerate(text.split("\n")):
        if not line.strip():
            continue
        record = _go_state_sum_record(line, "go.sum:" + str(index + 1))
        existing[record] = True
        if record[2].startswith("h1:"):
            key = record[:2]
            if key in supported and supported[key] != record[2]:
                _go_state_error("go.sum:" + str(index + 1), "conflicting h1 checksums for " + record[0] + " " + record[1])
            supported[key] = record[2]
    merged = dict(existing)
    for index, line in enumerate(records):
        where = "authenticated checksum:" + str(index + 1)
        if "\n" in line or "\r" in line:
            _go_state_error(where, "expected one native checksum line")
        record = _go_state_sum_record(line, where)
        if record[2].startswith("h1:"):
            key = record[:2]
            if key in supported and supported[key] != record[2]:
                _go_state_error(where, "conflicting h1 checksums for " + record[0] + " " + record[1])
            supported[key] = record[2]
        merged[record] = True
    if len(merged) == len(existing):
        return text
    return "".join([" ".join(record) + "\n" for record in sorted(merged, key = _go_state_sum_sort_key)])
