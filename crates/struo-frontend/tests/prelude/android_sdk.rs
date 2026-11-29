use struo_frontend::analysis::{with_active_store, AnalysisStore};

use super::{action_by_identifier, android_prelude_source, eval_prelude_source_to_repr};

#[test]
fn android_build_commands_own_output_directory_setup() {
    check_android_build_output_setup(false);
    check_android_build_output_setup(true);
}

fn check_android_build_output_setup(remote: bool) {
    let workspace = tempfile::tempdir().unwrap();
    let execution = if remote {
        r#"{"provider": "e2b"}"#
    } else {
        "None"
    };
    let source = format!(
        r#"{}
ctx = {{"label": {{"package": "", "name": "App", "id": "App"}}, "execution": {execution}}}
attrs = {{"application_id": "dev.struo.app"}}
tools = {{"aapt2": "aapt2", "java": "java", "javac": "javac", "d8": "d8", "sdk_root": "/sdk", "android_jar": "/sdk/android.jar", "compile_sdk": "35", "identity": "tools"}}
_, r_src, r_hash, _ = _android_link_resources(ctx, attrs, tools, "AndroidManifest.xml", [], [], False, [], [])
_android_compile_java(ctx, attrs, tools, ["Main.java"], r_src, r_hash, [])
_android_dex(ctx, attrs, tools, ["app.jar"])
result = repr("ok")
"#,
        android_prelude_source()
    );
    let output = ".struo/out/App";
    let store = AnalysisStore::new(workspace.path().into(), String::new(), output.into());
    let (store, result) = with_active_store(store, || eval_prelude_source_to_repr(source));
    result.unwrap();

    for (identifier, directory, setup_prefix) in [
        (
            "android_resource_link_tool_compile:App",
            "aapt2_link_tool/classes",
            "android_resource_link_tool",
        ),
        (
            "android_resource_link:App",
            "generated/r",
            "android_resource_link",
        ),
        (
            "android_java_source_list_tool_compile:App",
            "java_source_list_tool/classes",
            "android_java_source_list_tool",
        ),
        ("android_java_compile:App", "java_classes", "android_java"),
        ("android_dex:App", "dex", "android_dex"),
    ] {
        let action = action_by_identifier(&store, identifier);
        let directory = format!("{output}/{directory}");
        assert!(action.cacheable, "{identifier}");
        assert!(action.outputs.contains(&directory), "{identifier}");
        if remote {
            assert!(action.clean_paths.is_empty(), "{identifier}");
            assert!(action.create_dirs.is_empty(), "{identifier}");
            let prepare = action_by_identifier(&store, &format!("{setup_prefix}_prepare:App"));
            assert_eq!(prepare.outputs, [directory], "{identifier}");
            action_by_identifier(&store, &format!("{setup_prefix}_clean:App"));
        } else {
            assert!(action.clean_paths.contains(&directory), "{identifier}");
            assert_eq!(action.create_dirs, [directory], "{identifier}");
        }
    }
    if !remote {
        let link = action_by_identifier(&store, "android_resource_link:App");
        assert!(link.clean_paths.contains(&format!("{output}/R.txt")));
        assert!(store.actions.iter().all(|action| action.cacheable));
    }
}

#[test]
fn android_resources_select_installed_release_platforms() {
    for (installed, requested, expected, target_sdk) in [
        (vec!["35"], None, "35", "35"),
        (vec!["37.0"], None, "37.0", "37"),
        (vec!["37.0"], Some(37), "37.0", "37"),
        (vec!["37", "37.0"], Some(37), "37", "37"),
        (
            vec!["35", "37.2", "37.10", "38-beta1", "CANARY"],
            None,
            "37.10",
            "37",
        ),
        (
            vec!["CANARY", "38-beta1", "37.10", "37.2", "35"],
            None,
            "37.10",
            "37",
        ),
    ] {
        let workspace = tempfile::tempdir().unwrap();
        let sdk = workspace.path().join("sdk");
        for version in installed {
            let platform = sdk.join(format!("platforms/android-{version}"));
            std::fs::create_dir_all(&platform).unwrap();
            std::fs::write(platform.join("android.jar"), "platform").unwrap();
        }
        std::fs::write(workspace.path().join("AndroidManifest.xml"), "<manifest/>").unwrap();
        let requested = requested.map_or(String::new(), |api| format!("\"compile_sdk\": {api},"));
        let source = format!(
            r#"{}
def host_command(argv, env = None, merge_stderr = None):
    return "tool version test\n"

ctx = {{
    "label": {{"package": "", "name": "Resources", "id": "Resources"}},
    "attr": {{
        "android_sdk": {sdk:?},
        {requested}
        "build_tools_version": "37.0.0",
        "java": "/tools/java",
        "javac": "/tools/javac",
        "package": "dev.struo.resources",
    }},
    "deps": [],
    "srcs": [],
    "build_dir": ".struo/out/Resources",
}}
provider = _android_resource_impl(ctx)
result = repr(provider["target_kind"])
"#,
            android_prelude_source(),
            sdk = sdk.to_str().unwrap(),
        );
        let store = AnalysisStore::new(
            workspace.path().to_path_buf(),
            String::new(),
            ".struo/out/Resources".to_string(),
        );
        let (store, result) = with_active_store(store, || eval_prelude_source_to_repr(source));
        assert_eq!(result.unwrap(), "\"android_resource\"");
        let link = action_by_identifier(&store, "android_resource_link:Resources");
        let android_jar = sdk
            .join(format!("platforms/android-{expected}/android.jar"))
            .to_string_lossy()
            .into_owned();
        assert!(link
            .argv
            .windows(2)
            .any(|args| args == ["-I", &android_jar]));
        assert!(link
            .argv
            .windows(2)
            .any(|args| args == ["--target-sdk-version", target_sdk]));
    }
}
