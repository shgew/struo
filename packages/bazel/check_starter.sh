#!/usr/bin/env bash
set -euo pipefail

struo=${1:?pass the path to the built Struo executable}
: "${STRUO_BAZEL_INSTALL_BASE:?configure the pinned Bazel installation}"
: "${STRUO_BAZEL_BRIDGE_CLASSPATH:?configure the compiled Bazel bridge}"
: "${STRUO_BAZEL_DRIVER:?configure the Bazel bridge driver}"
: "${STRUO_BAZEL_PYTHON:?configure a Python interpreter}"
workspace=$(mktemp -d)
workspace=$(cd "$workspace" && pwd -P)
trap 'rm -rf "$workspace"' EXIT
export STRUO_CACHE_PROVIDER=local

for kind in bazel_workspace bazel_resolved_graph bazel_target bazel_binary bazel_test; do
  root="$workspace/$kind"
  mkdir -p "$root"
  "$struo" -C "$root" edit materialize-example "$kind" bazel-workspace-native-project --format json | jq -e '
    .materialized and .workspace_validation.valid and
    any(.suggested_calls[]; .tool == "struo_build_target" and .arguments.target == "bazel")
  '
  if [[ "$kind" != bazel_workspace ]]; then
    printf '{"lockFileVersion":28,"registryFileHashes":{}}\n' > "$workspace/expected.lock"
    cp "$workspace/expected.lock" "$root/MODULE.bazel.lock"
  fi
  "$struo" -C "$root" --format json build bazel --graph-inventory > "$workspace/build.json"

  jq -e '.lockFileVersion == 28' "$root/.struo/out/bazel_selected/MODULE.bazel.lock"
  jq -e '.updates | any(.destination == "MODULE.bazel.lock")' "$root/.struo/out/bazel_selected/source_transaction.json"
  if [[ "$kind" == bazel_workspace ]]; then
    test ! -e "$root/MODULE.bazel.lock"
  else
    cmp "$workspace/expected.lock" "$root/MODULE.bazel.lock"
  fi

  jq -e '
    .graph_inventory | select(.complete == true) | .targets |
    map({key: .id, value: .kind}) | from_entries |
    .bazel == "bazel_workspace" and
    .bazel_ready == "bazel_resolved_graph" and
    .bz_hello == "bazel_target" and
    .bz_hello_binary == "bazel_binary" and
    .bz_hello_test == "bazel_test"
  ' "$workspace/build.json"

  for entry in 'bz_hello hello.txt' 'bz_hello_binary hello_binary.ok' 'bz_hello_test hello_test.ok'; do
    read -r target output <<< "$entry"
    path=$(find "$root/.struo/out/$target/execroot/bazel-out" -type f -name "$output")
    if [[ "$output" == *.ok ]]; then
      test -x "$path"
      printf '#!/bin/sh\n# hello from %s\n' "$target" | cmp - "$path"
      test -L "$path.runfiles/_main/$output"
      test -L "$path.runfiles/_repo_mapping"
      cmp "$path" "$path.runfiles/_main/$output"
      cmp "$path.repo_mapping" "$path.runfiles/_repo_mapping"
      grep -Fqx "_main/$output $path" "$path.runfiles/MANIFEST"
      runfile=$(find "$path.runfiles" -type l -name runfile.txt)
      test -L "$runfile"
      printf 'hello from the local Bazel repository\n' | cmp - "$runfile"
      runfile_name=${runfile#"$path.runfiles/"}
      grep -Fqx "$runfile_name $root/.struo/out/$target/execroot/external/bazel_tools/tools/test/runfile.txt" "$path.runfiles/MANIFEST"
    else
      printf 'hello from %s\n' "$target" | cmp - "$path"
    fi
  done
done
