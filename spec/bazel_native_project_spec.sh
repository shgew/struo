#shellcheck shell=bash

Describe 'bazel native project'
  BeforeEach 'setup_workspace'
  AfterEach 'cleanup_workspace'

  setup_bazel_workspace() {
    cp -R "$REPO_ROOT/fixtures/bazel_rules_rust/." "$WORKSPACE/"
    export STRUO_BAZEL_DRIVER="${STRUO_BAZEL_DRIVER:-$REPO_ROOT/packages/bazel/driver.py}"
    export STRUO_BAZEL_PYTHON="${STRUO_BAZEL_PYTHON:-$SPEC_PYTHON3}"
    export STRUO_CACHE_PROVIDER=local STRUO_CHANGE_TRACKER=0
    if [ -n "${STRUO_BAZEL_INSTALL_BASE:-}" ]; then
      local test_tools="$STRUO_BAZEL_INSTALL_BASE/embedded_tools/tools/test"
      cp "$test_tools/"{test-setup.sh,generate-xml.sh,dummy.sh,collect_coverage.sh} "$WORKSPACE/tools/tools/test/"
    fi
    for command in bazel bazelisk; do
      printf '#!/bin/sh\necho LEGACY_BAZEL_MUST_NOT_RUN >&2\nexit 97\n' > "$WORKSPACE/tools/$command"
      chmod +x "$WORKSPACE/tools/$command"
    done
    export PATH="$WORKSPACE/tools:$PATH"
  }

  configure_bazel() {
    cat > "$WORKSPACE/struo.toml" <<'TOML'
[[target]]
name = "bazel"
kind = "bazel_workspace"
[target.attrs]
bazel = "/LEGACY_BAZEL_MUST_NOT_RUN"
resolver_inputs = ["MODULE.bazel", "tools/MODULE.bazel"]
native_flags = ["--host_platform=//:host", "--platforms=//:host"]
toolchain_inputs = ["/bin/sh", "/bin/cat"]
TOML
  }

  struo_bazel() {
    "$STRUO_BIN" -C "$WORKSPACE" "$@"
  }

  build_bazel() {
    struo_bazel build --quiet "$@" > "$SPEC_ROOT/build.log" 2>&1 || { cat "$SPEC_ROOT/build.log" >&2; return 1; }
  }

  bazel_output() {
    local root="$WORKSPACE/.struo/out/$1/execroot/bazel-out"
    local matches
    matches=$(find "$root" -type f -name "$2") || return
    [ -n "$matches" ] && [ "$(printf '%s\n' "$matches" | wc -l | tr -d ' ')" = 1 ] || return 1
    cat "$matches"
  }

  target_ids() {
    local targets
    build_bazel || return
    targets=$(struo_bazel --format json query targets) || return
    jq -r '.[] | "\(.kind) \(.id)"' <<< "$targets" | sort
  }

  It 'lets an owning Bazel root suppress nested ecosystem examples'
    setup_bazel_workspace

    When call target_ids
    The status should be success
    The stdout should include 'bazel_workspace bazel'
    The stdout should include 'bazel_target bz_support'
    The stdout should include 'bazel_test bz_support_test'
    The stdout should not include 'cargo_workspace'
    The stdout should not include 'swift_package_workspace'
    The path "$WORKSPACE/struo.toml" should not be exist
  End

  It 'builds and tests the complete workspace without a Struo manifest'
    setup_bazel_workspace

    When call struo_bazel test --quiet
    The status should be success
    The stdout should include 'test batches'
    The contents of file "$WORKSPACE/.struo/out/bz_support_test/test/test_results.json" should include '"status":"passed"'
    The path "$WORKSPACE/struo.toml" should not be exist
  End

  build_detected_root() {
    build_bazel || return
    bazel_output bz_support support.txt
  }

  It 'builds the complete workspace through the detected root'
    setup_bazel_workspace

    When call build_detected_root
    The status should be success
    The stdout should equal "$(cat "$WORKSPACE/support.cc")"
    The path "$WORKSPACE/struo.toml" should not be exist
  End

  It 'rejects WORKSPACE.bazel-only resolution without native solving'
    setup_bazel_workspace
    mv "$WORKSPACE/MODULE.bazel" "$WORKSPACE/WORKSPACE.bazel"

    When call struo_bazel --format json query targets
    The status should be failure
    The stderr should include '"code":"bazel_workspace_resolution_unsupported"'
    The stderr should not include 'LEGACY_BAZEL_MUST_NOT_RUN'
    The stdout should be blank
    The path "$WORKSPACE/struo.toml" should not be exist
  End

  It 'runs a test whose TestRunner needs native setup'
    setup_bazel_workspace
    configure_bazel

    When call struo_bazel --format json test bz_support_test
    The status should be success
    The stderr should be blank
    The stdout should include '"status":"completed"'
    The stdout should include '"cache":"bypass"'
  End

  owned_cache_roundtrip() {
    printf alpha > "$WORKSPACE/value.txt"
    cat >> "$WORKSPACE/BUILD.bazel" <<BZL
compat_copy(name = "cached", src = "value.txt", alias = True, counter = "$SPEC_ROOT/executions")
BZL
    local shadow="$WORKSPACE/.struo/out/bz_cached/execroot"
    mkdir -p "$shadow/bazel-out"
    printf unrelated > "$shadow/bazel-out/private"
    chmod 000 "$shadow/bazel-out/private"
    build_bazel bz_cached || return
    [ "$(bazel_output bz_cached alias.txt)" = alpha ] || return 1
    [ "$(cat "$SPEC_ROOT/executions")" = x ] || return 1
    [ -z "$(find "$shadow/bazel-out" -name unused)" ] || return 1
    rm -rf "$shadow"
    build_bazel bz_cached || return
    [ "$(bazel_output bz_cached alias.txt)" = alpha ] || return 1
    [ "$(cat "$SPEC_ROOT/executions")" = x ] || return 1
    printf beta > "$WORKSPACE/value.txt"
    build_bazel bz_cached || return
    [ "$(bazel_output bz_cached alias.txt)" = beta ] || return 1
    [ "$(cat "$SPEC_ROOT/executions")" = xx ] || return 1
    printf 'restored without execution; invalidated changed input\n'
  }

  It 'restores owned outputs from cache and invalidates changed sources'
    setup_bazel_workspace
    configure_bazel

    When call owned_cache_roundtrip
    The status should be success
    The stdout should equal 'restored without execution; invalidated changed input'
    The stderr should be blank
  End

  shared_producer_build() {
    printf shared > "$WORKSPACE/shared.src"
    cat > "$WORKSPACE/BUILD.bazel" <<BZL
load(":compatibility.bzl", "compat_copy")
platform(name = "host", tags = ["manual"])
compat_copy(name = "producer", src = "shared.src", counter = "$SPEC_ROOT/executions", tags = ["manual"])
compat_copy(name = "a", src = ":producer")
compat_copy(name = "b", src = ":producer")
BZL
    build_bazel || return
    [ "$(bazel_output bz_a a.txt)" = shared ] && [ "$(bazel_output bz_b b.txt)" = shared ] || return 1
    printf 'producer ran %s time(s)\n' "$(wc -c < "$SPEC_ROOT/executions" | tr -d ' ')"
  }

  It 'runs an action shared by several targets once per build'
    setup_bazel_workspace
    configure_bazel

    When call shared_producer_build
    The status should be success
    The stdout should equal 'producer ran 1 time(s)'
  End

  manual_targets_build() {
    cat > "$WORKSPACE/BUILD.bazel" <<'BZL'
load(":compatibility.bzl", "compat_copy", "compat_test")
platform(name = "host", tags = ["manual"])
compat_copy(name = "kept", src = "support.cc")
compat_test(name = "kept_test")
compat_test(name = "manual_test", poison = True, tags = ["manual"])
compat_copy(name = "subject", src = "missing", tags = ["manual"])
BZL
    build_bazel || return
    local roots targets
    roots=$(struo_bazel --format json query target bazel_ready) || return
    jq -c '[.attrs._default_test_roots, .deps]' <<< "$roots"
    targets=$(struo_bazel --format json query targets) || return
    jq -r '.[].id | select(test("^bz_(kept|kept_test|manual_test|subject)$"))' <<< "$targets" | sort | tr '\n' ' '
  }

  It 'selects the non-manual Bazel wildcard build and test roots'
    setup_bazel_workspace
    configure_bazel

    When call manual_targets_build
    The status should be success
    The line 1 of stdout should equal '[["bz_kept_test"],["bz_kept","bz_kept_test"]]'
    The line 2 of stdout should equal 'bz_kept bz_kept_test bz_manual_test bz_subject '
  End

  executable_build() {
    cat > "$WORKSPACE/BUILD.bazel" <<BZL
load(":compatibility.bzl", "compat_executable")
platform(name = "host")
compat_executable(name = "out", use_symlink = $1)
BZL
    build_bazel bz_out || return
    bazel_output bz_out out.txt || return
    if [ "$1" = True ]; then
      rm -rf "$WORKSPACE/.struo/out/bz_out/execroot"
      build_bazel bz_out || return
      bazel_output bz_out out.txt
    fi
  }

  It 'makes an executable symlink of a generated file executable like Bazel'
    setup_bazel_workspace
    configure_bazel

    When call executable_build True
    The status should be success
    The line 1 of stdout should equal 'ran'
    The line 2 of stdout should equal 'ran'
  End

  It 'writes an executable file write with its executable mode'
    setup_bazel_workspace
    configure_bazel

    When call executable_build False
    The status should be success
    The stdout should equal 'written'
  End

  external_copy_digest() (
    local source="$WORKSPACE"
    WORKSPACE="$1"
    mkdir -p "$WORKSPACE/repo" "$WORKSPACE/tools"
    cp "$source/compatibility.bzl" "$WORKSPACE/"
    cp -R "$source/tools/." "$WORKSPACE/tools/"
    cat > "$WORKSPACE/MODULE.bazel" <<'BZL'
module(name = "app")
bazel_dep(name = "repo", version = "1")
local_path_override(module_name = "repo", path = "repo")
local_path_override(module_name = "bazel_tools", path = "tools")
BZL
    printf 'module(name = "repo")\n' > "$WORKSPACE/repo/MODULE.bazel"
    printf 'exports_files(["tool.sh"])\n' > "$WORKSPACE/repo/BUILD.bazel"
    printf '%s\n' "$2" > "$WORKSPACE/repo/tool.sh"
    cat > "$WORKSPACE/BUILD.bazel" <<'BZL'
load(":compatibility.bzl", "compat_copy")
platform(name = "host")
compat_copy(name = "out", src = "@repo//:tool.sh")
BZL
    configure_bazel
    printf '\n' >> "$WORKSPACE/struo.toml"
    sed 's/"tools\/MODULE.bazel"/"tools\/MODULE.bazel", "repo\/MODULE.bazel"/' "$WORKSPACE/struo.toml" > "$SPEC_ROOT/external.toml"
    mv "$SPEC_ROOT/external.toml" "$WORKSPACE/struo.toml"
    build_bazel bz_out || return
    [ "$(bazel_output bz_out out.txt)" = "$2" ] || return 1
    struo_bazel --format json query evidence --limit 100 |
      jq -r '.[] | select(.kind == "action_result" and ((.outputs // {}) | keys | any(endswith("/external/repo+/tool.sh")))) | .action_digest' | sort -u
  )

  external_copies_across_checkouts() {
    local first second changed
    first=$(external_copy_digest "$SPEC_ROOT/one" same) || return
    second=$(external_copy_digest "$SPEC_ROOT/two/nested/deeper" same) || return
    changed=$(external_copy_digest "$SPEC_ROOT/three" different) || return
    [ -n "$first" ] && [ -n "$changed" ] || { echo 'no external copy recorded' >&2; return 1; }
    [ "$first" = "$second" ] && [ "$first" != "$changed" ] || return 1
    echo 'same key for same content only'
  }

  It 'keys external repository files by content, not by the checkout-specific output base'
    setup_bazel_workspace

    When call external_copies_across_checkouts
    The status should be success
    The stdout should equal 'same key for same content only'
  End

  runfiles_test() {
    printf payload > "$WORKSPACE/payload.txt"
    cat > "$WORKSPACE/BUILD.bazel" <<BZL
load(":compatibility.bzl", "compat_test")
platform(name = "host")
compat_test(name = "support_test", payload = "payload.txt", $1)
BZL
    struo_bazel test bz_support_test --quiet > "$SPEC_ROOT/test.log" 2>&1 || { cat "$SPEC_ROOT/test.log" >&2; return 1; }
  }

  owned_generated_runfiles() {
    runfiles_test "generated = True, runtime_env = {\"MESSAGE\": \"Hello, foo\"}, script = '''#!/bin/sh
[ \"\$(cat \"\$TEST_SRCDIR/_main/data/renamed.txt\")\" = payload ] &&
[ \"\$MESSAGE\" = 'Hello, foo' ] &&
[ \"\$(cat \"\$TEST_SRCDIR/_main/data/gen.txt\")\" = generated ] || exit 1
printf ran > '$SPEC_ROOT/ran'
'''" || return
    cat "$SPEC_ROOT/ran"
  }

  It 'runs an owned test with generated runfiles and its analyzed environment'
    setup_bazel_workspace
    configure_bazel

    When call owned_generated_runfiles
    The status should be success
    The stdout should equal 'ran'
  End

  owned_test_runfiles() {
    local attrs="shard_count = 2, args = [\"expected\"], script = '''#!/bin/sh
[ \"\$#\" = 1 ] && [ \"\$1\" = expected ] && [ \"\$DECLARED\" = runtime ] &&
[ \"\$TEST_TOTAL_SHARDS\" = 2 ] &&
[ \"\$(cat \"\$TEST_SRCDIR/_main/data/renamed.txt\")\" = payload ] &&
[ -f \"\$TEST_SRCDIR/_main/empty\" ] || exit 1
[ -z \"\$TEST_SHARD_STATUS_FILE\" ] || touch \"\$TEST_SHARD_STATUS_FILE\"
printf '%s\\n' \"\$TEST_SHARD_INDEX\" >> '$SPEC_ROOT/shards'
'''"
    printf '\n[target.attrs.test_env]\nDECLARED = "runtime"\n' >> "$WORKSPACE/struo.toml"
    runfiles_test "$attrs" || return
    [ "$(sort "$SPEC_ROOT/shards" | tr '\n' ',')" = '0,1,' ] || return 1
    local shadow="$WORKSPACE/.struo/out/bz_support_test/execroot"
    local tree
    tree=$(find "$shadow/bazel-out" -type d -name '*.runfiles') || return
    [ -d "$tree" ] || return 1
    printf stale > "$tree/stale"
    build_bazel bz_support_test || return
    [ ! -e "$tree/stale" ] || return 1
    rm "$SPEC_ROOT/shards"
    rm -rf "$shadow"
    runfiles_test "$attrs" || return
    [ "$(sort "$SPEC_ROOT/shards" | tr '\n' ',')" = '0,1,' ] || return 1
    printf 'ran both shards with mapped runfiles after restore\n'
  }

  It 'runs owned test shards with manifest-mapped runfiles and explicit environment'
    setup_bazel_workspace
    configure_bazel

    When call owned_test_runfiles
    The status should be success
    The stdout should equal 'ran both shards with mapped runfiles after restore'
    The stderr should be blank
  End
End
