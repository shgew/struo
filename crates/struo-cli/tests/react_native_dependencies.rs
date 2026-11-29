#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::process::Command;

#[test]
#[allow(clippy::too_many_lines)]
fn discovers_bob_expo_and_jest_and_ignores_unrelated_test_changes() {
    let workspace = tempfile::tempdir().unwrap();
    let root = workspace.path();
    for (path, contents) in [
        (
            "package.json",
            r#"{"name":"library","main":"lib/index.js","packageManager":"yarn@4.9.1","workspaces":["example","docs"],"scripts":{"prepack":"bob build","test":"jest"},"jest":{"setupFiles":["<rootDir>/jest/setup.js"]},"react-native-builder-bob":{"source":"src","output":"lib"}}"#,
        ),
        (
            "example/package.json",
            r#"{"name":"example","dependencies":{"expo":"58.0.0","library":"workspace:*"}}"#,
        ),
        (
            "example/app.json",
            r#"{"expo":{"name":"Example","slug":"example"}}"#,
        ),
        ("example/utils/example.js", "\n"),
        ("example/components/Button.js", "module.exports = 7\n"),
        ("example/.env.local", "EXPO_TOKEN=sentinel\n"),
        ("example/.npmrc", "_authToken=sentinel\n"),
        (
            ".yarnrc.yml",
            "yarnPath: '.yarn/releases/yarn.cjs' # pinned launcher\n",
        ),
        (
            ".yarn/releases/yarn.cjs",
            r"#!/usr/bin/env node
const fs = require('node:fs');
const path = require('node:path');
const [command, arg] = process.argv.slice(2);
if (command === '--version') console.log('4.9.1');
else if (command === 'install') {
  fs.mkdirSync('node_modules');
  fs.symlinkSync('..', 'node_modules/library', 'dir');
}
else if (arg === 'prepack') {
  fs.mkdirSync('lib');
  fs.copyFileSync('src/library.js', 'lib/index.js');
} else {
  if (['.env.local', '.npmrc', 'linked/.env.local'].some(p => fs.existsSync(p))) throw new Error('staged local credentials');
  if (!process.argv.includes('--no-bytecode')) throw new Error('Expo export must disable nondeterministic bytecode');
  const { createRequire } = require('node:module');
  const load = createRequire(path.resolve('package.json'));
  fs.mkdirSync('dist');
  fs.writeFileSync('dist/result', String(load('library') + load('./components/Button.js')));
}
",
        ),
        (
            "docs/package.json",
            r#"{"name":"docs","scripts":{"build":"node build.js"}}"#,
        ),
        (
            "fixtures/standalone/package.json",
            r#"{"name":"unowned-app","dependencies":{"expo":"58.0.0"}}"#,
        ),
        (
            "fixtures/standalone/app.json",
            r#"{"expo":{"name":"Not a workspace","slug":"standalone"}}"#,
        ),
        ("src/library.js", "module.exports = 35\n"),
        ("src/lib/math.ts", "\n"),
        ("lib/cached.test.js", "\n"),
        ("src/__tests__/library.test.js", "\n"),
        ("tests/regression.test.js", "\n"),
        ("features/login/__tests__/login.js", "\n"),
        ("features/login/__tests__/__snapshots__/login.js.snap", "\n"),
        ("jest/setup.js", "\n"),
        (
            "yarn.lock",
            "\"react-native-builder-bob@npm:0.40.0\":\n  version: 0.40.0\n",
        ),
    ] {
        let path = root.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, contents).unwrap();
    }
    std::fs::set_permissions(
        root.join(".yarn/releases/yarn.cjs"),
        std::fs::Permissions::from_mode(0o755),
    )
    .unwrap();
    std::fs::File::create(root.join("fixtures/standalone/app.config.js"))
        .unwrap()
        .set_len(17 * 1024 * 1024)
        .unwrap();
    std::fs::write(root.join("fixtures/.env.local"), "EXPO_TOKEN=sentinel\n").unwrap();
    std::os::unix::fs::symlink("../fixtures", root.join("example/linked")).unwrap();
    let query = |args: &[&str]| {
        let output = Command::new(env!("CARGO_BIN_EXE_struo"))
            .arg("-C")
            .arg(root)
            .args(["--format", "json", "query"])
            .args(args)
            .env("STRUO_CHANGE_TRACKER", "0")
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        serde_json::from_slice::<serde_json::Value>(&output.stdout).unwrap()
    };
    let graph = query(&["targets"]);
    let targets = graph.as_array().unwrap();
    for id in [
        "react-native",
        "react-native-dependencies",
        "library",
        "expo-example",
        "jest",
    ] {
        assert!(targets.iter().any(|target| target["id"] == id), "{graph}");
    }
    assert_eq!(targets.len(), 5, "{graph}");
    assert!(
        targets
            .iter()
            .any(|target| target["id"] == "react-native-dependencies"
                && target["kind"] == "javascript_dependencies"),
        "{graph}"
    );
    for path in [
        "src/library.js",
        "src/lib/math.ts",
        "src/__tests__/library.test.js",
        "tests/regression.test.js",
        "features/login/__tests__/login.js",
        "features/login/__tests__/__snapshots__/login.js.snap",
        "jest/setup.js",
        "yarn.lock",
    ] {
        let tests = query(&["affected-tests", "--changed-path", path]);
        assert_eq!(tests.as_array().unwrap().len(), 1, "{path}: {tests}");
        assert_eq!(tests[0]["id"], "jest");
    }
    for path in [
        "README.md",
        "lib/cached.test.js",
        "docs/package.json",
        "example/utils/example.js",
        "fixtures/standalone/app.json",
    ] {
        assert_eq!(
            query(&["affected-tests", "--changed-path", path]),
            serde_json::json!([]),
            "{path}"
        );
    }

    let home = tempfile::tempdir().unwrap();
    let build = Command::new(env!("CARGO_BIN_EXE_struo"))
        .arg("-C")
        .arg(root)
        .args(["build", "expo-example"])
        .env("HOME", home.path())
        .env("XDG_CACHE_HOME", home.path().join("cache"))
        .env("STRUO_CACHE_PROVIDER", "local")
        .env("STRUO_CHANGE_TRACKER", "0")
        .output()
        .unwrap();
    assert!(
        build.status.success(),
        "{}",
        String::from_utf8_lossy(&build.stderr)
    );
    assert_eq!(
        std::fs::read_to_string(root.join(".struo/out/expo-example/project/example/dist/result"))
            .unwrap(),
        "42"
    );

    let dummy_token = "fake-token-that-must-not-be-exported";
    for (path, setting) in [(".npmrc", "_authToken="), (".yarnrc.yml", "npmAuthToken: ")] {
        std::fs::write(root.join(path), format!("{setting}{dummy_token}\n")).unwrap();
    }
    query(&["graph-repro"]);
    for config in [".npmrc", ".yarnrc.yml"] {
        let exported =
            std::fs::read_to_string(root.join(".struo/graph-repro/workspace").join(config))
                .unwrap_or_default();
        assert!(
            !exported.contains(dummy_token),
            "exported a registry credential from {config}"
        );
    }

    std::fs::remove_file(root.join("yarn.lock")).unwrap();
    std::fs::write(root.join("pnpm-lock.yaml"), "lockfileVersion: '9.0'\n").unwrap();
    std::fs::remove_file(root.join("fixtures/standalone/app.config.js")).unwrap();
    std::fs::write(
        root.join("pnpm-workspace.yaml"),
        "packages: ['example', 'fixtures/*', '!fixtures/standalone']\n",
    )
    .unwrap();
    std::fs::write(root.join("package.json"), r#"{"name":"library","packageManager":"pnpm@10.0.0","scripts":{"prepack":"bob build"},"react-native-builder-bob":{"source":"src","output":"lib"}}"#).unwrap();
    let pnpm_graph = query(&["targets"]);
    assert!(
        pnpm_graph
            .as_array()
            .unwrap()
            .iter()
            .any(|target| target["id"] == "expo-example"),
        "{pnpm_graph}"
    );
    assert_eq!(pnpm_graph.as_array().unwrap().len(), 4, "{pnpm_graph}");
}

