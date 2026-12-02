def _mix_numeric(text):
    if not text or len(text) > 14 or (len(text) > 1 and text.startswith("0")):
        fail("Invalid Mix version component: " + text)
    for character in text.elems():
        if character not in "0123456789":
            fail("Invalid Mix version component: " + text)
    return int(text)

def _mix_version(text, approximate = False):
    build = text.split("+", 1)
    parts = build[0].split("-", 1)
    numbers = parts[0].split(".")
    if len(numbers) not in ([2, 3] if approximate else [3]):
        fail("Invalid Mix version: " + text)
    core = [_mix_numeric(number) for number in numbers]
    pre = []
    for identifiers in parts[1:] + build[1:]:
        for identifier in identifiers.split("."):
            if not identifier:
                fail("Invalid Mix version: " + text)
            for character in identifier.elems():
                if character not in "0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ-":
                    fail("Invalid Mix version: " + text)
    if len(parts) == 2:
        for identifier in parts[1].split("."):
            numeric = all([c in "0123456789" for c in identifier.elems()])
            pre.append((0, _mix_numeric(identifier)) if numeric else (1, identifier))
    return (core[0], core[1], core[2] if len(core) == 3 else 0, 1 if not pre else 0, pre, len(core))

def _mix_version_order(text):
    return (_mix_version(text)[:5], text)

def _mix_match_comparator(version, comparator):
    comparator = comparator.strip(" ")
    operator = "=="
    for candidate in ["~>", ">=", "<=", "==", "!=", ">", "<", "!"]:
        if comparator.startswith(candidate):
            operator = candidate
            comparator = comparator[len(candidate):].strip(" ")
            break
    required = _mix_version(comparator, approximate = operator == "~>")
    left = version[:5]
    right = required[:5]
    if operator == "==":
        return left == right
    if operator in ["!=", "!"]:
        return left != right
    if operator == "<":
        return left < right
    if operator == "<=":
        return left <= right
    admits_pre = version[3] == 1 or required[3] == 0
    if operator == ">":
        return left > right and admits_pre
    if operator == ">=":
        return left >= right and admits_pre
    upper = (required[0] + 1, 0, 0) if required[5] == 2 else (required[0], required[1] + 1, 0)
    return left >= right and version[:3] < upper and admits_pre

def mix_version_matches(version, requirement):
    parsed = _mix_version(version)
    if requirement == None:
        return True
    requirement = requirement.strip(" ")
    matches = []
    for alternative in requirement.split(" or "):
        matches.append(all([_mix_match_comparator(parsed, item) for item in alternative.split(" and ")]))
    return any(matches)

def _mix_hex_identity(dependency):
    for option in ["git", "github", "path", "in_umbrella"]:
        if option in dependency and dependency[option] not in [None, False]:
            fail("mix_resolve requires Hex declarations; Git and path manifests must be evaluated before selecting this Hex dependency set")
    for option in ["hex", "repo", "organization"]:
        if option in dependency and (type(dependency[option]) != type("") or not dependency[option]):
            fail("Invalid explicit Hex source option: " + option)
    repo = "hexpm:" + dependency["organization"] if dependency.get("organization") else dependency.get("repo") or "hexpm"
    return repo + "/" + (dependency.get("hex") or dependency["app"])

def _mix_dependency_identity(dependency):
    return dependency.get("_mix_source_key") or _mix_hex_identity(dependency)

def _mix_hex_lock_release(entry):
    if len(entry) < 6 or entry[0] != "hex" or type(entry[5]) != type([]):
        fail("Mix Hex lock entry must include its child declarations")
    dependencies = []
    for child in entry[5]:
        options = {item[0]: item[1] for item in reversed(child[2])}
        dependencies.append(dict(options, app = child[0], requirement = child[1]))
    return {
        "dependencies": dependencies,
        "checksum": entry[3],
        "managers": entry[4],
        "outer_checksum": entry[7] if len(entry) > 7 else None,
    }

