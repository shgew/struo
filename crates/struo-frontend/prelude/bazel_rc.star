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

# Full pure-Starlark .bazelrc loader supporting `import`, `try-import`, named
# configs (`build:ci`, `common:linux`), `--config=...`, platform-specific
# configs, and all standard Bazel build/test/run/common flags.

def _bazel_rc_resolve_import_path(raw, workspace_root):
    if raw.startswith("%workspace%/"):
        return workspace_root + "/" + raw[len("%workspace%/"):]
    if raw.startswith("/"):
        return raw
    return workspace_root + "/" + raw

def _bazel_rc_parse_file(source, workspace_root, entries, visited, file_map = None):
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
        directive = words[0]
        if directive in ["import", "try-import"]:
            if len(words) < 2:
                if directive == "import":
                    _bazel_rc_error(number, "missing path for `import`")
                continue
            target = _bazel_rc_resolve_import_path(words[1], workspace_root)
            if target in visited:
                continue
            visited[target] = True
            if file_map != None:
                rel = words[1][len("%workspace%/"):] if words[1].startswith("%workspace%/") else words[1]
                imported = file_map.get(rel)
            else:
                imported = host_file_read(target) if host_file_exists(target) else None
            if imported == None:
                if directive == "import":
                    _bazel_rc_error(number, "imported rc file not found: " + words[1])
                continue
            _bazel_rc_parse_file(imported, workspace_root, entries, visited, file_map = file_map)
            continue
        cmd, has_cfg, cfg_name = directive.partition(":")
        entries.append({
            "command": cmd,
            "config": cfg_name if has_cfg else "",
            "flags": list(words[1:]),
        })
    if logical:
        _bazel_rc_error(first, "unterminated continuation")

def _bazel_rc_normalize_flags(raw_flags):
    out = []
    i = 0
    n = len(raw_flags)
    value_flags = [
        "--config", "--compilation_mode", "-c", "--copt", "--cxxopt", "--conlyopt",
        "--linkopt", "--host_copt", "--host_cxxopt", "--host_linkopt", "--define",
        "--features", "--action_env", "--test_env", "--repo_env", "--platforms",
        "--host_platform", "--extra_toolchains", "--extra_execution_platforms",
        "--cpu", "--test_arg", "--test_output", "--test_filter", "--javacopt",
        "--java_language_version", "--java_runtime_version",
    ]
    for _ in range(n + 1):
        if i >= n:
            break
        tok = raw_flags[i]
        i += 1
        if tok == "-c" and i < n:
            out.append("--compilation_mode=" + raw_flags[i])
            i += 1
        elif tok in value_flags and i < n:
            out.append(tok + "=" + raw_flags[i])
            i += 1
        else:
            out.append(tok)
    return out

