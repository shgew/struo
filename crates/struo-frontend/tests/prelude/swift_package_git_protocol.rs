use super::*;

fn decode(body: &str) -> Result<String, String> {
    eval_prelude_source_to_repr(format!(
        "{}\nresult = _swiftpm_git_advertised_refs({})",
        include_str!("../../prelude/swift_package_git_protocol.star"),
        serde_json::to_string(body).unwrap(),
    ))
}

fn packet(payload: &str) -> String {
    format!("{:04x}{payload}", payload.len() + 4)
}

#[test]
fn native_http_advertisements_match_native_ref_discovery() {
    for format in ["sha1", "sha256"] {
        for empty in [true, false] {
            let root = TempDir::new().unwrap();
            let repository = root.path().join("repository.git");
            let git = |args: &[&str]| {
                let output = Command::new("git")
                    .args(args)
                    .env("GIT_CONFIG_NOSYSTEM", "1")
                    .env("GIT_CONFIG_GLOBAL", "/dev/null")
                    .output()
                    .unwrap();
                assert!(
                    output.status.success(),
                    "{}",
                    String::from_utf8_lossy(&output.stderr)
                );
                String::from_utf8(output.stdout).unwrap()
            };
            git(&[
                "init",
                "-q",
                &format!("--object-format={format}"),
                repository.to_str().unwrap(),
            ]);
            if !empty {
                let path = repository.to_str().unwrap();
                std::fs::write(repository.join("Package.swift"), "// fixture\n").unwrap();
                git(&["-C", path, "add", "."]);
                git(&[
                    "-C",
                    path,
                    "-c",
                    "user.name=Fixture",
                    "-c",
                    "user.email=fixture@example.invalid",
                    "commit",
                    "-qm",
                    "fixture",
                ]);
                git(&[
                    "-C",
                    path,
                    "-c",
                    "user.name=Fixture",
                    "-c",
                    "user.email=fixture@example.invalid",
                    "tag",
                    "-am",
                    "annotated",
                    "1.2.0",
                ]);
                git(&["-C", path, "branch", "café"]);
            }
            let response = Command::new("git")
                .arg("http-backend")
                .env("GIT_PROJECT_ROOT", root.path())
                .env("GIT_HTTP_EXPORT_ALL", "1")
                .env("GIT_CONFIG_NOSYSTEM", "1")
                .env("GIT_CONFIG_GLOBAL", "/dev/null")
                .env("REQUEST_METHOD", "GET")
                .env("PATH_INFO", "/repository.git/info/refs")
                .env("QUERY_STRING", "service=git-upload-pack")
                .env_remove("GIT_PROTOCOL")
                .env_remove("HTTP_GIT_PROTOCOL")
                .output()
                .unwrap();
            assert!(response.status.success());
            let response = String::from_utf8(response.stdout).unwrap();
            let (headers, body) = response.split_once("\r\n\r\n").unwrap();
            assert!(headers.contains("application/x-git-upload-pack-advertisement"));
            let decoded = decode(body).unwrap();
            let mut decoded: Vec<_> = decoded.lines().collect();
            decoded.sort_unstable();
            let expected = git(&["ls-remote", "--", repository.to_str().unwrap()]);
            let mut expected: Vec<_> = expected.lines().collect();
            expected.sort_unstable();
            assert_eq!(decoded, expected, "{format}, empty={empty}");
            let observed = git(&["ls-remote", "--symref", "--", repository.to_str().unwrap()]);
            let normalized = eval_prelude_source_to_repr(format!(
                "{}\nresult = _swiftpm_git_observed_refs({})",
                include_str!("../../prelude/swift_package_git_protocol.star"),
                serde_json::to_string(&observed).unwrap(),
            ))
            .unwrap();
            let mut normalized: Vec<_> = normalized.lines().collect();
            normalized.sort_unstable();
            assert_eq!(normalized, expected);
        }
    }
}

