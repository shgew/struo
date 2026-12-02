#shellcheck shell=bash

Describe 'Xcode static XCFramework link boundary'
  BeforeEach 'setup_workspace'
  AfterEach 'cleanup_workspace'

  xcode_unavailable() {
    [ "$(uname -s)" != Darwin ] || [ "$(uname -m)" != arm64 ] || ! xcrun --find swiftc >/dev/null 2>&1
  }

  prepare_fixture() {
    cp -R "$REPO_ROOT/fixtures/xcode_static_link_boundary/." "$WORKSPACE/" || return
    "$WORKSPACE/prepare.sh" "$@"
  }

  build_and_probe() {
    struo --quiet build App > "$WORKSPACE/build.log" 2>&1 || { cat "$WORKSPACE/build.log" >&2; return 1; }
    app="$WORKSPACE/.struo/out/App/App.app"
    "$WORKSPACE/probe.sh" "$app" || return
    "$app/Contents/MacOS/App" 2> "$WORKSPACE/launch.stderr"
  }

  It 'keeps a static XCFramework import available without linking it into a second image'
    Skip if 'requires arm64 Xcode' xcode_unavailable
    prepare_fixture

    When call build_and_probe
    The status should be success
    The line 1 of stdout should equal 'App defines PayloadMarker: 0'
    The line 2 of stdout should equal 'Bridge defines PayloadMarker: 1'
    The line 3 of stdout should equal '42'
    The contents of file "$WORKSPACE/launch.stderr" should not include 'PayloadMarker'
  End

  Describe 'compiler autolinking'
    Parameters
      framework
      library-autolink
    End

    It 'loads only the archive member the app uses'
      Skip if 'requires arm64 Xcode' xcode_unavailable
      prepare_fixture "$1"
      sed 's/Int(PayloadTag)/Int(payloadTag())/' "$WORKSPACE/App.swift" > "$WORKSPACE/Autolink.swift"
      mv "$WORKSPACE/Autolink.swift" "$WORKSPACE/App.swift"

      When call build_and_probe
      The status should be success
      The line 1 of stdout should equal 'App defines PayloadMarker: 0'
      The line 2 of stdout should equal 'Bridge defines PayloadMarker: 1'
      The line 3 of stdout should equal '42'
      The contents of file "$WORKSPACE/launch.stderr" should not include 'PayloadMarker'
    End
  End

  It 'preserves an explicitly linked static XCFramework'
    Skip if 'requires arm64 Xcode' xcode_unavailable
    prepare_fixture
    project="$WORKSPACE/App.xcodeproj/project.pbxproj"
    sed 's@/\* EXPLICIT_PAYLOAD \*/@00000000000000000000001C,@' "$project" > "$WORKSPACE/explicit.pbxproj"
    mv "$WORKSPACE/explicit.pbxproj" "$project"

    When call build_and_probe
    The status should be success
    The line 1 of stdout should equal 'App defines PayloadMarker: 1'
    The line 2 of stdout should equal 'Bridge defines PayloadMarker: 1'
    The line 3 of stdout should equal '42'
  End
End
