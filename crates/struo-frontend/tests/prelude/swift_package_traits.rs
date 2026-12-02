use super::{eval_prelude_source_to_repr, xcode_prelude_source};

fn evaluate(body: &str) -> String {
    eval_prelude_source_to_repr(format!("{}\n{body}", xcode_prelude_source())).unwrap()
}

#[test]
fn selected_package_lowering_uses_declared_output_files_and_settled_traits() {
    let result = evaluate(
        r#"
def host_command(argv, cwd = None, env = None):
    fail("selected graph lowering must not launch a process")
def host_file_read(path):
    fail("selected graph lowering must use declared file contents")
def workspace_root():
    return "/different/checkout"
source = ".struo/out/client/tree/main.swift"
packages = [
    {"identity": "vendor", "path": ".struo/out/vendor/tree", "info": {
        "name": "Vendor", "products": [{"name": "API", "targets": ["Core"]}],
        "targets": [{"name": "Core", "type": "regular"}],
    }},
    {"identity": "client", "path": ".struo/out/client/tree", "files": [source, ".struo/out/client/tree/Guide.docc/snippet.swift"], "contents": {source: "import Testing"}, "info": {
        "name": "Client", "dependencies": [{"sourceControl": [{"identity": "vendor", "nameForTargetDependencyResolutionOnly": "RenamedVendor"}]}],
        "targets": [{"name": "Client", "type": "regular", "path": ".", "dependencies": [{"product": ["API", "RenamedVendor", None, None]}]}],
    }},
]
def lower(kind):
    packages[1]["info"]["dependencies"] = [{kind: [{"identity": "vendor", "nameForTargetDependencyResolutionOnly": "RenamedVendor"}]}]
    graph = _xcode_local_swift_package_specs({"label": {"package": "apps"}, "attr": {}}, packages, "macos", "13.0", "simulator", lower_identities = ["client"], resolved_traits = {"client": ["Enabled"], "vendor": []})
    target = graph["specs"][0]
    return [target["srcs"], target["deps"], target["attrs"]["defines"], target["attrs"]["swift_testing"], len(graph["specs"])]
result = repr([lower(kind) for kind in ["sourceControl", "fileSystem", "registry"]])
"#,
    );
    assert_eq!(
        result,
        format!("[{}]", [r#"[[".struo/out/client/tree/main.swift"], ["./SwiftPackage_vendor_Core"], ["SWIFT_PACKAGE", "DEBUG", "Enabled"], True, 2]"#; 3].join(", "))
    );
}

#[test]
fn selected_package_datamodel_generation_uses_inventory_and_current_version() {
    let result = evaluate(
        r#"
def host_command(argv, cwd = None, env = None):
    fail("selected models must not launch host commands")
def host_file_read(path):
    fail("selected models must not read host files")
def glob(patterns):
    fail("selected models must not glob host files")
def workspace_root():
    return "/different/workspace"
root = ".struo/out/client/tree"
single = root + "/Sources/Client/Single.xcdatamodeld/A.xcdatamodel/contents"
older = root + "/Sources/Client/Versioned.xcdatamodeld/A.xcdatamodel/contents"
current = root + "/Sources/Client/Versioned.xcdatamodeld/B.xcdatamodel/contents"
marker = root + "/Sources/Client/Versioned.xcdatamodeld/.xccurrentversion"
main = root + "/Sources/Client/main.swift"
contents = {
    main: "",
    single: '<model sourceLanguage="Swift"><entity name="One" codeGenerationType="class"/></model>',
    older: '<model sourceLanguage="Swift"><entity name="Old" codeGenerationType="class"/></model>',
    current: '<model sourceLanguage="Swift"><entity name="New" codeGenerationType="category"/></model>',
    marker: '<plist><dict><key>_XCCurrentVersionName</key><string>B.xcdatamodel</string></dict></plist>',
}
packages = [{"identity": "client", "path": root, "files": sorted(contents), "contents": contents, "info": {"name": "Client", "targets": [{"name": "Client", "type": "regular"}]}}]
graph = _xcode_local_swift_package_specs({"label": {"package": ""}, "attr": {}}, packages, "macos", "13.0", "simulator", resolved_traits = {"client": []})
target = graph["specs"][0]
generated = [output.split("/")[-1] for action in target["attrs"]["prebuild_actions"] for output in json_decode(action)["outputs"]]
result = repr([sorted([source.split("/")[-1] for source in target["srcs"]]), sorted(generated), len(target["attrs"]["prebuild_actions"])])
"#,
    );
    assert_eq!(
        result,
        r#"[["main.swift"], ["New+CoreDataProperties.swift", "One+CoreDataClass.swift", "One+CoreDataProperties.swift", "Single+CoreDataModel.swift", "Versioned+CoreDataModel.swift"], 2]"#
    );
}

#[test]
fn selected_package_root_resources_keep_their_exact_inventory_paths() {
    let result = evaluate(
        r#"
def host_command(argv, cwd = None, env = None):
    fail("selected resources must not launch host commands")
def host_file_read(path):
    fail("selected resources must not read host files")
def workspace_root():
    return "/different/workspace"
root = ".struo/out/client/tree"
contents = {root + "/main.swift": "", root + "/Assets.xcassets/Contents.json": "{}", root + "/Copies/value.txt": "value"}
def lower(path):
    packages = [{"identity": "client", "path": root, "files": sorted(contents), "contents": contents, "info": {"targets": [{"name": "Client", "type": "regular", "path": path, "resources": [{"path": "Assets.xcassets", "rule": {"process": {}}}, {"path": "Copies", "rule": {"copy": {}}}]}]}}]
    graph = _xcode_local_swift_package_specs({"label": {"package": ""}, "attr": {}}, packages, "macos", "13.0", "simulator", resolved_traits = {"client": []})
    return [graph["specs"][0]["attrs"][key] for key in ["resources", "structured_resources"]]
result = repr([lower(path) for path in [".", "Sources/.."]])
"#,
    );
    let expected = r#"[[".struo/out/client/tree/Assets.xcassets", ".struo/out/client/tree/Copies"], [".struo/out/client/tree/Copies"]]"#;
    assert_eq!(result, format!("[{expected}, {expected}]"));
}

#[test]
fn selected_package_root_system_module_uses_declared_map_and_headers() {
    let result = evaluate(
        r#"
def host_command(argv, cwd = None, env = None):
    fail("selected system modules must not launch host commands")
def host_file_read(path):
    fail("selected system modules must not read host files")
root = ".struo/out/client/tree"
contents = {root + "/module.modulemap": 'module CClient { header "client.h"\nlink "sqlite3"\n}', root + "/client.h": "int value(void);"}
def lower(path):
    packages = [{"identity": "client", "path": root, "files": sorted(contents), "contents": contents, "info": {"targets": [{"name": "CClient", "type": "system", "path": path}]}}]
    graph = _xcode_local_swift_package_specs({"label": {"package": ""}, "attr": {}}, packages, "macos", "13.0", "simulator", resolved_traits = {"client": []})
    return [graph["specs"][0]["attrs"][key] for key in ["modulemap", "headers", "sdk_dylibs"]]
result = repr([lower(path) for path in [".", "Sources/.."]])
"#,
    );
    let expected = r#"[".struo/out/client/tree/module.modulemap", [".struo/out/client/tree/client.h"], ["sqlite3"]]"#;
    assert_eq!(result, format!("[{expected}, {expected}]"));
}

#[test]
fn system_module_lowering_uses_package_relative_headers() {
    let result = evaluate(
        r#"
def workspace_root():
    return "/checkout"
def lower(package, kind):
    attrs = {"modulemap": "packages/nested/Sources/C/module.modulemap", "headers": ["packages/nested/Sources/C/include/api.h", "packages/shared/include/types.h", "packages/nested/.headers/shim.h", ".headers/root.h"]}
    ctx = {"label": {"package": package}}
    result = _xcode_lowered_attrs(ctx, dict(attrs), kind)
    if kind == "apple_system_module" and [_package_relative(ctx, path) for path in result["headers"]] != attrs["headers"]:
        fail("lowered headers do not round-trip to the original workspace paths: " + repr(result["headers"]))
    return [result["modulemap"], result["headers"]]
def check_hidden_owner():
    ctx = {"label": {"package": ".hidden"}}
    path = ".hidden/Sources/C/shim.h"
    attrs = _xcode_lowered_attrs(ctx, {"headers": [path]}, "apple_system_module")
    if _package_relative(ctx, attrs["headers"][0]) != path:
        fail("already workspace-relative headers must stay workspace-relative")
check_hidden_owner()
result = repr([lower("packages/nested", "apple_system_module"), lower("", "apple_system_module"), lower("packages/nested", "apple_library")])
"#,
    );
    assert_eq!(
        result,
        r#"[["Sources/C/module.modulemap", ["Sources/C/include/api.h", "../shared/include/types.h", "../nested/.headers/shim.h", ".headers/root.h"]], ["packages/nested/Sources/C/module.modulemap", ["packages/nested/Sources/C/include/api.h", "packages/shared/include/types.h", "packages/nested/.headers/shim.h", ".headers/root.h"]], ["packages/nested/Sources/C/module.modulemap", ["packages/nested/Sources/C/include/api.h", "packages/shared/include/types.h", "packages/nested/.headers/shim.h", ".headers/root.h"]]]"#,
    );
}

#[test]
fn unifies_dependency_traits_and_expands_nested_traits_until_stable() {
    let result = evaluate(
        r#"
packages = [
    {"identity": "streaming", "info": {"traits": [
        {"name": "Streaming", "enabledTraits": ["Storage"]},
        {"name": "Storage", "enabledTraits": ["Streaming"]},
    ]}},
    {"identity": "transport", "info": {
        "traits": [{"name": "Client"}, {"name": "Server"}],
        "dependencies": [{"registry": [{"identity": "streaming", "traits": [
            {"name": "Streaming", "condition": {"traits": ["Client", "Unused"]}},
            {"name": "Disabled", "condition": {"traits": ["Unused"]}},
        ]}]}],
    }},
    {"identity": "client", "info": {"dependencies": [{"sourceControl": [
        {"identity": "TRANSPORT", "traits": [{"name": "Client"}]},
    ]}]}},
    {"identity": "server", "info": {"dependencies": [{"fileSystem": [
        {"identity": "transport", "traits": [{"name": "Server"}]},
    ]}]}},
]
traits = _xcode_swift_package_resolved_traits(packages)
reordered = _xcode_swift_package_resolved_traits(list(reversed(packages)))
result = repr([traits["transport"], traits["streaming"], traits == reordered])
"#,
    );
    assert_eq!(
        result,
        r#"[["Client", "Server"], ["Storage", "Streaming"], True]"#
    );
}

#[test]
fn preserves_omitted_defaults_and_respects_explicit_trait_selection() {
    let result = evaluate(
        r#"
def package(identity):
    return {"identity": identity, "info": {"traits": [
        {"name": "default", "enabledTraits": ["DefaultFeature"]},
        {"name": "DefaultFeature", "enabledTraits": ["Nested"]},
        {"name": "Nested"},
        {"name": "OptIn"},
    ]}}
root = package("root")
root["info"]["dependencies"] = [{"sourceControl": [
    {"identity": "omitted"},
    {"identity": "disabled", "traits": []},
    {"identity": "selected", "traits": [{"name": "OptIn"}]},
    {"identity": "defaults", "traits": [{"name": "default"}, {"name": "OptIn"}]},
]}]
packages = [root] + [package(name) for name in ["omitted", "disabled", "selected", "defaults"]]
traits = _xcode_swift_package_resolved_traits(packages, ["ROOT"])
direct_roots = _xcode_swift_package_resolved_traits(packages, ["root", "disabled"])
result = repr([
    [traits[name] for name in ["root", "omitted", "disabled", "selected", "defaults"]],
    direct_roots["disabled"],
])
"#,
    );
    assert_eq!(
        result,
        r#"[[["DefaultFeature", "Nested"], ["DefaultFeature", "Nested"], [], ["OptIn"], ["DefaultFeature", "Nested", "OptIn"]], ["DefaultFeature", "Nested"]]"#
    );
}

#[test]
fn distinguishes_empty_and_absent_dependency_trait_conditions() {
    let result = evaluate(
        r#"
packages = [
    {"identity": "root", "info": {"dependencies": [{"sourceControl": [
        {"identity": "empty", "traits": [{"name": "Feature", "condition": {"traits": []}}]},
        {"identity": "absent", "traits": [{"name": "Feature"}]},
    ]}]}},
    {"identity": "empty", "info": {"traits": [{"name": "Feature"}]}},
    {"identity": "absent", "info": {"traits": [{"name": "Feature"}]}},
]
traits = _xcode_swift_package_resolved_traits(packages, ["root"])
result = repr([traits["empty"], traits["absent"]])
"#,
    );
    assert_eq!(result, r#"[[], ["Feature"]]"#);
}

#[test]
fn applies_resolved_traits_to_compilation_and_conditional_dependencies() {
    let result = evaluate(
        r#"
def workspace_root():
    return "/workspace"
def host_file_exists(path):
    return False
def host_file_read(path):
    return ""
def _xcode_swift_package_target_sources(package_path, target, files = None):
    return ["Sources/" + target["name"] + ".swift"]
packages = [
    {"identity": "app", "path": "", "info": {"dependencies": [{"sourceControl": [
        {"identity": "streaming", "traits": [{"name": "Streaming"}]},
    ]}]}},
    {"identity": "streaming", "path": "Vendor/Streaming", "info": {
        "traits": [{"name": "Streaming"}],
        "targets": [
            {"name": "Storage", "type": "regular"},
            {"name": "Streaming", "type": "regular", "settings": [
                {"tool": "swift", "kind": {"define": {"_0": "HAS_STORAGE"}}, "condition": {"traits": ["Streaming", "Other"]}},
            ], "dependencies": [
                {"target": ["Storage", {"traits": ["Streaming", "Other"]}]},
                {"target": ["Disabled", {"traits": ["Other"]}]},
            ]},
            {"name": "Disabled", "type": "regular"},
            {"name": "Plugin", "type": "macro"},
        ],
    }},
]
graph = _xcode_local_swift_package_specs({"label": {"package": ""}, "attr": {}}, packages, "macos", "13.0", "simulator")
specs = {spec["name"]: spec for spec in graph["specs"]}
target = specs["SwiftPackage_streaming_Streaming"]
host = specs["SwiftPackage_streaming_Streaming_MacroHost"]
macro = specs["SwiftPackage_streaming_Plugin"]
result = repr([
    target["attrs"]["defines"],
    target["deps"],
    "HAS_STORAGE" in target["attrs"]["swift_flags"],
    "Streaming" in host["attrs"]["defines"],
    "Streaming" in macro["attrs"]["swift_flags"],
    _xcode_package_condition_allows({"platformNames": ["ios"], "traits": ["Streaming"]}, "macos", ["Streaming"]),
])
"#,
    );
    assert_eq!(
        result,
        r#"[["SWIFT_PACKAGE", "DEBUG", "Streaming"], ["./SwiftPackage_streaming_Storage"], True, True, True, False]"#
    );
}