#[test]
fn discovered_nested_yarn_install_only_stages_its_validated_config() {
    let workspace = tempfile::tempdir().unwrap();
    let root = workspace.path();
    let valid =
        "# Set npmAuthToken only in your user config.\n# npmAuthToken: \"\"\nyarnPath: yarn.cjs\n";
    for (path, contents) in [
        (".yarnrc.yml", "npmAuthToken: root-config-sentinel\n"),
        (
            "packages/ui/package.json",
            r#"{"name":"ui","packageManager":"yarn@4.9.1","scripts":{"prepack":"bob build"},"react-native-builder-bob":{"source":"src","output":"lib"}}"#,
        ),
        ("packages/ui/.yarnrc.yml", valid),
        ("packages/ui/yarn.lock", "__metadata:\n  version: 8\n"),
        (
            "packages/ui/yarn.cjs",
            r"#!/usr/bin/env node
const fs = require('node:fs');
if (process.argv[2] === '--version') {
  if (fs.existsSync('rewrite-config')) fs.writeFileSync('.yarnrc.yml', 'npmAuthToken: rewritten-config-sentinel\n');
  console.log('4.9.1');
} else fs.mkdirSync('node_modules');
",
        ),
    ] {
        let path = root.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, contents).unwrap();
    }
    std::fs::set_permissions(
        root.join("packages/ui/yarn.cjs"),
        std::fs::Permissions::from_mode(0o755),
    )
    .unwrap();
    let home = tempfile::tempdir().unwrap();
    let install = || {
        Command::new(env!("CARGO_BIN_EXE_struo"))
            .arg("-C")
            .arg(root)
            .args(["build", "packages/ui/react-native-dependencies"])
            .env("HOME", home.path())
            .env("XDG_CACHE_HOME", home.path().join("cache"))
            .env("STRUO_CACHE_PROVIDER", "local")
            .env("STRUO_CHANGE_TRACKER", "0")
            .output()
            .unwrap()
    };
    let output = install();
    assert!(output.status.success(), "{output:?}");
    let staged =
        root.join(".struo/out/packages/ui/react-native-dependencies/javascript/.yarnrc.yml");
    assert_eq!(std::fs::read_to_string(&staged).unwrap(), valid);
    std::fs::remove_file(&staged).unwrap();
    let config = root.join("packages/ui/.yarnrc.yml");
    let reject = || {
        let output = install();
        assert!(!output.status.success(), "{output:?}");
        let error = String::from_utf8_lossy(&output.stderr);
        assert!(
            error.contains("must not contain authentication tokens"),
            "{error}"
        );
        assert!(!staged.exists());
    };
    std::fs::write(
        &config,
        "yarnPath: yarn.cjs\nnpmScopes:\n  sample:\n    \"npmAuth\\u0054oken\": package-config-sentinel\n",
    )
    .unwrap();
    reject();
    std::fs::write(
        &config,
        "# npmAuthToken: commented-sentinel\nyarnPath: yarn.cjs\n",
    )
    .unwrap();
    reject();
    std::fs::write(
        &config,
        "# httpsProxy: https://user:commented-sentinel@example.net\nyarnPath: yarn.cjs\n",
    )
    .unwrap();
    reject();
    let proxy = "yarnPath: yarn.cjs\nnetworkSettings:\n  example.net:\n    httpsProxy: http://user:proxy-sentinel@example.net:8080\n";
    std::fs::write(&config, proxy).unwrap();
    reject();
    std::fs::write(&config, "yarnPath: yarn.cjs\n").unwrap();
    std::fs::write(root.join("packages/ui/rewrite-config"), "").unwrap();
    reject();
    assert!(std::fs::read_to_string(&config)
        .unwrap()
        .contains("rewritten-config-sentinel"));
    std::fs::remove_file(root.join("packages/ui/rewrite-config")).unwrap();

    std::fs::write(&config, proxy).unwrap();
    std::fs::write(
        root.join("packages/ui/struo.toml"),
        "[[target]]\nname = 'react-native-dependencies'\nkind = 'javascript_dependencies'\n[target.attrs]\nresolver_inputs = ['package.json', 'yarn.lock', '.yarnrc.yml']\npackage_manager_files = ['.yarnrc.yml']\npackage_manager_executable = 'packages/ui/yarn.cjs'\n",
    )
    .unwrap();
    reject();
}

