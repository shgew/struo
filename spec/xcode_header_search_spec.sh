#shellcheck shell=bash

Describe 'Xcode header search paths'
  BeforeEach 'setup_workspace'
  AfterEach 'cleanup_workspace'

  xcode_unavailable() {
    [ "$(uname -s)" != Darwin ] || ! xcrun --find swiftc >/dev/null 2>&1
  }

  build_garden() {
    STRUO_CHANGE_TRACKER=0 RUST_LOG=off struo --memory-limit 6GiB build Garden --format json > "$WORKSPACE/build.json" 2> "$WORKSPACE/build.err"
  }

  exercise_swift_only_directories() {
    cp -R "$REPO_ROOT/fixtures/xcode_header_search/." "$WORKSPACE/" || return
    build_garden || { cat "$WORKSPACE/build.err"; return 1; }
    [ "$("$WORKSPACE/.struo/out/Garden/Garden.app/Contents/MacOS/Garden")" = 42 ] || return 1

    printf '#define BRIDGE_VALUE 1\n' > "$WORKSPACE/Bridge/BridgeValue.h"
    build_garden || { cat "$WORKSPACE/build.err"; return 1; }
    [ "$("$WORKSPACE/.struo/out/Garden/Garden.app/Contents/MacOS/Garden")" = 43 ] || {
      printf 'Editing a sibling of the bridging header did not invalidate the compile\n'
      return 1
    }

    printf '#include <Unlisted.inc>\n' >> "$WORKSPACE/Garden/Clang/Value.m"
    if build_garden; then
      printf 'An unconfigured Swift source directory was searched for headers\n'
      return 1
    fi
    grep -F "'Unlisted.inc' file not found" "$WORKSPACE/build.err" >/dev/null || { cat "$WORKSPACE/build.err"; return 1; }

    perl -pi -e 's{(/Configured",)}{$1 "\$(SRCROOT)/Garden/Balance",}' "$WORKSPACE/Garden.xcodeproj/project.pbxproj" || return
    build_garden || { cat "$WORKSPACE/build.err"; return 1; }
    [ "$("$WORKSPACE/.struo/out/Garden/Garden.app/Contents/MacOS/Garden")" = 43 ]
  }

  It 'finds quoted and configured headers, not headers next to unrelated Swift files'
    Skip if 'requires Xcode' xcode_unavailable
    When call exercise_swift_only_directories
    The status should be success
    The output should equal ''
  End
End
