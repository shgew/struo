def _swift_package_workspace_resolver(ctx):
    attrs = ctx["attrs"]
    manifest = _swiftpm_manifest_file(attrs)
    if not ctx["files"].get(manifest):
        fail(ctx["label"]["id"] + ": Swift package manifest `" + manifest + "` is missing; include it in resolver_inputs, or srcs when resolver_inputs is omitted")
    platform = (attrs.get("platform") or "macos") if _apple_execution_os() == "linux" else "macos"
    compiler = _resolve_swiftc(platform, attrs.get("sdk_variant") or "simulator", attrs.get("xcode_developer_dir") or "")
    swift = _swiftpm_swift_executable(attrs.get("swift") or "swift", attrs.get("xcode_developer_dir") or "", compiler["swiftc_path"])
    native_context = _swiftpm_native_context(swift, compiler["env"])
    absolute = _xcode_normalize_path(_swiftpm_absolute_package_path(ctx, attrs.get("package_path") or "."))
    path = _xcode_normalize_path(_xcode_workspace_input_path(absolute))
    prefix = "SwiftPackageGraph_" + content_sha256(ctx["label"]["id"])[:16]
    producer = prefix + "_Manifest"
    state = {
        "attrs": attrs,
        "path": path,
        "absolute_path": absolute,
        "catalog": prefix,
        "manifest_producer": "./" + producer,
        "selection_name": prefix + "_Selection",
        "swift": swift,
        "toolchain_identity": compiler["identity"],
        "current_tools_version": host_command([compiler["swiftc_path"], "--version"], env = compiler["env"]).strip().split("version ")[1].split(" ")[0],
        "environment": native_context["environment"],
        "previous_lock": ctx["files"].get(_swiftpm_package_file(attrs, "Package.resolved")),
        "registry_configuration": _swiftpm_registry_configuration_at(absolute, native_context),
    }
    return {
        "targets": [{"name": producer, "kind": "swift_package_metadata", "attrs": {
            "operation": "manifest", "source": absolute, "source_inputs": sorted([_package_relative(ctx, path) for path in ctx["files"]]),
            "swift": swift, "toolchain_identity": compiler["identity"], "environment": native_context["environment"],
        }}],
        "roots": ["./" + prefix],
        "attrs": {"_default_test_roots": [prefix]},
        "deferred": [defer_graph(
            key = prefix + "_Start", after = ["./" + producer], implementation = "swift_package_workspace_start",
            promises = {prefix: "swift_package_catalog"}, args = state,
            read = {"./" + producer: ["manifest.json"]},
        )],
    }

def swift_package_workspace_start(ctx):
    state = dict(ctx["args"])
    info = json_decode(_swiftpm_metadata_contents(ctx, state["manifest_producer"], "manifest.json"))
    native_identity = _basename(state["path"]) or info["name"]
    identity = _basename(state["absolute_path"]).lower()
    candidate = {"path": state["absolute_path"], "root": True, "package_name": native_identity}
    packages = _swiftpm_resolution_accept({identity: [candidate]}, {"kind": "manifest", "identity": identity, "pin": candidate}, _json_encode(info), state["current_tools_version"])
    state.update({
        "roots": [{"identity": identity, "requirement": {"unversioned": candidate["path"]}}],
        "packages": packages,
        "root_identity": identity,
        "tools_version": info["toolsVersion"]["_version"],
        "sources": {_swiftpm_source_key(candidate): {"path": state["path"], "local": True}},
        "pins": _swiftpm_resolved_pins(json_decode(state["previous_lock"])) if state["previous_lock"] != None else [],
        "trust_identity": state["attrs"].get("dependency_trust_identity") or "anonymous-v1",
        "refresh_identity": state["attrs"].get("dependency_refresh_identity") or "initial",
        "cache_only": state["attrs"].get("dependency_cache_only") or False,
        "producers": ctx["after"],
    })
    return {"deferred": [
        defer_graph(key = state["catalog"] + "_Resolve", after = [], implementation = "swift_package_resolution_round", promises = {state["selection_name"]: "swift_package_metadata"}, args = state),
        defer_graph(key = state["catalog"] + "_SelectionReady", after = ["./" + state["selection_name"]], implementation = "swift_package_workspace_selected", promises = {state["catalog"]: "swift_package_catalog"}, args = state, read = {"./" + state["selection_name"]: ["selection.json"]}),
    ]}

