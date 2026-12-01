use std::fmt::Write as _;

use serde_json::{json, Value};

use super::gradle_selection::selection_with_inputs;

fn module() -> Value {
    let variants = [
        ("runtime8", "java-runtime", Some(8), "jar", "external", "standard-jvm"),
        ("runtime11", "java-runtime", Some(11), "jar", "external", "standard-jvm"),
        ("runtime21", "java-runtime", Some(21), "jar", "external", "standard-jvm"),
        ("api8", "java-api", Some(8), "jar", "external", "standard-jvm"),
        ("fallback", "java-runtime", None, "jar", "external", "standard-jvm"),
    ].into_iter().map(|(name, usage, jvm, elements, bundling, environment)| {
        let mut attrs = json!({"org.gradle.usage": usage, "org.gradle.category": "library", "org.gradle.libraryelements": elements, "org.gradle.dependency.bundling": bundling, "org.gradle.jvm.environment": environment});
        if let Some(jvm) = jvm {
            attrs["org.gradle.jvm.version"] = json!(jvm);
        }
        json!({"name": name, "attributes": attrs, "files": [{"name": format!("{name}.jar"), "url": format!("{name}.jar")}]})
    }).collect::<Vec<_>>();
    json!({"formatVersion": "1.1", "component": {"group": "g", "module": "lib", "version": "1"}, "variants": variants})
}

fn attributes(usage: &str, jvm: u32) -> Value {
    json!({"org.gradle.usage": usage, "org.gradle.category": "library", "org.gradle.jvm.version": jvm, "org.gradle.libraryelements": "jar", "org.gradle.dependency.bundling": "external", "org.gradle.jvm.environment": "standard-jvm"})
}

fn selected(module: Value, attrs: &Value) -> Result<String, String> {
    let result = selection_with_inputs(
        &[module],
        &json!({"selected": ["g:lib:1"]}),
        &json!({"configuration_attributes": {"selected": attrs}}),
        &[],
    )?;
    Ok(result["targets"]
        .as_array()
        .unwrap()
        .iter()
        .find(|target| target["kind"] == "maven_artifact")
        .unwrap()["attrs"]["file"]
        .as_str()
        .unwrap()
        .to_owned())
}

fn platform_module() -> Value {
    json!({
        "formatVersion": "1.1",
        "component": {"group": "g", "module": "lib", "version": "1"},
        "variants": [
            {"name": "regular", "attributes": {"org.gradle.usage": "java-runtime", "org.gradle.category": "platform"}, "files": [{"name": "regular.jar", "url": "regular.jar"}]},
            {"name": "enforced", "attributes": {"org.gradle.usage": "java-runtime", "org.gradle.category": "enforced-platform"}, "files": [{"name": "enforced.jar", "url": "enforced.jar"}]}
        ]
    })
}

#[test]
fn unrequested_category_prefers_regular_platform_in_either_producer_order() {
    let mut metadata = platform_module();
    for _ in 0..2 {
        assert_eq!(
            selected(
                metadata.clone(),
                &json!({"org.gradle.usage": "java-runtime"})
            )
            .unwrap(),
            "regular.jar"
        );
        metadata["variants"].as_array_mut().unwrap().reverse();
    }
}

#[test]
fn java_variants_choose_highest_compatible_jvm_after_usage_and_preserve_missing_attribute_fallbacks(
) {
    for (usage, jvm, expected) in [
        ("java-runtime", 17, "runtime11.jar"),
        ("java-runtime", 8, "runtime8.jar"),
        ("java-api", 17, "api8.jar"),
        ("java-runtime", 7, "fallback.jar"),
    ] {
        assert_eq!(
            selected(module(), &attributes(usage, jvm)).unwrap(),
            expected
        );
    }
    let mut no_fallback = module();
    no_fallback["variants"]
        .as_array_mut()
        .unwrap()
        .retain(|variant| variant["name"] != "fallback");
    assert!(selected(no_fallback, &attributes("java-runtime", 7))
        .unwrap_err()
        .contains("gradle_variant_ambiguous"));
    let mut classes = attributes("java-runtime", 17);
    classes["org.gradle.libraryelements"] = json!("classes");
    assert_eq!(selected(module(), &classes).unwrap(), "runtime11.jar");
}

