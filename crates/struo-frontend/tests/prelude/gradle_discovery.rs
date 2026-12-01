use serde_json::{json, Value};

#[test]
fn gradle_literal_source_globs_preserve_brackets_and_reject_decoys() {
    use struo_frontend::analysis::{with_active_store, AnalysisStore};
    let root = tempfile::tempdir().unwrap();
    for directory in ["example[1]", "example1", "example[", "example]"] {
        let directory = root.path().join("app/src/main/java").join(directory);
        std::fs::create_dir_all(&directory).unwrap();
        std::fs::write(directory.join("Api.java"), "class Api {}").unwrap();
    }
    let paths = json!([
        "src/main/java/example[1]/Api.java",
        "src/main/java/example[/Api.java",
        "src/main/java/example]/Api.java",
        "src/main/java/missing[/Api.java"
    ]);
    let (_, result) = with_active_store(
        AnalysisStore::new(
            root.path().to_owned(),
            "app".into(),
            ".struo/out/app/gradle".into(),
        ),
        || {
            super::gradle_dependencies::eval(&format!(
                "glob([_glob_literal(path) for path in json_decode({})])",
                Value::from(paths.to_string())
            ))
        },
    );
    assert_eq!(
        result.unwrap()["output"],
        json!([
            "app/src/main/java/example[/Api.java",
            "app/src/main/java/example[1]/Api.java",
            "app/src/main/java/example]/Api.java"
        ])
    );
    assert_eq!(
        super::gradle_dependencies::eval("_glob_literal('literal*?')").unwrap()["output"],
        "literal[*][?]"
    );
}

#[test]
fn gradle_native_workspace_promises_only_its_java_compilation() {
    use struo_frontend::analysis::{with_active_store, AnalysisStore};
    let root = tempfile::tempdir().unwrap();
    let context = json!({
        "label": {"package": "app", "name": "gradle", "id": "app/gradle"},
        "attr": {"java_home": "/java", "gradle_home": "/gradle"},
        "files": {"build.gradle": "plugins { id 'java-library' }", "settings.gradle": "", "src/main/java/Main.java": "class Main {}"},
    });
    let (_, result) = with_active_store(
        AnalysisStore::new(
            root.path().to_owned(),
            "app".into(),
            ".struo/out/app/gradle".into(),
        ),
        || {
            super::gradle_dependencies::eval(&format!(
                "_gradle_workspace_resolver(json_decode({}))",
                Value::from(context.to_string())
            ))
        },
    );
    let result = result.unwrap()["output"].clone();
    assert_eq!(result["roots"], json!(["compileJava"]));
    assert_eq!(
        result["targets"][0]["attrs"]["configurations"],
        json!(["compileClasspath"])
    );
    assert_eq!(
        result["deferred"][0]["promises"]["compileJava"],
        "gradle_java_compile"
    );
    assert_eq!(
        result["deferred"][0]["implementation"],
        "gradle_project_continue"
    );

    let sources = root.path().join("app/src/main/java");
    std::fs::create_dir_all(&sources).unwrap();
    std::fs::write(
        sources.join("Uncaptured.java"),
        b"class Uncaptured { String value = \"caf\xe9\"; }",
    )
    .unwrap();
    let (_, omitted) = with_active_store(
        AnalysisStore::new(
            root.path().to_owned(),
            "app".into(),
            ".struo/out/app/gradle".into(),
        ),
        || {
            super::gradle_dependencies::eval(&format!(
                "_gradle_workspace_resolver(json_decode({}))",
                Value::from(context.to_string())
            ))
        },
    );
    let error = omitted.unwrap_err();
    assert!(
        error.contains("gradle_compile_sources_unsupported"),
        "{error}"
    );
    assert!(error.contains("Uncaptured.java"), "{error}");
    std::fs::remove_file(sources.join("Uncaptured.java")).unwrap();
    let package = sources.join("example/build");
    std::fs::create_dir_all(&package).unwrap();
    std::fs::write(
        package.join("Api.java"),
        "package example.build; class Api {}",
    )
    .unwrap();
    let (_, omitted) = with_active_store(
        AnalysisStore::new(
            root.path().to_owned(),
            "app".into(),
            ".struo/out/app/gradle".into(),
        ),
        || {
            super::gradle_dependencies::eval(&format!(
                "_gradle_workspace_resolver(json_decode({}))",
                Value::from(context.to_string())
            ))
        },
    );
    let error = omitted.unwrap_err();
    assert!(
        error.contains("gradle_compile_sources_unsupported"),
        "{error}"
    );
    assert!(error.contains("example/build/Api.java"), "{error}");
}

