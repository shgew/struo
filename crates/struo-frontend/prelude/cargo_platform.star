def _cargo_platform_tokens(expression, budget, allow_invalid = False):
    if not _cargo_solver_spend(budget, len(expression)):
        return None
    tokens = []
    word = []
    quoted = None
    for index, character in enumerate(expression.elems()):
        if quoted != None:
            if character == "\"":
                tokens.append(expression[quoted:index + 1])
                quoted = None
            continue
        if character in "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ_" or (character in "0123456789" and word and word != ["r", "#"]):
            word.append(character)
            continue
        if character == "#" and word == ["r"]:
            word.append(character)
            continue
        if word:
            tokens.append("".join(word))
            word = []
        if character == "\"":
            quoted = index
        elif character in "(),=":
            tokens.append(character)
        elif character != " ":
            return _cargo_parse_error("invalid Cargo platform condition `" + expression + "`", allow_invalid)
    if quoted != None:
        return _cargo_parse_error("unterminated Cargo platform condition string", allow_invalid)
    if word:
        tokens.append("".join(word))
    return tokens

def _cargo_platform_matches(expression, platform, budget, allow_invalid = False):
    if expression == None:
        return True
    if not _cargo_solver_spend(budget, len(expression)):
        return None
    if not expression.startswith("cfg(") or not expression.endswith(")"):
        if any([not (character.isalnum() or character in "_-.") for character in expression.elems()]):
            return _cargo_parse_error("invalid Cargo target name `" + expression + "`", allow_invalid)
        return expression == platform["triple"]
    tokens = _cargo_platform_tokens(expression[4:-1], budget, allow_invalid)
    if tokens == None:
        return None
    frames = [{"kind": "root", "values": [], "expect": True}]
    cursor = 0
    cfg = platform.get("cfg") or {}
    for _ in range(len(tokens)):
        if cursor >= len(tokens):
            break
        if not _cargo_solver_spend(budget, 1):
            return None
        token = tokens[cursor]
        frame = frames[-1]
        if token == ")":
            if len(frames) == 1:
                return _cargo_parse_error("unmatched Cargo platform condition parenthesis", allow_invalid)
            frames.pop()
            values = frame["values"]
            kind = frame["kind"]
            if kind == "not" and (len(values) != 1 or frame["expect"]):
                return _cargo_parse_error("Cargo platform `" + kind + "` requires one predicate", allow_invalid)
            value = all(values) if kind == "all" else any(values) if kind == "any" else not values[0]
            frames[-1]["values"].append(value)
            frames[-1]["expect"] = False
            cursor += 1
        elif token == ",":
            if frame["expect"] or frame["kind"] in ["root", "not"]:
                return _cargo_parse_error("unexpected comma in Cargo platform condition", allow_invalid)
            frame["expect"] = True
            cursor += 1
        elif frame["expect"]:
            if token in ["(", "=", "", "r#"] or token.startswith("\""):
                return _cargo_parse_error("invalid Cargo platform predicate", allow_invalid)
            if token in ["all", "any", "not"]:
                if cursor + 1 >= len(tokens) or tokens[cursor + 1] != "(":
                    return _cargo_parse_error("Cargo platform `" + token + "` requires parentheses", allow_invalid)
                frames.append({"kind": token, "values": [], "expect": True})
                cursor += 2
            elif cursor + 1 < len(tokens) and tokens[cursor + 1] == "=":
                if cursor + 2 >= len(tokens) or not tokens[cursor + 2].startswith("\""):
                    return _cargo_parse_error("Cargo platform values must be quoted strings", allow_invalid)
                frame["values"].append(tokens[cursor + 2][1:-1] in cfg.get(token.removeprefix("r#"), []))
                frame["expect"] = False
                cursor += 3
            else:
                name = token.removeprefix("r#")
                frame["values"].append(name == "true" or (name != "false" and name in cfg and not cfg[name]))
                frame["expect"] = False
                cursor += 1
        else:
            return _cargo_parse_error("missing comma in Cargo platform condition", allow_invalid)
    if len(frames) != 1 or len(frames[0]["values"]) != 1 or frames[0]["expect"]:
        return _cargo_parse_error("incomplete Cargo platform condition", allow_invalid)
    return frames[0]["values"][0]
