#![cfg(unix)]

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;

use base64::Engine as _;
use sha2::Digest as _;

fn copy_tree(source: &Path, destination: &Path) {
    for entry in walkdir::WalkDir::new(source) {
        let entry = entry.unwrap();
        let path = destination.join(entry.path().strip_prefix(source).unwrap());
        if entry.file_type().is_dir() {
            std::fs::create_dir_all(path).unwrap();
        } else {
            std::fs::copy(entry.path(), path).unwrap();
        }
    }
}

#[test]
fn workspace_manifest_changes_select_only_reachable_tests() {
    let root = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    copy_tree(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/javascript_lockfiles/pnpm"),
        root.path(),
    );
    std::fs::write(
        root.path().join("struo.toml"),
        r#"
[[target]]
name = 'dependencies'
kind = 'javascript_dependencies'
[[target]]
name = 'root_test'
kind = 'vitest_test'
deps = ['node_modules']
[[target]]
name = 'a_test'
kind = 'vitest_test'
deps = ['packages+a.node_modules']
[[target]]
name = 'b_test'
kind = 'vitest_test'
deps = ['packages+b.node_modules']
"#,
    )
    .unwrap();
    for (path, expected) in [
        ("packages/a/package.json", vec!["a_test"]),
        ("packages/b/package.json", vec!["a_test", "b_test"]),
        ("pnpm-lock.yaml", vec!["a_test", "b_test", "root_test"]),
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_struo"))
            .arg("-C")
            .arg(root.path())
            .args([
                "--format",
                "json",
                "query",
                "affected-tests",
                "--changed-path",
                path,
            ])
            .env("XDG_CONFIG_HOME", home.path().join("config"))
            .env("XDG_CACHE_HOME", home.path().join("cache"))
            .env("XDG_DATA_HOME", home.path().join("data"))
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
        let records: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        let mut selected = records
            .as_array()
            .unwrap()
            .iter()
            .map(|record| record["id"].as_str().unwrap())
            .collect::<Vec<_>>();
        selected.sort();
        assert_eq!(selected, expected, "{path}");
    }
}

#[test]
fn workspace_bins_are_executable_after_sources_are_staged() {
    let root = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(root.path().join("packages/b")).unwrap();
    let manifest = serde_json::json!({
        "name": "root", "workspaces": ["packages/*"],
        "dependencies": {"b": "*"}, "scripts": {"build": "bee"}
    });
    let member = serde_json::json!({"name": "b", "version": "1.0.0", "bin": {"bee": "cli.js"}, "scripts": {"consume": "node -e \"require('fs').writeFileSync('product', require('fs').readFileSync('../../dist/result'))\""}});
    let lock = serde_json::json!({"lockfileVersion": 3, "packages": {
        "": manifest, "packages/b": member,
        "node_modules/b": {"resolved": "packages/b", "link": true}
    }});
    for (file, value) in [
        ("package.json", manifest),
        ("packages/b/package.json", member),
        ("package-lock.json", lock),
    ] {
        std::fs::write(root.path().join(file), value.to_string()).unwrap();
    }
    let bin = root.path().join("packages/b/cli.js");
    std::fs::write(&bin, "#!/usr/bin/env node\nrequire('fs').mkdirSync('dist', {recursive: true}); require('fs').writeFileSync('dist/result', 'workspace-bin');\n").unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o644)).unwrap();
    std::fs::write(root.path().join("struo.toml"), "[[target]]\nname = 'dependencies'\nkind = 'javascript_dependencies'\n\n[[target]]\nname = 'build'\nkind = 'javascript_build'\ndeps = ['node_modules']\nsrcs = ['package.json', 'packages/**/*.json', 'packages/**/*.js']\n[target.attrs]\nscript = 'build'\noutputs = ['dist']\nexport_products = true\n\n[[target]]\nname = 'consumer'\nkind = 'javascript_build'\ndeps = ['packages+b.node_modules', 'build']\nsrcs = ['package.json', 'packages/**/*.json', 'packages/**/*.js']\n[target.attrs]\nscript = 'consume'\npackage_dir = 'packages/b'\noutputs = ['packages/b/product']\n").unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_struo"))
        .arg("-C")
        .arg(root.path())
        .args(["build", "consumer"])
        .env("XDG_CACHE_HOME", home.path().join("cache"))
        .env("XDG_CONFIG_HOME", home.path().join("config"))
        .env("XDG_DATA_HOME", home.path().join("data"))
        .env("XDG_STATE_HOME", home.path().join("state"))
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
    assert_eq!(
        std::fs::read_to_string(root.path().join(".struo/out/build/project/dist/result")).unwrap(),
        "workspace-bin"
    );
    assert_eq!(
        std::fs::read_to_string(
            root.path()
                .join(".struo/out/consumer/project/packages/b/product")
        )
        .unwrap(),
        "workspace-bin"
    );
    assert_eq!(
        std::fs::metadata(bin).unwrap().permissions().mode() & 0o777,
        0o644,
        "source must remain unchanged"
    );
}