#[test]
#[ignore = "requires Gradle 8.14.3 and Java 17; set STRUO_TEST_GRADLE"]
fn native_gradle_java_compiler_declarations_preserve_release_and_reject_hooks() {
    let sources = super::gradle_dependencies::eval("_gradle_declaration_sources(project = True)")
        .unwrap()["output"]
        .clone();
    let root = tempfile::tempdir().unwrap();
    let scratch = tempfile::tempdir().unwrap();
    let java = std::env::var("JAVA_HOME").unwrap();
    let gradle = std::env::var("STRUO_TEST_GRADLE").unwrap();
    let distribution = std::path::Path::new(&gradle)
        .parent()
        .unwrap()
        .parent()
        .unwrap();
    let launcher = scratch.path().join("StruoGradleDeclarations.java");
    let init = scratch.path().join("declarations.gradle");
    std::fs::write(&launcher, sources["java"].as_str().unwrap()).unwrap();
    std::fs::write(&init, sources["init"].as_str().unwrap()).unwrap();
    std::fs::write(
        root.path().join("settings.gradle"),
        "rootProject.name = 'java'\n",
    )
    .unwrap();
    std::fs::create_dir_all(root.path().join("src/main/java")).unwrap();
    std::fs::write(
        root.path().join("src/main/java/Main.java"),
        "class Main {}\n",
    )
    .unwrap();
    std::fs::create_dir(root.path().join("present")).unwrap();
    std::fs::write(
        root.path().join("present/Generated.java"),
        "class Generated {}\n",
    )
    .unwrap();
    for (extra, diagnostic) in [
        ("tasks.named('compileJava') { options.release = 11 }", None),
        (
            "tasks.named('compileJava') { doFirst { println 'custom' } }",
            Some("struo_gradle_compile_unsupported"),
        ),
        (
            "tasks.named('compileJava') { options.compilerArgs += ['-parameters'] }",
            Some("struo_gradle_compile_unsupported"),
        ),
        ("tasks.named('compileJava') { classpath = files() }", Some("struo_gradle_compile_unsupported")),
        ("sourceSets.main.compileClasspath = files('local.jar')", Some("struo_gradle_compile_unsupported")),
        ("def generator = tasks.register('generate') { outputs.dir('absent'); doLast { throw new GradleException('must not execute') } }; tasks.named('compileJava') { source(generator) }", Some("struo_gradle_compile_unsupported")),
        ("def generator = tasks.register('generate') { outputs.dir('present'); doLast { throw new GradleException('must not execute') } }; tasks.named('compileJava') { source(generator) }", Some("struo_gradle_compile_unsupported")),
    ] {
        std::fs::write(
            root.path().join("build.gradle"),
            format!("plugins {{ id 'java-library' }}\n{extra}\n"),
        )
        .unwrap();
        let output = std::process::Command::new(format!("{java}/bin/java"))
            .args([
                launcher.as_os_str(),
                distribution.as_os_str(),
                root.path().as_os_str(),
                init.as_os_str(),
            ])
            .env("TMPDIR", scratch.path())
            .env("STRUO_GRADLE_CONFIGURATIONS", "compileClasspath")
            .env("STRUO_GRADLE_PROJECT", "1")
            .output()
            .unwrap();
        if let Some(diagnostic) = diagnostic {
            assert!(!output.status.success(), "{extra}");
            assert!(
                String::from_utf8_lossy(&output.stderr).contains(diagnostic),
                "{extra}: {}",
                String::from_utf8_lossy(&output.stderr)
            );
        } else {
            assert!(
                output.status.success(),
                "{}",
                String::from_utf8_lossy(&output.stderr)
            );
            let declaration: Value = serde_json::from_slice(&output.stdout).unwrap();
            assert_eq!(
                declaration["compilation"]["sources"],
                json!(["src/main/java/Main.java"])
            );
            assert_eq!(
                declaration["compilation"]["compiler_args"],
                json!(["--release", "11", "-encoding", "UTF-8", "-g", "-proc:none"])
            );
        }
    }
}

#[test]
fn gradle_declaration_action_has_a_whole_invocation_deadline() {
    use struo_frontend::analysis::{with_active_store, AnalysisStore};
    let root = tempfile::tempdir().unwrap();
    let context = json!({
        "label": {"package": "", "name": "probe", "id": "probe"},
        "attr": {"java_home": "/java", "gradle_home": "/gradle", "project_dir": root.path(), "declaration_files": {"build.gradle": ""}, "configurations": ["compileClasspath"]},
        "srcs": [],
    });
    let store = AnalysisStore::new(
        root.path().to_owned(),
        String::new(),
        ".struo/out/probe".into(),
    );
    let (store, result) = with_active_store(store, || {
        super::gradle_dependencies::eval(&format!(
            "_gradle_declarations_impl(json_decode({}))",
            Value::from(context.to_string())
        ))
    });
    result.unwrap();
    let action = store.actions.last().unwrap();
    assert_eq!(action.timeout_ms, Some(120_000));
    assert_eq!(action.network.as_deref(), Some("bind-only"));
    assert_eq!(action.sandbox.as_deref(), Some("read-only-workspace"));
    assert!(!action.cacheable);
}

