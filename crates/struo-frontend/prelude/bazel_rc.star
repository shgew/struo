_BAZEL_RC_LOADING = ["--incompatible_disallow_empty_glob", "--incompatible_java_info_merge_runtime_module_flags"]
_BAZEL_RC_BUILD_VALUES = [
    "--java_language_version", "--java_runtime_version", "--tool_java_language_version",
    "--tool_java_runtime_version", "--javacopt", "--cxxopt", "--host_cxxopt",
]
_BAZEL_RC_SWITCHES = _BAZEL_RC_LOADING + ["--interface_shared_objects"]

def _bazel_rc_error(line, reason):
    _diagnostic_fail(
        "bazel_rc_graph_unsupported", "resolver_inputs", ".bazelrc line " + str(line) + ": " + reason,
        "Use supported unconditional common, build or test options in the workspace .bazelrc",
    )

def _bazel_rc_words(line, number):
    words = []
    token = []
    quote = ""
    escape = False
    for char in line.elems():
        if escape:
            token.append(char)
            escape = False
        elif char == "\\":
            escape = True
        elif quote:
            if char == quote:
                quote = ""
            else:
                token.append(char)
        elif char == "#":
            break
        elif char in ["'", '"']:
            quote = char
        elif char in " \t\r":
            if token:
                words.append("".join(token))
                token = []
        else:
            token.append(char)
    if quote or escape:
        _bazel_rc_error(number, "unterminated quote or escape")
    if token:
        words.append("".join(token))
    return words

def _bazel_rc_read(source):
    sections = {"common": [], "build": [], "test": []}
    logical = ""
    first = 1
    for index, line in enumerate(source.replace("\r\n", "\n").split("\n")):
        logical += line
        if line.endswith("\\"):
            logical = logical[:-1]
            continue
        number = first
        first = index + 2
        words = _bazel_rc_words(logical.strip(" \t\r\f\v"), number)
        logical = ""
        if not words:
            continue
        section = words[0]
        if section not in sections:
            _bazel_rc_error(number, "unsupported directive `" + section + "`")
        value_pending = None
        for word in words[1:]:
            if value_pending:
                sections[section].append(value_pending + "=" + word)
                value_pending = None
                continue
            name, equals, value = word.partition("=")
            if name in _BAZEL_RC_BUILD_VALUES:
                if equals:
                    sections[section].append(word)
                else:
                    value_pending = name
                continue
            positive = "--" + name[4:] if name.startswith("--no") else name
            if positive in _BAZEL_RC_SWITCHES and (not equals or (name == positive and value in ["true", "false", "1", "0"])):
                sections[section].append(word)
                continue
            _bazel_rc_error(number, "unsupported option `" + name + "` in `" + section + "`")
        if value_pending:
            _bazel_rc_error(number, "missing value for `" + value_pending + "`")
    if logical:
        _bazel_rc_error(first, "unterminated continuation")
    return sections

def _bazel_rc_flags(graph, operation):
    sections = graph.get("rc", {})
    build = sections.get("common", []) + sections.get("build", [])
    explicit = graph["attrs"].get("native_flags", [])
    if operation == "query":
        # This loading query discovers packages for a build, not standalone bazel query.
        loading = _BAZEL_RC_LOADING + ["--no" + name[2:] for name in _BAZEL_RC_LOADING]
        return [flag for flag in build if flag.partition("=")[0] in loading]
    if operation == "repository" or operation == "extension":
        return build + sections.get("test", []) + [flag for flag in explicit if flag.startswith("--repo_env=")]
    # The output projection is a fallback for aquery, not a native test query.
    return build + explicit
