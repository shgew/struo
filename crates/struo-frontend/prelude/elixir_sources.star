def _mix_graph_declarations(ctx, declarations, directory, mix_env):
    result = []
    for item in declarations:
        declaration = dict(item)
        if item.get("git") or item.get("github"):
            url = item.get("git") or ("https://github.com/" + item["github"] + ".git")
            declaration["_mix_source_key"] = "git:" + url + "#" + content_sha256(_json_encode(_mix_git_options(item)))
            declaration["env"] = item.get("env") or ctx["attrs"].get("dependency_mix_env") or "prod"
        elif item.get("path") or item.get("in_umbrella"):
            path = _elixir_workspace_source_root("" if item.get("_mix_workspace_path") else directory, item.get("path") or ("../" + item["app"]))
            declaration["_mix_source_key"] = "path:" + path
            declaration["_mix_source_root"] = path
            declaration["env"] = item.get("env") or (mix_env if item.get("in_umbrella") else ctx["attrs"].get("dependency_mix_env") or "prod")
        result.append(declaration)
    return result

def _mix_workspace_source_inputs(ctx):
    source_root = _elixir_attr(ctx, "_mix_source_root", "") or _elixir_attr(ctx, "source_root", "")
    source_root = _elixir_workspace_source_root(ctx["label"]["package"], source_root)
    source_parts = source_root.split("/")
    for count in range(1, len(source_parts) + 1):
        prefix = "/".join(source_parts[:count])
        if host_symlink_target(workspace_root() + "/" + prefix):
            fail("Mix source projections do not support symbolic links; declare regular source files instead: " + prefix)
    excluded_names = [".git", ".struo", "_build", "deps", "node_modules"]
    inputs = walk_workspace_files(source_root, excluded_names = excluded_names)
    context = glob(_elixir_attr(ctx, "_mix_context_inputs", []), exclude = ["**/" + name + "/**" for name in excluded_names], symlinks = "reject")
    inputs = sorted(_unique(inputs + [path for path in context if not any([part in excluded_names for part in path.split("/")])]))
    checked = {}
    for path in inputs:
        parts = path.split("/")
        for count in range(1, len(parts) + 1):
            prefix = "/".join(parts[:count])
            if prefix not in checked:
                checked[prefix] = True
                if host_symlink_target(workspace_root() + "/" + prefix):
                    fail("Mix source projections do not support symbolic links; declare regular source files instead: " + prefix)
    return inputs

def _mix_stage_workspace(stage, inputs):
    prepare_path(stage, "remove")
    copy_path(inputs, stage, kind = "files", strip_prefix = "", inputs = inputs)

def _mix_metadata_inputs(ctx):
    if _elixir_attr(ctx, "_mix_root", False):
        return glob(_elixir_attr(ctx, "_mix_context_inputs", []), exclude = ["**/" + name + "/**" for name in _MIX_SOURCE_EXCLUDES], symlinks = "reject")
    return _mix_workspace_source_inputs(ctx)

def _mix_environment_attributes(declaration):
    changes = dict(declaration.get("system_env") or [])
    for key, value in changes.items():
        if type(key) != type("") or (value != None and type(value) != type("")):
            fail("Mix system_env requires string keys and string or nil values")
        if key in ["HOME", "PATH", "MIX_HOME", "MIX_ARCHIVES", "MIX_TARGET", "MIX_BUILD_ROOT", "MIX_BUILD_PATH", "MIX_DEPS_PATH", "MIX_REBAR3"] or any([key.startswith(prefix) for prefix in ["HEX_", "STRUO_", "ERL_", "ELIXIR_", "REBAR_"]]):
            fail("Mix system_env cannot override Struo execution isolation: " + key)
    return {"env": {key: value for key, value in changes.items() if value != None}, "_mix_env_unset": sorted([key for key in changes if changes[key] == None])}

def _mix_dependency_action_env(ctx, toolchain, extra):
    env = _elixir_action_env_with(ctx, toolchain, extra)
    env.update(_elixir_attr(ctx, "env", {}))
    for key in _elixir_attr(ctx, "_mix_env_unset", []):
        env.pop(key, None)
    return env