#[test]
fn native_locks_install_runnable_closures_and_restore_in_another_checkout() {
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let fixtures =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/javascript_lockfiles");
    let mirror = tempfile::tempdir().unwrap();
    let npm: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(fixtures.join("npm/package-lock.json")).unwrap(),
    )
    .unwrap();
    let mut pins = BTreeMap::new();
    for (path, package) in npm["packages"].as_object().unwrap() {
        let Some(integrity) = package["integrity"].as_str() else {
            continue;
        };
        let name = package["name"]
            .as_str()
            .unwrap_or_else(|| path.rsplit("node_modules/").next().unwrap());
        let version = package["version"].as_str().unwrap();
        let filename = format!("{}-{version}.tgz", name.rsplit('/').next().unwrap());
        if pins.contains_key(integrity) {
            continue;
        }
        let source = mirror.path().join("source");
        let root = source.join("package");
        std::fs::create_dir_all(&root).unwrap();
        let manifest = serde_json::json!({
            "name": name, "version": version, "main": "index.js",
            "dependencies": package["dependencies"],
            "bin": {name.rsplit('/').next().unwrap(): "cli.js"},
        });
        std::fs::write(root.join("package.json"), manifest.to_string()).unwrap();
        std::fs::write(root.join("index.js"), format!(
            "exports.name = {name:?}; exports.version = {version:?}; exports.dependency = name => require(name);"
        )).unwrap();
        std::fs::write(
            root.join("cli.js"),
            format!("#!/usr/bin/env node\nconsole.log({version:?});\n"),
        )
        .unwrap();
        let archive = mirror.path().join(&filename);
        assert!(Command::new("tar")
            .args(["czf"])
            .arg(&archive)
            .arg("-C")
            .arg(&source)
            .arg("package")
            .status()
            .unwrap()
            .success());
        let digest = sha2::Sha512::digest(std::fs::read(&archive).unwrap());
        pins.insert(
            integrity.to_string(),
            (
                format!(
                    "sha512-{}",
                    base64::engine::general_purpose::STANDARD.encode(digest)
                ),
                filename,
            ),
        );
    }

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    let stop = Arc::new(AtomicBool::new(false));
    let online = Arc::new(AtomicBool::new(true));
    let requests = Arc::new(AtomicUsize::new(0));
    let server_stop = stop.clone();
    let server_online = online.clone();
    let server_requests = requests.clone();
    let mirror_path = mirror.path().to_owned();
    let server = std::thread::spawn(move || {
        while !server_stop.load(Ordering::SeqCst) {
            match listener.accept() {
                Ok((mut stream, _)) => {
                    stream
                        .set_read_timeout(Some(std::time::Duration::from_secs(5)))
                        .unwrap();
                    let mut bytes = [0; 8192];
                    let len = stream.read(&mut bytes).unwrap();
                    if len == 0 {
                        continue;
                    }
                    let request = String::from_utf8_lossy(&bytes[..len]);
                    let filename = request
                        .split_whitespace()
                        .nth(1)
                        .unwrap()
                        .rsplit('/')
                        .next()
                        .unwrap();
                    server_requests.fetch_add(1, Ordering::SeqCst);
                    if !server_online.load(Ordering::SeqCst) {
                        let _ = stream.write_all(b"HTTP/1.1 503 Unavailable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                        continue;
                    }
                    let data = std::fs::read(mirror_path.join(filename)).unwrap();
                    write!(
                        stream,
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        data.len()
                    )
                    .unwrap();
                    stream.write_all(&data).unwrap();
                }
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(std::time::Duration::from_millis(5))
                }
                Err(error) => panic!("{error}"),
            }
        }
    });

    for manager in ["pnpm", "npm", "bun", "yarn1", "berry"] {
        online.store(true, Ordering::SeqCst);
        let first = tempfile::tempdir().unwrap();
        let second = tempfile::tempdir().unwrap();
        let remote = tempfile::tempdir().unwrap();
        let listener = runtime
            .block_on(tokio::net::TcpListener::bind("127.0.0.1:0"))
            .unwrap();
        let cache_url = format!("http://{}", listener.local_addr().unwrap());
        let remote_path = remote.path().to_owned();
        let cache_server = runtime.spawn(struo_cas::server::serve(
            listener,
            remote_path,
            "test-secret".to_string(),
            64 * 1024 * 1024,
            struo_cas::TransferBudget::default(),
        ));
        copy_tree(&fixtures.join(manager), first.path());
        let lockfile = match manager {
            "pnpm" => "pnpm-lock.yaml",
            "npm" => "package-lock.json",
            "bun" => "bun.lock",
            _ => "yarn.lock",
        };
        let lock_path = first.path().join(lockfile);
        let mut lock = std::fs::read_to_string(&lock_path).unwrap();
        if manager != "berry" {
            for (old, (new, _)) in &pins {
                lock = lock.replace(old, new);
            }
            lock = lock
                .replace("https://registry.npmjs.org", &origin)
                .replace("https://registry.yarnpkg.com", &origin);
            std::fs::write(&lock_path, &lock).unwrap();
            std::fs::write(first.path().join(".npmrc"), format!("registry={origin}/\n")).unwrap();
        }
        std::fs::write(first.path().join("struo.toml"), format!(
            "[infrastructures.cache]\nkind = 'http_cache'\nurl = '{cache_url}'\ntoken_env = 'JS_TEST_CACHE_TOKEN'\n[infrastructure.cache]\nprovider = 'cache'\n\n[[target]]\nname = 'dependencies'\nkind = 'javascript_dependencies'\n"
        )).unwrap();
        copy_tree(first.path(), second.path());
        let before = requests.load(Ordering::SeqCst);
        for (index, checkout) in [first.path(), second.path()].into_iter().enumerate() {
            let home = tempfile::tempdir().unwrap();
            let output = Command::new(env!("CARGO_BIN_EXE_struo"))
                .arg("-C")
                .arg(checkout)
                .args(["--memory-limit", "1GiB", "build", "packages+a.node_modules"])
                .env("HOME", home.path())
                .env("XDG_CACHE_HOME", home.path().join("cache"))
                .env("XDG_CONFIG_HOME", home.path().join("config"))
                .env("XDG_DATA_HOME", home.path().join("data"))
                .env("XDG_STATE_HOME", home.path().join("state"))
                .env_remove("STRUO_CACHE_PROVIDER")
                .env("JS_TEST_CACHE_TOKEN", "test-secret")
                .env("STRUO_CHANGE_TRACKER", "0")
                .output()
                .unwrap();
            assert!(
                output.status.success(),
                "{manager} checkout {index}: {}\n{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
            let root = checkout.join(".struo/out/packages+a.node_modules/root");
            let assertion = if manager == "berry" {
                "if (require('is-number')(42) !== true || require('isnum6')(42) !== true) throw Error('wrong Berry packages')"
            } else {
                "if (require('is-number').version !== '7.0.0' || require('isnum6').version !== '6.0.0' || require('use-sync-external-store').dependency('react').version !== '18.2.0' || sibling('is-even').dependency('is-odd').version !== '0.1.2') throw Error('wrong package instance')"
            };
            let script = format!(
                "const {{createRequire}} = require('module'); const path = require('path'); const sibling = createRequire(path.resolve(process.argv[1], 'packages/b/package.json')); ((require) => {{ {assertion} }})(createRequire(path.resolve(process.argv[1], 'packages/a/package.json')));"
            );
            let output = Command::new("node")
                .args(["-e", &script])
                .arg(&root)
                .output()
                .unwrap();
            assert!(
                output.status.success(),
                "{manager}: {}",
                String::from_utf8_lossy(&output.stderr)
            );
            if manager == "pnpm" {
                let bin = root.join("node_modules/.pnpm/is-odd@0.1.2/node_modules/.bin/is-number");
                assert!(!std::fs::read_link(&bin).unwrap().is_absolute());
                let output = Command::new(bin).output().unwrap();
                assert!(output.status.success());
                assert_eq!(String::from_utf8(output.stdout).unwrap().trim(), "3.0.0");
            }
            if index == 0 && manager != "berry" {
                assert_eq!(
                    requests.load(Ordering::SeqCst) - before,
                    13,
                    "one fetch per content pin"
                );
            }
            online.store(false, Ordering::SeqCst);
            // Each checkout's local CAS disappears before the next build.
        }
        assert_eq!(
            requests.load(Ordering::SeqCst) - before,
            if manager == "berry" { 0 } else { 13 },
            "{manager}: second checkout must restore without fetching"
        );
        assert!(
            std::fs::read_dir(remote.path()).unwrap().count() > 0,
            "shared server must contain uploaded cache objects"
        );
        if manager == "pnpm" {
            let control = tempfile::tempdir().unwrap();
            let home = tempfile::tempdir().unwrap();
            copy_tree(&fixtures.join(manager), control.path());
            std::fs::write(control.path().join(lockfile), &lock).unwrap();
            std::fs::write(
                control.path().join(".npmrc"),
                format!("registry={origin}/\n"),
            )
            .unwrap();
            std::fs::write(
                control.path().join("struo.toml"),
                "[[target]]\nname = 'dependencies'\nkind = 'javascript_dependencies'\n",
            )
            .unwrap();
            let output = Command::new(env!("CARGO_BIN_EXE_struo"))
                .arg("-C")
                .arg(control.path())
                .args(["build", "packages+a.node_modules"])
                .env("HOME", home.path())
                .env("XDG_CACHE_HOME", home.path().join("cache"))
                .env("XDG_CONFIG_HOME", home.path().join("config"))
                .env("XDG_DATA_HOME", home.path().join("data"))
                .env("XDG_STATE_HOME", home.path().join("state"))
                .env("STRUO_CACHE_PROVIDER", "local")
                .env("STRUO_CHANGE_TRACKER", "0")
                .output()
                .unwrap();
            assert!(
                !output.status.success(),
                "without remote cache, offline origin must fail"
            );
            assert!(requests.load(Ordering::SeqCst) > before + 13);
        }
        cache_server.abort();
    }
    stop.store(true, Ordering::SeqCst);
    server.join().unwrap();
}