def _mix_hex_lock_entry(declaration, version, release):
    children = []
    for child in sorted(release["dependencies"], key = _mix_dependency_order):
        children.append([child["app"], child.get("requirement"), [
            ["hex", child.get("hex") or child["app"]],
            ["repo", _mix_hex_identity(child).rsplit("/", 1)[0]],
            ["optional", child.get("optional", False)],
        ]])
    return ["hex", declaration.get("hex") or declaration["app"], version,
            release["checksum"], release.get("managers"), children,
            _mix_hex_identity(declaration).rsplit("/", 1)[0], release.get("outer_checksum")]

def _mix_dependency_order(dependency):
    return (dependency["app"], _mix_dependency_identity(dependency), dependency.get("requirement") or "")

def _mix_compilation_options(declaration):
    return [(key in declaration, declaration.get(key)) for key in ["_mix_app", "compile", "manager"]] + [declaration.get("env", "prod"), declaration.get("system_env", [])]

def _mix_source_context(declaration):
    return {"env": declaration.get("env", "prod"), "system_env": declaration.get("system_env", []), "manager": declaration.get("manager") or declaration.get("_mix_parent_manager")}

def _mix_selection_constraints(roots, selected):
    declarations = sorted(roots, key = _mix_dependency_order)
    overrides = {}
    for root in declarations:
        if root.get("override"):
            if root["app"] in overrides and overrides[root["app"]] != root:
                return {"error": "Conflicting root overrides for " + root["app"]}
            overrides[root["app"]] = root
    required = {}
    optional = []
    expanded = {}
    for index in range(4096):
        if index >= len(declarations):
            break
        dependency = declarations[index]
        app = dependency["app"]
        if dependency.get("optional") and index >= len(roots):
            optional.append(dependency)
            continue
        required.setdefault(app, []).append(dependency)
        if app not in expanded and app in selected:
            expanded[app] = True
            declarations.extend(selected[app]["release"]["dependencies"])
    if len(declarations) > 4096:
        return {"error": "Mix dependency declaration limit exceeded", "limit": True}
    packages = {}
    for app in sorted(required):
        active = overrides.get(app) or required[app][0]
        identity = _mix_dependency_identity(active)
        if identity in packages and packages[identity] != app:
            return {"error": "Conflicting Mix aliases " + packages[identity] + " and " + app + " for " + identity}
        packages[identity] = app
        if app not in overrides:
            for declaration in required[app]:
                if _mix_dependency_identity(declaration) != identity:
                    return {"error": "Conflicting Mix source declarations for " + app}
                if _mix_compilation_options(declaration) != _mix_compilation_options(active):
                    return {"error": "Conflicting Mix compilation options for " + app}
    for declaration in optional:
        identity = _mix_dependency_identity(declaration)
        if identity in packages:
            app = packages[identity]
            if app != declaration["app"]:
                return {"error": "Conflicting Mix aliases " + app + " and " + declaration["app"] + " for " + identity}
        app = declaration["app"]
        if app in required and app not in overrides:
            if _mix_dependency_identity(required[app][0]) != identity:
                return {"error": "Conflicting optional Mix source declarations for " + app}
            if _mix_compilation_options(declaration) != _mix_compilation_options(required[app][0]):
                return {"error": "Conflicting optional Mix compilation options for " + app}
            required[app].append(declaration)
    return {
        "required": {app: [overrides[app]] if app in overrides else required[app] for app in sorted(required)},
        "packages": packages,
    }

def _mix_candidate_matches(candidate, requirements):
    return candidate["identity"] == _mix_dependency_identity(requirements[0]) and all([
        mix_version_matches(candidate["version"], item.get("requirement")) for item in requirements
    ])

