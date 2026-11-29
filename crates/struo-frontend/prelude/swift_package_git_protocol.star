def _swiftpm_git_advertisement_url(location):
    url = _swiftpm_git_acquisition_url(location)
    if any([part in url for part in ["?", "#", "\\"]]) or any([point <= 32 or point == 127 for point in url.codepoints()]):
        fail("Swift package mutable Git refs require an anonymous HTTPS or absolute local repository")
    if url.startswith("file:///"):
        return "git+" + url
    authority = url[len("https://"):].split("/")[0] if url.startswith("https://") else ""
    if not authority or "@" in authority:
        fail("Swift package mutable Git refs require an anonymous HTTPS or absolute local repository")
    return "git+" + url

def _swiftpm_git_acquisition_url(location):
    if not location.startswith("/"):
        return location
    parts = []
    digits = "0123456789ABCDEF"
    for character in location.elems():
        if character in "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789/-._~":
            parts.append(character)
            continue
        point = list(character.codepoints())[0]
        if point < 128:
            encoded = [point]
        elif point < 2048:
            encoded = [192 + point // 64, 128 + point % 64]
        elif point < 65536:
            encoded = [224 + point // 4096, 128 + (point // 64) % 64, 128 + point % 64]
        else:
            encoded = [240 + point // 262144, 128 + (point // 4096) % 64, 128 + (point // 64) % 64, 128 + point % 64]
        parts.extend(["%" + digits[byte // 16] + digits[byte % 16] for byte in encoded])
    return "file://" + "".join(parts)

def _swiftpm_git_packet(body, offset):
    prefix = body[offset:offset + 4]
    if len(prefix) != 4 or any([c not in "0123456789abcdef" for c in prefix.elems()]):
        fail("invalid Git advertisement packet length")
    size = int(prefix, 16)
    start = offset + 4
    if size == 0:
        return (None, start)
    if size < 5 or size > 65520:
        fail("unsupported Git advertisement packet length")
    count = 0
    consumed = 0
    for point in body[start:start + size - 4].codepoints():
        consumed += 1 if point < 128 else (2 if point < 2048 else (3 if point < 65536 else 4))
        count += 1
        if consumed >= size - 4:
            break
    if consumed != size - 4:
        fail("truncated or invalid UTF-8 Git advertisement packet")
    return (body[start:start + count], start + count)

def _swiftpm_git_refname(name):
    name = name[:-3] if name.endswith("^{}") else name
    return name == "HEAD" or (name.startswith("refs/") and not any([part in name for part in ["..", "@{", "//", "\\", "~", "^", ":", "?", "*", "["]]) and not any([point <= 32 or point == 127 for point in name.codepoints()]) and all([part and not part.startswith(".") and not part.endswith(".lock") for part in name.split("/")]) and not name.endswith("."))

def _swiftpm_git_observed_refs(body):
    if body and not body.endswith("\n"):
        fail("truncated Git reference observation")
    lines = body.splitlines()
    if len(lines) > 100000:
        fail("Git reference observation exceeds the reference budget")
    refs = {}
    symbolic = {}
    width = None
    for line in lines:
        record = line.split("\t")
        if len(record) != 2 or not _swiftpm_git_refname(record[1]):
            fail("invalid Git reference observation")
        value, name = record
        if value.startswith("ref: "):
            target = value[len("ref: "):]
            if not _swiftpm_git_refname(target) or target.endswith("^{}") or name.endswith("^{}") or name in symbolic:
                fail("invalid or duplicate symbolic Git reference")
            symbolic[name] = target
        else:
            if width == None:
                width = len(value)
            if width not in [40, 64] or len(value) != width or value == "0" * width or any([c not in "0123456789abcdef" for c in value.elems()]) or name in refs:
                fail("invalid or duplicate Git reference object ID")
            refs[name] = value
    if any([not name.startswith("refs/tags/") or name[:-3] not in refs for name in refs if name.endswith("^{}")]):
        fail("orphan or non-tag peeled Git reference")
    if any([name not in refs or target not in refs or refs[name] != refs[target] for name, target in symbolic.items()]):
        fail("inconsistent symbolic Git reference")
    return "\n".join([refs[name] + "\t" + name for name in sorted(refs)])

def _swiftpm_git_advertised_refs(body):
    payload, offset = _swiftpm_git_packet(body, 0)
    if payload not in ["# service=git-upload-pack", "# service=git-upload-pack\n"]:
        fail("unsupported Git advertisement service or protocol")
    payload, offset = _swiftpm_git_packet(body, offset)
    if payload != None:
        fail("Git advertisement is missing its service flush")
    refs = {}
    width = 40
    empty = False
    for index in range(100001):
        payload, offset = _swiftpm_git_packet(body, offset)
        if payload == None:
            if index == 0 or offset != len(body):
                fail("empty or trailing Git advertisement data")
            if any([not name.startswith("refs/tags/") or name[:-3] not in refs for name in refs if name.endswith("^{}")]):
                fail("orphan or non-tag peeled Git advertisement ref")
            return "\n".join([refs[name] + "\t" + name for name in sorted(refs)])
        if empty:
            fail("Git advertisement has refs after its empty-repository marker")
        line = payload[:-1] if payload.endswith("\n") else payload
        parts = line.split("\x00")
        if index == 0:
            if len(parts) != 2 or not parts[1] or any([point < 32 or point == 127 for point in parts[1].codepoints()]):
                fail("invalid Git advertisement capabilities")
            formats = [cap[len("object-format="):] for cap in parts[1].split(" ") if cap.startswith("object-format=")]
            if len(formats) > 1 or (formats and formats[0] not in ["sha1", "sha256"]):
                fail("unsupported Git advertisement object format")
            width = 64 if formats == ["sha256"] else 40
        elif len(parts) != 1:
            fail("Git advertisement capabilities occur after the first ref")
        record = parts[0].split(" ")
        if len(record) != 2 or len(record[0]) != width or any([c not in "0123456789abcdef" for c in record[0].elems()]):
            fail("invalid Git advertisement object ID or ref")
        revision, name = record
        if index == 0 and name == "capabilities^{}" and revision == "0" * width:
            empty = True
        elif revision == "0" * width or not _swiftpm_git_refname(name) or name in refs:
            fail("invalid or duplicate Git advertisement ref")
        else:
            refs[name] = revision
    fail("Git advertisement exceeds the reference budget")
