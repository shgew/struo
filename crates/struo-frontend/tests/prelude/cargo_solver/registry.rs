use super::*;
use serde_json::json;

#[test]
fn cargo_registry_discovers_metadata_beyond_known_active_branches() {
    let fixture = r#"
source = "registry+https://example.com/index"
roots = [{"name": "known", "source": source}, {"name": "missing", "source": source}]
packages = [
    {"name": "known", "version": "1.0.0", "source": source, "dependencies": [{"name": "transit", "source": source}, {"name": "disabled", "source": source, "optional": True}]},
    {"name": "known", "version": "1.1.0", "source": source, "dependencies": [{"name": "unselected", "source": source}]},
    {"name": "transit", "version": "1.0.0", "source": source, "dependencies": [{"name": "leaf", "source": source}]},
]
locked = [{"name": "known", "version": "1.0.0", "source": source}]
available = {(name, source): True for name in ["known", "transit"]}
before = repr((roots, packages, locked, available))
answer = _cargo_resolve_versions(roots, packages, locked = locked, metadata_available = available, activate_features = True)
unchanged = before == repr((roots, packages, locked, available))
observed = [dict(request, version = "1.0.0") for request in answer["requests"]]
next_available = dict(available)
next_available.update({(request["name"], request["source"]): True for request in answer["requests"]})
complete = _cargo_resolve_versions(roots, packages + observed, locked = locked, metadata_available = next_available, activate_features = True)
result = repr((answer["status"], [request["name"] for request in answer["requests"]], complete["status"], [(package["name"], package["version"]) for package in complete.get("packages", [])], unchanged))
"#;
    let answer =
        eval_prelude_source_to_repr(format!("{}\n{fixture}", all_prelude_source())).unwrap();
    assert_eq!(
        answer,
        r#"("needs_metadata", ["missing", "leaf"], "resolved", [("known", "1.0.0"), ("leaf", "1.0.0"), ("missing", "1.0.0"), ("transit", "1.0.0")], True)"#
    );
}

#[test]
fn cargo_registry_discovers_active_siblings_in_one_metadata_round() {
    let fixture = r#"
source = "registry+https://example.com/index"
roots = [{"name": name, "source": origin} for name, origin in [
    ("git", "git+https://example.com/repo"),
    ("other", "registry+https://other.example.com/index"),
    ("known", source), ("right", source), ("left", source), ("left", source),
]]
available = {("known", source): True}
before = repr((roots, available))
answer = _cargo_resolve_versions(roots, [], metadata_available = available)
result = repr((answer["status"], answer["request"], answer["requests"], before == repr((roots, available))))
"#;
    let answer =
        eval_prelude_source_to_repr(format!("{}\n{fixture}", all_prelude_source())).unwrap();
    assert_eq!(
        answer,
        r#"("needs_metadata", {"name": "left", "source": "registry+https://example.com/index"}, [{"name": "left", "source": "registry+https://example.com/index"}, {"name": "right", "source": "registry+https://example.com/index"}], True)"#
    );
}

#[test]
fn cargo_registry_lazy_versions_replay_features_without_mutating_inputs() {
    let fixture = r#"
source = _CARGO_CRATES_IO_SOURCES[0]
def packages(name, versions):
    rows = [_json_encode(dict(v, name = name, cksum = "a" * 64)) for v in versions]
    return _cargo_registry_packages("\n".join(rows), source, name)

alias = {"name": "renamed", "package": "shared", "req": "1", "optional": True}
drivers = packages("driver", [
    {"vers": "1.0.0", "deps": [alias], "features": {"default": ["dep:renamed", "renamed/slow"]}},
    {"vers": "1.1.0", "deps": [{"name": "missing", "req": "1"}, alias], "features": {"default": ["dep:renamed", "renamed/fast"]}},
])
shared = packages("shared", [{"vers": "1.0.0", "deps": [{"name": "fast-leaf", "req": "1", "optional": True}], "features": {"fast": ["dep:fast-leaf"], "slow": []}}])
leaf = packages("fast-leaf", [{"vers": "1.0.0", "deps": []}])
root = {"name": "app", "version": "1.0.0", "source": "path+app", "workspace_member": True, "dependencies": [{"name": "driver", "req": "1", "source": source}]}
records = [root] + drivers + shared + leaf
before = repr(records)
answers = [_cargo_resolve_manifest_graph(records, [root], max_work = 100000, validated_registry = lazy) for lazy in [True, False, True]]
answer = answers[0]
result = repr((answers[0] == answers[1] and answers[0] == answers[2], repr(records) == before, answer["status"], [(p["name"], p["version"], p["features"], [d["slot"] for d in p["dependency_edges"]]) for p in answer["selection"]["packages"]]))
"#;
    let answer =
        eval_prelude_source_to_repr(format!("{}\n{fixture}", all_prelude_source())).unwrap();
    assert_eq!(
        answer,
        r#"(True, True, "resolved", [("app", "1.0.0", [], [0]), ("driver", "1.0.0", ["default"], [0]), ("shared", "1.0.0", ["slow"], [])])"#
    );
}