def _mix_candidates(app, requirements, metadata, lock, sources):
    identity = _mix_dependency_identity(requirements[0])
    if requirements[0].get("_mix_source_key"):
        source = sources.get(identity)
        if source == None or (source.get("evaluation") != None and source["evaluation"] != _mix_source_context(requirements[0])):
            return {"source_request": identity, "declaration": requirements[0]}
        if source["app"] != app:
            return {"error": "Mix source manifest declares " + source["app"] + " instead of " + app}
        candidate = {"identity": identity, "version": source["version"], "release": source, "source": True}
        return {"candidates": [candidate] if _mix_candidate_matches(candidate, requirements) else []}
    versions = metadata.get(identity)
    prior = lock.get(app)
    pinned = None
    if prior and prior[0] == "hex":
        prior_identity = (prior[6] if len(prior) > 6 and prior[6] else "hexpm") + "/" + prior[1]
        if prior_identity == identity:
            pinned = {"identity": identity, "version": prior[2], "release": _mix_hex_lock_release(prior)}
            if not _mix_candidate_matches(pinned, requirements):
                pinned = None
    if versions == None and (pinned == None or not pinned["release"].get("outer_checksum")):
        return {"request": identity}
    candidates = []
    if pinned != None:
        observed = (versions or {}).get(pinned["version"])
        if observed != None:
            for checksum in ["checksum", "outer_checksum"]:
                expected = pinned["release"].get(checksum)
                if expected and observed.get(checksum) != expected:
                    return {"error": "Hex metadata changed the locked " + checksum + " for " + identity + " " + pinned["version"]}
            locked_children = _mix_hex_lock_entry(requirements[0], pinned["version"], pinned["release"])[5]
            observed_children = _mix_hex_lock_entry(requirements[0], pinned["version"], observed)[5]
            if locked_children != observed_children:
                return {"error": "Hex metadata disagrees with locked child declarations for " + identity + " " + pinned["version"]}
            if not pinned["release"].get("outer_checksum"):
                if not observed.get("outer_checksum"):
                    return {"error": "Authenticated Hex metadata is missing its outer checksum for " + identity}
                pinned["release"] = dict(pinned["release"], outer_checksum = observed["outer_checksum"])
        if pinned["release"].get("outer_checksum"):
            candidates.append(pinned)
    for version in sorted(versions or {}, key = _mix_version_order, reverse = True):
        release = versions[version]
        candidate = {"identity": identity, "version": version, "release": release}
        if pinned != None and version == pinned["version"]:
            continue
        if _mix_candidate_matches(candidate, requirements):
            if release.get("dependencies") == None or not release.get("checksum") or not release.get("outer_checksum"):
                return {"error": "Incomplete authenticated Hex release metadata for " + identity + " " + version}
            if any([not child.get("requirement") for child in release["dependencies"]]):
                return {"error": "Hex release child metadata is missing its requirement for " + identity + " " + version}
            candidates.append(candidate)
    return {"candidates": candidates}

def _mix_declaration_active(declaration, env, target):
    for key, value in [("only", env), ("targets", target)]:
        selection = declaration.get(key)
        if selection != None:
            selection = selection if type(selection) == type([]) else [selection]
            if value not in selection:
                return False
    return True

