def _gradle_workspace_resolver(ctx):
    selection = dict(ctx)
    attrs = dict(ctx["attr"])
    prefix = ctx["label"]["package"] + "/" if ctx["label"]["package"] else ""
    excluded = [pattern for name in [".git", ".gradle"] for pattern in [name + "/**", "**/" + name + "/**"]]
    for path in glob(["**/*.java"], exclude = excluded):
        if path[len(prefix):] not in ctx["files"]:
            _diagnostic_fail("gradle_compile_sources_unsupported", "resolver_inputs", "Java source `" + path + "` is absent from the captured UTF-8 inputs", "Use UTF-8 Java sources and include them in resolver_inputs; non-UTF-8 source snapshots are unsupported")
    for tool in ["java", "gradle"]:
        home = attrs.get(tool + "_home") or host_env(tool.upper() + "_HOME")
        if not home:
            binary = _version_manager_tool(tool, host_which(tool))
            if not binary:
                _diagnostic_fail("gradle_declaration_toolchain_required", tool + "_home", "Native Gradle discovery cannot find `" + tool + "`", "Install Gradle 8.14.3 and Java 17, or set java_home and gradle_home on gradle_workspace")
            home = _parent_dir(_parent_dir(host_path_canonicalize(binary)))
        attrs[tool + "_home"] = home
    attrs["configurations"] = ["compileClasspath"]
    selection["attr"] = attrs
    result = _gradle_declaration_resolver(selection)
    result["targets"][0]["attrs"]["project_compilation"] = True
    result["roots"] = ["compileJava"]
    result["deferred"][0]["implementation"] = "gradle_project_continue"
    result["deferred"][0]["promises"]["compileJava"] = "gradle_java_compile"
    return result

def gradle_project_continue(ctx):
    records = [record for records in ctx["inputs"].values() for record in records if "declarations.json" in record["files"]]
    if len(records) != 1:
        _diagnostic_fail("gradle_declarations_invalid", "metadata_mode", "Expected one native project output", "Rebuild the declaration producer")
    declaration = json_decode(records[0]["files"]["declarations.json"])
    compilation = declaration.get("compilation") or {}
    selection = dict(ctx["args"])
    attrs = dict(selection["attr"])
    policy = (declaration.get("dependency_locking") or {}).get("compileClasspath")
    if not attrs.get("lock_mode"):
        locks = _gradle_lockfile_entries(selection["files"].get("gradle.lockfile") or "", "gradle.lockfile")[1] if policy else {}
        attrs["lock_mode"] = "locked" if policy == "STRICT" or "compileClasspath" in locks else "update"
    attrs["metadata_refresh"] = attrs.get("metadata_refresh") or "gradle-native-v1:" + content_sha256(_json_encode([selection["files"].get("gradle.lockfile"), selection["files"].get("gradle/verification-metadata.xml")]))
    selection["attr"] = attrs
    selection["_gradle_java_compilation"] = True
    continued = dict(ctx)
    continued["args"] = selection
    result = gradle_declaration_continue(continued)
    sources = compilation.get("sources")
    if type(sources) != "list" or type(compilation.get("compiler_args")) != "list" or any([source not in selection["files"] for source in sources]):
        _diagnostic_fail("gradle_compile_sources_unsupported", "resolver_inputs", "Native compiler sources must be captured Java files", "Include every compiler source in resolver_inputs; generated sources require an explicit graph target")
    result["targets"].append({"name": "compileJava", "kind": "gradle_java_compile", "srcs": [_glob_literal(source) for source in sources], "deps": ["./" + selection["label"]["name"] + ".configuration.compileClasspath"], "attrs": {"java_home": attrs["java_home"], "compiler_args": compilation["compiler_args"]}})
    return result

gradle_workspace = target_kind(
    docs = "Discover one supported Gradle Java-library project's main Java compilation without native dependency selection. Native evaluation is uncached; native affected queries and source publication remain unsupported.",
    attrs = [
        attr("resolver_inputs", "list<string>", default = "[]", docs = "Package-relative native declarations and Java source globs.", configurable = False),
        attr("java_home", "string", docs = "Java 17 home; defaults to JAVA_HOME or resolved java.", configurable = False),
        attr("gradle_home", "string", docs = "Gradle 8.14.3 home; defaults to GRADLE_HOME or resolved gradle.", configurable = False),
        attr("metadata_refresh", "string", docs = "Explicit immutable metadata generation. By default, derived from native lock and verification bytes; set a new value for authorized refresh.", configurable = False),
        attr("metadata_cache_only", "bool", default = "False", configurable = False),
        attr("lock_mode", "string", docs = "Optional locked/update override. Otherwise follows active native locking; STRICT requires state, DEFAULT without state resolves without pins.", configurable = False),
    ],
    deps = [dep("deps", ["gradle_compilation"], "Discovered main Java compilation.")],
    providers = ["gradle_workspace"],
    capabilities = [capability("build", [])],
    examples = [example("gradle-workspace-minimal", name = "Discover a Gradle Java-library project", use_when = "Build main Java classes directly while Struo resolves the compile classpath.")],
    resolver = _gradle_workspace_resolver,
    impl = _gradle_dependencies_impl,
)

gradle = native_project(
    target_kind = "gradle_workspace",
    docs = "Recognize Gradle Java-library projects from their native build scripts.",
    markers = ["build.gradle"],
    target_name = "gradle",
    inputs = ["build.gradle", "build.gradle.kts", "settings.gradle", "settings.gradle.kts", "gradle.properties", "gradle.lockfile", "gradle/*.toml", "gradle/verification-metadata.xml", "**/*.java", "buildSrc/**"],
    manifests = ["build.gradle", "build.gradle.kts", "settings.gradle", "settings.gradle.kts", "gradle.properties", "gradle.lockfile", "gradle/*.toml", "gradle/verification-metadata.xml"],
    exclude = _native_project_generated_dirs() + ["node_modules"],
    input_exclude = [".git", ".gradle"],
    on_match = "stop",
    requires_tools = ["gradle", "java", "javac"],
    package_claimed_by = ["gradle_workspace", "gradle_dependencies", "gradle_declarations"],
)

gradle_kotlin_dsl = dict(gradle, markers = ["build.gradle.kts"])