#[test]
fn cargo_registry_lazy_version_reports_the_dependency_that_exhausted_work() {
    let fixture = r#"
source = _CARGO_CRATES_IO_SOURCES[0]
row = _json_encode({"name": "driver", "vers": "1.0.0", "deps": [{"name": "leaf", "req": "^1" + " " * 1000}], "cksum": "a" * 64})
records = _cargo_selection_packages(_cargo_registry_packages(row, source, "driver"), [100000])
answer = _cargo_resolve_versions([{"name": "driver", "source": source}], records, activate_features = True, validated_registry = True, max_work = 500)
result = repr((answer["status"], answer["diagnostic"]["target"], answer["diagnostic"]["code"], answer["diagnostic"]["attribute"]))
"#;
    let answer =
        eval_prelude_source_to_repr(format!("{}\n{fixture}", all_prelude_source())).unwrap();
    assert_eq!(
        answer,
        r#"("limit", "leaf", "cargo.resolve.limit", "dependencies")"#
    );
}

#[test]
fn cargo_registry_reuses_platform_validation_in_reduced_rustix_history() {
    // Keep the repeated libc predicate from the registry history read by Helix.
    let target = concat!(
        r#"cfg(all(not(rustix_use_libc), not(miri), target_os = "linux", "#,
        r#"any(target_arch = "x86", all(target_arch = "x86_64", target_pointer_width = "64"), "#,
        r#"all(target_endian = "little", any(target_arch = "arm", all(target_arch = "aarch64", "#,
        r#"target_pointer_width = "64"), target_arch = "powerpc64", target_arch = "riscv64", "#,
        r#"target_arch = "mips", target_arch = "mips64")))))"#,
    );
    let text = ["0.38.0", "0.38.1", "0.38.2"]
        .map(|version| {
            json!({
                "name": "rustix", "vers": version, "cksum": "a".repeat(64),
                "deps": [{"name": "libc", "req": "^0.2", "target": target}],
                "features": {},
            })
            .to_string()
        })
        .join("\n");
    let packages: serde_json::Value = serde_json::from_str(
        &eval_prelude_source_to_repr(format!(
            "{}\nresult = _json_encode(_cargo_registry_packages({text:?}, \"https://github.com/rust-lang/crates.io-index\", \"rustix\", max_work = 3200))\n",
            all_prelude_source()
        )).unwrap()
    ).unwrap();
    assert_eq!(packages.as_array().unwrap().len(), 3);
    for package in packages.as_array().unwrap() {
        assert_eq!(package["dependencies"][0]["target"], target);
    }
}