def mix_resolve(declarations, metadata, lock = None, lock_text = "", retained_terms = None, mix_env = "prod", mix_target = "host", sources = None):
    declarations = [item for item in declarations if _mix_declaration_active(item, mix_env, mix_target)]
    lock = lock or {}
    pending = [{}]
    alternatives = {}
    conflict = "Mix dependency requirements have no compatible solution"
    for _step in range(10000):
        if not pending:
            if alternatives:
                return {"status": "metadata", "requests": sorted(alternatives)}
            return {"status": "conflict", "message": conflict}
        selected = pending.pop()
        constraints = _mix_selection_constraints(declarations, selected)
        if constraints.get("error"):
            if constraints.get("limit"):
                return {"status": "limit", "message": constraints["error"]}
            conflict = constraints["error"]
            continue
        required = constraints["required"]
        if any([not _mix_candidate_matches(selected[app], required[app]) for app in required if app in selected]):
            continue
        unresolved = [app for app in required if app not in selected]
        if unresolved:
            requests = []
            source_requests = {}
            choices = {}
            for app in unresolved:
                result = _mix_candidates(app, required[app], metadata, lock, sources or {})
                if result.get("error"):
                    return {"status": "conflict", "message": result["error"]}
                if result.get("request"):
                    requests.append(result["request"])
                elif result.get("source_request"):
                    source_requests[result["source_request"]] = result["declaration"]
                else:
                    choices[app] = result["candidates"]
            if source_requests:
                return {"status": "sources", "requests": sorted(source_requests), "source_declarations": source_requests, "metadata_requests": sorted(_unique(requests))}
            if requests:
                return {"status": "metadata", "requests": sorted(_unique(requests))}
            app = unresolved[0]
            if not choices[app]:
                conflict = "Mix dependency " + app + " has incompatible requirements: " + ", ".join([item.get("requirement") or "any" for item in required[app]])
            for candidate in reversed(choices[app]):
                if not candidate.get("source") and candidate["identity"] not in metadata:
                    alternatives[candidate["identity"]] = True
                pending.append(dict(selected, **{app: candidate}))
            if len(pending) > 4096:
                return {"status": "limit", "message": "Mix candidate search frontier limit exceeded"}
            continue
        updated = dict(lock)
        edges = {}
        for app in required:
            choice = selected[app]
            if choice.get("source"):
                if choice["release"].get("lock"):
                    updated[app] = choice["release"]["lock"]
            else:
                entry = _mix_hex_lock_entry(required[app][0], choice["version"], choice["release"])
                prior = lock.get(app)
                updated[app] = prior if prior and prior[0] == "hex" and _mix_hex_lock_release(prior) == choice["release"] and prior[1] == entry[1] and prior[2] == entry[2] and (prior[6] if len(prior) > 6 and prior[6] else "hexpm") == entry[6] else entry
            edges[app] = sorted(_unique([child["app"] for child in choice["release"]["dependencies"] if child["app"] in required]))
        ordered = {}
        for _ in range(len(required)):
            ready = [app for app in required if app not in ordered and all([child in ordered for child in edges[app]])]
            if not ready:
                break
            ordered.update({app: True for app in ready})
        if len(ordered) != len(required):
            conflict = "Mix dependency graph contains a cycle"
            continue
        return {
            "status": "solved",
            "lock": updated,
            "lock_text": mix_encode_lock(updated, previous = lock, previous_text = lock_text, retained_terms = retained_terms),
            "dependencies": edges,
            "declarations": {app: required[app][0] for app in required},
        }
    return {"status": "limit", "message": "Mix candidate search step limit exceeded"}

def _mix_lock_string(value):
    return "\"" + value.replace("\\", "\\\\").replace("\"", "\\\"").replace("\n", "\\n").replace("\r", "\\r").replace("\t", "\\t").replace("\u2028", "\\u2028").replace("\u2029", "\\u2029").replace("#{", "\\#{") + "\""

def _mix_lock_atom(value):
    return ":" + _mix_lock_string(value)

def _mix_lock_options(options):
    result = []
    for key, value in options:
        if type(value) == type(True):
            encoded = "true" if value else "false"
        elif type(value) == type(0):
            encoded = str(value)
        elif value == None:
            encoded = "nil"
        elif key in ["hex", "manager"]:
            encoded = _mix_lock_atom(value)
        elif type(value) == type(""):
            encoded = _mix_lock_string(value)
        else:
            fail("Unsupported native Mix lock option: " + key)
        result.append("{" + _mix_lock_atom(key) + ", " + encoded + "}")
    return "[" + ", ".join(result) + "]"

def _mix_lock_term(entry):
    if entry[0] == "git" and len(entry) == 4:
        return "{:git, " + _mix_lock_string(entry[1]) + ", " + _mix_lock_string(entry[2]) + ", " + _mix_lock_options(entry[3]) + "}"
    if entry[0] != "hex" or len(entry) not in [6, 7, 8]:
        fail("Unsupported Mix lock entry; retain its native term before editing the lock")
    children = []
    for app, requirement, options in entry[5]:
        children.append("{" + _mix_lock_atom(app) + ", " + ("nil" if requirement == None else _mix_lock_string(requirement)) + ", " + _mix_lock_options(options) + "}")
    managers = "nil" if entry[4] == None else "[" + ", ".join([_mix_lock_atom(manager) for manager in entry[4]]) + "]"
    fields = [":hex", _mix_lock_atom(entry[1]), _mix_lock_string(entry[2]), _mix_lock_string(entry[3]), managers, "[" + ", ".join(children) + "]"]
    fields.extend(["nil" if value == None else _mix_lock_string(value) for value in entry[6:]])
    return "{" + ", ".join(fields) + "}"