def _bazel_rc_load_full(workspace_root, command = "build", active_configs = None, platform_os = "linux", extra_flags = None, file_map = None):
    """Loads `.bazelrc` (plus imports) and resolves active command/config flags into structured build options."""
    entries = []
    visited = {}
    if file_map != None:
        root_text = file_map.get(".bazelrc")
        if root_text != None:
            visited[workspace_root + "/.bazelrc"] = True
            _bazel_rc_parse_file(root_text, workspace_root, entries, visited, file_map = file_map)
    else:
        root_rc = workspace_root + "/.bazelrc"
        root_text = host_file_read(root_rc) if host_file_exists(root_rc) else None
        if root_text != None:
            visited[root_rc] = True
            _bazel_rc_parse_file(root_text, workspace_root, entries, visited)

    # Command inheritance matching Bazel:
    # common -> build -> test / run / aquery / cquery
    inheritance = {
        "common": ["common"],
        "query": ["common", "query"],
        "build": ["common", "build"],
        "cquery": ["common", "build", "cquery"],
        "aquery": ["common", "build", "aquery"],
        "test": ["common", "build", "test"],
        "run": ["common", "build", "run"],
    }
    allowed_cmds = inheritance.get(command, ["common", "build"])

    # Collect base flags and discover --config and --enable_platform_specific_config
    base_flags = []
    for e in entries:
        if e["config"] == "" and e["command"] in allowed_cmds:
            base_flags.extend(_bazel_rc_normalize_flags(e["flags"]))
    extra = _bazel_rc_normalize_flags(extra_flags or [])

    requested_configs = list(active_configs or [])
    enable_platform_cfg = False
    for flag in base_flags + extra:
        if flag == "--enable_platform_specific_config" or flag == "--enable_platform_specific_config=true":
            enable_platform_cfg = True
        elif flag == "--noenable_platform_specific_config" or flag == "--enable_platform_specific_config=false":
            enable_platform_cfg = False
        elif flag.startswith("--config="):
            requested_configs.append(flag[len("--config="):])
    if enable_platform_cfg:
        os_cfg = {"darwin": "macos", "macos": "macos", "windows": "windows"}.get(platform_os, "linux")
        requested_configs.append(os_cfg)

    # Expand transitive --config=... references deterministically
    expanded_flags = list(base_flags)
    seen_cfgs = {}
    queue = list(requested_configs)
    for _ in range(64):
        if not queue:
            break
        cfg = queue.pop(0)
        if cfg in seen_cfgs:
            continue
        seen_cfgs[cfg] = True
        for e in entries:
            if e["config"] == cfg and e["command"] in allowed_cmds:
                norm = _bazel_rc_normalize_flags(e["flags"])
                for f in norm:
                    if f.startswith("--config="):
                        sub = f[len("--config="):]
                        if sub not in seen_cfgs:
                            queue.append(sub)
                    else:
                        expanded_flags.append(f)
    expanded_flags.extend(extra)

    # Parse resolved flags into structured engine options
    opts = {
        "compilation_mode": "fastbuild",
        "cpu": None,
        "copts": [],
        "cxxopts": [],
        "conlyopts": [],
        "linkopts": [],
        "defines": {},
        "features": [],
        "disabled_features": [],
        "action_env": {},
        "test_env": {},
        "test_args": [],
        "platforms": [],
        "extra_toolchains": [],
        "extra_execution_platforms": [],
        "build_settings": {},
        "disallow_empty_glob": False,
        "raw_flags": expanded_flags,
    }
    for flag in expanded_flags:
        if flag.startswith("--compilation_mode="):
            mode = flag[len("--compilation_mode="):]
            if mode in ["fastbuild", "dbg", "opt"]:
                opts["compilation_mode"] = mode
        elif flag.startswith("--cpu="):
            opts["cpu"] = flag[len("--cpu="):]
        elif flag.startswith("--copt="):
            opts["copts"].append(flag[len("--copt="):])
        elif flag.startswith("--cxxopt="):
            opts["cxxopts"].append(flag[len("--cxxopt="):])
        elif flag.startswith("--conlyopt="):
            opts["conlyopts"].append(flag[len("--conlyopt="):])
        elif flag.startswith("--linkopt="):
            opts["linkopts"].append(flag[len("--linkopt="):])
        elif flag.startswith("--define="):
            kv = flag[len("--define="):]
            k, _, v = kv.partition("=")
            opts["defines"][k] = v
        elif flag.startswith("--features="):
            feat = flag[len("--features="):]
            if feat.startswith("-"):
                opts["disabled_features"].append(feat[1:])
            else:
                opts["features"].append(feat)
        elif flag.startswith("--action_env="):
            kv = flag[len("--action_env="):]
            k, eq, v = kv.partition("=")
            if eq:
                opts["action_env"][k] = v
        elif flag.startswith("--test_env="):
            kv = flag[len("--test_env="):]
            k, eq, v = kv.partition("=")
            if eq:
                opts["test_env"][k] = v
        elif flag.startswith("--test_arg="):
            opts["test_args"].append(flag[len("--test_arg="):])
        elif flag.startswith("--platforms="):
            opts["platforms"] = [p for p in flag[len("--platforms="):].split(",") if p]
        elif flag.startswith("--extra_toolchains="):
            opts["extra_toolchains"].extend([t for t in flag[len("--extra_toolchains="):].split(",") if t])
        elif flag.startswith("--extra_execution_platforms="):
            opts["extra_execution_platforms"].extend([p for p in flag[len("--extra_execution_platforms="):].split(",") if p])
        elif flag == "--incompatible_disallow_empty_glob" or flag == "--incompatible_disallow_empty_glob=true":
            opts["disallow_empty_glob"] = True
        elif flag == "--noincompatible_disallow_empty_glob" or flag == "--incompatible_disallow_empty_glob=false":
            opts["disallow_empty_glob"] = False
        elif flag.startswith("--//") or flag.startswith("--@") or flag.startswith("--no//") or flag.startswith("--no@"):
            # Starlark build setting flag: --//pkg:flag=val or --no//pkg:bool_flag
            if flag.startswith("--no//") or flag.startswith("--no@"):
                lbl = flag[4:]
                opts["build_settings"][lbl] = False
            else:
                body = flag[2:]
                lbl, eq, val = body.partition("=")
                opts["build_settings"][lbl] = val if eq else True
    return opts