#[test]
fn dependency_cache_restores_lifecycle_generated_files() {
    let workspace = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    let node = Command::new("node")
        .args(["-p", "process.execPath"])
        .output()
        .expect("Node.js required for React Native dependency regression");
    assert!(node.status.success(), "{node:?}");
    let node = String::from_utf8(node.stdout).unwrap().trim().to_string();
    let manager = workspace.path().join("npm");
    std::fs::write(
        &manager,
        "#!/bin/sh\nif [ \"$1\" = --version ]; then echo 11.0.0; else node install.js; fi\n",
    )
    .unwrap();
    std::fs::set_permissions(&manager, std::fs::Permissions::from_mode(0o755)).unwrap();
    std::fs::write(workspace.path().join("package.json"), "{}\n").unwrap();
    std::fs::write(
        workspace.path().join("package-lock.json"),
        r#"{"lockfileVersion":3,"packages":{"node_modules/react-native":{"version":"0.86.0"},"node_modules/hermes-compiler":{"version":"0.14.0"}}}"#,
    )
    .unwrap();
    std::fs::write(
        workspace.path().join("install.js"),
        "const fs = require('fs'); fs.mkdirSync('node_modules', {recursive:true}); fs.mkdirSync('generated', {recursive:true}); fs.writeFileSync('generated/token.txt', require('crypto').randomUUID());\n",
    )
    .unwrap();
    std::fs::write(
        workspace.path().join("struo.toml"),
        format!(
            "[[target]]\nname = \"Dependencies\"\nkind = \"react_native_dependencies\"\nsrcs = [\"install.js\"]\n\n[target.attrs]\nresolver_inputs = [\"package.json\", \"package-lock.json\"]\nnode = {node:?}\npackage_manager_executable = {:?}\n",
            manager.to_string_lossy()
        ),
    )
    .unwrap();
    let generated = workspace
        .path()
        .join(".struo/out/Dependencies/javascript/generated/token.txt");
    let mut expected = None;
    for delete_outputs in [false, false, true] {
        if delete_outputs {
            std::fs::remove_dir_all(workspace.path().join(".struo/out")).unwrap();
        }
        let output = Command::new(env!("CARGO_BIN_EXE_struo"))
            .arg("-C")
            .arg(workspace.path())
            .args(["--memory-limit", "512MiB", "build", "Dependencies"])
            .env("HOME", home.path())
            .env("XDG_CACHE_HOME", home.path().join("cache"))
            .env("XDG_CONFIG_HOME", home.path().join("config"))
            .env("XDG_DATA_HOME", home.path().join("data"))
            .env("XDG_STATE_HOME", home.path().join("state"))
            .env("STRUO_CACHE_PROVIDER", "local")
            .env("STRUO_CHANGE_TRACKER", "0")
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        let token = std::fs::read_to_string(&generated)
            .expect("lifecycle-generated file must survive cache replay");
        assert_eq!(expected.get_or_insert_with(|| token.clone()), &token);
    }
}