#[test]
fn cargo_registry_platform_cache_preserves_validation_and_fatal_exhaustion() {
    let source = "https://github.com/rust-lang/crates.io-index";
    let target = "cfg(target_os = \"linux\")";
    let dependencies = [
        json!({"name": "libc", "req": "^0.2", "target": target}),
        json!({"name": "libc", "req": "^0.2", "target": target, "kind": "dev", "optional": true}),
        json!({"name": "libc", "req": "^0.2", "target": target, "features": [17]}),
        json!({"name": "libc", "req": "^0.2", "target": "cfg("}),
        json!({"name": "libc", "req": "^0.2", "target": "cfg("}),
        json!({"name": "libc", "req": "^0.2", "target": []}),
        json!({"name": "libc", "req": "^0.2", "target": {}}),
        json!({"name": "libc", "req": "^0.2", "target": target}),
    ];
    let text = dependencies.iter().enumerate().map(|(index, dependency)| {
        json!({"name": "example", "vers": format!("0.1.{index}"), "cksum": "a".repeat(64), "deps": [dependency], "features": {}}).to_string()
    }).collect::<Vec<_>>().join("\n");
    let packages: serde_json::Value = serde_json::from_str(
        &eval_prelude_source_to_repr(format!(
            "{}\nresult = _json_encode(_cargo_registry_packages({text:?}, {source:?}, \"example\"))\n",
            all_prelude_source()
        )).unwrap()
    ).unwrap();
    let versions = packages
        .as_array()
        .unwrap()
        .iter()
        .map(|package| package["version"].as_str().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(versions, ["0.1.0", "0.1.7"]);

    let predicate = format!("cfg(all({}))", vec!["target_os = \"linux\""; 20].join(","));
    let text = [
        json!({"name": "example", "vers": "0.1.0", "cksum": "a".repeat(64), "deps": [], "features": {}}),
        json!({"name": "example", "vers": "0.1.1", "cksum": "a".repeat(64), "deps": [{"name": "libc", "req": "^0.2", "target": predicate}], "features": {}}),
    ].map(|record| record.to_string()).join("\n");
    let max_work = text.len() + source.len() + "example".len() + 100;
    let error = eval_prelude_source_to_repr(format!(
        "{}\nresult = _cargo_registry_packages({text:?}, {source:?}, \"example\", max_work = {max_work})\n",
        all_prelude_source()
    )).unwrap_err();
    assert!(error.contains("work budget"), "{error}");
}

#[test]
fn cargo_registry_reuses_repeated_features_in_reduced_windows_history() {
    // crates.io windows 0.36.0, 0.36.1 and 0.37.0, reduced to Direct3D features.
    let features = json!({
        "Win32": [], "Win32_Graphics": ["Win32"],
        "Win32_Graphics_Direct3D": ["Win32_Graphics"],
        "Win32_Graphics_Direct3D10": ["Win32_Graphics"],
        "Win32_Graphics_Direct3D11": ["Win32_Graphics"],
        "Win32_Graphics_Direct3D11on12": ["Win32_Graphics"],
        "Win32_Graphics_Direct3D12": ["Win32_Graphics"],
        "Win32_Graphics_Direct3D9": ["Win32_Graphics"],
        "Win32_Graphics_Direct3D9on12": ["Win32_Graphics"],
        "Win32_Graphics_Direct3D_Dxc": ["Win32_Graphics_Direct3D"],
        "Win32_Graphics_Direct3D_Fxc": ["Win32_Graphics_Direct3D"]
    });
    let text = [
        (
            "0.36.0",
            "36e5436ab30c3d1422272fc6f7b5e7d46e93c94bfca83be808404df9ea5bea76",
        ),
        (
            "0.36.1",
            "e53b97a83176b369b0eb2fd8158d4ae215357d02df9d40c1e1bf1879c5482c80",
        ),
        (
            "0.37.0",
            "57b543186b344cc61c85b5aab0d2e3adf4e0f99bc076eff9aa5927bcc0b8a647",
        ),
    ]
    .map(|(version, checksum)| {
        json!({
            "name": "windows", "vers": version, "cksum": checksum,
            "deps": [], "features": features,
        })
        .to_string()
    })
    .join("\n");
    let packages: serde_json::Value = serde_json::from_str(
        &eval_prelude_source_to_repr(format!(
            "{}\nresult = _json_encode(_cargo_registry_packages({text:?}, \"https://github.com/rust-lang/crates.io-index\", \"windows\", max_work = 4000))\n",
            all_prelude_source()
        )).unwrap()
    ).unwrap();
    assert_eq!(packages.as_array().unwrap().len(), 3);
    for package in packages.as_array().unwrap() {
        assert_eq!(package["features"], features);
    }
}

fn registry_packages(text: &str, source: &str, name: &str) -> serde_json::Value {
    serde_json::from_str(
        &eval_prelude_source_to_repr(format!(
            "{}\nresult = _json_encode(_cargo_registry_packages({text:?}, {source:?}, {name:?}))\n",
            all_prelude_source()
        ))
        .unwrap(),
    )
    .unwrap()
}

#[test]
fn cargo_registry_compact_index_rejects_an_oversized_row_before_decoding() {
    let error = eval_prelude_source_to_repr(format!(
        "{}\ntext = '{{\"future\":[' + '[0],' * 140000 + '0]}}'\nresult = _cargo_registry_packages(text, 'https://example.invalid/index', 'leaf', compact = True)\n",
        all_prelude_source()
    ))
    .unwrap_err();
    assert!(error.contains("row exceeds its size limit"), "{error}");
}

#[test]
fn cargo_registry_compact_index_bounds_cumulative_normalization() {
    let error = eval_prelude_source_to_repr(format!(
        "{}\nrows = [_json_encode({{'name': 'leaf', 'vers': '1.0.' + str(patch), 'deps': [{{'name': 'dep', 'req': '>=1.0.0, <2.0.0'}}], 'cksum': 'a' * 64}}) for patch in range(20)]\nresult = _cargo_registry_packages('\\n'.join(rows), 'https://example.invalid/index', 'leaf', max_work = 256, compact = True)\n",
        all_prelude_source()
    ))
    .unwrap_err();
    assert!(
        error.contains("normalization exhausted its work budget"),
        "{error}"
    );
}

#[test]
fn cargo_registry_compact_index_bounds_repeated_header_metadata() {
    let error = eval_prelude_source_to_repr(format!(
        "{}\nrows = [_json_encode({{'name': 'leaf', 'vers': '1.0.' + str(patch), 'deps': [], 'cksum': 'a' * 64}}) for patch in range(1100)]\nsource = 'sparse+https://example.invalid/' + 'x' * 16384 + '/'\nresult = _cargo_registry_packages('\\n'.join(rows), source, 'leaf', max_work = 2000000, compact = True)\n",
        all_prelude_source()
    ))
    .unwrap_err();
    assert!(
        error.contains("exceeds its compact metadata limit"),
        "{error}"
    );
}

#[test]
fn cargo_registry_cached_features_preserve_context_and_value_ownership() {
    let mut entries = Vec::new();
    for (version, dependencies, features) in [
        ("1.0.0", json!([]), json!({"enable": ["dep:codec"]})),
        (
            "1.0.1",
            json!([{"name": "codec", "req": "1", "optional": true}]),
            json!({"enable": ["dep:codec"]}),
        ),
        (
            "1.0.2",
            json!([{"name": "codec", "req": "1"}]),
            json!({"enable": ["dep:codec"]}),
        ),
        (
            "1.0.3",
            json!([]),
            json!({"enable": ["missing"], "missing": []}),
        ),
        ("1.0.4", json!([]), json!({"enable": ["missing"]})),
        ("1.0.5", json!([]), json!({"enable": []})),
        ("1.0.6", json!([]), json!({"enable": ["missing"]})),
    ] {
        entries.push(json!({"name": "driver", "vers": version, "cksum": "a".repeat(64), "deps": dependencies, "features": features}).to_string());
    }
    let text = entries.join("\n");
    let packages = registry_packages(&text, "https://example.invalid/index", "driver");
    assert_eq!(
        packages
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["version"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["1.0.1", "1.0.3", "1.0.5"]
    );
    let answer = eval_prelude_source_to_repr(format!(
        "{}\npackages = _cargo_registry_packages({text:?}, \"https://example.invalid/index\", \"driver\")\npackages[0][\"features\"][\"enable\"].append(\"changed\")\nresult = repr(packages[1][\"features\"][\"enable\"])\n",
        all_prelude_source(), text = format!("{}\n{}", entries[1], entries[1].replace("1.0.1", "1.0.7"))
    )).unwrap();
    assert_eq!(answer, "[\"dep:codec\"]");
}

#[test]
fn cargo_registry_preserves_aliases_features_and_registry_source_identity() {
    let text = json!({
        "name": "driver", "vers": "1.0.0", "cksum": "a".repeat(64), "v": 2,
        "deps": [
            {"name": "codec", "package": "implementation", "req": "1", "optional": true, "default_features": false, "features": ["base"]},
            {"name": "tool", "req": "2", "kind": "build", "target": "cfg(unix)", "registry": "https://github.com/rust-lang/crates.io-index"},
            {"name": "test", "req": "3", "kind": "dev", "registry": "sparse+https://private.invalid/index/"}
        ],
        "features": {"enable": ["dep:codec"]},
        "features2": {"enable": ["codec?/fast"]},
        "rust_version": "1.85", "links": "native", "yanked": true
    }).to_string();
    let packages = registry_packages(&text, "sparse+https://private.invalid/index/", "driver");
    let package = &packages[0];
    assert_eq!(package["source"], "sparse+https://private.invalid/index/");
    assert_eq!(package["checksum"], "a".repeat(64));
    assert_eq!(
        package["features"]["enable"],
        json!(["dep:codec", "codec?/fast"])
    );
    assert!(package["features"].get("codec").is_none());
    assert_eq!(package["rust_version"], "1.85");
    assert_eq!(package["links"], "native");
    assert_eq!(package["yanked"], true);
    let deps = package["dependencies"].as_array().unwrap();
    assert_eq!(deps[0]["name"], "implementation");
    assert_eq!(deps[0]["rename"], "codec");
    assert_eq!(deps[0]["source"], package["source"]);
    assert_eq!(deps[0]["uses_default_features"], false);
    assert_eq!(deps[0]["features"], json!(["base"]));
    assert_eq!(
        deps[1]["source"],
        "registry+https://github.com/rust-lang/crates.io-index"
    );
    assert_eq!(deps[1]["kind"], "build");
    assert_eq!(deps[1]["target"], "cfg(unix)");
    assert_eq!(deps[1]["uses_default_features"], true);
    assert_eq!(deps[2]["source"], package["source"]);
    assert_eq!(deps[2]["kind"], "dev");
    let crates_io = registry_packages(
        &json!({"name":"driver", "vers":"1.0.0", "deps":[], "cksum":"a".repeat(64)}).to_string(),
        "sparse+https://index.crates.io/",
        "driver",
    );
    assert_eq!(
        crates_io[0]["source"],
        "registry+https://github.com/rust-lang/crates.io-index"
    );
    let source = "registry+https://example.invalid/index";
    let driver = json!({"name":"driver","vers":"1.0.0","deps":[{"name":"","package":"real","req":"1","optional":true}],"features":{"enable":["dep:"]},"cksum":"a".repeat(64)});
    let real = json!({"name":"real","vers":"1.0.0","deps":[],"cksum":"b".repeat(64)});
    let answer: serde_json::Value = serde_json::from_str(&eval_prelude_source_to_repr(format!(
        "{}\npackages = _cargo_registry_packages({:?}, {source:?}, \"driver\") + _cargo_registry_packages({:?}, {source:?}, \"real\")\nresult = _json_encode(_cargo_resolve_versions([{{\"name\":\"driver\",\"source\":{source:?},\"req\":\"1\",\"features\":[\"enable\"]}}], _cargo_selection_packages(packages, [100000]), activate_features = True))\n",
        all_prelude_source(), driver.to_string(), real.to_string()
    )).unwrap()).unwrap();
    assert_eq!(answer["status"], "resolved", "{answer}");
    assert_eq!(
        answer["packages"][0]["dependencies"],
        json!([["real", "1.0.0", source]])
    );
}

#[cfg(unix)]
#[test]
#[allow(clippy::too_many_lines)]
fn cargo_registry_native_index_selects_the_same_versions_and_feature_closure() {
    use sha2::{Digest, Sha256};

    let root = TempDir::new().unwrap();
    let index = root.path().join("index");
    let archives = root.path().join("archives");
    std::fs::create_dir_all(&index).unwrap();
    std::fs::create_dir_all(&archives).unwrap();
    let source = format!("registry+file://{}", index.display());
    let mut entries = Vec::new();
    for (name, features, dependencies) in [
        (
            "driver",
            "[features]\nenable=['dep:codec','codec?/fast']\n",
            "[dependencies]\ncodec={package='implementation',version='1',optional=true,default-features=false,features=['base']}\n",
        ),
        ("implementation", "[features]\nbase=[]\nfast=[]\n", ""),
    ] {
        let directory = format!("{name}-1.0.0");
        let path = root.path().join(&directory);
        std::fs::create_dir_all(path.join("src")).unwrap();
        std::fs::write(path.join("src/lib.rs"), "").unwrap();
        std::fs::write(path.join("Cargo.toml"), format!("[package]\nname={name:?}\nversion='1.0.0'\nedition='2021'\n{features}{dependencies}")).unwrap();
        let archive = archives.join(format!("{directory}.crate"));
        assert!(
            Command::new("tar")
                .current_dir(root.path())
                .arg("-czf")
                .arg(&archive)
                .arg(&directory)
                .status()
                .unwrap()
                .success()
        );
        let checksum = hex::encode(Sha256::digest(std::fs::read(&archive).unwrap()));
        let entry = if name == "driver" {
            json!({"name":name,"vers":"1.0.0","cksum":checksum,"v":2,"yanked":false,
                "deps":[{"name":"codec","package":"implementation","req":"1","kind":"future","optional":true,"default_features":false,"features":["base", ""]}],
                "features":{"enable":["dep:codec"]},"features2":{"enable":["codec?/fast"]},"pubtime":"2000- 2-29T23:59:60Z"})
        } else {
            json!({"name":name,"vers":"1.0.0","cksum":checksum,"v":null,"yanked":null,"deps":[],"features2":null,"features":{"base":[],"fast":[]},"pubtime":"-001-02-28T00:00:00Z"})
        };
        let mut text = format!("{entry}\n");
        if name == "driver" {
            let mut future = entry.clone();
            future["vers"] = json!("1.9.0");
            future["v"] = json!(99);
            writeln!(text, "{future}").unwrap();
            text += "{invalid JSON\nnull\n[]\n";
            for (index, (field, value)) in [
                ("features", json!("bad")),
                ("yanked", json!("false")),
                ("rust_version", json!("^1.80")),
                ("pubtime", json!(false)),
                ("pubtime", json!("not-a-timestamp")),
                ("pubtime", json!("1900-02-29T19:30:12Z")),
                ("pubtime", json!("2025-11-12T19:30:61Z")),
                ("pubtime", json!("9999-12-30T22:00:01Z")),
                ("pubtime", json!("9999-12-31T00:00:00Z")),
                ("deps", json!([{"name":"broken", "req":">=wat"}])),
                (
                    "deps",
                    json!([{"name":"broken", "req":"1", "target":"cfg(unix,,)"}]),
                ),
                (
                    "deps",
                    json!([{"name":"broken", "req":"1", "kind":"dev", "optional":true}]),
                ),
                (
                    "deps",
                    json!([{"name":"broken", "req":"1", "public":"true"}]),
                ),
                ("deps", json!([{"name":"broken", "req":"1", "lib":null}])),
                (
                    "deps",
                    json!([{"name":"broken", "req":"1", "bindep_target":false}]),
                ),
                (
                    "deps",
                    json!([{"name":"broken", "req":"1", "registry":"https://[broken"}]),
                ),
            ]
            .into_iter()
            .enumerate()
            {
                let mut invalid = entry.clone();
                invalid["vers"] = json!(format!("1.{}.0", index + 1));
                invalid["features"] = json!({"enable":[]});
                invalid["features2"] = json!({});
                invalid[field] = value;
                writeln!(text, "{invalid}").unwrap();
            }
            writeln!(text,
                "{{\"name\":\"driver\",\"vers\":\"1.99.0\",\"deps\":[],\"cksum\":{checksum:?},\"features\":{{\"enable\":[]}},\"yanked\":true,\"yanked\":false}}"
            ).unwrap();
            writeln!(text,
                "{{\"name\":\"driver\",\"vers\":\"1.98.0\",\"deps\":[{{\"name\":\"broken\",\"req\":\"1\",\"optional\":true,\"optional\":false}}],\"cksum\":{checksum:?},\"features\":{{\"enable\":[]}}}}"
            ).unwrap();
            for (version, value) in [("1.97.0", "false"), ("1.96.0", "[false]")] {
                writeln!(text,
                    "{{\"name\":\"driver\",\"vers\":{version:?},\"deps\":[],\"cksum\":{checksum:?},\"features\":{{\"enable\":{value},\"enable\":[]}}}}"
                ).unwrap();
            }
        } else {
            text = format!(
                "{},\"extension\":true,\"extension\":false}}\n",
                entry.to_string().trim_end_matches('}')
            )
            .replace("\"base\":[]", "\"base\":[\"missing\"],\"base\":[]");
        }
        let relative = format!("{}/{}/{name}", &name[..2], &name[2..4]);
        let path = index.join(relative);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, &text).unwrap();
        entries.push((name, text));
    }
    std::fs::write(
        index.join("config.json"),
        json!({"dl":format!("file://{}/{{crate}}-{{version}}.crate",archives.display())})
            .to_string(),
    )
    .unwrap();
    for args in [
        vec!["init", "--quiet"],
        vec!["add", "."],
        vec![
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=fixture@example.invalid",
            "commit",
            "--quiet",
            "-m",
            "fixture",
        ],
    ] {
        assert!(Command::new("git")
            .current_dir(&index)
            .args(args)
            .status()
            .unwrap()
            .success());
    }
    let app = root.path().join("app");
    std::fs::create_dir_all(app.join("src")).unwrap();
    std::fs::create_dir_all(app.join(".cargo")).unwrap();
    std::fs::write(app.join("src/lib.rs"), "").unwrap();
    std::fs::write(app.join("Cargo.toml"), "[package]\nname='app'\nversion='1.0.0'\nedition='2021'\n[dependencies]\ndriver={version='1',registry='fixture',features=['enable'],default-features=false}\n").unwrap();
    std::fs::write(
        app.join(".cargo/config.toml"),
        format!("[registries.fixture]\nindex='file://{}'\n", index.display()),
    )
    .unwrap();
    let native = Command::new("cargo")
        .current_dir(&app)
        .args(["metadata", "--format-version", "1"])
        .env("CARGO_HOME", root.path().join("home"))
        .output()
        .unwrap();
    assert!(
        native.status.success(),
        "{}",
        String::from_utf8_lossy(&native.stderr)
    );
    let metadata: serde_json::Value = serde_json::from_slice(&native.stdout).unwrap();
    let packages = entries
        .iter()
        .flat_map(|(name, text)| {
            registry_packages(text, &source, name)
                .as_array()
                .unwrap()
                .clone()
        })
        .collect::<Vec<_>>();
    assert_eq!(
        packages.len(),
        2,
        "unknown schemas must not become candidates"
    );
    let answer: serde_json::Value = serde_json::from_str(&eval_prelude_source_to_repr(format!(
        "{}\npackages = _cargo_selection_packages(json_decode({:?}), [100000])\nresult = _json_encode(_cargo_resolve_versions([{{\"name\":\"driver\",\"source\":{source:?},\"req\":\"1\",\"features\":[\"enable\"],\"default_features\":False}}], packages, activate_features = True))\n",
        all_prelude_source(), json!(packages).to_string(),
    )).unwrap()).unwrap();
    assert_eq!(answer["status"], "resolved", "{answer}");
    let mut expected = metadata["resolve"]["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|node| {
            let package = metadata["packages"]
                .as_array()
                .unwrap()
                .iter()
                .find(|package| package["id"] == node["id"])
                .unwrap();
            (package["source"] != serde_json::Value::Null).then(|| {
                (
                    package["name"].clone(),
                    package["version"].clone(),
                    node["features"].clone(),
                )
            })
        })
        .collect::<Vec<_>>();
    expected.sort_by_key(|(name, _, _)| name.to_string());
    let actual = answer["packages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|package| {
            (
                package["name"].clone(),
                package["version"].clone(),
                package["features"].clone(),
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(actual, expected);
    let encoded: String = serde_json::from_str(&eval_prelude_source_to_repr(format!(r#"
{}
selected = json_decode({:?})["packages"]
candidates = json_decode({:?})
ids = {{_cargo_solver_identity(package): str(index) for index, package in enumerate(selected)}}
checksums = {{_cargo_solver_identity(package): package["checksum"] for package in candidates}}
locked = [dict(package, id = ids[_cargo_solver_identity(package)], checksum = checksums[_cargo_solver_identity(package)], dependencies = [ids[tuple(dependency)] for dependency in package["dependencies"]]) for package in selected]
locked.append({{"id":"app", "name":"app", "version":"1.0.0", "source":"", "dependencies":[ids[("driver", "1.0.0", {source:?})]]}})
result = _json_encode(_cargo_lock_encode(locked))
"#, all_prelude_source(), answer.to_string(), json!(packages).to_string())).unwrap()).unwrap();
    let native_lock: toml::Value =
        toml::from_str(&std::fs::read_to_string(app.join("Cargo.lock")).unwrap()).unwrap();
    assert_eq!(
        toml::from_str::<toml::Value>(&encoded).unwrap(),
        native_lock
    );
    std::fs::write(app.join("Cargo.lock"), &encoded).unwrap();
    let replay = Command::new("cargo")
        .current_dir(&app)
        .args(["metadata", "--offline", "--locked", "--format-version", "1"])
        .env("CARGO_HOME", root.path().join("home"))
        .output()
        .unwrap();
    assert!(
        replay.status.success(),
        "{}",
        String::from_utf8_lossy(&replay.stderr)
    );
    assert_eq!(
        std::fs::read_to_string(app.join("Cargo.lock")).unwrap(),
        encoded
    );
}

#[test]
fn cargo_registry_rejects_untrusted_shapes_and_bounds_the_input() {
    let valid = json!({"name":"driver", "vers":"1.0.0", "deps":[], "cksum":"a".repeat(64)});
    assert_eq!(
        registry_packages(
            "[]\nnull\n{invalid",
            "https://example.invalid/index",
            "driver"
        ),
        json!([])
    );
    for entry in [
        json!({"name":"different", "vers":"1.0.0", "deps":[], "cksum":"a".repeat(64)}),
        json!({"name":"driver", "vers":"1.0.0", "deps":[], "cksum":"not-a-digest"}),
        json!({"name":"driver", "vers":"1.0.0", "deps":[{"name":"foo","req":"1","kind":false}], "cksum":"a".repeat(64)}),
        json!({"name":"driver", "vers":"1.0.0", "deps":[{"name":"foo","req":"1","optional":"false"}], "cksum":"a".repeat(64)}),
        json!({"name":"driver", "vers":"1.0.0", "deps":[{"name":"foo","req":"1","public":"true"}], "cksum":"a".repeat(64)}),
        json!({"name":"driver", "vers":"1.0.0", "deps":[{"name":"foo","req":"1","lib":null}], "cksum":"a".repeat(64)}),
        json!({"name":"driver", "vers":"1.0.0", "deps":[{"name":"foo","req":"1","bindep_target":false}], "cksum":"a".repeat(64)}),
        json!({"name":"driver", "vers":"1.0.0", "deps":[], "features":{"x":[false]}, "cksum":"a".repeat(64)}),
        json!({"name":"driver", "vers":"1.0.0", "deps":[], "pubtime":false, "cksum":"a".repeat(64)}),
        json!({"name":"driver", "vers":"1.0.0", "deps":[], "pubtime":"not-a-timestamp", "cksum":"a".repeat(64)}),
    ] {
        assert_eq!(
            registry_packages(
                &entry.to_string(),
                "https://example.invalid/index",
                "driver"
            ),
            json!([]),
            "accepted {entry}"
        );
    }
    let duplicate = format!("{valid}\n{valid}\n");
    let result = eval_prelude_source_to_repr(format!(
        "{}\nresult = repr(_cargo_registry_packages({duplicate:?}, \"registry+https://example.invalid/index\", \"driver\"))\n",
        all_prelude_source()
    ));
    assert!(result.unwrap_err().contains("repeats version"));
    let result = eval_prelude_source_to_repr(format!(
        "{}\nresult = repr(_cargo_registry_packages({:?}, \"registry+https://example.invalid/index\", \"driver\", max_work = 100))\n",
        all_prelude_source(),
        valid.to_string()
    ));
    assert!(result.unwrap_err().contains("work budget"));
    let newer = json!({"name":"driver", "vers":"1.1.0", "deps":[], "cksum":"b".repeat(64)});
    let forward = registry_packages(
        &format!("{valid}\n{newer}\n"),
        "https://example.invalid/index",
        "driver",
    );
    let backward = registry_packages(
        &format!("{newer}\n{valid}\n"),
        "https://example.invalid/index",
        "driver",
    );
    assert_eq!(forward, backward);
    let newer = newer.to_string();
    let limited = [
        newer.trim_end_matches('}'),
        ",\"",
        &"k".repeat(60000),
        "\":{",
        &["\"x\":0"; 400].join(","),
        "}}",
    ]
    .concat();
    let result = eval_prelude_source_to_repr(format!(
        "{}\nresult = repr(_cargo_registry_packages({:?}, \"https://example.invalid/index\", \"driver\"))\n",
        all_prelude_source(),
        format!("{valid}\n{limited}")
    ));
    assert!(
        result.is_err(),
        "resource limits must not silently select an older release"
    );
}

#[test]
fn cargo_registry_normalizes_native_source_spellings_without_merging_protocols() {
    let entry = json!({"name":"driver", "vers":"1.0.0", "deps":[{"name":"foo","req":"1","registry":"https://PRIVATE.invalid:443/index"}], "cksum":"a".repeat(64)}).to_string();
    let packages = registry_packages(
        &entry,
        "registry+https://private.invalid/index.git/",
        "driver",
    );
    assert_eq!(
        packages[0]["source"],
        packages[0]["dependencies"][0]["source"]
    );
    assert_eq!(
        packages[0]["source"],
        "registry+https://private.invalid/index"
    );
    let sparse = registry_packages(&entry, "sparse+https://private.invalid/index/", "driver");
    assert_ne!(sparse[0]["source"], packages[0]["source"]);
    let github = registry_packages(
        &entry,
        "registry+http://github.com/RUST-LANG/crates.io-index.git/",
        "driver",
    );
    assert_eq!(
        github[0]["source"],
        "registry+https://github.com/rust-lang/crates.io-index"
    );
    let github_port = registry_packages(&entry, "http://github.com:443/Org/Index.git", "driver");
    let github_default = registry_packages(&entry, "https://github.com/Org/Index", "driver");
    assert_eq!(github_port[0]["source"], github_default[0]["source"]);
    let github_other = registry_packages(&entry, "https://github.com:8443/Org/Index", "driver");
    assert_ne!(github_other[0]["source"], github_default[0]["source"]);
    let sparse_git =
        registry_packages(&entry, "sparse+https://github.com/Org/Index.git/", "driver");
    assert_eq!(
        sparse_git[0]["source"],
        "sparse+https://github.com/Org/Index.git/"
    );
    for source in [
        "sparse+https://github.com/Org/Index.git/",
        "sparse+https://private.invalid/Org/Index.git/",
    ] {
        let mixed = source.replacen("sparse+", "SPARSE+", 1);
        assert_eq!(
            registry_packages(&entry, &mixed, "driver")[0]["source"],
            source
        );
    }
    let first =
        json!({"name":"driver", "vers":"1.0.0+first", "deps":[], "cksum":"a".repeat(64), "v":0});
    let second = json!({"name":"driver", "vers":"1.0.0+second", "deps":[], "cksum":"a".repeat(64)});
    assert_eq!(
        registry_packages(
            &format!("{first}\n{second}"),
            "registry+https://example.invalid/index",
            "driver"
        )
        .as_array()
        .unwrap()
        .len(),
        2
    );
}

#[test]
fn cargo_registry_admission_matches_native_timestamps_and_feature_aliases() {
    let cases = [
        ("2000-02-29T23:59:60Z", true),
        ("2000- 2-29T23:59:60Z", true),
        ("2000-\x0c2-29T23:59:60Z", true),
        ("2000-\x0b2-29T23:59:60Z", false),
        ("-001-02-28T00:00:00Z", true),
        ("+001-02-28T00:00:00Z", true),
        ("9999-12-30T22:00:00Z", true),
        ("9999-12-30T22:00:01Z", false),
        ("9999-12-31T00:00:00Z", false),
        ("-9999-1-02T01:59:59Z", true),
        ("-9999-1-02T01:59:58Z", false),
        ("1900-02-29T00:00:00Z", false),
        ("2000-02-30T00:00:00Z", false),
        ("2000-00-01T00:00:00Z", false),
        ("2000-01-01T24:00:00Z", false),
        ("2000-01-01T23:60:00Z", false),
        ("2000-01-01T23:59:61Z", false),
        ("2000-01-01T23:59:59+00:00", false),
    ];
    let mut entries = cases.map(|(time, _)| {
        json!({"name":"driver", "vers":"1.0.0", "deps":[], "cksum":"a".repeat(64), "pubtime":time}).to_string()
    }).to_vec();
    let mut expected = cases.map(|(_, valid)| valid).to_vec();
    for (alias, features, valid) in [
        ("", json!({}), false),
        ("", json!({"enable":["dep:"]}), true),
        ("a/b", json!({"enable":["dep:a/b"]}), false),
    ] {
        entries.push(json!({"name":"driver", "vers":"1.0.0", "deps":[{"name":alias,"package":"real","req":"1","optional":true}], "cksum":"a".repeat(64), "features":features}).to_string());
        expected.push(valid);
    }
    let actual: serde_json::Value = serde_json::from_str(
        &eval_prelude_source_to_repr(format!(
            "{}\nresult = _json_encode([len(_cargo_registry_packages(text, \"https://example.invalid/index\", \"driver\")) == 1 for text in json_decode({:?})])\n",
            all_prelude_source(), json!(entries).to_string()
        )).unwrap()
    ).unwrap();
    let root = TempDir::new().unwrap();
    let index = root.path().join("index");
    std::fs::create_dir_all(index.join("dr/iv")).unwrap();
    std::fs::write(
        index.join("config.json"),
        r#"{"dl":"https://example.invalid"}"#,
    )
    .unwrap();
    std::fs::create_dir_all(index.join("re/al")).unwrap();
    std::fs::write(
        index.join("re/al/real"),
        json!({"name":"real","vers":"1.0.0","deps":[],"cksum":"b".repeat(64)}).to_string(),
    )
    .unwrap();
    for args in [
        vec!["init", "--quiet"],
        vec!["config", "user.name", "Fixture"],
        vec!["config", "user.email", "fixture@example.invalid"],
    ] {
        assert!(Command::new("git")
            .current_dir(&index)
            .args(args)
            .status()
            .unwrap()
            .success());
    }
    std::fs::create_dir_all(root.path().join("src")).unwrap();
    std::fs::write(root.path().join("src/lib.rs"), "").unwrap();
    std::fs::write(root.path().join("Cargo.toml"), "[package]\nname='app'\nversion='1.0.0'\nedition='2021'\n[dependencies]\ndriver={version='1',registry='fixture'}\n").unwrap();
    std::fs::create_dir_all(root.path().join(".cargo")).unwrap();
    std::fs::write(
        root.path().join(".cargo/config.toml"),
        format!("[registries.fixture]\nindex='file://{}'\n", index.display()),
    )
    .unwrap();
    for (case, (entry, valid)) in entries.into_iter().zip(&expected).enumerate() {
        std::fs::write(index.join("dr/iv/driver"), &entry).unwrap();
        for args in [vec!["add", "."], vec!["commit", "--quiet", "-m", "fixture"]] {
            assert!(Command::new("git")
                .current_dir(&index)
                .args(args)
                .status()
                .unwrap()
                .success());
        }
        let native = Command::new("cargo")
            .current_dir(root.path())
            .arg("generate-lockfile")
            .env("CARGO_HOME", root.path().join(format!("home-{case}")))
            .output()
            .unwrap();
        assert_eq!(
            native.status.success(),
            *valid,
            "{entry}: {}",
            String::from_utf8_lossy(&native.stderr)
        );
    }
    assert_eq!(actual, json!(expected));
}
