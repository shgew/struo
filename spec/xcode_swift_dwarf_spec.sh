#shellcheck shell=bash

Describe 'Xcode Swift DWARF'
  xcode_unavailable() {
    [ "$(uname -s)" != Darwin ] ||
      ! xcrun --sdk iphonesimulator --show-sdk-path >/dev/null 2>&1 ||
      ! xcrun --find lldb >/dev/null 2>&1
  }

  with_project() (
    trap cleanup_workspace EXIT
    setup_workspace || return
    cp -R "$REPO_ROOT/fixtures/xcode_swift_dwarf/." "$WORKSPACE/" || return
    "$@"
  )

  build_app() {
    STRUO_CHANGE_TRACKER=0 struo build App > "$SPEC_ROOT/build.log" 2>&1 || {
      cat "$SPEC_ROOT/build.log"
      return 1
    }
  }

  breakpoint_status() {
    (
      cd "$WORKSPACE" || return
      xcrun lldb -b --no-lldbinit --file "$1" \
        -o "breakpoint set --file $2 --line $3" -o 'breakpoint list'
    ) > "$SPEC_ROOT/lldb.log" 2>&1 || { cat "$SPEC_ROOT/lldb.log"; return 1; }
    awk '/^[0-9]+: file = .*locations = [0-9]+/ { sub(/^.*locations = /, ""); print $0+0 }' "$SPEC_ROOT/lldb.log"
  }

  inspect_app_and_extension() {
    build_app || return
    breakpoint_status .struo/out/App/App.app/App AppCode.swift 5 || return
    breakpoint_status .struo/out/Widget/Widget.appex/Widget Widget.swift 6
  }

  It 'resolves Swift source breakpoints in an app and its extension'
    Skip if 'requires an iOS Simulator SDK and LLDB' xcode_unavailable
    When call with_project inspect_app_and_extension
    The status should be success
    The output should equal "$(printf '1\n1')"
  End

  remove_debug_format() {
    sed -i '' 's/DEBUG_INFORMATION_FORMAT = dwarf; //' \
      "$WORKSPACE/Demo.xcodeproj/project.pbxproj"
  }

  unset_debug_format() {
    remove_debug_format || return
    inspect_app_and_extension
  }

  It 'resolves Swift source breakpoints with the default debug format'
    Skip if 'requires an iOS Simulator SDK and LLDB' xcode_unavailable
    When call with_project unset_debug_format
    The status should be success
    The output should equal "$(printf '1\n1')"
  End

  without_debug_symbols() {
    sed -i '' 's/DEBUG_INFORMATION_FORMAT = dwarf;/DEBUG_INFORMATION_FORMAT = dwarf; GCC_GENERATE_DEBUGGING_SYMBOLS = NO;/' \
      "$WORKSPACE/Demo.xcodeproj/project.pbxproj" || return
    inspect_app_and_extension
  }

  It 'leaves Swift source breakpoints unresolved with debug symbols disabled'
    Skip if 'requires an iOS Simulator SDK and LLDB' xcode_unavailable
    When call with_project without_debug_symbols
    The status should be success
    The output should equal "$(printf '0\n0')"
  End

  set_response_flags() {
    printf '%s\n' "$@" > "$WORKSPACE/SwiftFlags.rsp" || return
    sed -i '' -e 's/PRODUCT_NAME = App;/PRODUCT_NAME = App; OTHER_SWIFT_FLAGS = "@SwiftFlags.rsp";/' \
      -e 's/PRODUCT_NAME = Widget;/PRODUCT_NAME = Widget; OTHER_SWIFT_FLAGS = "@SwiftFlags.rsp";/' \
      "$WORKSPACE/Demo.xcodeproj/project.pbxproj"
  }

  debug_with_response_file() {
    set_response_flags '-whole-module-optimization' || return
    inspect_app_and_extension
  }

  It 'resolves Swift breakpoints with whole-module optimization in a response file'
    Skip if 'requires an iOS Simulator SDK and LLDB' xcode_unavailable
    When call with_project debug_with_response_file
    The status should be success
    The output should equal "$(printf '1\n1')"
  End

  default_debug_with_response_file() {
    remove_debug_format || return
    debug_with_response_file
  }

  It 'resolves Swift breakpoints with the default format and whole-module optimization in a response file'
    Skip if 'requires an iOS Simulator SDK and LLDB' xcode_unavailable
    When call with_project default_debug_with_response_file
    The status should be success
    The output should equal "$(printf '1\n1')"
  End

  disable_debug_with_response_file() {
    set_response_flags '-gnone' || return
    inspect_app_and_extension
  }

  It 'leaves Swift breakpoints unresolved with an explicit format overridden by a response file'
    Skip if 'requires an iOS Simulator SDK and LLDB' xcode_unavailable
    When call with_project disable_debug_with_response_file
    The status should be success
    The output should equal "$(printf '0\n0')"
  End
End