fn write_workspace_build_fixture(
    workspace: &tempfile::TempDir,
    node: &str,
    manager: &std::path::Path,
) {
    std::fs::create_dir_all(workspace.path().join("packages/local")).unwrap();
    std::fs::create_dir_all(workspace.path().join("example")).unwrap();
    for (path, contents) in [
        ("package.json", "{}"),
        (
            "package-lock.json",
            r#"{"lockfileVersion":3,"packages":{"node_modules/react-native":{"version":"0.86.0"},"node_modules/hermes-compiler":{"version":"0.14.0"}}}"#,
        ),
        (
            "install.js",
            r#"const fs = require('fs');
fs.mkdirSync('node_modules', {recursive:true});
fs.mkdirSync('example/node_modules/private', {recursive:true});
fs.writeFileSync('example/node_modules/private/index.js', 'module.exports = "nested"');
fs.symlinkSync('../packages/local', 'node_modules/local');
"#,
        ),
        (
            "packages/local/index.js",
            "module.exports = require('fs').readFileSync(__dirname + '/source.txt', 'utf8');",
        ),
        (
            "example/build.js",
            r"const fs = require('fs');
const value = require('local') + ':' + require('private') + ':' + process.env.BUILD_SUFFIX;
fs.mkdirSync('dist', {recursive:true});
fs.writeFileSync('dist/result', value);
",
        ),
        ("packages/local/source.txt", "first"),
    ] {
        std::fs::write(workspace.path().join(path), contents).unwrap();
    }
    std::fs::write(
        workspace.path().join("struo.toml"),
        format!(
            r#"
[[target]]
name = "Dependencies"
kind = "react_native_dependencies"
srcs = ["install.js", "packages/local/index.js"]
[target.attrs]
resolver_inputs = ["package.json", "package-lock.json"]
node = {node:?}
package_manager_executable = {manager:?}
"#,
            manager = manager.to_string_lossy()
        ),
    )
    .unwrap();
    std::fs::write(
        workspace.path().join("example/struo.toml"),
        format!(
            r#"
[[target]]
name = "Library"
kind = "javascript_build"
srcs = ["../packages/local/source.txt", "build.js"]
deps = ["../Dependencies"]
[target.attrs]
script = "build"
package_dir = "example"
outputs = ["example/dist"]
node = {node:?}
env = {{ BUILD_SUFFIX = "explicit" }}
"#,
        ),
    )
    .unwrap();
}

