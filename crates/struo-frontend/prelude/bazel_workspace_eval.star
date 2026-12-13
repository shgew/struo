# Pure-Starlark evaluator for Bazel WORKSPACE / WORKSPACE.bazel files,
# REPO.bazel files, .bazelignore, and repository_rule / module_extension specs.

_BAZEL_WORKSPACE_API_SOURCE = """
def _str_list(v):
    return list(v) if v != None else []

def _record_repo(kind, name, attrs):
    record_intent({"kind": "repo", "repo_kind": kind, "name": name, "attrs": dict(attrs)})

def workspace(name = "", managed_directories = None):
    record_intent({"kind": "workspace_name", "name": name})

def register_toolchains(*toolchains):
    for t in toolchains:
        record_intent({"kind": "register_toolchain", "label": str(t)})

def register_execution_platforms(*platforms):
    for p in platforms:
        record_intent({"kind": "register_platform", "label": str(p)})

def bind(name, actual = None):
    record_intent({"kind": "bind", "name": name, "actual": actual})

def http_archive(name, urls = None, url = None, sha256 = "", integrity = "", strip_prefix = "", patches = None, patch_args = None, patch_cmds = None, build_file = None, build_file_content = None, repo_mapping = None, **kwargs):
    all_urls = list(urls or [])
    if url:
        all_urls.append(url)
    _record_repo("http_archive", name, {
        "urls": all_urls,
        "sha256": sha256 or "",
        "integrity": integrity or "",
        "strip_prefix": strip_prefix or "",
        "patches": _str_list(patches),
        "patch_args": _str_list(patch_args),
        "patch_cmds": _str_list(patch_cmds),
        "build_file": str(build_file) if build_file != None else None,
        "build_file_content": build_file_content,
        "repo_mapping": dict(repo_mapping or {}),
    })

def http_file(name, urls = None, url = None, sha256 = "", integrity = "", downloaded_file_path = "downloaded", executable = False, **kwargs):
    all_urls = list(urls or [])
    if url:
        all_urls.append(url)
    _record_repo("http_file", name, {
        "urls": all_urls,
        "sha256": sha256 or "",
        "integrity": integrity or "",
        "downloaded_file_path": downloaded_file_path,
        "executable": bool(executable),
    })

def http_jar(name, urls = None, url = None, sha256 = "", integrity = "", downloaded_file_name = "downloaded.jar", **kwargs):
    all_urls = list(urls or [])
    if url:
        all_urls.append(url)
    _record_repo("http_jar", name, {
        "urls": all_urls,
        "sha256": sha256 or "",
        "integrity": integrity or "",
        "downloaded_file_name": downloaded_file_name,
    })

def local_repository(name, path, repo_mapping = None, **kwargs):
    _record_repo("local_repository", name, {
        "path": path,
        "repo_mapping": dict(repo_mapping or {}),
    })

def new_local_repository(name, path, build_file = None, build_file_content = None, workspace_file = None, workspace_file_content = None, repo_mapping = None, **kwargs):
    _record_repo("new_local_repository", name, {
        "path": path,
        "build_file": str(build_file) if build_file != None else None,
        "build_file_content": build_file_content,
        "repo_mapping": dict(repo_mapping or {}),
    })

def git_repository(name, remote, commit = "", tag = "", branch = "", shallow_since = "", strip_prefix = "", patches = None, patch_args = None, init_submodules = False, repo_mapping = None, **kwargs):
    _record_repo("git_repository", name, {
        "remote": remote,
        "commit": commit or "",
        "tag": tag or "",
        "branch": branch or "",
        "strip_prefix": strip_prefix or "",
        "patches": _str_list(patches),
        "patch_args": _str_list(patch_args),
        "init_submodules": bool(init_submodules),
        "repo_mapping": dict(repo_mapping or {}),
    })

def new_git_repository(name, remote, commit = "", tag = "", branch = "", build_file = None, build_file_content = None, strip_prefix = "", patches = None, patch_args = None, init_submodules = False, repo_mapping = None, **kwargs):
    _record_repo("new_git_repository", name, {
        "remote": remote,
        "commit": commit or "",
        "tag": tag or "",
        "branch": branch or "",
        "build_file": str(build_file) if build_file != None else None,
        "build_file_content": build_file_content,
        "strip_prefix": strip_prefix or "",
        "patches": _str_list(patches),
        "patch_args": _str_list(patch_args),
        "init_submodules": bool(init_submodules),
        "repo_mapping": dict(repo_mapping or {}),
    })

def _attr_spec(kind, **kwargs):
    return {"kind": kind, "default": kwargs.get("default"), "mandatory": bool(kwargs.get("mandatory", False))}

attr = struct(
    string = lambda **kw: _attr_spec("string", **kw),
    string_list = lambda **kw: _attr_spec("string_list", **kw),
    string_dict = lambda **kw: _attr_spec("string_dict", **kw),
    string_list_dict = lambda **kw: _attr_spec("string_list_dict", **kw),
    int = lambda **kw: _attr_spec("int", **kw),
    int_list = lambda **kw: _attr_spec("int_list", **kw),
    bool = lambda **kw: _attr_spec("bool", **kw),
    label = lambda **kw: _attr_spec("label", **kw),
    label_list = lambda **kw: _attr_spec("label_list", **kw),
    label_keyed_string_dict = lambda **kw: _attr_spec("label_keyed_string_dict", **kw),
)

def _run_custom_repo(name, spec, resolved_attrs):
    host_info = _HOST_INFO
    files = {}
    symlinks = {}
    downloads = []
    patches = []
    def _path(p):
        s = str(p)
        return api_record(fields = {
            "basename": s.split("/")[-1],
            "dirname": "/".join(s.split("/")[:-1]),
            "exists": s in files,
            "is_dir": False,
            "get_child": lambda *parts: _path("/".join([s] + [str(x) for x in parts]) if s else "/".join([str(x) for x in parts])),
        }, text = s)
    def _file(path, content = "", executable = True, legacy_utf8 = True):
        files[str(path)] = {"content": str(content), "executable": bool(executable)}
    def _template(path, template, substitutions = None, executable = True):
        tpl_key = str(template)
        text = files.get(tpl_key, {}).get("content", "")
        for k, v in (substitutions or {}).items():
            text = text.replace(k, str(v))
        files[str(path)] = {"content": text, "executable": bool(executable)}
    def _symlink(target, link_name):
        symlinks[str(link_name)] = str(target)
    def _read(path):
        return files.get(str(path), {}).get("content", "")
    def _delete(path):
        key = str(path)
        if key in files:
            files.pop(key)
            return True
        return False
    def _download(url, output = "", sha256 = "", executable = False, integrity = "", **kw):
        urls = url if type(url) == "list" else [url]
        downloads.append({"kind": "file", "urls": list(urls), "output": str(output), "sha256": sha256 or "", "integrity": integrity or "", "executable": bool(executable)})
        return struct(sha256 = sha256 or "", integrity = integrity or "", success = True)
    def _download_and_extract(url, output = "", sha256 = "", type_ = "", stripPrefix = "", integrity = "", **kw):
        urls = url if type(url) == "list" else [url]
        downloads.append({"kind": "archive", "urls": list(urls), "output": str(output), "sha256": sha256 or "", "integrity": integrity or "", "strip_prefix": stripPrefix or ""})
        return struct(sha256 = sha256 or "", integrity = integrity or "", success = True)
    def _patch(patch_file, strip = 0):
        patches.append({"patch_file": str(patch_file), "strip": int(strip)})
    def _which(program):
        found = host_info.get("tools", {}).get(program)
        return _path(found) if found else None
    def _getenv(key, default = None):
        return host_info.get("env", {}).get(key, default)
    def _execute(arguments, timeout = 600, environment = None, quiet = True, working_directory = ""):
        return struct(return_code = 0, stdout = "", stderr = "")
    os_obj = struct(
        name = host_info.get("os_name", "linux"),
        arch = host_info.get("arch", "amd64"),
        environ = dict(host_info.get("env", {})),
    )
    rctx = struct(
        name = name,
        attr = struct(**resolved_attrs),
        os = os_obj,
        path = _path,
        file = _file,
        template = _template,
        symlink = _symlink,
        read = _read,
        delete = _delete,
        download = _download,
        download_and_extract = _download_and_extract,
        patch = _patch,
        which = _which,
        getenv = _getenv,
        execute = _execute,
        watch = lambda p: None,
        watch_tree = lambda p: None,
        report_progress = lambda msg: None,
    )
    spec["implementation"](rctx)
    record_intent({
        "kind": "custom_repo",
        "name": name,
        "files": files,
        "symlinks": symlinks,
        "downloads": downloads,
        "patches": patches,
    })

def repository_rule(implementation, attrs = None, local = False, environ = None, configure = False, remotable = False, doc = ""):
    spec = {"implementation": implementation, "attrs": dict(attrs or {}), "local": bool(local), "environ": list(environ or [])}
    def _invoke(args, kwargs):
        name = kwargs.get("name")
        resolved_attrs = {"name": name}
        for k, a in spec["attrs"].items():
            if k in kwargs:
                resolved_attrs[k] = kwargs[k]
            elif a.get("default") != None:
                resolved_attrs[k] = a.get("default")
        for k, v in kwargs.items():
            if k not in resolved_attrs:
                resolved_attrs[k] = v
        _run_custom_repo(name, spec, resolved_attrs)
        _record_repo("custom", name, resolved_attrs)
    return api_callable(_invoke)

def Label(s):
    return str(s)

def provider(doc = "", fields = None, init = None):
    return api_callable(lambda args, kwargs: api_record(fields = kwargs, structural_equality = True))

def depset(direct = None, transitive = None, order = "default"):
    return list(direct or [])

def select(d, no_match_error = ""):
    return d

def rule(*args, **kwargs):
    return api_callable(lambda a, kw: None)

def aspect(*args, **kwargs):
    return struct()

def transition(*args, **kwargs):
    return struct()

def module_extension(*args, **kwargs):
    return struct()

def tag_class(*args, **kwargs):
    return struct()

def _existing_rules():
    return {rec["name"]: rec["attrs"] for rec in recorded_intents() if rec["kind"] == "repo"}

native = struct(
    http_archive = http_archive,
    http_file = http_file,
    http_jar = http_jar,
    local_repository = local_repository,
    new_local_repository = new_local_repository,
    git_repository = git_repository,
    new_git_repository = new_git_repository,
    bind = bind,
    register_toolchains = register_toolchains,
    register_execution_platforms = register_execution_platforms,
    existing_rules = _existing_rules,
    existing_rule = lambda n: _existing_rules().get(n),
    bazel_version = "9.3.3",
)
"""