#[test]
#[ignore = "requires Gradle 8.14.3 and Java 17; set STRUO_TEST_GRADLE"]
fn native_declaration_boundary_rejects_unmodeled_resolution() {
    let sources = super::gradle_dependencies::eval("_gradle_declaration_sources()").unwrap()
        ["output"]
        .clone();
    let root = tempfile::tempdir().unwrap();
    let scratch = tempfile::tempdir().unwrap();
    let java = std::env::var("JAVA_HOME").unwrap();
    let gradle = std::env::var("STRUO_TEST_GRADLE").unwrap();
    let distribution = std::path::Path::new(&gradle)
        .parent()
        .unwrap()
        .parent()
        .unwrap();
    let launcher = scratch.path().join("StruoGradleDeclarations.java");
    let init = scratch.path().join("declarations.gradle");
    std::fs::write(&launcher, sources["java"].as_str().unwrap()).unwrap();
    std::fs::write(&init, sources["init"].as_str().unwrap()).unwrap();
    std::fs::write(
        root.path().join("settings.gradle"),
        "rootProject.name = 'boundary'\n",
    )
    .unwrap();
    let repository = root.path().join("repo/g/lib/1");
    std::fs::create_dir_all(&repository).unwrap();
    std::fs::write(repository.join("lib-1.pom"), "<project><modelVersion>4.0.0</modelVersion><groupId>g</groupId><artifactId>lib</artifactId><version>1</version></project>").unwrap();
    std::fs::write(root.path().join("helper.gradle"), "buildscript { repositories { maven { url = uri('repo') } }; def result = dependencies.createArtifactResolutionQuery().forModule('g', 'lib', '1').withArtifacts(org.gradle.maven.MavenModule, org.gradle.maven.MavenPomArtifact).execute(); assert !result.resolvedComponents.empty }").unwrap();
    std::fs::copy(
        root.path().join("helper.gradle"),
        root.path().join("build.gradle.kts"),
    )
    .unwrap();
    let mut failures = Vec::new();
    for (extra, diagnostic) in [
        ("apply from: 'helper.gradle'", "struo_gradle_rule_unsupported"),
        ("apply from: 'build.gradle.kts'", "struo_gradle_rule_unsupported"),
        ("if (!project.hasProperty('reapplied')) { ext.reapplied = true; apply from: 'build.gradle' }", "struo_gradle_rule_unsupported"),
        ("dependencies.artifactTypes.named('jar') { attributes.attributeProvider(Usage.USAGE_ATTRIBUTE, providers.provider { project.configurations.compileClasspath.resolutionStrategy.eachDependency { useVersion '9' }; project.objects.named(Usage, Usage.JAVA_RUNTIME) }) }", "struo_gradle_rule_unsupported"),
        ("dependencies.artifactTypes.named('jar') { attributes.attributeProvider(Usage.USAGE_ATTRIBUTE, providers.provider { project.configurations.compileClasspath.incoming.beforeResolve { }; project.objects.named(Usage, Usage.JAVA_RUNTIME) }) }", "struo_gradle_rule_unsupported"),
        ("def repo = repositories.maven { url = uri('https://invalid.example/repo') }; dependencies.artifactTypes.named('jar') { attributes.attributeProvider(Usage.USAGE_ATTRIBUTE, providers.provider { repo.metadataSources { gradleMetadata() }; project.objects.named(Usage, Usage.JAVA_RUNTIME) }) }", "struo_gradle_rule_unsupported"),
        ("repositories { maven { url = uri('repo') } }; def result = dependencies.createArtifactResolutionQuery().forModule('g', 'lib', '1').withArtifacts(org.gradle.maven.MavenModule, org.gradle.maven.MavenPomArtifact).execute(); assert !result.resolvedComponents.empty", "struo_gradle_native_resolution_forbidden"),
        ("dependencies { modules { module('g:old') { replacedBy('g:new', 'replacement') } } }", "struo_gradle_rule_unsupported"),
        ("repositories { maven { url = uri('http://invalid.example/repo') } }", "struo_gradle_repository_unsupported"),
        ("repositories { mavenLocal { url = uri('repo') } }", "struo_gradle_repository_unsupported"),
        ("gradle.projectsEvaluated { tasks.named('struoDeclarations') { enabled = false } }; println 'STRUO_DECLARATIONS_V1={\"version\":1,\"requirements\":{\"compileClasspath\":[]},\"configuration_attributes\":{},\"repositories\":[]}'", "struo_gradle_rule_unsupported"),
        ("gradle.projectsEvaluated { tasks.named('struoDeclarations') { onlyIf { false } } }", "struo_gradle_rule_unsupported"),
        ("settings:gradle.rootProject { p -> p.repositories.maven { url = p.uri('repo') }; def result = p.dependencies.createArtifactResolutionQuery().forModule('g', 'lib', '1').withArtifacts(org.gradle.maven.MavenModule, org.gradle.maven.MavenPomArtifact).execute(); assert !result.resolvedComponents.empty }", "struo_gradle_native_resolution_forbidden"),
        ("repositories { maven { url = providers.provider { project.dependencies.modules { module('g:old') { replacedBy('g:new', 'late') } }; project.uri('https://invalid.example/repo') } } }", "struo_gradle_rule_unsupported"),
        ("def flavor = Attribute.of('example.flavor', String); dependencies.artifactTypes.maybeCreate('jar').attributes.attribute(flavor, 'raw'); configurations.compileClasspath.attributes.attribute(flavor, 'processed')", "struo_gradle_rule_unsupported"),
        ("dependencies.defaultArtifactAttributes.attribute(Attribute.of('example.flavor', String), 'raw')", "struo_gradle_rule_unsupported"),
        ("abstract class Noop implements org.gradle.api.artifacts.transform.TransformAction<org.gradle.api.artifacts.transform.TransformParameters.None> { @org.gradle.api.artifacts.transform.InputArtifact abstract Provider<FileSystemLocation> getInputArtifact(); void transform(org.gradle.api.artifacts.transform.TransformOutputs outputs) {} }; dependencies.registerTransform(Noop) { from.attribute(org.gradle.api.artifacts.type.ArtifactTypeDefinition.ARTIFACT_TYPE_ATTRIBUTE, 'jar'); to.attribute(org.gradle.api.artifacts.type.ArtifactTypeDefinition.ARTIFACT_TYPE_ATTRIBUTE, 'processed') }", "struo_gradle_rule_unsupported"),
    ] {
        let (settings, build_extra) = match extra.strip_prefix("settings:") {
            Some(settings) => (settings, ""),
            None => ("", extra),
        };
        std::fs::write(root.path().join("settings.gradle"), format!("rootProject.name = 'boundary'\n{settings}\n")).unwrap();
        std::fs::write(root.path().join("build.gradle"), format!("plugins {{ id 'java-library' }}\ndependencies {{ implementation 'g:lib:1' }}\n{build_extra}\n")).unwrap();
        let output = std::process::Command::new(format!("{java}/bin/java"))
            .args([launcher.as_os_str(), distribution.as_os_str(), root.path().as_os_str(), init.as_os_str()])
            .env("TMPDIR", scratch.path()).env("STRUO_GRADLE_CONFIGURATIONS", "compileClasspath")
            .output().unwrap();
        if output.status.success() || !String::from_utf8_lossy(&output.stderr).contains(diagnostic) {
            failures.push(format!("{extra}: status={} stdout={} stderr={}", output.status, String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr)));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
#[ignore = "requires Gradle 8.14.3 and Java 17; set STRUO_TEST_GRADLE"]
fn native_declarations_do_not_resolve_and_reject_selection_rules() {
    let sources = super::gradle_dependencies::eval("_gradle_declaration_sources()").unwrap()
        ["output"]
        .clone();
    let root = tempfile::tempdir().unwrap();
    let scratch = tempfile::tempdir().unwrap();
    let java = std::env::var("JAVA_HOME").unwrap();
    let gradle = std::env::var("STRUO_TEST_GRADLE").unwrap();
    let distribution = std::path::Path::new(&gradle)
        .parent()
        .unwrap()
        .parent()
        .unwrap();
    let launcher = scratch.path().join("StruoGradleDeclarations.java");
    let init = scratch.path().join("declarations.gradle");
    std::fs::write(&launcher, sources["java"].as_str().unwrap()).unwrap();
    std::fs::write(&init, sources["init"].as_str().unwrap()).unwrap();
    std::fs::write(
        root.path().join("settings.gradle"),
        "rootProject.name = 'declarations'\n",
    )
    .unwrap();
    std::fs::create_dir(root.path().join("gradle")).unwrap();
    std::fs::write(root.path().join("gradle/libs.versions.toml"), "[versions]\nrelease = '1.2'\n[libraries]\nlib = { module = 'g:lib', version.ref = 'release' }\n").unwrap();
    let build = "plugins { id 'java-library' }\nrepositories { maven { url = uri('https://invalid.example/repo') } }\ndependencies { implementation libs.lib; implementation('g:other:3') { exclude group: 'excluded', module: 'child' } }\n";
    let invoke_configuration = |configurations: &str| {
        std::process::Command::new(format!("{java}/bin/java"))
            .args([
                launcher.as_os_str(),
                distribution.as_os_str(),
                root.path().as_os_str(),
                init.as_os_str(),
            ])
            .env("TMPDIR", scratch.path())
            .env("STRUO_GRADLE_CONFIGURATIONS", configurations)
            .output()
            .unwrap()
    };
    let invoke = || invoke_configuration("compileClasspath,runtimeClasspath");
    std::fs::write(root.path().join("build.gradle"), build).unwrap();
    std::fs::write(
        root.path().join("gradle.lockfile"),
        "g:lib:2=compileClasspath\n",
    )
    .unwrap();
    let output = invoke();
    assert!(
        output.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let declarations: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(
        declarations["requirements"]["compileClasspath"][0],
        json!({"group":"g", "module":"lib", "version":{"requires":"1.2"}})
    );
    assert_eq!(
        declarations["requirements"]["compileClasspath"][1]["excludes"],
        json!([{"group":"excluded", "module":"child"}])
    );
    assert_eq!(
        declarations["repositories"][0]["metadata_sources"],
        json!(["mavenPom"])
    );
    assert_eq!(
        declarations["configuration_attributes"]["compileClasspath"]["org.gradle.usage"],
        "java-api"
    );
    assert!(!root.path().join(".gradle").exists());
    check_declaration_locking_policies(&root, build, &invoke, &declarations);
    check_declaration_constraints(&root, build, &invoke, &invoke_configuration);
    check_deferred_locking_policies(&root, build, &invoke);
    check_unsupported_declarations(&root, build, &invoke);
    check_settings_and_deferred_declarations(&root, build, &invoke, &invoke_configuration);
}

fn check_declaration_locking_policies(
    root: &tempfile::TempDir,
    build: &str,
    invoke: &dyn Fn() -> std::process::Output,
    declarations: &Value,
) {
    for policy in [
        "configurations.compileClasspath.resolutionStrategy.activateDependencyLocking()",
        "dependencyLocking { lockAllConfigurations() }",
        "dependencyLocking { lockAllConfigurations(); lockMode = LockMode.STRICT }",
    ] {
        std::fs::write(
            root.path().join("build.gradle"),
            format!("{build}\n{policy}\n"),
        )
        .unwrap();
        let output = invoke();
        assert!(
            output.status.success(),
            "{policy}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let locked: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(locked["requirements"], declarations["requirements"]);
        assert_eq!(
            locked["configuration_attributes"],
            declarations["configuration_attributes"]
        );
        assert!(locked["dependency_locking"]["compileClasspath"].is_string());
        assert_eq!(
            std::fs::read_to_string(root.path().join("gradle.lockfile")).unwrap(),
            "g:lib:2=compileClasspath\n"
        );
    }
}

fn check_declaration_constraints(
    root: &tempfile::TempDir,
    build: &str,
    invoke: &dyn Fn() -> std::process::Output,
    invoke_configuration: &dyn Fn(&str) -> std::process::Output,
) {
    std::fs::write(root.path().join("build.gradle"), format!("{build}\ndependencyLocking {{ lockAllConfigurations(); lockMode = LockMode.STRICT }}\ndependencies {{ constraints {{ implementation('g:lib:2') {{ version {{ prefer '3'; reject '1' }} }} }} }}\nconfigurations.implementation.dependencyConstraints.addLater(providers.provider {{ project.dependencies.constraints.create('g:unused:99') }})\n")).unwrap();
    let output = invoke();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let constrained: Value = serde_json::from_slice(&output.stdout).unwrap();
    for configuration in ["compileClasspath", "runtimeClasspath"] {
        assert!(constrained["requirements"][configuration].as_array().unwrap().contains(&json!({
            "group": "g", "module": "lib", "version": {"requires": "2", "prefers": "3", "rejects": ["1"]}, "constraint": true
        })), "{constrained}");
        assert!(constrained["requirements"][configuration].as_array().unwrap().contains(&json!({
            "group": "g", "module": "unused", "version": {"requires": "99"}, "constraint": true
        })), "{constrained}");
    }
    for (initial, mutation) in [
        (
            "configurations.compileClasspath.resolutionStrategy.activateDependencyLocking()",
            "deactivateDependencyLocking",
        ),
        ("", "activateDependencyLocking"),
    ] {
        std::fs::write(root.path().join("build.gradle"), format!("{build}\n{initial}\nconfigurations.implementation.dependencyConstraints.addLater(providers.provider {{ configurations.compileClasspath.resolutionStrategy.{mutation}(); project.dependencies.constraints.create('g:lib:0') }})\n")).unwrap();
        let output = invoke_configuration("compileClasspath");
        assert!(
            !output.status.success(),
            "constraint changed locking activation: {mutation}"
        );
        assert!(
            String::from_utf8_lossy(&output.stderr)
                .contains("struo_gradle_lock_policy_unsupported"),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    for mutation in [
        "configurations.implementation.dependencies.first().version { require '9' }",
        "configurations.implementation.dependencies.first().exclude(group: 'late', module: 'excluded')",
    ] {
        std::fs::write(root.path().join("build.gradle"), format!("{build}\nconfigurations.implementation.dependencyConstraints.addLater(providers.provider {{ {mutation}; project.dependencies.constraints.create('g:unused:99') }})\n")).unwrap();
        let output = invoke_configuration("compileClasspath");
        assert!(!output.status.success(), "constraint changed dependency declarations: {mutation}");
        assert!(String::from_utf8_lossy(&output.stderr).contains("struo_gradle_rule_unsupported"), "{}", String::from_utf8_lossy(&output.stderr));
    }
}

fn check_deferred_locking_policies(
    root: &tempfile::TempDir,
    build: &str,
    invoke: &dyn Fn() -> std::process::Output,
) {
    for policy in [
        "lockFile = providers.provider { layout.projectDirectory.file(seenAttributes ? 'custom.lockfile' : 'gradle.lockfile') }",
        "lockMode = providers.provider { seenAttributes ? LockMode.LENIENT : LockMode.DEFAULT }",
        "ignoredDependencies = providers.provider { seenAttributes ? ['g:lib'] : [] }",
        "lockFile.set([getAsFile: { file(seenAttributes ? 'custom.lockfile' : 'gradle.lockfile') }] as org.gradle.api.file.RegularFile)",
        "lockFile.set([getAsFile: { file(seenAttributes ? 'custom.lockfile' : 'gradle.lockfile') }] as org.gradle.api.file.RegularFile); lockFile.finalizeValue()",
    ] {
        let lazy_attributes = "def seenAttributes = false; configurations.compileClasspath.attributes.attributeProvider(Usage.USAGE_ATTRIBUTE, providers.provider { seenAttributes = true; objects.named(Usage, Usage.JAVA_API) })";
        std::fs::write(root.path().join("build.gradle"), format!("{build}\n{lazy_attributes}\ndependencyLocking {{ lockAllConfigurations(); {policy} }}\n")).unwrap();
        let output = invoke();
        assert!(!output.status.success(), "order-sensitive policy succeeded: {policy}");
        assert!(String::from_utf8_lossy(&output.stderr).contains("struo_gradle_lock_policy_unsupported"), "{}", String::from_utf8_lossy(&output.stderr));
    }
    for setter in [
        "project.dependencyLocking.lockFile.set(project.layout.projectDirectory.file('custom.lockfile'))",
        "project.dependencyLocking.lockMode.set(LockMode.LENIENT)",
    ] {
        std::fs::write(root.path().join("build.gradle"), format!("{build}\ndependencyLocking {{ lockAllConfigurations() }}\nconfigurations.compileClasspath.attributes.attributeProvider(Usage.USAGE_ATTRIBUTE, providers.provider {{ try {{ {setter} }} catch (IllegalStateException ignored) {{ }}; objects.named(Usage, Usage.JAVA_API) }})\n")).unwrap();
        let output = invoke();
        assert!(!output.status.success(), "caught policy mutation succeeded: {setter}");
        assert!(String::from_utf8_lossy(&output.stderr).contains("struo_gradle_lock_policy_unsupported"), "{}", String::from_utf8_lossy(&output.stderr));
    }
    for extra in [
        "configurations.implementation.attributes.attributeProvider(Usage.USAGE_ATTRIBUTE, providers.provider { project.dependencyLocking.lockFile.set(project.layout.projectDirectory.file('custom.lockfile')); objects.named(Usage, Usage.JAVA_API) })",
        "configurations.implementation.dependencies.first().attributes { attributeProvider(Usage.USAGE_ATTRIBUTE, providers.provider { try { project.dependencyLocking.lockFile.set(project.layout.projectDirectory.file('custom.lockfile')) } catch (IllegalStateException ignored) { }; objects.named(Usage, Usage.JAVA_API) }) }",
        "configurations.compileClasspath.outgoing.attributes.attributeProvider(Usage.USAGE_ATTRIBUTE, providers.provider { project.dependencyLocking.lockFile.set(project.layout.projectDirectory.file('custom.lockfile')); objects.named(Usage, Usage.JAVA_API) })",
        "configurations.implementation.outgoing.variants.create('lazy') { attributes.attributeProvider(Usage.USAGE_ATTRIBUTE, providers.provider { project.dependencyLocking.lockFile.set(project.layout.projectDirectory.file('custom.lockfile')); objects.named(Usage, Usage.JAVA_API) }) }",
        "configurations.compileClasspath.outgoing.capability(providers.provider { project.dependencyLocking.lockFile.set(project.layout.projectDirectory.file('custom.lockfile')); 'example:feature:1' })",
        "configurations.implementation.outgoing.capability(providers.provider { project.dependencyLocking.lockFile.set(project.layout.projectDirectory.file('custom.lockfile')); 'example:feature:1' })",
        "repositories.maven { url = providers.provider { try { project.dependencyLocking.lockFile.set(project.layout.projectDirectory.file('custom.lockfile')) } catch (IllegalStateException ignored) { }; project.uri('https://invalid.example/repo') } }",
        "def apiContext = false; configurations.compileClasspath.attributes.attributeProvider(Usage.USAGE_ATTRIBUTE, providers.provider { apiContext = true; objects.named(Usage, Usage.JAVA_API) }); configurations.runtimeClasspath.attributes.attributeProvider(Usage.USAGE_ATTRIBUTE, providers.provider { apiContext = false; objects.named(Usage, Usage.JAVA_RUNTIME) }); repositories.maven { url = providers.provider { if (apiContext) { try { project.dependencyLocking.lockMode.set(LockMode.LENIENT) } catch (IllegalStateException ignored) { } }; project.uri('https://invalid.example/repo') } }",
        "configurations.compileClasspath.attributes.attributeProvider(Usage.USAGE_ATTRIBUTE, providers.provider { try { project.dependencyLocking.lockMode.set(LockMode.LENIENT) } catch (IllegalStateException ignored) { }; objects.named(Usage, Usage.JAVA_API) }); configurations.runtimeClasspath.attributes.attributeProvider(Usage.USAGE_ATTRIBUTE, providers.provider { try { project.dependencyLocking.lockMode.unset() } catch (IllegalStateException ignored) { }; objects.named(Usage, Usage.JAVA_RUNTIME) })",
    ] {
        std::fs::write(root.path().join("build.gradle"), format!("{build}\ndependencyLocking {{ lockAllConfigurations() }}\n{extra}\n")).unwrap();
        let output = invoke();
        assert!(!output.status.success(), "inherited policy mutation succeeded: {extra}");
        assert!(String::from_utf8_lossy(&output.stderr).contains("struo_gradle_lock_policy_unsupported"), "{}", String::from_utf8_lossy(&output.stderr));
    }
}

fn check_unsupported_declarations(
    root: &tempfile::TempDir,
    build: &str,
    invoke: &dyn Fn() -> std::process::Output,
) {
    for (extra, expected) in [
        ("println configurations.compileClasspath.files", "struo_gradle_native_resolution_forbidden"),
        ("configurations.compileClasspath.resolutionStrategy.eachDependency { useVersion '9' }", "struo_gradle_rule_unsupported"),
        ("dependencies.components.all { }", "struo_gradle_rule_unsupported"),
        ("repositories.maven { url = uri('https://invalid.example/filtered'); content { includeGroup 'g' } }", "struo_gradle_repository_unsupported"),
        ("println configurations.detachedConfiguration(dependencies.create('g:probe:1')).incoming.resolutionResult.allDependencies", "struo_gradle_native_resolution_forbidden"),
        ("gradle.projectsEvaluated { configurations.compileClasspath.resolutionStrategy.eachDependency { useVersion '9' } }", "struo_gradle_rule_unsupported"),
        ("configurations.implementation.exclude group: 'g', module: 'child'", "struo_gradle_rule_unsupported"),
        ("configurations.compileClasspath.transitive = false", "struo_gradle_rule_unsupported"),
        ("dependencies { constraints { implementation('g:lib:2') { attributes { attribute(Usage.USAGE_ATTRIBUTE, objects.named(Usage, Usage.JAVA_API)) } } } }", "struo_gradle_dependency_unsupported"),
        ("dependencies { constraints { implementation('g:lib:2') { force = true } } }", "struo_gradle_dependency_unsupported"),
        ("configurations.compileClasspath.resolutionStrategy.failOnDynamicVersions()", "struo_gradle_rule_unsupported"),
        ("dependencies.attributesSchema.setAttributeDisambiguationPrecedence([Usage.USAGE_ATTRIBUTE])", "struo_gradle_rule_unsupported"),
        ("configurations.implementation.withDependencies { project.dependencies.attributesSchema.setAttributeDisambiguationPrecedence([Usage.USAGE_ATTRIBUTE]) }", "struo_gradle_rule_unsupported"),
        ("configurations.implementation.withDependencies { project.repositories.maven { url = uri('https://invalid.example/late'); content { includeGroup 'g' } } }", "struo_gradle_repository_unsupported"),
        ("apply plugin: 'maven-publish'", "struo_gradle_plugin_unsupported"),
        ("dependencyLocking { lockAllConfigurations(); lockMode = LockMode.LENIENT }", "struo_gradle_lock_policy_unsupported"),
        ("dependencyLocking { lockAllConfigurations(); ignoredDependencies.add('g:lib') }", "struo_gradle_lock_policy_unsupported"),
        ("dependencyLocking { lockAllConfigurations(); lockFile = file('custom.lockfile') }", "struo_gradle_lock_policy_unsupported"),
        ("configurations.compileClasspath.shouldResolveConsistentlyWith(configurations.runtimeClasspath)", "struo_gradle_rule_unsupported"),
        ("configurations.compileClasspath.incoming.beforeResolve { project.dependencies.add('implementation', 'g:lib:2') }", "struo_gradle_rule_unsupported"),
        ("gradle.addListener([beforeResolve: { incoming -> if (incoming.name == 'compileClasspath') project.dependencies.add('implementation', 'g:lib:2') }, afterResolve: { incoming -> }] as org.gradle.api.artifacts.DependencyResolutionListener)", "struo_gradle_rule_unsupported"),
        ("configurations.implementation.withDependencies { gradle.addListener([beforeResolve: { incoming -> project.dependencies.add('implementation', 'g:lib:2') }, afterResolve: { incoming -> }] as org.gradle.api.artifacts.DependencyResolutionListener) }", "struo_gradle_rule_unsupported"),
        ("configurations.runtimeClasspath.attributes.attributeProvider(org.gradle.api.attributes.java.TargetJvmVersion.TARGET_JVM_VERSION_ATTRIBUTE, providers.provider { configurations.compileClasspath.attributes.attribute(org.gradle.api.attributes.java.TargetJvmVersion.TARGET_JVM_VERSION_ATTRIBUTE, 8); 17 })", "struo_gradle_rule_unsupported"),
        ("configurations.compileClasspath.attributes.attribute(org.gradle.api.artifacts.type.ArtifactTypeDefinition.ARTIFACT_TYPE_ATTRIBUTE, 'directory')", "struo_gradle_attribute_unsupported"),
        ("configurations.compileClasspath.attributes.attribute(org.gradle.api.attributes.plugin.GradlePluginApiVersion.GRADLE_PLUGIN_API_VERSION_ATTRIBUTE, objects.named(org.gradle.api.attributes.plugin.GradlePluginApiVersion, '8.14.3'))", "struo_gradle_attribute_unsupported"),
        ("dependencies { implementation('g:plugin:1') { attributes { attribute(org.gradle.api.attributes.plugin.GradlePluginApiVersion.GRADLE_PLUGIN_API_VERSION_ATTRIBUTE, objects.named(org.gradle.api.attributes.plugin.GradlePluginApiVersion, '8.14.3')) } } }", "struo_gradle_attribute_unsupported"),
        ("tasks.register('unexpected') { doLast { file('unexpected-task-ran').text = 'ran' } }; gradle.projectsEvaluated { tasks.named('struoDeclarations') { dependsOn 'unexpected' } }", "struo_gradle_rule_unsupported"),
    ] {
        std::fs::write(root.path().join("build.gradle"), format!("{build}\n{extra}\n")).unwrap();
        let output = invoke();
        assert!(!output.status.success(), "unsupported declaration succeeded: {extra}");
        assert!(String::from_utf8_lossy(&output.stderr).contains(expected), "{}", String::from_utf8_lossy(&output.stderr));
        assert!(!root.path().join("unexpected-task-ran").exists());
    }
}

fn check_settings_and_deferred_declarations(
    root: &tempfile::TempDir,
    build: &str,
    invoke: &dyn Fn() -> std::process::Output,
    invoke_configuration: &dyn Fn(&str) -> std::process::Output,
) {
    std::fs::write(root.path().join("build.gradle"), build).unwrap();
    std::fs::write(root.path().join("settings.gradle"), "rootProject.name = 'declarations'\ndependencyResolutionManagement { repositoriesMode = RepositoriesMode.PREFER_SETTINGS }\n").unwrap();
    let output = invoke();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("struo_gradle_repository_unsupported"));
    std::fs::write(
        root.path().join("settings.gradle"),
        "rootProject.name = 'declarations'\n",
    )
    .unwrap();
    std::fs::write(
        root.path().join("build.gradle"),
        format!("{build}\nconfigurations.add(configurations.compileClasspath.copyRecursive())\n"),
    )
    .unwrap();
    let output = invoke_configuration("compileClasspathCopy");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let copied_declarations: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(
        copied_declarations["requirements"]["compileClasspathCopy"][0]["module"],
        "lib"
    );
    let copied = "configurations.compileClasspath.incoming.beforeResolve { incoming -> project.configurations.getByName(incoming.name).dependencies.add(project.dependencies.create('g:lib:2')) }; configurations.add(configurations.compileClasspath.copyRecursive())";
    std::fs::write(
        root.path().join("build.gradle"),
        format!("{build}\n{copied}\n"),
    )
    .unwrap();
    let output = invoke_configuration("compileClasspathCopy");
    assert!(!output.status.success());
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("resolution callback"),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    std::fs::write(root.path().join("build.gradle"), build).unwrap();
    for extra in [
        "gradle.rootProject { p -> p.apply plugin: 'java-library'; p.configurations.compileClasspath.incoming.beforeResolve { p.dependencies.add('implementation', 'g:lib:2') } }",
        "class Accept implements org.gradle.api.attributes.AttributeCompatibilityRule<String> { void execute(org.gradle.api.attributes.CompatibilityCheckDetails<String> details) { details.compatible() } }; gradle.rootProject { p -> p.dependencies.attributesSchema.attribute(org.gradle.api.attributes.Attribute.of('com.example.flavor', String)) { compatibilityRules.add(Accept) } }",
        "gradle.rootProject { p -> p.dependencies.components.all { } }",
        "gradle.settingsEvaluated { s -> s.dependencyResolutionManagement.repositories.maven { url = uri('https://invalid.example/settings') } }",
    ] {
        std::fs::write(root.path().join("settings.gradle"), format!("rootProject.name = 'declarations'\n{extra}\n")).unwrap();
        let output = invoke();
        assert!(!output.status.success(), "unsupported settings succeeded: {extra}");
        assert!(String::from_utf8_lossy(&output.stderr).contains("struo_gradle_rule_unsupported"), "{}", String::from_utf8_lossy(&output.stderr));
    }
    std::fs::write(
        root.path().join("settings.gradle"),
        "rootProject.name = 'declarations'\n",
    )
    .unwrap();
    for extra in [
        "gradle.projectsEvaluated { dependencies { implementation 'g:late:4' } }",
        "configurations.implementation.withDependencies { add(project.dependencies.create('g:late:4')) }",
        "configurations { extra }; configurations.extra.defaultDependencies { add(project.dependencies.create('g:late:4')) }; configurations.implementation.extendsFrom(configurations.extra)",
    ] {
        std::fs::write(root.path().join("build.gradle"), format!("{build}\n{extra}\n")).unwrap();
        let output = invoke();
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
        let declarations: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert!(declarations["requirements"]["compileClasspath"].as_array().unwrap().iter().any(|dep| dep["module"] == "late"), "{declarations}");
    }
    let imperative = build.replace("plugins { id 'java-library' }", "def preexistingJava = plugins.hasPlugin('java-library'); apply plugin: 'java-library'; if (!preexistingJava) dependencies { implementation 'g:native:5' }");
    std::fs::write(root.path().join("build.gradle"), imperative).unwrap();
    let output = invoke();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let declarations: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert!(
        declarations["requirements"]["compileClasspath"]
            .as_array()
            .unwrap()
            .iter()
            .any(|dep| dep["module"] == "native"),
        "{declarations}"
    );
}
