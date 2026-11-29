#![cfg(unix)]

#[path = "support/javascript_managers.rs"]
mod javascript_managers;

use std::io::{Read, Write};
use std::net::TcpListener;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use base64::Engine as _;
use sha2::Digest as _;

fn package(name: &str) -> Vec<u8> {
    let encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    let mut archive = tar::Builder::new(encoder);
    let manifest = format!(r#"{{"name":"{name}","version":"1.0.0","main":"index.js"}}"#);
    for (file, contents) in [
        ("package/package.json", manifest.as_str()),
        ("package/index.js", "module.exports = 42;"),
    ] {
        let mut header = tar::Header::new_gnu();
        header.set_size(contents.len() as u64);
        header.set_mode(0o644);
        header.set_cksum();
        archive
            .append_data(&mut header, file, contents.as_bytes())
            .unwrap();
    }
    archive.into_inner().unwrap().finish().unwrap()
}

#[test]
fn a_build_finishes_while_an_unrelated_workspace_dependency_is_still_downloading() {
    readiness(false, "pnpm");
}

#[test]
fn a_build_finishes_while_an_unrelated_workspace_is_still_resolving() {
    readiness(true, "pnpm");
}

#[test]
fn yarn_build_finishes_while_an_unrelated_workspace_is_still_resolving() {
    readiness(true, "yarn");
}

#[test]
fn npm_build_finishes_while_an_unrelated_workspace_is_still_resolving() {
    readiness(true, "npm");
}

#[test]
fn bun_build_finishes_while_an_unrelated_workspace_is_still_resolving() {
    readiness(true, "bun");
}

#[test]
#[ignore = "requires JS_TEST_BERRY_YARN pointing to the Yarn 4.19.0 CLI JavaScript file"]
fn berry_build_finishes_while_an_unrelated_workspace_is_still_resolving() {
    readiness(true, "berry");
}

fn readiness(update: bool, manager: &str) {
    let root = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    let managers = javascript_managers::NativeManagerGuard::new();
    let fast = package("fast");
    let slow = package("slow");
    let sri = |bytes: &[u8]| {
        format!(
            "sha512-{}",
            base64::engine::general_purpose::STANDARD.encode(sha2::Sha512::digest(bytes))
        )
    };
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    let release = Arc::new(AtomicBool::new(false));
    let stop = Arc::new(AtomicBool::new(false));
    let (seen, received) = std::sync::mpsc::channel();
    let server_release = release.clone();
    let server_stop = stop.clone();
    let fast_bytes = fast.clone();
    let slow_bytes = slow.clone();
    let metadata = |name: &str, bytes: &[u8]| {
        serde_json::json!({
            "name": name, "dist-tags": {"latest": "1.0.0"},
            "versions": {"1.0.0": {"name": name, "version": "1.0.0", "dist": {
                "tarball": format!("{origin}/{name}/{name}.tgz"), "integrity": sri(bytes)
            }}}
        })
        .to_string()
        .into_bytes()
    };
    let fast_metadata = metadata("fast", &fast);
    let slow_metadata = metadata("slow", &slow);
    let server = std::thread::spawn(move || {
        let mut pending = Vec::new();
        let reply = |mut stream: std::net::TcpStream, data: &[u8]| {
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                data.len()
            )
            .unwrap();
            stream.write_all(data).unwrap();
        };
        while !server_stop.load(Ordering::SeqCst) {
            if server_release.load(Ordering::SeqCst) {
                for (stream, metadata) in pending.drain(..) {
                    reply(
                        stream,
                        if metadata {
                            &slow_metadata
                        } else {
                            &slow_bytes
                        },
                    );
                }
            }
            match listener.accept() {
                Ok((mut stream, _)) => {
                    stream
                        .set_read_timeout(Some(Duration::from_secs(5)))
                        .unwrap();
                    let mut buffer = [0; 8192];
                    let count = stream.read(&mut buffer).unwrap();
                    if count == 0 {
                        continue;
                    }
                    let request = String::from_utf8_lossy(&buffer[..count]);
                    let path = request.split_whitespace().nth(1).unwrap();
                    if path == "/slow" || path == "/slow/slow.tgz" {
                        pending.push((stream, path == "/slow"));
                        seen.send(()).unwrap();
                    } else {
                        reply(
                            stream,
                            if path == "/fast" {
                                &fast_metadata
                            } else {
                                &fast_bytes
                            },
                        );
                    }
                }
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(5))
                }
                Err(error) => panic!("{error}"),
            }
        }
    });
    std::fs::create_dir_all(root.path().join("packages/other")).unwrap();
    std::fs::write(
        root.path().join("package.json"),
        r#"{"name":"root","private":true,"workspaces":["packages/*"],"dependencies":{"fast":"1.0.0"},"scripts":{"build":"node build.cjs"}}"#,
    )
    .unwrap();
    std::fs::write(
        root.path().join("packages/other/package.json"),
        r#"{"name":"other","dependencies":{"slow":"1.0.0"}}"#,
    )
    .unwrap();
    std::fs::write(root.path().join("build.cjs"), "const fs = require('fs'); if (require('fast') !== 42) throw Error('bad dependency'); fs.mkdirSync('dist', {recursive:true}); fs.writeFileSync('dist/result', 'compiled');").unwrap();
    std::fs::write(
        root.path().join("pnpm-workspace.yaml"),
        "packages:\n  - packages/*\n",
    )
    .unwrap();
    std::fs::write(root.path().join(".npmrc"), format!("registry={origin}/\n")).unwrap();
    if manager == "berry" {
        let manifest_path = root.path().join("package.json");
        let mut manifest: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&manifest_path).unwrap()).unwrap();
        manifest["packageManager"] = serde_json::json!("yarn@4.19.0");
        std::fs::write(manifest_path, manifest.to_string()).unwrap();
        std::fs::write(
            root.path().join(".yarnrc.yml"),
            format!("nodeLinker: node-modules\nnpmRegistryServer: '{origin}/'\n"),
        )
        .unwrap();
    }
    if !update {
        std::fs::write(
            root.path().join("pnpm-lock.yaml"),
            format!(
                r#"lockfileVersion: '9.0'
importers:
  .:
    dependencies:
      fast:
        specifier: 1.0.0
        version: 1.0.0
  packages/other:
    dependencies:
      slow:
        specifier: 1.0.0
        version: 1.0.0
packages:
  fast@1.0.0:
    resolution: {{integrity: '{}', tarball: '{origin}/fast/fast.tgz'}}
  slow@1.0.0:
    resolution: {{integrity: '{}', tarball: '{origin}/slow/slow.tgz'}}
snapshots:
  fast@1.0.0: {{}}
  slow@1.0.0: {{}}
"#,
                sri(&fast),
                sri(&slow)
            ),
        )
        .unwrap();
    }
    let update_attrs = if update {
        let filename = match manager {
            "yarn" | "berry" => "yarn.lock",
            "npm" => "package-lock.json",
            "bun" => "bun.lock",
            _ => "pnpm-lock.yaml",
        };
        let berry = if manager == "berry" {
            format!("berry_yarn = {:?}\n", managers.berry_cli())
        } else {
            String::new()
        };
        format!("[target.attrs]\nlockfile = '{filename}'\nresolution = 'update'\nmetadata_generation = 'test-1'\n{berry}")
    } else {
        String::new()
    };
    std::fs::write(
        root.path().join("struo.toml"),
        format!(
            r#"[[target]]
name = 'dependencies'
kind = 'javascript_dependencies'
{update_attrs}
[[target]]
name = 'compile'
kind = 'javascript_build'
deps = ['node_modules']
srcs = ['package.json', 'build.cjs']
[target.attrs]
script = 'build'
outputs = ['dist']
"#
        ),
    )
    .unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_struo"))
        .arg("-C")
        .arg(root.path())
        .args([
            "--memory-limit",
            "2GiB",
            "--cpu-limit",
            "4",
            "build",
            "--all",
        ])
        .env(
            "PATH",
            format!(
                "{}:{}",
                managers.path().display(),
                std::env::var("PATH").unwrap()
            ),
        )
        .env("XDG_CACHE_HOME", home.path().join("cache"))
        .env("XDG_CONFIG_HOME", home.path().join("config"))
        .env("XDG_DATA_HOME", home.path().join("data"))
        .env("XDG_STATE_HOME", home.path().join("state"))
        .env("STRUO_CACHE_PROVIDER", "local")
        .env("STRUO_CHANGE_TRACKER", "0")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let download_started = received.recv_timeout(Duration::from_secs(20)).is_ok();
    let product = root.path().join(".struo/out/compile/project/dist/result");
    let deadline = Instant::now() + Duration::from_secs(20);
    while !product.exists() && Instant::now() < deadline && child.try_wait().unwrap().is_none() {
        std::thread::sleep(Duration::from_millis(10));
    }
    let compiled_before_release = product.exists();
    release.store(true, Ordering::SeqCst);
    let output = child.wait_with_output().unwrap();
    stop.store(true, Ordering::SeqCst);
    server.join().unwrap();
    managers.assert_unused();
    assert!(
        output.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        download_started && compiled_before_release,
        "compile must finish before unrelated download is released"
    );
    assert_eq!(std::fs::read_to_string(product).unwrap(), "compiled");
}
