def _mix_git_commit(value):
    return type(value) == type("") and len(value) in [40, 64] and all([character in "0123456789abcdefABCDEF" for character in value.elems()])

def _mix_git_options(declaration):
    if declaration.get("sparse"):
        fail("Mix Git sparse checkouts require a confined sparse source projection, which is not supported yet")
    if len([key for key in ["branch", "ref", "tag"] if declaration.get(key) != None]) > 1:
        fail("Mix Git dependencies accept only one of branch, ref or tag")
    options = declaration.get("_mix_git_lock_options") or [[key, declaration[key]] for key in ["branch", "ref", "tag", "sparse", "subdir", "depth"] if declaration.get(key) != None]
    return options + ([["submodules", True]] if declaration.get("submodules") else [])

def _mix_git_selection(declaration, prior = None, references = None):
    url = declaration.get("git") or ("https://github.com/" + declaration["github"] + ".git")
    options = _mix_git_options(declaration)
    revision = None
    if prior and len(prior) == 4 and prior[0] == "git" and prior[1] == url and prior[3] == options and _mix_git_commit(prior[2]):
        revision = prior[2]
    elif _mix_git_commit(declaration.get("ref")):
        revision = declaration["ref"]
    elif references == None:
        return None
    else:
        refs = {}
        for line in references.split("\n"):
            parts = line.split("\t")
            if len(parts) == 2 and _mix_git_commit(parts[0]):
                if parts[1] in refs and refs[parts[1]] != parts[0]:
                    fail("Conflicting Git reference observation: " + parts[1])
                refs[parts[1]] = parts[0]
        if declaration.get("tag"):
            name = "refs/tags/" + declaration["tag"]
            revision = refs.get(name + "^{}") or refs.get(name)
        elif declaration.get("branch"):
            revision = refs.get("HEAD" if declaration["branch"] == "HEAD" else "refs/heads/" + declaration["branch"])
        elif declaration.get("ref"):
            name = declaration["ref"]
            candidates = _unique([refs.get(key + "^{}") or refs[key] for key in [name, "refs/heads/" + name, "refs/tags/" + name] if key in refs])
            if len(candidates) != 1:
                fail("Mix Git ref is missing or ambiguous; use a full commit ID: " + name)
            revision = candidates[0]
        else:
            revision = refs.get("HEAD")
        if revision == None:
            fail("Mix Git reference not found for " + declaration["app"] + "; use an advertised branch, tag or full commit ID")
    revision = revision.lower()
    return {"url": url, "revision": revision, "lock": ["git", url, revision, options]}

def _mix_git_metadata_impl(ctx):
    attrs = ctx["attr"]
    if not attrs.get("_mix_git_revision"):
        fetch_response(
            url = "git+" + attrs["_mix_git_url"], destination = declare_output("references"),
            trust_identity = "mix-git-references.v1", refresh_identity = attrs.get("_mix_git_refresh") or "initial",
            max_bytes = 16 * 1024 * 1024, cache_only = attrs.get("_mix_git_offline", False),
        )
        return {}
    source = declare_output("source")
    git_acquire(url = attrs["_mix_git_url"], revision = attrs["_mix_git_revision"], destination = source, submodules = "recursive" if attrs.get("_mix_git_submodules") else "reject", cache_only = attrs.get("_mix_git_offline", False))
    stage = ctx["scratch_dir"] + "/source"
    script = ctx["scratch_dir"] + "/manifest.exs"
    lock = ctx["scratch_dir"] + "/empty.lock"
    output = declare_output("manifest.json")
    copy_path(source, stage, kind = "tree", inputs = [source])
    write_path(script, _mix_manifest_reader_source())
    write_path(lock, "%{}\n")
    toolchain = _elixir_mix_toolchain()
    subdir = attrs.get("_mix_git_subdir") or ""
    if subdir.startswith("/") or ".." in subdir.replace("\\", "/").split("/") or "\\" in subdir:
        fail("Mix Git subdir must be a relative directory inside the acquired source")
    manifest = stage + ("/" + subdir if subdir else "") + "/mix.exs"
    run_action(
        argv = [toolchain["elixir"], script, manifest, lock, attrs["mix_env"]],
        inputs = [script, lock, stage], outputs = [output],
        env = _mix_dependency_action_env(ctx, toolchain, {"MIX_HOME": toolchain["mix_home"], "MIX_ARCHIVES": toolchain["mix_home"] + "/archives", "MIX_ENV": attrs["mix_env"], "MIX_TARGET": attrs["mix_target"], "HEX_OFFLINE": "true", "STRUO_MIX_SOURCE_APP": attrs["_mix_source_app"], "STRUO_MIX_SOURCE_MANAGER": attrs.get("_mix_source_manager") or ""}),
        stdout = output, cacheable = False,
        sandbox = "read-only-workspace", network = "deny", track_reads = True, untracked_entries = ["_build"],
        toolchain_identity = toolchain["identity"] + "\x00mix-git-manifest.v1",
    )
    return {}
