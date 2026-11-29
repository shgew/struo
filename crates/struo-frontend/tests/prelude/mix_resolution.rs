#![cfg(unix)]

use super::{all_prelude_source, eval_prelude_string_function_in};
use serde_json::Value;
use std::process::Command;
use tempfile::TempDir;

#[test]
#[allow(clippy::too_many_lines)]
fn mix_reads_hex_closure_without_sources_and_rejects_a_stale_lock() {
    let workspace = TempDir::new().unwrap();
    let root = workspace.path();
    std::fs::write(
        root.join("mix.exs"),
        r#"defmodule Demo.MixProject do
  use Mix.Project
  def project, do: [app: :demo, version: "0.1.0", deps: [
    {:parent, "~> 1.0", hex: :parent_package, repo: :hexpm, manager: :rebar3},
    {:optional_child, "~> 2.0", only: :test}
  ]]
end
"#,
    )
    .unwrap();
    let lock = r#"%{
  parent: {:hex, :parent_package, "1.2.0", "inner", [:mix], [
    {:child, "~> 3.0", [hex: :child, repo: "hexpm", optional: false]},
    {:optional_child, "~> 2.0", [hex: :optional_child, repo: "hexpm", optional: true]}
  ], "hexpm", "outer"},
  child: {:hex, :child, "3.1.0", "inner", [:rebar3], [], "hexpm", "outer"},
  optional_child: {:hex, :optional_child, "2.4.0", "inner", nil, [], "hexpm"}
}
"#;
    std::fs::write(root.join("mix.lock"), lock).unwrap();
    std::fs::write(
        root.join("reader.exs"),
        eval_prelude_string_function_in(all_prelude_source(), "_mix_lock_reader_source", "()")
            .unwrap(),
    )
    .unwrap();
    let read = || {
        let output = Command::new("elixir")
            .arg(root.join("reader.exs"))
            .args([
                root.join("mix.exs"),
                root.join("mix.lock"),
                root.to_path_buf(),
            ])
            .args(["dev", "test"])
            .env("MIX_HOME", root.join("empty-mix"))
            .env("MIX_ARCHIVES", root.join("empty-archives"))
            .env("HEX_HOME", root.join("empty-hex"))
            .env("HEX_OFFLINE", "true")
            .env("ERL_FLAGS", "+S 2:2")
            .current_dir(root)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        serde_json::from_slice::<Value>(&output.stdout).unwrap()
    };
    let graph = read();
    let dependencies = |env: &str| {
        graph["environments"][env]["dependencies"]
            .as_array()
            .unwrap_or_else(|| panic!("{graph}"))
            .iter()
            .map(|dep| dep["app"].as_str().unwrap().to_owned())
            .collect::<Vec<_>>()
    };
    assert_eq!(dependencies("dev"), ["child", "parent"]);
    assert_eq!(dependencies("test"), ["child", "optional_child", "parent"]);
    let dev = graph["environments"]["dev"]["dependencies"]
        .as_array()
        .unwrap();
    assert_eq!(dev[0]["manager"], "rebar3");
    assert_eq!(dev[1]["manager"], "rebar3");
    assert_eq!(dev[1]["dependencies"], serde_json::json!(["child"]));
    assert_eq!(
        graph["environments"]["test"]["dependencies"][2]["dependencies"],
        serde_json::json!(["child", "optional_child"])
    );
    assert!(!root.join("deps").exists(), "graph loading fetched sources");
    assert_eq!(
        std::fs::read_to_string(root.join("mix.lock")).unwrap(),
        lock
    );

    for (old, new, app) in [
        ("\"1.2.0\"", "\"4.0.0\"", "parent"),
        ("\"3.1.0\"", "\"5.0.0\"", "child"),
        (
            ":parent_package, \"1.2.0\"",
            ":wrong_package, \"1.2.0\"",
            "parent",
        ),
    ] {
        std::fs::write(root.join("mix.lock"), lock.replace(old, new)).unwrap();
        let stale = read();
        let error = stale["environments"]["dev"]["error"].as_str().unwrap();
        assert!(
            error.contains(app) && error.contains("mix deps.get"),
            "{error}"
        );
    }

    std::fs::write(
        root.join("mix.exs"),
        r#"defmodule Demo.MixProject do
  use Mix.Project
  def project, do: [app: :demo, version: "0.1.0", deps: [
    {:parent, "~> 1.0", hex: :parent_package},
    {:other_alias, "~> 1.0", hex: :parent_package}
  ]]
end
"#,
    )
    .unwrap();
    let conflicting = lock.replace(
        "  parent:",
        "  other_alias: {:hex, :parent_package, \"1.2.0\", \"inner\", [:mix], [], \"hexpm\", \"outer\"},\n  parent:",
    );
    std::fs::write(root.join("mix.lock"), conflicting).unwrap();
    let rejected = read();
    let error = rejected["environments"]["dev"]["error"].as_str().unwrap();
    assert!(
        error.contains("parent_package") && error.contains("mix deps.get"),
        "{error}"
    );

    std::fs::write(
        root.join("mix.exs"),
        "defmodule Demo.MixProject do\n  use Mix.Project\n  def project, do: [app: :demo, version: \"0.1.0\", deps: [{:parent, \"~> 1.0\"}, {:bar, \"~> 1.0\", hex: :shared}]]\nend\n",
    )
    .unwrap();
    std::fs::write(
        root.join("mix.lock"),
        r#"%{
  parent: {:hex, :parent, "1.2.0", "inner", [:mix], [
    {:foo, "~> 2.0", [hex: :shared, repo: "hexpm", optional: true]}
  ], "hexpm", "outer"},
  bar: {:hex, :shared, "1.2.0", "inner", [:mix], [], "hexpm", "outer"}
}
"#,
    )
    .unwrap();
    let optional_alias = read();
    let error = optional_alias["environments"]["dev"]["error"]
        .as_str()
        .unwrap_or_else(|| panic!("optional package constraint was lost: {optional_alias}"));
    assert!(error.contains("shared") && error.contains("mix deps.get"));

    let manifest = std::fs::read_to_string(root.join("mix.exs")).unwrap();
    let optional_lock = std::fs::read_to_string(root.join("mix.lock")).unwrap();
    std::fs::write(
        root.join("mix.exs"),
        manifest.replace("hex: :shared", "hex: :shared, override: true"),
    )
    .unwrap();
    std::fs::write(
        root.join("mix.lock"),
        optional_lock.replace("{:foo,", "{:bar,"),
    )
    .unwrap();
    let overridden = read();
    assert!(
        overridden["environments"]["dev"]["error"].is_null(),
        "{overridden}"
    );

    std::fs::create_dir_all(root.join("alias-local")).unwrap();
    std::fs::write(
        root.join("alias-local/mix.exs"),
        "defmodule Foo.MixProject do\n  use Mix.Project\n  def project, do: [app: :foo, version: \"0.1.0\"]\nend\n",
    )
    .unwrap();
    std::fs::write(
        root.join("mix.exs"),
        manifest.replace(
            "deps: [",
            "deps: [{:foo, path: \"alias-local\", override: true}, ",
        ),
    )
    .unwrap();
    std::fs::write(root.join("mix.lock"), optional_lock).unwrap();
    let path_override = read();
    let error = path_override["environments"]["dev"]["error"]
        .as_str()
        .unwrap_or_else(|| panic!("path override hid conflicting aliases: {path_override}"));
    assert!(error.contains("shared") && error.contains("mix deps.get"));

    std::fs::create_dir_all(root.join("local")).unwrap();
    std::fs::create_dir_all(root.join("deps/foo")).unwrap();
    std::fs::write(
        root.join("mix.exs"),
        r#"defmodule Demo.MixProject do
  use Mix.Project
  def project, do: [app: :demo, version: "0.1.0", deps: [
    {:local, path: "local", manager: :rebar3}
  ]]
end
"#,
    )
    .unwrap();
    std::fs::write(
        root.join("local/rebar.config"),
        "{deps, [{foo, \"~> 1.0\"}]}.\n",
    )
    .unwrap();
    std::fs::write(
        root.join("deps/foo/mix.exs"),
        "defmodule Foo.MixProject do\n  use Mix.Project\n  def project, do: [app: :foo, version: \"1.0.0\"]\nend\n",
    )
    .unwrap();
    std::fs::write(
        root.join("mix.lock"),
        "%{foo: {:hex, :foo, \"1.0.0\", \"inner\", nil, [], \"hexpm\"}}\n",
    )
    .unwrap();
    let inherited = read();
    let foo = inherited["environments"]["dev"]["dependencies"]
        .as_array()
        .unwrap()
        .iter()
        .find(|dep| dep["app"] == "foo")
        .unwrap();
    assert_eq!(foo["manager"], "rebar3", "{inherited}");

    std::fs::write(
        root.join("mix.exs"),
        "defmodule Demo.MixProject do\n  use Mix.Project\n  def project, do: [app: :demo, version: \"0.1.0\", deps: [{:foo, \"~> 1.0\"}]]\nend\n",
    )
    .unwrap();
    std::fs::remove_file(root.join("deps/foo/mix.exs")).unwrap();
    for (filename, content, manager) in [
        ("rebar", "", "rebar3"),
        ("rebar.config", "", "rebar3"),
        ("rebar.config.script", "CONFIG.", "rebar3"),
        ("rebar.lock", "", "rebar3"),
        ("Makefile", "", "make"),
        ("Makefile.win", "", "make"),
    ] {
        let path = root.join("deps/foo").join(filename);
        std::fs::write(&path, content).unwrap();
        let inferred = read();
        assert_eq!(
            inferred["environments"]["dev"]["dependencies"][0]["manager"], manager,
            "{filename}: {inferred}"
        );
        std::fs::remove_file(path).unwrap();
    }
}