#[test]
fn workspace_build_uses_private_sources_and_restores_products() {
    let workspace = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    let node = Command::new("node")
        .args(["-p", "process.execPath"])
        .output()
        .unwrap();
    assert!(node.status.success());
    let node = String::from_utf8(node.stdout).unwrap().trim().to_string();
    let manager = workspace.path().join("npm");
    std::fs::write(&manager, "#!/bin/sh\nif [ \"$1\" = --version ]; then test -f package.json || exit 98; echo 11.0.0; elif [ \"$1\" = run ]; then node build.js; else node install.js; fi\n").unwrap();
    std::fs::set_permissions(&manager, std::fs::Permissions::from_mode(0o755)).unwrap();
    write_workspace_build_fixture(&workspace, &node, &manager);
    let validation = Command::new(env!("CARGO_BIN_EXE_struo"))
        .arg("-C")
        .arg(workspace.path())
        .args(["query", "validate-workspace"])
        .output()
        .unwrap();
    assert!(validation.status.success(), "{validation:?}");
    let product = workspace
        .path()
        .join(".struo/out/example/Library/project/example/dist/result");
    for (source, delete_outputs) in [("first", false), ("second", false), ("second", true)] {
        std::fs::write(workspace.path().join("packages/local/source.txt"), source).unwrap();
        if delete_outputs {
            std::fs::remove_dir_all(workspace.path().join(".struo/out")).unwrap();
            std::fs::write(
                &manager,
                "#!/bin/sh\nif [ \"$1\" = --version ]; then test -f package.json || exit 98; echo 11.0.0; else exit 99; fi\n",
            )
            .unwrap();
        }
        let output = Command::new(env!("CARGO_BIN_EXE_struo"))
            .arg("-C")
            .arg(workspace.path())
            .args(["--memory-limit", "512MiB", "build", "example/Library"])
            .env("HOME", home.path())
            .env("XDG_CACHE_HOME", home.path().join("cache"))
            .env("XDG_CONFIG_HOME", home.path().join("config"))
            .env("XDG_STATE_HOME", home.path().join("state"))
            .env("STRUO_CACHE_PROVIDER", "local")
            .env("STRUO_CHANGE_TRACKER", "0")
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(
            std::fs::read_to_string(&product).unwrap(),
            format!("{source}:nested:explicit")
        );
        assert!(!workspace
            .path()
            .join(".struo/out/Dependencies/javascript/packages/local/source.txt")
            .exists());
    }
}

fn copy_dir(from: &std::path::Path, to: &std::path::Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

#[test]
fn workspace_root_target_installs_sibling_workspace_packages() {
    let workspace = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    copy_dir(
        std::path::Path::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/react_native_workspace"
        )),
        workspace.path(),
    );
    let output = Command::new(env!("CARGO_BIN_EXE_struo"))
        .arg("-C")
        .arg(workspace.path())
        .args(["--memory-limit", "512MiB", "build", "Dependencies"])
        .env("HOME", home.path())
        .env("XDG_CACHE_HOME", home.path().join("cache"))
        .env("XDG_CONFIG_HOME", home.path().join("config"))
        .env("XDG_STATE_HOME", home.path().join("state"))
        .env("STRUO_CACHE_PROVIDER", "local")
        .env("STRUO_CHANGE_TRACKER", "0")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let resolved = Command::new("node")
        .args([
            "-p",
            "require('@acme/theme') + ':' + require('react-native/package.json').version",
        ])
        .current_dir(
            workspace
                .path()
                .join(".struo/out/Dependencies/javascript/apps/mobile"),
        )
        .output()
        .unwrap();
    assert!(resolved.status.success(), "{resolved:?}");
    assert_eq!(
        String::from_utf8_lossy(&resolved.stdout).trim(),
        "blue:0.86.0"
    );
}