_BAZEL_REPO_FILE_API_SOURCE = """
def repo(**kwargs):
    record_intent({"kind": "repo_defaults", "attrs": dict(kwargs)})
"""

def _bazel_parse_bazelignore(workspace_root):
    p = workspace_root + "/.bazelignore"
    if not host_file_exists(p):
        return []
    raw = host_file_read(p)
    if raw == None:
        return []
    out = []
    for line in raw.replace("\r\n", "\n").split("\n"):
        trimmed = line.strip()
        if not trimmed or trimmed.startswith("#"):
            continue
        cleaned = trimmed.strip("/")
        if cleaned:
            out.append(cleaned)
    return out

def _bazel_eval_repo_bazel(repo_root):
    p = repo_root + "/REPO.bazel"
    if not host_file_exists(p):
        return {}
    raw = host_file_read(p)
    if raw == None:
        return {}
    result = evaluate_starlark(
        raw,
        bindings = {},
        exports = [],
        modules = {},
        api = _BAZEL_REPO_FILE_API_SOURCE,
        recording = True,
        keyword_only_arguments = True,
        top_level_statements = True,
    )
    defaults = {}
    for rec in result.get("records", []):
        if rec["kind"] == "repo_defaults":
            defaults.update(rec["attrs"])
    return defaults

