def _zig_zon_members(tokens, open_index):
    end = _zig_zon_struct_end(tokens, open_index)
    members = {}
    index = open_index + 1
    for _ in range(len(tokens)):
        if index >= end:
            break
        start = index
        field = _zig_zon_field_at(tokens, index, encoded_name = True)
        if field == None or tokens[field[1]]["value"] != "=":
            fail("expected field assignment in build.zig.zon")
        name, equals = field
        if name in members:
            fail("duplicate field `" + name + "` in build.zig.zon")
        value_start = equals + 1
        index = value_start
        depth = 0
        for _ in range(len(tokens)):
            if index >= end:
                break
            token = tokens[index]
            value = token["value"] if token["kind"] == "punct" else ""
            if depth == 0 and value == ",":
                break
            if value == "{":
                depth += 1
            elif value == "}":
                depth -= 1
            index += 1
        if index == value_start:
            fail("missing value in build.zig.zon")
        comma = index if index < end else None
        members[name] = {"start": start, "value_start": value_start, "value_end": index, "comma": comma}
        index += 1
    return members

def _zig_zon_member_struct(tokens, member):
    start = member["value_start"]
    if tokens[start]["value"] != "." or tokens[start + 1]["value"] != "{" or _zig_zon_struct_end(tokens, start + 1) != member["value_end"] - 1:
        fail("expected dependency struct in build.zig.zon")
    return start + 1

def _zig_zon_apply(source, replacements, start, end):
    parts = []
    position = start
    for edit_start, edit_end, value in sorted(replacements):
        if edit_start < position:
            fail("overlapping build.zig.zon edits")
        parts.extend([source[position:edit_start], value])
        position = edit_end
    parts.append(source[position:end])
    return "".join(parts)

def _zig_zon_edit_struct(source, tokens, open_index, edits, whole_source = False, quote_names = False):
    members = _zig_zon_members(tokens, open_index)
    close = _zig_zon_struct_end(tokens, open_index)
    replacements = []
    additions = []
    for name in sorted(edits):
        value = edits[name]
        member = members.get(_zig_zon_name_key(name))
        if member == None:
            if value != None:
                identifier = "@" + _zig_string_literal(name) if quote_names else name
                additions.append("." + identifier + " = " + value + ", ")
        elif value == None:
            start = tokens[member["start"]]["start"]
            end = tokens[member["comma"]]["end"] if member["comma"] != None else tokens[member["value_end"] - 1]["end"]
            replacements.append((start, end, ""))
        else:
            replacements.append((tokens[member["value_start"]]["start"], tokens[member["value_end"] - 1]["end"], value))
    if additions:
        deleted = {_zig_zon_name_key(name): True for name in edits if edits[name] == None}
        retained = [member for name, member in members.items() if name not in deleted]
        if retained:
            last = retained[-1]
            if last["comma"] == None:
                last_end = tokens[last["value_end"] - 1]["end"]
                replacements.append((last_end, last_end, ","))
        replacements.append((tokens[close]["start"], tokens[close]["start"], " " + "".join(additions)))
    start = 0 if whole_source else tokens[open_index - 1]["start"]
    end = len(source) if whole_source else tokens[close]["end"]
    return _zig_zon_apply(source, replacements, start, end)

def _zig_zon_dependency_edit(source, tokens, member, changes):
    if type(changes) != "dict" or any([name not in ["url", "hash", "path", "lazy"] for name in changes]):
        fail("dependency edits accept only url, hash, path and lazy fields")
    if changes.get("url") != None and changes.get("path") != None:
        fail("a Zig dependency must have exactly one of url or path")
    values = {}
    if member != None:
        open_index = _zig_zon_member_struct(tokens, member)
        fields = _zig_zon_members(tokens, open_index)
        for name in fields:
            field = fields[name]
            values[name] = _zig_zon_scalar(tokens, field["value_start"], field["value_end"])
    values.update(changes)
    edits = dict(changes)
    if changes.get("path") != None:
        values["url"] = None
        values["hash"] = None
        edits.update({"url": None, "hash": None})
    elif changes.get("url") != None:
        values["path"] = None
        edits["path"] = None
    if values.get("path") != None:
        if values.get("url") != None or values.get("hash") != None:
            fail("path dependencies cannot have url or hash fields")
        required = ["path"]
    else:
        required = ["url", "hash"]
    for name in required:
        if type(values.get(name)) != "string" or not values[name]:
            fail("resolved Zig dependency requires a nonempty `" + name + "`")
    if values.get("lazy") != None and type(values["lazy"]) != "bool":
        fail("Zig dependency lazy must be a bool or None")
    rendered = {}
    for name, value in edits.items():
        if value != None and name != "lazy" and type(value) != "string":
            fail("Zig dependency `" + name + "` must be a string")
        rendered[name] = None if value == None else ("true" if value else "false") if name == "lazy" else _zig_string_literal(value)
    if member == None:
        fields = ["." + name + " = " + rendered[name] for name in ["url", "hash", "path", "lazy"] if rendered.get(name) != None]
        return ".{ " + ", ".join(fields) + " }"
    return _zig_zon_edit_struct(source, tokens, open_index, rendered)

def zig_update_manifest(source, edits):
    if type(source) != "string" or type(edits) != "dict":
        fail("zig_update_manifest requires source text and a dependency edit dict")
    if not edits:
        return source
    tokens = _zig_zon_tokens(source, encoded_strings = True)
    if len(tokens) < 3 or tokens[0]["value"] != "." or tokens[1]["value"] != "{" or _zig_zon_struct_end(tokens, 1) != len(tokens) - 1:
        fail("build.zig.zon must contain one root struct")
    root = _zig_zon_members(tokens, 1)
    dependencies = root.get("dependencies")
    members = _zig_zon_members(tokens, _zig_zon_member_struct(tokens, dependencies)) if dependencies != None else {}
    replacements = {}
    for alias in sorted(edits):
        if type(alias) != "string" or not alias:
            fail("Zig dependency aliases must be nonempty strings")
        changes = edits[alias]
        replacements[alias] = None if changes == None else _zig_zon_dependency_edit(source, tokens, members.get(_zig_zon_name_key(alias)), changes)
    if dependencies != None:
        value = _zig_zon_edit_struct(source, tokens, _zig_zon_member_struct(tokens, dependencies), replacements, quote_names = True)
    else:
        fields = [".@" + _zig_string_literal(alias) + " = " + replacements[alias] for alias in sorted(replacements) if replacements[alias] != None]
        if not fields:
            return source
        value = ".{ " + ", ".join(fields) + " }"
    return _zig_zon_edit_struct(source, tokens, 1, {"dependencies": value}, whole_source = True)