def swift_package_workspace_selected(ctx):
    state = dict(ctx["args"])
    selection = json_decode(_swiftpm_metadata_contents(ctx, "./" + state["selection_name"], "selection.json"))
    state["selection"] = selection
    producers = sorted({source["producer"]: True for source in selection["sources"].values() if not source.get("local")})
    return {"deferred": [defer_graph(
        key = state["catalog"] + "_Lower", after = producers,
        implementation = "swift_package_workspace_lower", promises = {state["catalog"]: "swift_package_catalog"},
        args = state, read = {producer: ["**/*.swift", "*.swift", "**/*.modulemap", "*.modulemap", "**/.xccurrentversion", "**/*.xcdatamodel/contents", "**/Contents.json"] for producer in producers},
    )]}

def swift_package_workspace_lower(ctx):
    state = ctx["args"]
    selection = state["selection"]
    attrs = state["attrs"]
    packages = _swiftpm_selected_package_infos(selection, selection["sources"], state["catalog"])
    root = None
    for package in packages:
        if any([target.get("pluginUsages") for target in package["info"].get("targets") or []]):
            fail("selected Swift package plugins require a resolution-free plugin planner; native SwiftPM planning is not permitted")
        source = selection["sources"][_swiftpm_source_key(package["pin"])]
        if source.get("local"):
            package["files"] = walk_workspace_files(package["path"])
        else:
            package.update(_swiftpm_source_view(ctx, source))
        package["info"] = _xcode_swift_package_with_implicit_resources(package["path"], "", package["info"], files = package["files"])
        if package["identity"] == state["root_identity"]:
            root = package
    graph = _xcode_local_swift_package_specs(
        {"label": ctx["label"], "attr": attrs}, packages,
        attrs.get("platform") or "macos", attrs.get("minimum_os") or "13.0", attrs.get("sdk_variant") or "simulator",
        target_prefix = state["catalog"],
        root_identities = [state["root_identity"]],
        resolved_traits = selection["traits"],
        module_aliases = _swiftpm_module_alias_plan(packages, selection["traits"], attrs.get("platform") or "macos"),
        host_module_aliases = _swiftpm_module_alias_plan(packages, selection["traits"], "macos"),
    )
    emitted = {spec["name"]: spec for spec in graph["specs"]}
    tools = []
    products = []
    product_names = {product["name"]: True for product in root["info"]["products"]}
    for target in root["info"]["targets"]:
        if target.get("type") != "executable":
            continue
        name = root["target_names"][target["name"]]
        spec = emitted.get(name) or {}
        if spec.get("kind") != "apple_application" or not _filter_swift_sources(spec["srcs"]):
            continue
        tools.append("./" + name)
        if target["name"] not in product_names:
            products.append(name)
    for product in root["info"]["products"]:
        if "plugin" in (product.get("type") or {}):
            continue
        targets = graph["products"].get(root["identity"] + "\x1f" + product["name"]) or []
        products.extend(targets if type(targets) == "list" else [targets])
    tests = [root["target_names"][target["name"]] for target in root["info"]["targets"] if target.get("type") == "test"]
    for spec in graph["specs"]:
        if spec["kind"] in ["apple_library", "apple_framework", "apple_application", "apple_executable", "apple_test_bundle", "swift_macro"]:
            for key in ["explicit_modules", "dependency_check", "xcode_developer_dir"]:
                if key in attrs:
                    spec["attrs"][key] = attrs[key]
        if spec["name"] in tests and tools:
            spec["dependencies"] = {"test_tools": tools}
    if attrs.get("coverage_per_test"):
        _apple_coverage_native_specs(graph["specs"])
    return {"targets": graph["specs"] + [{"name": state["catalog"], "kind": "swift_package_catalog", "deps": ["./" + name for name in _unique(products)], "attrs": {"_default_test_roots": tests}}]}

def _swiftpm_catalog_impl(ctx):
    return {"swift_package_catalog": True, "targets": ctx["deps"]}

swift_package_catalog = target_kind(
    docs = "Settled Swift package products and first-party test discovery. Compilation is provided by its concrete Apple dependencies.",
    attrs = [attr("_default_test_roots", "list<string>", default = "[]", configurable = False)],
    deps = [dep("deps", ["apple_application", "apple_executable", "apple_linkable", "apple_test_bundle", "native_linkable"])],
    providers = ["swift_package_catalog"], capabilities = [capability("build", ["default"])],
    examples = [example("swift-package-workspace-native-project", name = "Swift package product catalog", use_when = "Discover products and tests from a native Swift manifest.", platforms = ["macos"], entrypoint = "swift_package_workspace")],
    impl = _swiftpm_catalog_impl,
)