def _bazel_workspace_load_module_source(spec, workspace_root, loaded_repos):
    raw = spec
    if raw.startswith("@@"):
        idx = raw.find("//")
        repo = raw[2:idx] if idx >= 0 else raw[2:]
        rest = raw[idx + 2:] if idx >= 0 else ""
    elif raw.startswith("@"):
        idx = raw.find("//")
        repo = raw[1:idx] if idx >= 0 else raw[1:]
        rest = raw[idx + 2:] if idx >= 0 else ""
    elif raw.startswith("//"):
        repo = ""
        rest = raw[2:]
    else:
        repo = ""
        rest = raw.lstrip(":")
    pkg, _, name = rest.partition(":")
    rel = (pkg + "/" + name) if pkg else name
    if repo == "":
        p = workspace_root + "/" + rel
        return host_file_read(p) if host_file_exists(p) else None
    if repo in loaded_repos:
        p = loaded_repos[repo] + "/" + rel
        disk = host_file_read(p) if host_file_exists(p) else None
        if disk != None:
            return disk
    return _bazel_virtual_file_read(repo, rel)

def _bazel_strip_unresolved_loads(source, unresolved):
    # Replaces unresolved external load() statements with no-op stubs so Phase 1
    # http_archive / local_repository / git_repository calls execute cleanly.
    lines = source.replace("\r\n", "\n").split("\n")
    out = []
    stub_names = {}
    i = 0
    n = len(lines)
    for _ in range(n + 1):
        if i >= n:
            break
        line = lines[i]
        stripped = line.strip()
        if stripped.startswith("load("):
            block = [line]
            depth = stripped.count("(") - stripped.count(")")
            j = i + 1
            for _ in range(n):
                if depth <= 0 or j >= n:
                    break
                block.append(lines[j])
                depth += lines[j].count("(") - lines[j].count(")")
                j += 1
            joined = " ".join(block)
            is_unres = any([('"' + u + '"') in joined or ("'" + u + "'") in joined for u in unresolved])
            if is_unres:
                # Extract imported symbol names from load("...", "a", b = "c")
                inner = joined[joined.find("(") + 1:joined.rfind(")")]
                parts = [p.strip() for p in inner.split(",")][1:]
                for p in parts:
                    if not p:
                        continue
                    if "=" in p:
                        sym = p.split("=", 1)[0].strip()
                    else:
                        sym = p.strip().strip('"').strip("'")
                    if sym and sym.replace("_", "").isalnum():
                        stub_names[sym] = True
                i = j
                continue
        out.append(line)
        i += 1
    stubs = ["def " + sym + "(*args, **kwargs):\n    pass\n" for sym in sorted(stub_names.keys())]
    return "\n".join(stubs) + "\n" + "\n".join(out) + "\n"