// `npm run` and `pnpm run` only run package.json scripts, so a package binary
// such as `expo` runs through the manager's exec command instead.
#[test]
fn javascript_build_runs_package_binaries_through_the_package_manager() {
    let node = Command::new("node")
        .args(["-p", "process.execPath"])
        .output()
        .unwrap();
    assert!(node.status.success());
    let node = String::from_utf8(node.stdout).unwrap().trim().to_string();
    for (manager, lockfile, expected) in [
        (
            "npm",
            "package-lock.json",
            "exec --no -- tool export --out dist",
        ),
        // pnpm must not reinstall the staged tree before running the binary.
        (
            "pnpm",
            "pnpm-lock.yaml",
            "exec tool export --out dist falsefalse",
        ),
    ] {
        let workspace = tempfile::tempdir().unwrap();
        let home = tempfile::tempdir().unwrap();
        let executable = workspace.path().join(manager);
        std::fs::write(
            &executable,
            "#!/bin/sh\nif [ \"$1\" = --version ]; then echo 10.0.0; elif [ \"$1\" = install ] || [ \"$1\" = ci ]; then mkdir -p node_modules; else mkdir -p dist && echo \"$@\" \"${pnpm_config_verify_deps_before_run:-}${npm_config_verify_deps_before_run:-}\" > dist/argv; fi\n",
        )
        .unwrap();
        std::fs::set_permissions(&executable, std::fs::Permissions::from_mode(0o755)).unwrap();
        std::fs::write(workspace.path().join("package.json"), "{}\n").unwrap();
        std::fs::write(
            workspace.path().join(lockfile),
            if manager == "npm" {
                r#"{"lockfileVersion":3,"packages":{"node_modules/react-native":{"version":"0.86.0"},"node_modules/hermes-compiler":{"version":"0.14.0"}}}"#
            } else {
                "lockfileVersion: '9.0'\n\npackages:\n\n  react-native@0.86.0:\n    resolution: {}\n\n  hermes-compiler@0.14.0:\n    resolution: {}\n"
            },
        )
        .unwrap();
        std::fs::write(
            workspace.path().join("struo.toml"),
            format!(
                r#"
[[target]]
name = "Dependencies"
kind = "react_native_dependencies"
[target.attrs]
lockfile = "{lockfile}"
resolver_inputs = ["package.json", "{lockfile}"]
node = {node:?}
package_manager_executable = {executable:?}

[[target]]
name = "Export"
kind = "javascript_build"
deps = ["./Dependencies"]
[target.attrs]
command = "tool"
args = ["export", "--out", "dist"]
outputs = ["dist"]
node = {node:?}
"#,
                executable = executable.to_string_lossy()
            ),
        )
        .unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_struo"))
            .arg("-C")
            .arg(workspace.path())
            .args(["--memory-limit", "512MiB", "build", "Export"])
            .env("HOME", home.path())
            .env("XDG_CACHE_HOME", home.path().join("cache"))
            .env("XDG_CONFIG_HOME", home.path().join("config"))
            .env("XDG_STATE_HOME", home.path().join("state"))
            .env("STRUO_CACHE_PROVIDER", "local")
            .env("STRUO_CHANGE_TRACKER", "0")
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{manager}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(
            std::fs::read_to_string(workspace.path().join(".struo/out/Export/project/dist/argv"))
                .unwrap()
                .trim(),
            expected,
            "{manager}"
        );
    }
}

