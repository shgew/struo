#![cfg(unix)]

#[test]
#[ignore = "requires Gradle 8.14.3, Java 17 and enforced read-only-workspace support"]
fn direct_declaration_sources_and_tool_symlinks_preserve_the_owning_project() {
    let java_home = std::env::var("JAVA_HOME").unwrap();
    let gradle = std::env::var("STRUO_TEST_GRADLE").unwrap();
    let gradle_home = std::path::Path::new(&gradle)
        .parent()
        .unwrap()
        .parent()
        .unwrap();
    let mut failures = Vec::new();
    for (package, sources, from_path) in [
        ("app", "['build.gradle', 'settings.gradle']", false),
        ("app", "['*.gradle']", false),
        ("", "['build.gradle', 'settings.gradle']", true),
    ] {
        let root = tempfile::tempdir().unwrap();
        let project = root.path().join(package);
        std::fs::create_dir_all(&project).unwrap();
        if !package.is_empty() {
            std::fs::write(root.path().join("struo.toml"), "[workspace]\n").unwrap();
            std::fs::write(
                root.path().join("build.gradle"),
                "throw new GradleException('wrong root project')\n",
            )
            .unwrap();
            std::fs::write(
                root.path().join("settings.gradle"),
                "throw new GradleException('wrong root settings')\n",
            )
            .unwrap();
        }
        std::fs::write(
            project.join("build.gradle"),
            "plugins { id 'java-library' }\ndependencies { implementation 'g:owned:2' }\n",
        )
        .unwrap();
        std::fs::write(
            project.join("settings.gradle"),
            "rootProject.name = 'owned'\n",
        )
        .unwrap();
        let homes = if from_path {
            String::new()
        } else {
            format!(
                "java_home = {java_home:?}\ngradle_home = {:?}\n",
                gradle_home.to_str().unwrap()
            )
        };
        std::fs::write(project.join("struo.toml"), format!("[[target]]\nname = 'probe'\nkind = 'gradle_declarations'\nsrcs = {sources}\n[target.attrs]\n{homes}configurations = ['compileClasspath']\n")).unwrap();
        let bin = root.path().join("tools");
        std::fs::create_dir(&bin).unwrap();
        std::os::unix::fs::symlink(format!("{java_home}/bin/java"), bin.join("java")).unwrap();
        std::os::unix::fs::symlink(&gradle, bin.join("gradle")).unwrap();
        let target = if package.is_empty() {
            "probe"
        } else {
            "app/probe"
        };
        let output = std::process::Command::new(env!("CARGO_BIN_EXE_struo"))
            .current_dir(root.path())
            .args(["--format", "json", "build", target])
            .env("STRUO_CACHE_PROVIDER", "local")
            .env("STRUO_CHANGE_TRACKER", "0")
            .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
            .env_remove("JAVA_HOME")
            .env_remove("GRADLE_HOME")
            .output()
            .unwrap();
        if !output.status.success() {
            failures.push(format!(
                "package={package:?} sources={sources} from_path={from_path}: {}\n{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            ));
            continue;
        }
        assert_owned_declarations(root.path(), package);
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

fn assert_owned_declarations(root: &std::path::Path, package: &str) {
    let declarations: serde_json::Value = serde_json::from_slice(
        &std::fs::read(
            root.join(".struo/out")
                .join(package)
                .join("probe/declarations.json"),
        )
        .unwrap(),
    )
    .unwrap();
    assert_eq!(
        declarations["requirements"]["compileClasspath"][0]["module"],
        "owned"
    );
    assert_eq!(
        declarations["requirements"]["compileClasspath"][0]["version"]["requires"],
        "2"
    );
}

#[test]
#[ignore = "requires Gradle 8.14.3, Java 17 and enforced read-only-workspace support"]
fn native_gradle_declarations_use_confined_private_scratch() {
    let root = tempfile::tempdir().unwrap();
    let java_home = std::env::var("JAVA_HOME").unwrap();
    let gradle = std::env::var("STRUO_TEST_GRADLE").unwrap();
    let gradle_home = std::path::Path::new(&gradle)
        .parent()
        .unwrap()
        .parent()
        .unwrap();
    std::fs::write(
        root.path().join("settings.gradle"),
        "rootProject.name = 'confined'\n",
    )
    .unwrap();
    let build = "plugins { id 'java-library' }\ndependencies { implementation 'g:lib:1' }\n";
    std::fs::write(root.path().join("build.gradle"), build).unwrap();
    std::fs::write(
        root.path().join("struo.toml"),
        format!(
            r#"
[[target]]
name = "probe"
kind = "gradle_declarations"
srcs = ["build.gradle", "settings.gradle"]
[target.attrs]
java_home = {java_home:?}
gradle_home = {:?}
project_dir = {:?}
configurations = ["compileClasspath"]
[target.attrs.declaration_files]
"settings.gradle" = "rootProject.name = 'confined'\n"
"build.gradle" = {build:?}
"#,
            gradle_home.to_str().unwrap(),
            root.path().to_str().unwrap()
        ),
    )
    .unwrap();
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_struo"))
        .current_dir(root.path())
        .args(["--format", "json", "build", "probe"])
        .env("STRUO_CACHE_PROVIDER", "local")
        .env("STRUO_CHANGE_TRACKER", "0")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let declarations: serde_json::Value = serde_json::from_slice(
        &std::fs::read(root.path().join(".struo/out/probe/declarations.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(
        declarations["requirements"]["compileClasspath"][0]["module"],
        "lib"
    );
    assert_eq!(
        std::fs::read_to_string(root.path().join("build.gradle")).unwrap(),
        build
    );
    assert!(!root.path().join(".gradle").exists());
    assert_declaration_confinement(&root, build);
}

fn assert_declaration_confinement(root: &tempfile::TempDir, build: &str) {
    for (extra, diagnostic) in [
        ("file('forbidden-source-write').text = 'changed'", None),
        ("def child = ['/bin/sh', '-c', 'printf changed > forbidden-child-write'].execute(); assert child.waitFor() == 0", None),
        ("println configurations.compileClasspath.files", Some("struo_gradle_native_resolution_forbidden")),
    ] {
        let changed_build = format!("{build}\n{extra}\n");
        std::fs::write(root.path().join("build.gradle"), &changed_build).unwrap();
        let manifest_path = root.path().join("struo.toml");
        let manifest = std::fs::read_to_string(&manifest_path).unwrap();
        let start = manifest.find("\"build.gradle\" = ").unwrap();
        std::fs::write(&manifest_path, format!("{}\"build.gradle\" = {changed_build:?}\n", &manifest[..start])).unwrap();
        let output = std::process::Command::new(env!("CARGO_BIN_EXE_struo"))
            .current_dir(root.path())
            .args(["--format", "json", "build", "probe"])
            .env("STRUO_CACHE_PROVIDER", "local")
            .env("STRUO_CHANGE_TRACKER", "0")
            .output()
            .unwrap();
        assert!(!output.status.success(), "unsupported execution succeeded: {extra}");
        if let Some(diagnostic) = diagnostic {
            assert!(String::from_utf8_lossy(&output.stderr).contains(diagnostic), "{}", String::from_utf8_lossy(&output.stderr));
        }
        assert!(!root.path().join("forbidden-source-write").exists());
        assert!(!root.path().join("forbidden-child-write").exists());
        assert!(!root.path().join(".gradle").exists());
    }
}