#[test]
fn malformed_or_unsupported_is_not_an_empty_repository() {
    let header = format!("{}0000", packet("# service=git-upload-pack\n"));
    let first = packet(&format!("{} HEAD\0object-format=sha1\n", "a".repeat(40)));
    let valid = format!("{header}{first}0000");
    let mut invalid = vec![
        String::new(),
        format!("{}\trefs/heads/main\n", "a".repeat(40)),
        "<html>not a repository</html>".to_owned(),
        format!("{header}0000"),
        format!("{header}0001"),
        format!("{header}0002"),
        format!("{header}0004"),
        format!("{header}ffff"),
        format!("{header}{}0000", packet("version 2\n")),
        format!("{header}{first}"),
        format!("{valid}trailing"),
        valid.replacen("upload-pack", "receive-pak", 1),
        valid.replacen("object-format=sha1", "object-format=sha9", 1),
    ];
    for payload in [
        format!("{} HEAD\n", "a".repeat(40)),
        format!(
            "{} refs/tags/1.0.0^{{}}\0object-format=sha1\n",
            "a".repeat(40)
        ),
        format!("{} HEAD^{{}}\0object-format=sha1\n", "a".repeat(40)),
        format!(
            "{} refs/heads/main^{{}}\0object-format=sha1\n",
            "a".repeat(40)
        ),
        format!("{} HEAD\0object-format=sha256\n", "a".repeat(40)),
        format!(
            "{} HEAD\0object-format=sha1 object-format=sha256\n",
            "a".repeat(40)
        ),
        format!(
            "{} refs/heads/bad..name\0object-format=sha1\n",
            "a".repeat(40)
        ),
        format!("{} HEAD\0object-format=sha1\0extra\n", "a".repeat(40)),
    ] {
        invalid.push(format!("{header}{}0000", packet(&payload)));
    }
    invalid.push(format!(
        "{header}{first}{}0000",
        packet(&format!("{} HEAD\n", "b".repeat(40)))
    ));
    invalid.push(format!(
        "{header}{first}{}0000",
        packet(&format!("{} refs/heads/x\0cap\n", "a".repeat(40)))
    ));
    for body in invalid {
        let error = decode(&body).unwrap_err();
        assert!(
            error.contains("Git advertisement"),
            "{error}, body={body:?}"
        );
    }
    for end in 0..valid.len() {
        assert!(
            decode(&valid[..end]).is_err(),
            "accepted truncated advertisement at {end}"
        );
    }
}

#[test]
fn discovery_preserves_the_exact_repository_endpoint_without_transport_fallback() {
    let source = include_str!("../../prelude/swift_package_git_protocol.star");
    assert_eq!(
        eval_prelude_source_to_repr(format!("{source}\nresult = _swiftpm_git_advertisement_url('https://example.invalid/group/repository/')")).unwrap(),
        "git+https://example.invalid/group/repository/",
    );
    for location in ["/tmp/repository", "file:///tmp/repository"] {
        assert_eq!(
            eval_prelude_source_to_repr(format!(
                "{source}\nresult = _swiftpm_git_advertisement_url({})",
                serde_json::to_string(location).unwrap()
            ))
            .unwrap(),
            "git+file:///tmp/repository"
        );
    }
    for location in [
        "git@example.invalid:repository",
        "ssh://example.invalid/repository",
        "http://example.invalid/repository",
        "https://user:secret@example.invalid/repository",
        "https://example.invalid/repository?query",
        "https://example.invalid/repository#fragment",
    ] {
        let error = eval_prelude_source_to_repr(format!(
            "{source}\nresult = _swiftpm_git_advertisement_url({})",
            serde_json::to_string(location).unwrap()
        ))
        .unwrap_err();
        assert!(
            error.contains("require an anonymous HTTPS or absolute local repository"),
            "{error}"
        );
    }
}

#[test]
fn immutable_local_acquisition_encodes_utf8_and_reserved_path_bytes() {
    let source = include_str!("../../prelude/swift_package_git_protocol.star");
    let path = "/tmp/café/😀 repo%#?/repository";
    assert_eq!(
        eval_prelude_source_to_repr(format!(
            "{source}\nresult = _swiftpm_git_acquisition_url({})",
            serde_json::to_string(path).unwrap()
        ))
        .unwrap(),
        "file:///tmp/caf%C3%A9/%F0%9F%98%80%20repo%25%23%3F/repository",
    );
}