#[test]
fn pnpm_install_leaves_out_its_checkout_specific_state() {
    let node = Command::new("node")
        .args(["-p", "process.execPath"])
        .output()
        .unwrap();
    assert!(node.status.success());
    let node = String::from_utf8(node.stdout).unwrap().trim().to_string();
    let workspace = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    let executable = workspace.path().join("pnpm");
    // pnpm writes its install state with the absolute store path and a
    // timestamp, so it differs between checkouts and between runs.
    std::fs::write(
        &executable,
        "#!/bin/sh\nif [ \"$1\" = --version ]; then echo 10.33.4; else mkdir -p node_modules/dep && echo ok > node_modules/dep/index.js && pwd > node_modules/.modules.yaml && date +%s%N > node_modules/.pnpm-workspace-state-v1.json; fi\n",
    )
    .unwrap();
    std::fs::set_permissions(&executable, std::fs::Permissions::from_mode(0o755)).unwrap();
    std::fs::write(workspace.path().join("package.json"), "{}\n").unwrap();
    std::fs::write(
        workspace.path().join("pnpm-lock.yaml"),
        "lockfileVersion: '9.0'\n\npackages:\n\n  react-native@0.86.0:\n    resolution: {}\n\n  hermes-compiler@0.14.0:\n    resolution: {}\n",
    )
    .unwrap();
    std::fs::write(
        workspace.path().join("struo.toml"),
        format!(
            "[[target]]\nname = \"Dependencies\"\nkind = \"react_native_dependencies\"\n[target.attrs]\nlockfile = \"pnpm-lock.yaml\"\nresolver_inputs = [\"package.json\", \"pnpm-lock.yaml\"]\nnode = {node:?}\npackage_manager_executable = {:?}\n",
            executable.to_string_lossy()
        ),
    )
    .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_struo"))
        .arg("-C")
        .arg(workspace.path())
        .args(["--memory-limit", "512MiB", "build", "Dependencies"])
        .env("HOME", home.path())
        .env("XDG_CACHE_HOME", home.path().join("cache"))
        .env("XDG_CONFIG_HOME", home.path().join("config"))
        .env("XDG_STATE_HOME", home.path().join("state"))
        .env("STRUO_CACHE_PROVIDER", "local")
        .env("STRUO_CHANGE_TRACKER", "0")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let node_modules = workspace
        .path()
        .join(".struo/out/Dependencies/javascript/node_modules");
    assert!(node_modules.join("dep/index.js").is_file());
    let mut entries = std::fs::read_dir(&node_modules)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect::<Vec<_>>();
    entries.sort();
    assert_eq!(entries, ["dep"]);
}

