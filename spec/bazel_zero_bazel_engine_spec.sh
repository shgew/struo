#shellcheck shell=bash

Describe 'bazel zero-bazel engine'
  BeforeEach 'setup_workspace'
  AfterEach 'cleanup_workspace'

  setup_poison_bazel() {
    export STRUO_CACHE_PROVIDER=local STRUO_CHANGE_TRACKER=0
    unset STRUO_BAZEL_INSTALL_BASE STRUO_BAZEL_BRIDGE_CLASSPATH STRUO_BAZEL_DRIVER STRUO_BAZEL_PYTHON
    mkdir -p "$SPEC_ROOT/poison-bin"
    for cmd in bazel bazelisk; do
      printf '#!/bin/sh\necho BAZEL_BINARY_MUST_NOT_RUN >&2\nexit 97\n' > "$SPEC_ROOT/poison-bin/$cmd"
      chmod +x "$SPEC_ROOT/poison-bin/$cmd"
    done
    export PATH="$SPEC_ROOT/poison-bin:$PATH"
  }

  It 'loads, builds, runs, and tests a MODULE.bazel workspace with cc, genrule, sh, py, and custom bzl rules without bazel'
    setup_poison_bazel
    cat > "$WORKSPACE/MODULE.bazel" <<'MOD'
module(name = "zero_bazel_demo", version = "1.0.0")
MOD
    cat > "$WORKSPACE/defs.bzl" <<'BZL'
GreetingInfo = provider(fields = ["msg"])

def _banner_impl(ctx):
    out = ctx.actions.declare_file(ctx.label.name + ".txt")
    ctx.actions.write(output = out, content = "banner:" + ctx.attr.text + "\n")
    return [DefaultInfo(files = depset([out])), GreetingInfo(msg = ctx.attr.text)]

banner = rule(
    implementation = _banner_impl,
    attrs = {"text": attr.string(mandatory = True)},
)
BZL
    cat > "$WORKSPACE/add.h" <<'H'
int add_nums(int a, int b);
H
    cat > "$WORKSPACE/add.cc" <<'CC'
#include "add.h"
int add_nums(int a, int b) { return a + b; }
CC
    cat > "$WORKSPACE/main.cc" <<'CC'
#include <iostream>
#include "add.h"
int main() {
    std::cout << "sum=" << add_nums(20, 22) << "\n";
    return 0;
}
CC
    cat > "$WORKSPACE/add_test.cc" <<'CC'
#include "add.h"
int main() { return add_nums(2, 3) == 5 ? 0 : 1; }
CC
    cat > "$WORKSPACE/check.sh" <<'SH'
#!/bin/sh
set -eu
test -f "$1"
grep -q "banner:hello-struo" "$1"
SH
    chmod +x "$WORKSPACE/check.sh"
    cat > "$WORKSPACE/BUILD.bazel" <<'BZL'
load(":defs.bzl", "banner")

banner(
    name = "hello_banner",
    text = "hello-struo",
)

genrule(
    name = "shout",
    srcs = [":hello_banner"],
    outs = ["shout.txt"],
    cmd = "tr 'a-z' 'A-Z' < $< > $@",
)

cc_library(
    name = "add",
    srcs = ["add.cc"],
    hdrs = ["add.h"],
)

cc_binary(
    name = "calc",
    srcs = ["main.cc"],
    deps = [":add"],
)

cc_test(
    name = "add_test",
    srcs = ["add_test.cc"],
    deps = [":add"],
)

sh_test(
    name = "banner_test",
    srcs = ["check.sh"],
    data = [":hello_banner"],
    args = ["$(location :hello_banner)"],
)
BZL

    run_demo() {
      "$STRUO_BIN" -C "$WORKSPACE" build --quiet bz_shout || return 1
      out_file=$(find "$WORKSPACE/.struo/out/bz_shout" -name shout.txt -type f | head -n 1)
      [ -n "$out_file" ] || return 1
      grep -q "BANNER:HELLO-STRUO" "$out_file" || return 1
      "$STRUO_BIN" -C "$WORKSPACE" run bz_calc || return 1
      grep -q "sum=42" "$WORKSPACE/.struo/out/bz_calc/run/stdout.log" || return 1
      "$STRUO_BIN" -C "$WORKSPACE" test --quiet bz_add_test || return 1
      "$STRUO_BIN" -C "$WORKSPACE" test --quiet bz_banner_test || return 1
    }
    When call run_demo
    The status should be success
    The stdout should include 'bz_calc'
  End

  It 'loads and builds a WORKSPACE.bazel-only repo with .bazelrc try-import and --config without bazel'
    setup_poison_bazel
    printf 'workspace(name = "legacy_ws")\n' > "$WORKSPACE/WORKSPACE.bazel"
    printf 'build:extra --copt=-DLEGACY_VAL=77\n' > "$WORKSPACE/extra.bazelrc"
    cat > "$WORKSPACE/.bazelrc" <<'RC'
try-import %workspace%/extra.bazelrc
try-import %workspace%/nonexistent.bazelrc
build --config=extra
RC
    cat > "$WORKSPACE/app.cc" <<'CC'
#include <iostream>
int main() {
    std::cout << "val=" << LEGACY_VAL << "\n";
    return 0;
}
CC
    cat > "$WORKSPACE/BUILD.bazel" <<'BZL'
cc_binary(
    name = "app",
    srcs = ["app.cc"],
)
BZL

    run_legacy() {
      "$STRUO_BIN" -C "$WORKSPACE" run bz_app >/dev/null || return 1
      cat "$WORKSPACE/.struo/out/bz_app/run/stdout.log"
    }
    When call run_legacy
    The status should be success
    The stdout should include 'val=77'
  End
End