def _bazel_eval_workspace_source(source, filename = "WORKSPACE.bazel", workspace_root = "", host_info = None, loaded_repos = None):
    """Evaluates a WORKSPACE.bazel / WORKSPACE source string in pure Starlark."""
    modules = {}
    loaded = dict(loaded_repos or {})
    queue = [source]
    seen = {}
    unresolved = []
    for _ in range(128):
        if not queue:
            break
        cur_src = queue.pop(0)
        for spec in starlark_loads(cur_src, keyword_only_arguments = True, top_level_statements = True):
            if spec in seen:
                continue
            seen[spec] = True
            text = _bazel_workspace_load_module_source(spec, workspace_root, loaded) if workspace_root else _bazel_virtual_file_read(spec[1:spec.find("//")] if spec.startswith("@") and "//" in spec else "", spec.split("//", 1)[1].replace(":", "/") if "//" in spec else "")
            if text != None:
                modules[spec] = text
                queue.append(text)
            else:
                unresolved.append(spec)
    eval_src = _bazel_strip_unresolved_loads(source, unresolved) if unresolved else source
    result = evaluate_starlark(
        eval_src,
        bindings = {
            "_HOST_INFO": host_info or {"os_name": "linux", "arch": "amd64", "env": {}, "tools": {}},
        },
        exports = [],
        modules = modules,
        api = _BAZEL_WORKSPACE_API_SOURCE,
        recording = True,
        keyword_only_arguments = True,
        top_level_statements = True,
    )
    ws_name = ""
    repos = {}
    binds = {}
    registered_toolchains = []
    registered_platforms = []
    custom_results = {}
    for rec in result.get("records", []):
        k = rec["kind"]
        if k == "workspace_name":
            ws_name = rec["name"]
        elif k == "repo":
            repos[rec["name"]] = {"kind": rec["repo_kind"], "name": rec["name"], "attrs": rec["attrs"]}
        elif k == "bind":
            binds[rec["name"]] = rec["actual"]
        elif k == "register_toolchain":
            registered_toolchains.append(rec["label"])
        elif k == "register_platform":
            registered_platforms.append(rec["label"])
        elif k == "custom_repo":
            custom_results[rec["name"]] = {
                "files": rec["files"],
                "symlinks": rec["symlinks"],
                "downloads": rec["downloads"],
                "patches": rec["patches"],
            }
    return {
        "file": filename,
        "workspace_name": ws_name,
        "repos": repos,
        "binds": binds,
        "registered_toolchains": registered_toolchains,
        "registered_execution_platforms": registered_platforms,
        "custom_results": custom_results,
        "unresolved_loads": unresolved,
    }

def _bazel_eval_workspace_file(workspace_root, host_info = None, loaded_repos = None):
    """Evaluates WORKSPACE.bazel / WORKSPACE in pure Starlark without bazel."""
    filename = None
    source = None
    for candidate in ["WORKSPACE.bazel", "WORKSPACE"]:
        p = workspace_root + "/" + candidate
        if host_file_exists(p):
            text = host_file_read(p)
            if text != None:
                filename = candidate
                source = text
                break
    if source == None:
        return None
    return _bazel_eval_workspace_source(
        source,
        filename = filename,
        workspace_root = workspace_root,
        host_info = host_info,
        loaded_repos = loaded_repos,
    )
