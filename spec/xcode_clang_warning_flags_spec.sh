#shellcheck shell=bash

Describe 'Xcode warning flags'
  BeforeEach 'setup_workspace'
  AfterEach 'cleanup_workspace'

  xcode_unavailable() {
    [ "$(uname -s)" != Darwin ] || ! xcrun --find clang >/dev/null 2>&1
  }

  build_reader() {
    cp -R "$REPO_ROOT/fixtures/xcode_clang_warning_flags/." "$WORKSPACE/"
    (close_shellspec_fds; STRUO_CHANGE_TRACKER=0 "$STRUO_BIN" -C "$WORKSPACE" build SignalReader --format json) > "$WORKSPACE/build.json" 2> "$WORKSPACE/build.err" || {
      cat "$WORKSPACE/build.err"
      return 1
    }
    DYLD_FRAMEWORK_PATH="$WORKSPACE/.struo/out/SignalKit" "$WORKSPACE/.struo/out/SignalReader/SignalReader.app/Contents/MacOS/SignalReader"
  }

  It 'applies inherited and expanded warning flags with target and per-file overrides'
    Skip if 'requires Xcode' xcode_unavailable
    When call build_reader
    The status should be success
    The output should equal 'signal ready'
  End
End
