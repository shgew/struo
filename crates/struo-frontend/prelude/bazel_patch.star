# Pure-Starlark unified diff patcher for Bazel single_version_override,
# source.json patches, and http_archive patches without external tools.

def _bazel_patch_strip_path(raw, strip):
    path = raw.split("\t")[0].strip()
    if path == "/dev/null":
        return None
    if path.startswith('"') and path.endswith('"') and len(path) >= 2:
        path = path[1:-1]
    parts = [part for part in path.split("/") if part and part != "."]
    if strip > 0:
        if len(parts) <= strip:
            return None
        parts = parts[strip:]
    if not parts or any([part == ".." for part in parts]):
        fail("Bazel patch path escapes repository root: " + raw)
    return "/".join(parts)

def _bazel_patch_parse_range(token):
    # "+1,4" or "-10" -> (start_1based, count)
    body = token[1:]
    start_s, comma, count_s = body.partition(",")
    start = int(start_s)
    count = int(count_s) if comma else 1
    return (start, count)

def _bazel_patch_parse(patch_text):
    lines = patch_text.replace("\r\n", "\n").split("\n")
    if lines and lines[-1] == "":
        lines = lines[:-1]
    entries = []
    index = 0
    total = len(lines)
    for _ in range(total + 1):
        if index >= total:
            break
        line = lines[index]
        if line.startswith("--- ") and index + 1 < total and lines[index + 1].startswith("+++ "):
            old_raw = line[4:]
            new_raw = lines[index + 1][4:]
            index += 2
            hunks = []
            for _ in range(total + 1):
                if index >= total:
                    break
                header = lines[index]
                if not header.startswith("@@ "):
                    if header.startswith("--- ") or header.startswith("diff "):
                        break
                    index += 1
                    continue
                parts = header.split(" ")
                if len(parts) < 4 or parts[3] != "@@":
                    fail("Malformed unified diff hunk header: " + header)
                old_start, old_count = _bazel_patch_parse_range(parts[1])
                new_start, new_count = _bazel_patch_parse_range(parts[2])
                index += 1
                hunk_lines = []
                old_seen = 0
                new_seen = 0
                old_no_newline = False
                new_no_newline = False
                last_tag = " "
                for _ in range(total + 1):
                    if index >= total or (old_seen >= old_count and new_seen >= new_count and (index >= total or not lines[index].startswith("\\"))):
                        break
                    item = lines[index]
                    if item.startswith("\\"):
                        if last_tag == "-":
                            old_no_newline = True
                        elif last_tag == "+":
                            new_no_newline = True
                        else:
                            old_no_newline = True
                            new_no_newline = True
                        index += 1
                        continue
                    if item.startswith(" ") or item == "":
                        text = item[1:] if item.startswith(" ") else ""
                        hunk_lines.append((" ", text))
                        old_seen += 1
                        new_seen += 1
                        last_tag = " "
                    elif item.startswith("-"):
                        hunk_lines.append(("-", item[1:]))
                        old_seen += 1
                        last_tag = "-"
                    elif item.startswith("+"):
                        hunk_lines.append(("+", item[1:]))
                        new_seen += 1
                        last_tag = "+"
                    else:
                        break
                    index += 1
                if old_seen != old_count or new_seen != new_count:
                    fail("Unified diff hunk line count mismatch: " + header)
                hunks.append({
                    "old_start": old_start,
                    "old_count": old_count,
                    "new_start": new_start,
                    "new_count": new_count,
                    "lines": hunk_lines,
                    "old_no_newline": old_no_newline,
                    "new_no_newline": new_no_newline,
                })
            entries.append({"old_raw": old_raw, "new_raw": new_raw, "hunks": hunks})
        else:
            index += 1
    return entries

def _bazel_patch_match_at(source_lines, position, expected):
    if position < 0 or position + len(expected) > len(source_lines):
        return False
    for offset in range(len(expected)):
        if source_lines[position + offset] != expected[offset]:
            return False
    return True

def _bazel_patch_apply_hunks(original, hunks, path):
    has_trailing_newline = original.endswith("\n") if original else True
    if original == "":
        source_lines = []
    else:
        normalized = original.replace("\r\n", "\n")
        source_lines = normalized[:-1].split("\n") if normalized.endswith("\n") else normalized.split("\n")
    out = []
    cursor = 0
    trailing_newline = has_trailing_newline
    for hunk in hunks:
        expected = [text for tag, text in hunk["lines"] if tag in [" ", "-"]]
        replacement = [text for tag, text in hunk["lines"] if tag in [" ", "+"]]
        target = (hunk["old_start"] - 1) if hunk["old_start"] > 0 else 0
        pos = -1
        if _bazel_patch_match_at(source_lines, target, expected) and target >= cursor:
            pos = target
        else:
            for delta in range(1, len(source_lines) + 1):
                if target + delta >= cursor and _bazel_patch_match_at(source_lines, target + delta, expected):
                    pos = target + delta
                    break
                if target - delta >= cursor and _bazel_patch_match_at(source_lines, target - delta, expected):
                    pos = target - delta
                    break
        if pos < 0:
            fail("Bazel patch hunk failed to apply to " + path + " at line " + str(hunk["old_start"]))
        out.extend(source_lines[cursor:pos])
        out.extend(replacement)
        cursor = pos + len(expected)
        if cursor == len(source_lines):
            if hunk["new_no_newline"]:
                trailing_newline = False
            elif any([tag == "+" for tag, _ in hunk["lines"]]):
                trailing_newline = True
    out.extend(source_lines[cursor:])
    if not out:
        return ""
    return "\n".join(out) + ("\n" if trailing_newline else "")

def _bazel_patch_apply_file(original, patch_text, target_path, strip = 0):
    """Applies only hunks targeting `target_path` from `patch_text` to `original`."""
    content = original
    for entry in _bazel_patch_parse(patch_text):
        old_path = _bazel_patch_strip_path(entry["old_raw"], strip)
        new_path = _bazel_patch_strip_path(entry["new_raw"], strip)
        path = new_path or old_path
        if path != target_path:
            continue
        if new_path == None:
            content = ""
        else:
            content = _bazel_patch_apply_hunks(content, entry["hunks"], path)
    return content

def _bazel_patch_apply_tree(files, patch_text, strip = 0):
    """Applies all hunks in `patch_text` to a `{path: text}` map and returns the updated map."""
    updated = dict(files)
    for entry in _bazel_patch_parse(patch_text):
        old_path = _bazel_patch_strip_path(entry["old_raw"], strip)
        new_path = _bazel_patch_strip_path(entry["new_raw"], strip)
        if old_path == None and new_path != None:
            updated[new_path] = _bazel_patch_apply_hunks("", entry["hunks"], new_path)
        elif new_path == None and old_path != None:
            if old_path not in updated:
                fail("Bazel patch deletes missing file: " + old_path)
            _bazel_patch_apply_hunks(updated[old_path], entry["hunks"], old_path)
            updated.pop(old_path)
        elif new_path != None:
            if old_path not in updated:
                fail("Bazel patch modifies missing file: " + str(old_path))
            patched = _bazel_patch_apply_hunks(updated[old_path], entry["hunks"], new_path)
            if old_path != new_path:
                updated.pop(old_path)
            updated[new_path] = patched
    return updated