#[test]
fn offline_policy_preserves_the_online_observation_target_and_output_identity() {
    let source = format!(
        r#"{}
state = {{"selection_name": "selection", "roots": [{{"identity": "lib", "requirement": {{"location": "https://example.invalid/lib", "exact": "1.0.0"}}}}], "trust_identity": "anonymous-v1", "refresh_identity": "generation-1"}}
def request(offline):
    return swift_package_resolution_round({{"args": dict(state, cache_only = offline), "label": {{"package": ""}}, "after": [], "inputs": {{}}}})["targets"][0]
online = request(False)
offline = request(True)
result = repr([online["name"] == offline["name"], online["attrs"]["cache_only"], offline["attrs"]["cache_only"]])
"#,
        all_prelude_source()
    );
    assert_eq!(
        eval_prelude_source_to_repr(source).unwrap(),
        "[True, False, True]"
    );
}

#[test]
fn offline_policy_preserves_the_online_source_target_and_output_identity() {
    let source = format!(
        r#"{}
pin = {{"kind": "remoteSourceControl", "location": "https://example.invalid/lib", "revision": "a" * 40, "version": "1.0.0"}}
state = {{"selection_name": "selection", "roots": [{{"identity": "lib", "requirement": {{"exact": "1.0.0"}}}}], "packages": {{"lib": [pin]}}, "tools_version": "6.4.2"}}
def request(offline):
    return swift_package_resolution_round({{"args": dict(state, cache_only = offline), "label": {{"package": ""}}, "after": [], "inputs": {{}}}})["targets"][0]
online = request(False)
offline = request(True)
result = repr([online["name"] == offline["name"], online["attrs"]["operation"], online["attrs"]["cache_only"], offline["attrs"]["cache_only"]])
"#,
        all_prelude_source()
    );
    assert_eq!(
        eval_prelude_source_to_repr(source).unwrap(),
        "[True, \"source\", False, True]"
    );
}

#[test]
fn git_reference_observations_keep_object_ids_and_validate_symbolic_refs() {
    let source = include_str!("../../prelude/swift_package_git_protocol.star");
    for width in [40, 64] {
        let object = "a".repeat(width);
        let tag = "b".repeat(width);
        let refs = format!("ref: refs/heads/main\tHEAD\n{object}\tHEAD\n{object}\trefs/heads/main\n{tag}\trefs/tags/1.0.0\n{object}\trefs/tags/1.0.0^{{}}\n");
        let actual = eval_prelude_source_to_repr(format!(
            "{source}\nresult = _swiftpm_git_observed_refs({})",
            serde_json::to_string(&refs).unwrap()
        ))
        .unwrap();
        assert_eq!(actual, format!("{object}\tHEAD\n{object}\trefs/heads/main\n{tag}\trefs/tags/1.0.0\n{object}\trefs/tags/1.0.0^{{}}"));
        for bad in [
            refs.replace("ref: refs/heads/main", "ref: refs/heads/missing"),
            refs.replace(&format!("{object}\tHEAD"), &format!("{tag}\tHEAD")),
            refs.replace("refs/tags/1.0.0\n", "refs/tags/other\n"),
            format!("{refs}{object}\trefs/heads/main\n"),
            refs.trim_end().to_owned(),
            format!(
                "{}\trefs/heads/mixed\n{refs}",
                "c".repeat(if width == 40 { 64 } else { 40 })
            ),
            format!("{}\trefs/heads/zero\n", "0".repeat(width)),
            format!("{object}\trefs/heads/invalid..name\n"),
            "<html>not a repository</html>\n".to_owned(),
        ] {
            assert!(eval_prelude_source_to_repr(format!(
                "{source}\nresult = _swiftpm_git_observed_refs({})",
                serde_json::to_string(&bad).unwrap()
            ))
            .is_err());
        }
    }
    assert_eq!(
        eval_prelude_source_to_repr(format!("{source}\nresult = _swiftpm_git_observed_refs('')"))
            .unwrap(),
        ""
    );
}
