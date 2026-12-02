#shellcheck shell=bash

Describe 'Xcode shared framework SDK specialization'
  BeforeEach 'setup_workspace'
  AfterEach 'cleanup_workspace'

  simulator_sdks_unavailable() {
    [ "$(uname -s)" != Darwin ] || ! xcrun --sdk iphonesimulator --show-sdk-path >/dev/null 2>&1 || ! xcrun --sdk watchsimulator --show-sdk-path >/dev/null 2>&1
  }

  build_both_consumers() {
    cp -R "$REPO_ROOT/fixtures/xcode_shared_platforms/." "$WORKSPACE/" || return 1
    STRUO_CHANGE_TRACKER=0 struo build --format json > "$WORKSPACE/build.json" 2> "$WORKSPACE/build.err" || { cat "$WORKSPACE/build.json" "$WORKSPACE/build.err"; return 1; }
    [ -x "$WORKSPACE/.struo/out/Phone/Phone.app/Phone" ] || return 1
    [ -x "$WORKSPACE/.struo/out/Watch/Watch.app/Watch" ] || return 1
    [ -x "$WORKSPACE/.struo/out/Phone/Phone.app/Watch/Watch.app/Watch" ] || return 1
    STRUO_CHANGE_TRACKER=0 struo build Shared --format json > "$WORKSPACE/direct.json" 2> "$WORKSPACE/direct.err" || { cat "$WORKSPACE/direct.json" "$WORKSPACE/direct.err"; return 1; }
    STRUO_CHANGE_TRACKER=0 struo build --format json > "$WORKSPACE/cached.json" 2> "$WORKSPACE/cached.err" || { cat "$WORKSPACE/cached.json" "$WORKSPACE/cached.err"; return 1; }
  }

  It 'builds an SDKROOT=auto framework for both iOS and watchOS simulator consumers'
    Skip if 'requires the iOS and watchOS simulator SDKs' simulator_sdks_unavailable
    When call build_both_consumers
    The status should be success
    The output should equal ''
  End
End
