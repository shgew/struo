def _swiftpm_git_tag_version(tag):
    version = tag[1:] if tag.startswith("v") else tag
    core = version.split("+")[0].split("-")[0]
    if len(core.split(".")) == 2:
        version = core + ".0" + version[len(core):]
    parsed = _swiftpm_parse_version(version)
    if parsed == None:
        return None
    suffix = version[len(core):] if len(core.split(".")) == 3 else version[len(core) + 2:]
    if any([character not in "0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ-+." for character in suffix.elems()]):
        return None
    return ".".join([str(part) for part in parsed["core"]]) + version[len(version.split("+")[0].split("-")[0]):]

def _swiftpm_git_candidates(text, location, tools_version, requirements = []):
    refs = {}
    for line in text.split("\n"):
        if not line.strip():
            continue
        fields = line.split()
        if len(fields) != 2 or len(fields[0]) not in [40, 64] or any([character not in "0123456789abcdef" for character in fields[0].elems()]):
            fail("invalid Git reference metadata for Swift package")
        if fields[1] in refs and refs[fields[1]] != fields[0]:
            fail("conflicting Git reference metadata for `" + fields[1] + "`")
        refs[fields[1]] = fields[0]
    tools = _swiftpm_parse_version(tools_version)
    if tools == None:
        fail("invalid Swift tools version `" + tools_version + "`")
    components = [str(part) for part in tools["core"]]
    suffixes = ["@swift-" + ".".join(components[:count]) for count in [3, 2, 1]]
    ordinary = {}
    specific = {}
    for ref in sorted(refs):
        if not ref.startswith("refs/tags/") or ref.endswith("^{}"):
            continue
        tag = ref[len("refs/tags/"):]
        stripped = tag
        destination = ordinary
        for suffix in suffixes:
            if tag.endswith(suffix):
                stripped = tag[:-len(suffix)]
                destination = specific
                break
        version = _swiftpm_git_tag_version(stripped)
        if version == None:
            continue
        priority = (len(tag.split(".")), not tag.startswith("v"), tag)
        previous = destination.get(version)
        if previous == None or priority > previous[0]:
            destination[version] = (priority, refs.get(ref + "^{}") or refs[ref])
    versions = specific or ordinary
    location = percent_decode(location[len("file://"):]) if location.startswith("file:///") else location
    base = {"location": location, "kind": "localSourceControl" if location.startswith("/") else "remoteSourceControl"}
    candidates = sorted([dict(base, version = version, revision = versions[version][1]) for version in versions], key = _swiftpm_solver_candidate_key, reverse = True)
    references = {}
    for requirement in requirements:
        if requirement.get("branch"):
            branch = requirement["branch"]
            commit = refs.get("refs/heads/" + branch)
            if commit:
                references[("branch", branch)] = dict(base, branch = branch, revision = commit)
        elif requirement.get("revision"):
            revision = requirement["revision"]
            if len(revision) in [40, 64] and all([character in "0123456789abcdef" for character in revision.lower().elems()]):
                commit = revision.lower()
            else:
                commit = refs.get(revision + "^{}") or refs.get(revision) or refs.get("refs/tags/" + revision + "^{}") or refs.get("refs/tags/" + revision) or refs.get("refs/heads/" + revision)
            if commit:
                references[("revision", revision)] = dict(base, revision = commit, requested_revision = revision)
    return candidates + [references[key] for key in sorted(references)]