def mix_encode_lock(lock, previous = None, previous_text = "", retained_terms = None):
    if previous == lock and previous_text:
        return previous_text
    retained_terms = retained_terms or {}
    entries = []
    for app in sorted(lock):
        term = retained_terms.get(app) if previous and previous.get(app) == lock[app] else None
        entries.append("  " + _mix_lock_string(app) + ": " + (term or _mix_lock_term(lock[app])) + ",\n")
    return "%{\n" + "".join(entries) + "}\n"

def _mix_manifest_reader_source():
    return _mix_publication_check_source() + """
Mix.start()
[manifest, lockfile | environments] = System.argv()
manifest = Path.expand(manifest)
lockfile = Path.expand(lockfile)
workspace_view = case System.get_env("STRUO_MIX_WORKSPACE_VIEW") do
  nil -> nil
  path -> Path.expand(path)
end
expected_manifest = case System.get_env("STRUO_MIX_EXPECTED_MANIFEST") do
  nil -> nil
  path -> Path.expand(path)
end

normalize = fn value, recur ->
  cond do
    is_nil(value) -> :null
    is_boolean(value) or is_binary(value) or is_number(value) -> value
    is_atom(value) -> Atom.to_string(value)
    is_tuple(value) -> value |> Tuple.to_list() |> Enum.map(&recur.(&1, recur))
    is_list(value) -> Enum.map(value, &recur.(&1, recur))
    is_map(value) and not is_struct(value) ->
      Map.new(value, fn {key, item} -> {to_string(key), recur.(item, recur)} end)
    true -> raise "Unsupported Mix declaration value: #{inspect(value)}"
  end
end

project_value = fn value, recur, seen ->
  encode = &recur.(&1, recur, seen)
  cond do
    is_atom(value) -> ["atom", Atom.to_string(value)]
    is_binary(value) -> ["binary", Base.encode64(value)]
    is_integer(value) -> ["integer", Integer.to_string(value)]
    is_float(value) -> ["float", :erlang.float_to_binary(value)]
    is_tuple(value) -> ["tuple", value |> Tuple.to_list() |> Enum.map(encode)]
    is_list(value) -> ["list", Enum.map(value, encode)]
    is_struct(value, Regex) ->
      encoded = ["regex", encode.(Regex.source(value)), encode.(Regex.opts(value))]
      regexes = Process.get(seen, %{})
      if Map.get(regexes, encoded, value) !== value,
        do: raise("Unsupported ambiguous compiled regex in Mix project configuration: #{inspect(value)}")
      Process.put(seen, Map.put(regexes, encoded, value))
      encoded
    is_map(value) and not is_struct(value) ->
      ["map", value |> Enum.map(fn {key, item} -> [encode.(key), encode.(item)] end) |> Enum.sort()]
    true -> raise "Unsupported nonserializable Mix project configuration: #{inspect(value)}"
  end
end

project_config = fn value ->
  seen = make_ref()
  try do
    project_value.(value, project_value, seen)
  after
    Process.delete(seen)
  end
end

declaration = fn dependency ->
  {app, requirement, options} = case dependency do
    {app, options} when is_atom(app) and is_list(options) -> {app, nil, options}
    {app, requirement} when is_atom(app) and is_binary(requirement) -> {app, requirement, []}
    {app, requirement, options} when is_atom(app) and is_binary(requirement) and is_list(options) ->
      {app, requirement, options}
    _ -> raise "Unsupported Mix dependency declaration: #{inspect(dependency)}"
  end
  unless Keyword.keyword?(options), do: raise "Mix dependency options must be a keyword list"
  git_options = Keyword.take(options, [:branch, :ref, :tag, :sparse, :subdir, :depth])
  options = options |> Enum.reverse() |> Map.new()
  options = if options[:git] || options[:github], do: Map.put(options, :_mix_git_lock_options, git_options), else: options
  options = if Map.has_key?(options, :app), do: Map.put(options, :_mix_app, options[:app]), else: options
  options = if Map.has_key?(options, :system_env), do: Map.update!(options, :system_env, &Enum.to_list/1), else: options
  options = case {options[:path], workspace_view} do
    {path, view} when is_binary(path) and is_binary(view) ->
      if Path.type(path) == :absolute do
        root = Path.expand(view)
        unless String.starts_with?(Path.expand(path), root <> "/"),
          do: raise("Mix path dependency is outside the workspace source view")
        options |> Map.put(:path, Path.relative_to(Path.expand(path), root)) |> Map.put(:_mix_workspace_path, true)
      else
        options
      end
    _ -> options
  end
  options
  |> Map.put(:app, app)
  |> Map.put(:requirement, requirement)
  |> normalize.(normalize)
end

loaded = Map.new(environments, fn environment ->
  env = String.to_atom(environment)
  Mix.env(env)
  source_app = System.get_env("STRUO_MIX_SOURCE_APP")
  source_manager = System.get_env("STRUO_MIX_SOURCE_MANAGER")
  rebar = source_manager == "rebar3" or (!File.regular?(manifest) and source_app && Enum.any?(["rebar", "rebar.config", "rebar.config.script", "rebar.lock"], &File.regular?(Path.join(Path.dirname(manifest), &1))))
  value = if rebar do
    File.cd!(Path.dirname(manifest), fn ->
      config = Mix.Rebar.load_config(".")
      if config[:overrides] not in [nil, []], do: raise("Graph Rebar source overrides are not supported yet")
      app = String.to_atom(source_app)
      app_file = Enum.find(["src/#{app}.app.src", "ebin/#{app}.app"], &File.regular?/1) || raise("Rebar source has no application metadata for #{app}")
      {:ok, [{:application, ^app, properties}]} = :file.consult(String.to_charlist(app_file))
      %{
        "app" => source_app, "version" => to_string(properties[:vsn]),
        "project" => project_config.(config),
        "declarations" => Enum.map(Mix.Rebar.deps(config), fn dep ->
          value = declaration.(dep)
          if value["git"] || value["github"], do: Map.put(value, "_mix_parent_manager", "rebar3"), else: value
        end),
        "manager" => "rebar3", "apps_paths" => %{}, "deps_path" => "deps",
        "mix_env" => environment, "mix_target" => to_string(Mix.target())
      }
    end)
  else
    Mix.Project.in_project(:"struo_manifest_#{environment}", Path.dirname(manifest), [env: env], fn _ ->
    config = Mix.Project.config()
    %{
      "app" => normalize.(config[:app], normalize),
      "version" => config[:version],
      "manager" => "mix",
      "project" => project_config.(Keyword.drop(config, [:deps])),
      "declarations" => Enum.map(config[:deps] || [], declaration),
      "apps_paths" => normalize.(Mix.Project.apps_paths(config) || %{}, normalize),
      "deps_path" => config[:deps_path] || "deps",
      "mix_env" => environment,
      "mix_target" => to_string(Mix.target())
    }
    end)
  end
  {environment, value}
end)
lock = Mix.Dep.Lock.read(lockfile)
manifest_bytes = if File.regular?(manifest) do
  File.read!(manifest)
else
  path = Path.join(Path.dirname(manifest), "rebar.config")
  case File.read(path) do
    {:ok, bytes} -> bytes
    {:error, :enoent} -> ""
    {:error, reason} -> raise File.Error, reason: reason, action: "read file", path: path
  end
end
result = %{
  "manifest" => manifest_bytes,
  "lockfile" => if(File.regular?(lockfile), do: File.read!(lockfile), else: ""),
  "lock" => normalize.(lock, normalize),
  "retained_terms" => Map.new(lock, fn {app, term} ->
    {to_string(app), inspect(term, limit: :infinity, printable_limit: :infinity, charlists: :as_lists)}
  end),
  "environments" => loaded
}
encoded = result |> :json.encode() |> IO.iodata_to_binary()
if expected_manifest && :json.decode(File.read!(expected_manifest)) !== :json.decode(encoded) do
  raise "Mix manifest changes in its declared source projection; include its supporting files in resolver_inputs. Empty-directory context and location-dependent configuration are unsupported"
end
check_preimages.()
IO.binwrite(encoded)
"""