def _mix_source_metadata_impl(ctx):
    attrs = ctx["attr"]
    if attrs.get("_mix_git_url"):
        return _mix_git_metadata_impl(ctx)
    mix_env = attrs.get("mix_env") or "prod"
    mix_target = attrs.get("mix_target") or "host"
    source = _elixir_workspace_source_root(ctx["label"]["package"], attrs["source_root"])
    stage = ctx["scratch_dir"] + "/workspace"
    script = ctx["scratch_dir"] + "/manifest.exs"
    lock = ctx["scratch_dir"] + "/empty.lock"
    guards = ctx["scratch_dir"] + "/preimages.json"
    native = declare_output("native-manifest.json")
    output = declare_output("manifest.json")
    inputs = _mix_metadata_inputs(ctx)
    _mix_stage_workspace(stage, inputs)
    write_path(script, _mix_manifest_reader_source())
    write_path(lock, "%{}\n")
    write_path(guards, attrs.get("_mix_publication") or "{}")
    toolchain = _elixir_mix_toolchain()
    env = {"MIX_HOME": toolchain["mix_home"], "MIX_ARCHIVES": toolchain["mix_home"] + "/archives", "MIX_ENV": mix_env, "MIX_TARGET": mix_target, "HEX_OFFLINE": "true", "STRUO_MIX_PREIMAGES": guards, "STRUO_MIX_GUARD_ROOT": workspace_root(), "STRUO_MIX_SOURCE_APP": attrs.get("_mix_source_app") or "", "STRUO_MIX_SOURCE_MANAGER": attrs.get("_mix_source_manager") or ""}
    manifest = _elixir_workspace_source_root(ctx["label"]["package"], attrs["_mix_manifest"]) if attrs.get("_mix_root") else source + "/mix.exs"
    native_lock = _elixir_workspace_source_root(ctx["label"]["package"], attrs["_mix_lockfile"]) if attrs.get("_mix_root") else lock
    run_action(
        argv = [toolchain["elixir"], script, manifest, native_lock, mix_env],
        inputs = inputs + [script, lock, guards], outputs = [native],
        env = _mix_dependency_action_env(ctx, toolchain, dict(env, STRUO_MIX_WORKSPACE_VIEW = ".")),
        stdout = native, cacheable = False,
        sandbox = "read-only-workspace", network = "deny", track_reads = True, untracked_entries = ["_build"],
        toolchain_identity = toolchain["identity"] + "\x00mix-native-manifest.v2",
    )
    run_action(
        argv = [toolchain["elixir"], script, stage + "/" + manifest, stage + "/" + native_lock if attrs.get("_mix_root") else lock, mix_env],
        inputs = [script, lock, guards, stage, native], outputs = [output],
        env = _mix_dependency_action_env(ctx, toolchain, dict(env, STRUO_MIX_WORKSPACE_VIEW = stage, STRUO_MIX_EXPECTED_MANIFEST = native)),
        stdout = output, cacheable = False,
        sandbox = "read-only-workspace", network = "deny", track_reads = True, untracked_entries = ["_build"],
        toolchain_identity = toolchain["identity"] + "\x00mix-manifest.v3",
    )
    return {}

def _mix_graph_read_source(ctx, declaration, value):
    environment = value["environments"][declaration["env"]]
    return {
        "app": environment["app"], "version": environment["version"],
        "dependencies": [item for item in _mix_graph_declarations(ctx, environment["declarations"], declaration["_mix_source_root"], declaration["env"]) if _mix_declaration_active(item, declaration["env"], environment["mix_target"])],
        "source_root": declaration["_mix_source_root"], "mix_env": declaration["env"],
        "repository_root": declaration.get("_mix_repository_root"),
        "manager": environment.get("manager") or "mix",
        "evaluation": _mix_source_context(declaration),
        "lock": declaration.get("_mix_git_lock"),
        "producer": declaration.get("_mix_git_producer"),
    }
