#shellcheck shell=bash

Describe 'Xcode Swift framework linker response files'
  BeforeEach 'setup_workspace'
  AfterEach 'cleanup_workspace'

  xcode_unavailable() {
    [ "$(uname -s)" != Darwin ] || ! xcrun --find swiftc >/dev/null 2>&1
  }

  prepare_framework() {
    cp -R "$REPO_ROOT/fixtures/xcode_framework_linker_response/." "$WORKSPACE/"
    framework="$WORKSPACE/.struo/out/HeaderKit/HeaderKit.framework"
  }

  build_framework() {
    struo --format json build HeaderKit >/dev/null || return
    grep -q '@interface Marker' "$framework/Headers/HeaderKit-Swift.h" || return
    xcrun otool -l "$framework/HeaderKit" | grep -F "path @loader_path/$1 Frameworks (offset"
  }

  rebuild_framework() {
    mv "$WORKSPACE/Linker Flags.resp" "$WORKSPACE/Content.rsp" || return
    printf '%s\n' '@Content.rsp' > "$WORKSPACE/Linker Flags.resp"
    build_framework Response || return
    printf '%s\n' '-Wl,-rpath,"@loader_path/Edited Frameworks"' > "$WORKSPACE/Content.rsp"
    build_framework Edited || return
    ! xcrun otool -l "$framework/HeaderKit" | grep -qF 'path @loader_path/Response Frameworks (offset'
  }

  It 'links with nested response flags and relinks when the inner file changes'
    Skip if 'requires Xcode' xcode_unavailable
    prepare_framework

    When call rebuild_framework
    The status should be success
    The stdout should include 'path @loader_path/Response Frameworks (offset'
    The stdout should include 'path @loader_path/Edited Frameworks (offset'
  End

  It 'links with the equivalent inline linker flags'
    Skip if 'requires Xcode' xcode_unavailable
    prepare_framework
    printf '%s\n' 'OTHER_LDFLAGS = $(inherited) "-Wl,-rpath,@loader_path/Response Frameworks"' > "$WORKSPACE/LinkSettings.xcconfig"

    When call build_framework Response
    The status should be success
    The stdout should include 'path @loader_path/Response Frameworks (offset'
  End

  It 'rejects a response file that names a different Swift header output'
    Skip if 'requires Xcode' xcode_unavailable
    prepare_framework
    printf '%s\n' '-emit-objc-header-path="Alternate Header.h"' > "$WORKSPACE/Linker Flags.resp"

    When call struo --format json build HeaderKit
    The status should equal 2
    The stderr should include '"attribute":"linkopts"'
    The stderr should include "can override the framework's managed header"
  End
End