#[test]
#[allow(clippy::too_many_lines)]
fn vendored_yarn_runs_from_each_staged_tree_with_portable_keys() {
    let root = tempfile::tempdir().unwrap();
    let mut keys = Vec::new();
    for checkout in ["short", "long/path/checkout"] {
        let workspace = root.path().join(checkout);
        let cache = workspace.join(".cache");
        std::fs::create_dir_all(workspace.join(".yarn/releases")).unwrap();
        std::fs::create_dir_all(workspace.join("example")).unwrap();
        let launcher = workspace.join(".yarn/releases/yarn.cjs");
        std::fs::write(
            &launcher,
            r"#!/usr/bin/env node
const fs = require('node:fs');
const path = require('node:path');
const [command, , tag = 'cold'] = process.argv.slice(2);
if (command === '--version') console.log('4.9.1');
else {
    if (process.env.YARN_NODE_LINKER !== 'node-modules') throw new Error('wrong Yarn linker');
    const dir = command === 'install' ? 'node_modules' : 'dist';
    fs.mkdirSync(dir, { recursive: true });
    fs.writeFileSync(`${dir}/launcher`, `${path.relative(process.cwd(), __filename)}:${tag}`);
    // Yarn Berry stores mutable project metadata separately from its node-modules map.
    const root = command === 'install' ? process.cwd() : path.dirname(process.cwd());
    const state = process.env.YARN_INSTALL_STATE_PATH || path.join(root, '.yarn/install-state.gz');
    if (fs.existsSync(state)) throw new Error(`stale project state: ${state}`);
    fs.mkdirSync(path.dirname(state), { recursive: true });
    fs.writeFileSync(state, root);
    if (command === 'install') fs.writeFileSync('node_modules/.yarn-state.yml', 'stable linker map');
}
",
        )
        .unwrap();
        std::fs::set_permissions(&launcher, std::fs::Permissions::from_mode(0o755)).unwrap();
        std::fs::write(workspace.join(".yarn/install-state.gz"), checkout).unwrap();
        std::fs::write(
            workspace.join("package.json"),
            r#"{"packageManager":"yarn@4.9.1"}"#,
        )
        .unwrap();
        std::fs::write(workspace.join("example/package.json"), "{}").unwrap();
        std::fs::write(workspace.join("yarn.lock"), "\"react-native@npm:0.86.0\":\n  version: 0.86.0\n\"hermes-compiler@npm:0.14.0\":\n  version: 0.14.0\n").unwrap();
        let manifest = r#"
[[target]]
name = "Dependencies"
kind = "react_native_dependencies"
srcs = ["example/package.json", ".yarn/install-state.gz"]
[target.attrs]
resolver_inputs = ["package.json", "yarn.lock"]
package_manager_executable = ".yarn/releases/yarn.cjs"

[[target]]
name = "Library"
kind = "javascript_build"
srcs = [".yarn/install-state.gz"]
deps = ["./Dependencies"]
[target.attrs]
script = "build"
package_dir = "example"
outputs = ["example/dist"]
"#;
        let config = workspace.join("struo.toml");
        std::fs::write(&config, manifest).unwrap();
        let run = || {
            Command::new(env!("CARGO_BIN_EXE_struo"))
                .arg("-C")
                .arg(&workspace)
                .args(["-vv", "build", "Library"])
                .env("NO_COLOR", "1")
                .env_remove("RUST_LOG")
                .env("HOME", &cache)
                .env("XDG_CACHE_HOME", cache.join("cache"))
                .env("XDG_CONFIG_HOME", cache.join("config"))
                .env("XDG_STATE_HOME", cache.join("state"))
                .env("STRUO_CACHE_PROVIDER", "local")
                .env("STRUO_CHANGE_TRACKER", "0")
                .output()
                .unwrap()
        };
        let output = run();
        let log = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{log}");
        let out = workspace.join(".struo/out");
        let installed = out.join("Dependencies/javascript/node_modules/launcher");
        let built = out.join("Library/project/example/dist/launcher");
        assert!(!out
            .join("Dependencies/javascript/.yarn/install-state.gz")
            .exists());
        assert!(!out.join("Library/project/.yarn/install-state.gz").exists());
        assert!(out
            .join("Library/project/node_modules/.yarn-state.yml")
            .is_file());
        assert_eq!(
            std::fs::read_to_string(&installed).unwrap(),
            ".yarn/releases/yarn.cjs:cold"
        );
        assert_eq!(
            std::fs::read_to_string(&built).unwrap(),
            "../.yarn/releases/yarn.cjs:cold"
        );
        keys.push(
            [
                "Dependencies:package-install",
                "Library:stage-dependencies",
                "Library:javascript-build",
            ]
            .map(|id| {
                log.lines()
                    .find(|line| {
                        line.contains(&format!("identifier={id} cache="))
                            && line.contains("completed cacheable declared graph action")
                    })
                    .unwrap()
                    .split_once("action_digest=")
                    .unwrap()
                    .1
                    .to_owned()
            }),
        );
        if checkout == "short" {
            std::fs::remove_dir_all(out).unwrap();
            std::fs::write(
                &config,
                manifest.replace(
                    "script = \"build\"",
                    "script = \"build\"\nargs = [\"replay\"]",
                ),
            )
            .unwrap();
            let output = run();
            let log = String::from_utf8_lossy(&output.stderr);
            assert!(output.status.success(), "{log}");
            assert!(
                log.contains("identifier=Dependencies:package-install cache=\"hit\""),
                "{log}"
            );
            assert!(
                log.contains("identifier=Library:javascript-build cache=\"miss\""),
                "{log}"
            );
            assert_eq!(
                std::fs::read_to_string(&built).unwrap(),
                "../.yarn/releases/yarn.cjs:replay"
            );

            std::fs::copy(&launcher, workspace.join("yarn.cjs")).unwrap();
            std::fs::write(
                &config,
                manifest
                    .replace(".yarn/releases/yarn.cjs", "./yarn.cjs")
                    .replace(
                        "srcs = [\".yarn/install-state.gz\"]",
                        "srcs = [\"yarn.cjs\"]",
                    ),
            )
            .unwrap();
            let output = run();
            assert!(
                output.status.success(),
                "{}",
                String::from_utf8_lossy(&output.stderr)
            );
            assert_eq!(std::fs::read_to_string(&built).unwrap(), "../yarn.cjs:cold");

            std::fs::write(
                &config,
                manifest.replace("outputs = [\"example/dist\"]", "outputs = [\".yarn\"]"),
            )
            .unwrap();
            let output = run();
            let log = String::from_utf8_lossy(&output.stderr);
            assert!(
                !output.status.success()
                    && log.contains("overlaps the staged package manager executable"),
                "{log}"
            );

            std::os::unix::fs::symlink("yarn.cjs", launcher.with_file_name("link.cjs")).unwrap();
            std::fs::create_dir_all(workspace.join("tools")).unwrap();
            for (path, error) in [
                (".yarn/releases/link.cjs", "must be a regular file"),
                ("tools/../.yarn/releases/yarn.cjs", "cannot contain `..`"),
            ] {
                std::fs::write(&config, manifest.replace(".yarn/releases/yarn.cjs", path)).unwrap();
                let output = run();
                let log = String::from_utf8_lossy(&output.stderr);
                assert!(!output.status.success() && log.contains(error), "{log}");
            }
        }
    }
    assert_eq!(keys[0], keys[1]);
}
