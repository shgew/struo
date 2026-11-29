_MIX_SOURCE_EXCLUDES = [".git", ".struo", "_build", "deps", "node_modules"]

def _mix_publication_snapshot(ctx, inputs, patterns = None, source_root = None):
    posix_modes = host_os() != "windows"
    reads = {}
    for path in inputs:
        original = ctx.get("files", {}).get(_elixir_from_package(ctx, path))
        digest = content_digest(original, "sha256") if original != None else host_file_sha256(workspace_root() + "/" + path)
        reads[path] = {"kind": "sha256", "digest": digest}
    for path, digest in (ctx.get("configuration_preimages") or {}).items():
        reads[path] = {"kind": "sha256", "digest": digest} if digest != None else {"kind": "absent"}
    directories = {}
    pending = [(source_root, None)] if source_root != None else []
    visited = {}
    for pattern in patterns or []:
        parts = glob_components(pattern)
        prefix = []
        wildcard = False
        for part in parts:
            if any([char in part for char in ["*", "?", "["]]):
                wildcard = True
                break
            prefix.append(part)
        if not wildcard:
            path = _elixir_workspace_source_root(ctx["label"]["package"], pattern)
            if not host_path_exists(workspace_root() + "/" + path):
                reads[path] = {"kind": "absent"}
            prefix = prefix[:-1]
        directory = _elixir_workspace_source_root(ctx["label"]["package"], "/".join(prefix) or ".")
        pending.append((directory, parts[len(prefix):] if wildcard else []))
    for _ in range(10000):
        if not pending:
            break
        directory, remaining = pending.pop()
        state = (directory, tuple(remaining) if remaining != None else None)
        if state in visited:
            continue
        visited[state] = True
        absolute = workspace_root() + "/" + directory
        if host_symlink_target(absolute):
            fail("Mix publication context does not support directory symlinks: " + directory)
        if not host_path_exists(absolute):
            reads[directory] = {"kind": "absent"}
            continue
        entries = sorted([name for name in host_read_dir(absolute) if name not in _MIX_SOURCE_EXCLUDES])
        directories[directory] = {"path": directory, "entries": entries, "exclude": _MIX_SOURCE_EXCLUDES}
        if posix_modes:
            directories[directory]["mode"] = host_path_mode(absolute)
        if remaining and remaining[0] == "**":
            pending.append((directory, remaining[1:]))
        if remaining == None or (remaining and (len(remaining) > 1 or remaining[0] == "**")):
            for name in entries:
                if remaining != None and not glob_matches(remaining[0], name):
                    continue
                child = (directory + "/" if directory != "." else "") + name
                if host_symlink_target(workspace_root() + "/" + child):
                    fail("Mix publication context does not support symbolic links: " + child)
                if host_file_exists(workspace_root() + "/" + child):
                    if child not in reads:
                        reads[child] = {"kind": "sha256", "digest": host_file_sha256(workspace_root() + "/" + child)}
                else:
                    pending.append((child, None if remaining == None else remaining if remaining[0] == "**" else remaining[1:]))
    if pending:
        fail("Mix publication directory traversal limit exceeded")
    return {
        "reads": [dict({"path": path, "expected": reads[path]}, **({"mode": host_file_mode(workspace_root() + "/" + path)} if posix_modes and reads[path]["kind"] != "absent" else {})) for path in sorted(reads)],
        "directories": [directories[path] for path in sorted(directories)],
    }

def _mix_merge_publication(left, right):
    reads = {item["path"]: item for item in left.get("reads", [])}
    directories = {item["path"]: item for item in left.get("directories", [])}
    for item in right.get("reads", []):
        if item["path"] in reads and reads[item["path"]] != item:
            fail("Mix resolution inputs changed during discovery: " + item["path"])
        reads[item["path"]] = item
    for item in right.get("directories", []):
        if item["path"] in directories and directories[item["path"]] != item:
            fail("Mix directory membership changed during discovery: " + item["path"])
        directories[item["path"]] = item
    return {"reads": [reads[path] for path in sorted(reads)], "directories": [directories[path] for path in sorted(directories)]}

def _mix_publication_check_source():
    return """
check_preimages = fn ->
  if file = System.get_env("STRUO_MIX_PREIMAGES") do
    root = System.fetch_env!("STRUO_MIX_GUARD_ROOT")
    guards = :json.decode(File.read!(file))
    for read <- guards["reads"] || [] do
      path = Path.join(root, read["path"])
      actual = case File.read(path) do
        {:ok, bytes} -> %{"kind" => "sha256", "digest" => Base.encode16(:crypto.hash(:sha256, bytes), case: :lower)}
        {:error, :enoent} -> %{"kind" => "absent"}
        {:error, reason} -> raise "Mix input #{read["path"]}: #{:file.format_error(reason)}"
      end
      unless actual == read["expected"], do: raise("Mix resolution input changed: #{read["path"]}")
      if Map.has_key?(read, "mode") && Bitwise.band(File.stat!(path).mode, 0o7777) != read["mode"] do
        raise "Mix resolution input mode changed: #{read["path"]}"
      end
    end
    for directory <- guards["directories"] || [] do
      path = Path.join(root, directory["path"])
      actual = path |> File.ls!() |> Enum.reject(&(&1 in directory["exclude"])) |> Enum.sort()
      unless actual == directory["entries"], do: raise("Mix directory membership changed: #{directory["path"]}")
      if Map.has_key?(directory, "mode") && Bitwise.band(File.stat!(path).mode, 0o7777) != directory["mode"] do
        raise "Mix directory mode changed: #{directory["path"]}"
      end
    end
  end
end
check_preimages.()
"""