#[test]
fn plugin_api_version_matching_is_not_approximated_as_exact_equality() {
    let metadata = json!({
        "formatVersion": "1.1",
        "component": {"group": "g", "module": "lib", "version": "1"},
        "variants": [
            {"name": "api8", "attributes": {"org.gradle.usage": "java-api", "org.gradle.plugin.api-version": "8.0"}, "files": [{"name": "api8.jar", "url": "api8.jar"}]},
            {"name": "fallback", "attributes": {"org.gradle.usage": "java-api"}, "files": [{"name": "fallback.jar", "url": "fallback.jar"}]}
        ]
    });
    for attrs in [
        json!({"org.gradle.usage": "java-api", "org.gradle.plugin.api-version": "8.14.3"}),
        json!({"org.gradle.usage": "java-api"}),
    ] {
        assert!(selected(metadata.clone(), &attrs)
            .unwrap_err()
            .contains("gradle_attribute_unsupported"));
    }
    assert!(selected(
        module(),
        &json!({"org.gradle.usage": "java-api", "org.gradle.plugin.api-version": "8.14.3"})
    )
    .unwrap_err()
    .contains("gradle_attribute_unsupported"));
}

#[test]
#[ignore = "requires Gradle; set STRUO_TEST_GRADLE to its executable"]
fn native_gradle_confirms_java_variant_compatibility_and_disambiguation() {
    let workspace = tempfile::tempdir().unwrap();
    let root = workspace.path();
    let repo = root.join("repo/g/lib/1");
    std::fs::create_dir_all(&repo).unwrap();
    std::fs::write(
        repo.join("lib-1.module"),
        super::gradle_selection::module_source(&module()),
    )
    .unwrap();
    for variant in module()["variants"].as_array().unwrap() {
        std::fs::write(repo.join(variant["files"][0]["name"].as_str().unwrap()), []).unwrap();
    }
    std::fs::write(
        root.join("settings.gradle"),
        "rootProject.name = 'variants'\n",
    )
    .unwrap();
    let mut build = String::from("plugins { id 'java-library' }\nrepositories { maven { url = uri('repo'); metadataSources { gradleMetadata() } } }\n");
    let mut checks = String::new();
    for (index, (usage, jvm, elements, expected)) in [
        ("java-runtime", 17, "jar", "runtime11.jar"),
        ("java-runtime", 8, "jar", "runtime8.jar"),
        ("java-api", 17, "jar", "api8.jar"),
        ("java-runtime", 7, "jar", "fallback.jar"),
        ("java-runtime", 17, "classes", "runtime11.jar"),
    ]
    .into_iter()
    .enumerate()
    {
        let _ = write!(build, "configurations.create('case{index}') {{ attributes {{ attribute(Usage.USAGE_ATTRIBUTE, objects.named(Usage, '{usage}')); attribute(Category.CATEGORY_ATTRIBUTE, objects.named(Category, 'library')); attribute(org.gradle.api.attributes.java.TargetJvmVersion.TARGET_JVM_VERSION_ATTRIBUTE, {jvm}); attribute(LibraryElements.LIBRARY_ELEMENTS_ATTRIBUTE, objects.named(LibraryElements, '{elements}')); attribute(Bundling.BUNDLING_ATTRIBUTE, objects.named(Bundling, 'external')); attribute(org.gradle.api.attributes.java.TargetJvmEnvironment.TARGET_JVM_ENVIRONMENT_ATTRIBUTE, objects.named(org.gradle.api.attributes.java.TargetJvmEnvironment, 'standard-jvm')) }} }}\ndependencies.add('case{index}', 'g:lib:1')\n");
        let _ = writeln!(
            checks,
            "assert configurations.case{index}.files*.name == ['{expected}']"
        );
    }
    for index in 0..2 {
        let name = format!("platform{index}");
        let mut metadata = platform_module();
        metadata["component"]["module"] = json!(name);
        if index == 1 {
            metadata["variants"].as_array_mut().unwrap().reverse();
        }
        let repository = root.join(format!("repo/g/{name}/1"));
        std::fs::create_dir_all(&repository).unwrap();
        std::fs::write(
            repository.join(format!("{name}-1.module")),
            super::gradle_selection::module_source(&metadata),
        )
        .unwrap();
        for file in ["regular.jar", "enforced.jar"] {
            std::fs::write(repository.join(file), []).unwrap();
        }
        let _ = write!(build, "configurations.create('{name}') {{ attributes {{ attribute(Usage.USAGE_ATTRIBUTE, objects.named(Usage, 'java-runtime')) }} }}\ndependencies.add('{name}', 'g:{name}:1')\n");
        let _ = writeln!(
            checks,
            "assert configurations.{name}.files*.name == ['regular.jar']"
        );
    }
    let _ = writeln!(
        build,
        "tasks.register('verify') {{ doLast {{ {checks} }} }}"
    );
    std::fs::write(root.join("build.gradle"), build).unwrap();
    let gradle = std::env::var("STRUO_TEST_GRADLE").unwrap_or_else(|_| "gradle".to_owned());
    let output = std::process::Command::new(gradle)
        .current_dir(root)
        .env("GRADLE_USER_HOME", root.join("home"))
        .args(["--offline", "--no-daemon", "--console=plain", "verify"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}
