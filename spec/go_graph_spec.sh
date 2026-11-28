#shellcheck shell=bash
# End-to-end specs for Go graph targets and locked vendored modules.

Describe 'Go graph'
  BeforeEach 'setup_workspace'
  AfterEach 'cleanup_workspace'

  go_toolchain_unavailable() {
    ! command -v go >/dev/null 2>&1
  }

  change_tracker_unavailable() {
    case "$(uname -s)" in Linux|Darwin) return 1 ;; esac
    return 0
  }

  query_native_go_with_large_release_binary() {
    mkdir -p "$WORKSPACE/dist/linux/amd64"
    printf 'module example.test/release\n\ngo 1.24.0\n' > "$WORKSPACE/go.mod"
    printf 'package main\nfunc main() {}\n' > "$WORKSPACE/main.go"
    printf 'FROM scratch\nCOPY dist/linux/amd64/app /app\n' > "$WORKSPACE/Dockerfile"
    (
      cd "$WORKSPACE" || exit
      GOTOOLCHAIN=local go build -o dist/linux/amd64/app . || exit
      "$SPEC_PYTHON3" -c 'with open("dist/linux/amd64/app", "ab") as f: f.truncate(17 * 1024 * 1024)'
    ) || return
    struo --format json query targets |
      jq -e 'any(.[]; .kind == "go_binary") and any(.[]; .kind == "dockerfile_image")'
  }

  It 'discovers Go and a Docker image beside a large native release binary'
    Skip if 'Go toolchain unavailable on this host' go_toolchain_unavailable
    When call query_native_go_with_large_release_binary
    The status should be success
    The stdout should equal 'true'
  End

  rebuild_with_new_native_embed_file() {
    mkdir -p "$WORKSPACE/assets"
    printf 'module example.test/release\n\ngo 1.24.0\n' > "$WORKSPACE/go.mod"
    cat > "$WORKSPACE/main.go" <<'EOF_GO'
package main

import (
    "embed"
    "fmt"
)

//go:embed assets/*.txt
var assets embed.FS

func main() {
    files, _ := assets.ReadDir("assets")
    fmt.Println(len(files))
}
EOF_GO
    printf 'first\n' > "$WORKSPACE/assets/a.txt"
    export STRUO_CHANGE_TRACKER=1 STRUO_RESOLUTION_CACHE=1
    struo --quiet build go_release > /dev/null || return
    "$WORKSPACE/.struo/out/go_release/go_release" || return
    test -s "$WORKSPACE/.struo/resolution.json" || return
    printf 'second\n' > "$WORKSPACE/assets/b.txt"
    rm -rf "$WORKSPACE/.struo/build-receipts"
    struo --quiet build go_release > /dev/null || return
    "$WORKSPACE/.struo/out/go_release/go_release"
  }

  It 're-resolves a native Go graph when an embedded file appears'
    Skip if 'Go toolchain unavailable on this host' go_toolchain_unavailable
    Skip if 'filesystem change tracker requires Unix' change_tracker_unavailable
    When call rebuild_with_new_native_embed_file
    The status should be success
    The line 1 of stdout should equal '1'
    The line 2 of stdout should equal '2'
  End

  rebuild_with_changed_assembly_constraint() {
    printf 'module example.test/release\n\ngo 1.24.0\n' > "$WORKSPACE/go.mod"
    printf 'package main\nfunc main() {}\n' > "$WORKSPACE/main.go"
    printf '//go:build windows\n\nNOT_AN_ASSEMBLY_INSTRUCTION\n' > "$WORKSPACE/extra.s"
    export STRUO_CHANGE_TRACKER=1 STRUO_RESOLUTION_CACHE=1
    struo --quiet build --sandbox inputs go_release > /dev/null || return
    test -s "$WORKSPACE/.struo/resolution.json" || return
    printf '//go:build !windows\n\nNOT_AN_ASSEMBLY_INSTRUCTION\n' > "$WORKSPACE/extra.s"
    rm -rf "$WORKSPACE/.struo/build-receipts"
    struo --quiet build --sandbox inputs go_release > /dev/null 2> "$SPEC_ROOT/build.err" && return 1
    grep -q 'extra.s:3' "$SPEC_ROOT/build.err"
  }

  It 're-resolves a native Go graph when an assembly build constraint changes'
    Skip if 'Go toolchain unavailable on this host' go_toolchain_unavailable
    Skip if 'filesystem change tracker requires Unix' change_tracker_unavailable
    When call rebuild_with_changed_assembly_constraint
    The status should be success
  End

  query_native_go_with_ignored_symlink() {
    printf 'module example.test/release\n\ngo 1.24.0\n' > "$WORKSPACE/go.mod"
    printf 'package main\nfunc main() {}\n' > "$WORKSPACE/main.go"
    ln -s missing.s "$WORKSPACE/extra_windows.s" || return
    struo --format json query targets | jq -e 'any(.[]; .kind == "go_binary")'
  }

  It 'discovers native Go despite an ignored dangling assembly symlink'
    Skip if 'Go toolchain unavailable on this host' go_toolchain_unavailable
    Skip if 'filesystem change tracker requires Unix' change_tracker_unavailable
    When call query_native_go_with_ignored_symlink
    The status should be success
    The stdout should equal 'true'
  End

  copy_go_example() {
    cp -R "$REPO_ROOT/crates/struo-frontend/prelude/examples/go-comprehensive/." "$WORKSPACE/"
  }

  exercise_go_starter() {
    struo --format json query targets > "$WORKSPACE/targets.json" || return
    struo --format json build --sandbox inputs Hello > "$WORKSPACE/build.json" || return

    hello_binary="$WORKSPACE/.struo/out/Hello/Hello"
    if [ -f "$hello_binary.exe" ]; then
      hello_binary="$hello_binary.exe"
    fi
    "$hello_binary" > "$WORKSPACE/hello.txt" || return

    struo --format json run Hello > "$WORKSPACE/run.json" || return
    struo --format json test --sandbox inputs GreetingTests > "$WORKSPACE/full-test.json" || return
    cp "$WORKSPACE/.struo/out/GreetingTests/test/test_results.json" \
      "$WORKSPACE/full-test-results.json" || return
    struo --format json query test-manifest GreetingTests > "$WORKSPACE/test-manifest.json" || return
    struo --format json test GreetingTests \
      --test-unit 'GreetingTests::TestMessage' > "$WORKSPACE/exact-test.json" || return
    manifest="$WORKSPACE/.struo/test-manifests/GreetingTests/manifest.json"
    jq '.units += [{"id":"GreetingTests::DoesNotExist","name":"DoesNotExist","suite":"./internal/greeting"}]' \
      "$manifest" > "$WORKSPACE/manifest-with-missing-unit.json" || return
    cp "$WORKSPACE/manifest-with-missing-unit.json" "$manifest" || return
    missing_batch='0000000000000000000000000000000000000000000000000000000000000000'
    struo --format json test GreetingTests \
      --batch-test-unit 'GreetingTests::DoesNotExist' \
      --test-batch-id "$missing_batch" > "$WORKSPACE/missing-test.json" || return
    struo --format json build HelloLinux > "$WORKSPACE/cross-build.json"
  }

  It 'builds, runs, tests, and cross-compiles the starter with a vendored external module'
    Skip if 'Go toolchain unavailable on this host' go_toolchain_unavailable
    copy_go_example

    When call exercise_go_starter
    The status should be success
    The contents of file "$WORKSPACE/targets.json" should include '"kind":"go_module"'
    The contents of file "$WORKSPACE/targets.json" should include 'go-module-github.com_x47_pkg_x47_errors_x64_v0.9.1'
    The contents of file "$WORKSPACE/build.json" should include '"target":"Hello"'
    The contents of file "$WORKSPACE/hello.txt" should equal 'Hello, Struo!'
    The contents of file "$WORKSPACE/run.json" should include '"target":"Hello"'
    The contents of file "$WORKSPACE/.struo/out/Hello/run/stdout.log" should include 'Hello, Struo!'
    The contents of file "$WORKSPACE/full-test-results.json" should include '"type":"go_test"'
    The contents of file "$WORKSPACE/full-test-results.json" should include '"status":"passed"'
    The contents of file "$WORKSPACE/full-test-results.json" should include 'GreetingTests::TestEmptyName'
    The contents of file "$WORKSPACE/full-test-results.json" should include 'GreetingTests::TestMessage'
    The contents of file "$WORKSPACE/test-manifest.json" should include 'GreetingTests::BenchmarkMessage'
    The contents of file "$WORKSPACE/.struo/out/GreetingTests/test/test_results.json" should include '"total":1'
    The contents of file "$WORKSPACE/.struo/out/GreetingTests/test/test_results.json" should include 'GreetingTests::TestMessage'
    The contents of file "$WORKSPACE/.struo/out/GreetingTests/test/test_results.json" should not include 'GreetingTests::TestEmptyName'
    The contents of file "$WORKSPACE/.struo/out/GreetingTests/test/batches/0000000000000000000000000000000000000000000000000000000000000000/test_results.json" should not include 'GreetingTests::DoesNotExist'
    The path "$WORKSPACE/.struo/out/GreetingTests/test/coverage.out" should be file
    The path "$WORKSPACE/.struo/out/GreetingTests/test/native_results.jsonl" should be file
    The path "$WORKSPACE/.struo/out/HelloLinux/HelloLinux" should be file
  End
End
