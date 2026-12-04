#shellcheck shell=bash

Describe 'Xcode Info.plist development region'
  BeforeEach 'setup_workspace'
  AfterEach 'cleanup_workspace'

  xcode_unavailable() {
    [ "$(uname -s)" != Darwin ] || ! xcrun --find xcodebuild >/dev/null 2>&1
  }

  build_plists() {
    bash "$REPO_ROOT/fixtures/xcode_development_region/replay.sh" "$STRUO_BIN"
  }

  It 'uses the project region unless the build setting or authored plist overrides it'
    Skip if 'requires Xcode' xcode_unavailable
    When call build_plists
    The status should be success
    The line 1 of output should equal 'authored: fr (com.example.demo)'
    The line 2 of output should equal 'generated: fr (com.example.demo)'
    The line 3 of output should equal 'authored-override: ja (com.example.demo)'
    The line 4 of output should equal 'generated-override: ja (com.example.demo)'
    The line 5 of output should equal 'literal: de (com.example.demo)'
    The line 6 of output should equal 'absent: en (com.example.demo)'
    The line 7 of output should equal 'authored-inherited: fr (com.example.demo)'
    The line 8 of output should equal 'generated-inherited: fr (com.example.demo)'
    The line 9 of output should equal 'authored-target-inherited: fr (com.example.demo)'
    The line 10 of output should equal 'generated-target-inherited: fr (com.example.demo)'
  End
End
