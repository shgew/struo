#shellcheck shell=bash

Describe 'Xcode XCFramework header search paths'
  BeforeEach 'setup_workspace'
  AfterEach 'cleanup_workspace'

  xcode_unavailable() {
    [ "$(uname -s)" != Darwin ] || ! xcrun --find xcodebuild >/dev/null 2>&1
  }

  prepare_project() {
    fixture="$REPO_ROOT/fixtures/xcode_xcframework_header_search"
    work="$(cd "$SPEC_ROOT" && pwd -P)"
    WORKSPACE="$work/project"
    (close_shellspec_fds; CONTROL="$1" MODULE_MAPS="${2:-0}" bash "$fixture/prepare.sh" "$work") > "$work/prepare.log" 2>&1 || {
      cat "$work/prepare.log" >&2
      return 1
    }
  }

  build_consumer() {
    (close_shellspec_fds; STRUO_CHANGE_TRACKER=0 struo build Consumer) > "$work/build.log" 2>&1 || {
      cat "$work/build.log" >&2
      return 1
    }
    bash "$fixture/verify.sh" "$work" struo "$@"
  }

  build_private_headers() {
    prepare_project 0 || return 1
    build_consumer || return 1
    header="$(find "$work/vendor/Core.xcframework" -name Value.h -print -quit)"
    [ -n "$header" ] || return 1
    printf '#define CORE_VALUE 43\n' > "$header" || return 1
    build_consumer
  }

  build_standard_headers() {
    prepare_project 1 || return 1
    build_consumer
  }

  build_module_maps() {
    prepare_project 1 1 || return 1
    build_consumer mapped_value
  }

  It 'finds headers via the selected slice and recompiles when they change'
    Skip if 'requires Xcode' xcode_unavailable
    When call build_private_headers
    The status should be success
    The line 1 of stdout should equal '42'
    The line 2 of stdout should equal '43'
  End

  It 'continues to find headers in a linked framework standard header directory'
    Skip if 'requires Xcode' xcode_unavailable
    When call build_standard_headers
    The status should be success
    The stdout should equal '42'
  End

  It 'loads the authored Clang module maps from XCFramework and source-built products'
    Skip if 'requires Xcode' xcode_unavailable
    When call build_module_maps
    The status should be success
    The stdout should equal '19'
  End
End
