#shellcheck shell=bash

Describe 'Xcode Swift language features'
  BeforeEach 'setup_workspace'
  AfterEach 'cleanup_workspace'

  xcode_unavailable() {
    [ "$(uname -s)" != Darwin ] || ! xcrun --find swiftc >/dev/null 2>&1
  }

  project_flags() {
    cp -R "$REPO_ROOT/fixtures/xcode_test_configuration/." "$WORKSPACE/" || return
    sed -i '' "s/SWIFT_VERSION = 5.0;/SWIFT_VERSION = $1; SWIFT_UPCOMING_FEATURE_CONCISE_MAGIC_FILE = YES; SWIFT_UPCOMING_FEATURE_REGION_BASED_ISOLATION = YES; SWIFT_UPCOMING_FEATURE_MEMBER_IMPORT_VISIBILITY = MIGRATE;/" "$WORKSPACE/Reader.xcodeproj/project.pbxproj" || return
    (close_shellspec_fds; "$STRUO_BIN" -C "$WORKSPACE" --format json query target Reader) > "$WORKSPACE/target.json" || return
    jq -cr '.attrs.swift_flags as $flags | [range($flags | length) as $i | select($flags[$i] == "-swift-version" or $flags[$i] == "-enable-upcoming-feature") | $flags[$i:$i+2]]' "$WORKSPACE/target.json"
  }

  It 'keeps opt-in Swift 6 features but omits features already in the language mode'
    Skip if 'requires Xcode' xcode_unavailable
    When call project_flags 6.0
    The status should be success
    The output should equal '[["-swift-version","6"],["-enable-upcoming-feature","MemberImportVisibility:migrate"]]'
  End

  It 'keeps explicitly enabled upcoming features in Swift 5 mode'
    Skip if 'requires Xcode' xcode_unavailable
    When call project_flags 5.0
    The status should be success
    The output should equal '[["-swift-version","5"],["-enable-upcoming-feature","ConciseMagicFile"],["-enable-upcoming-feature","MemberImportVisibility:migrate"],["-enable-upcoming-feature","RegionBasedIsolation"]]'
  End
End
