#shellcheck shell=bash

Describe 'Apple bundle cleanup analysis'
  BeforeEach 'setup_workspace'
  AfterEach 'cleanup_workspace'

  xcode_unavailable() {
    [ "$(uname -s)" != Darwin ] || ! xcrun --sdk macosx --find clang >/dev/null 2>&1
  }

  build_sample() {
    (close_shellspec_fds; struo --cpu-limit 2 --format json build Sample) > "$SPEC_ROOT/build.json" 2> "$SPEC_ROOT/build.log" || {
      cat "$SPEC_ROOT/build.log" "$SPEC_ROOT/build.json" >&2
      return 1
    }
  }

  exercise_bundle_cleanup() (
    cp -R "$REPO_ROOT/fixtures/bundle_extra_entries/." "$WORKSPACE/" || return
    export STRUO_CACHE_PROVIDER=local STRUO_CHANGE_TRACKER=0 STRUO_ANALYSIS_MEMO=1
    export RUST_LOG=struo::commands::graph::analysis=debug
    app="$WORKSPACE/.struo/out/Sample/Sample.app"
    resources="$app/Contents/Resources/en.lproj"
    build_sample && test "$(cat "$resources/Greeting.txt")" = Hello || return
    build_sample || return
    if grep 'stored analysis no longer describes the host' "$SPEC_ROOT/build.log" | grep 'Sample\.app'; then
      return 1
    fi
    mkdir "$app/Unused" && touch "$app/Unused/file" "$resources/Unused.txt" || return
    build_sample || return
    test ! -e "$app/Unused" && test ! -e "$resources/Unused.txt" &&
      test "$(cat "$resources/Greeting.txt")" = Hello && codesign --verify --strict "$app" &&
      "$app/Contents/MacOS/Sample"
  )

  It 'keeps analysis reusable after its own bundle writes and prunes unexpected entries'
    Skip if 'requires macOS and Xcode' xcode_unavailable
    When call exercise_bundle_cleanup
    The status should be success
    The output should equal 'bundle ready'
  End

  change_tracker_unavailable() {
    case "$(uname -s)" in Linux|Darwin) return 1 ;; esac
    return 0
  }

  exercise_filtered_receipt() (
    cp -R "$REPO_ROOT/fixtures/bundle_extra_entries/." "$WORKSPACE/" || return
    export STRUO_CACHE_PROVIDER=local STRUO_CHANGE_TRACKER=1
    export RUST_LOG=struo::commands::graph::build_receipt=debug
    export DIRECTORY_COMMAND="$1" FILTERED_DIRECTORY="$SPEC_ROOT/external"
    mkdir -p "$FILTERED_DIRECTORY" "$WORKSPACE/.struo/out/filtered" || return
    touch "$FILTERED_DIRECTORY/keep.txt" || return
    if [ "$DIRECTORY_COMMAND" = opaque ]; then
      printf 'first\n' > "$FILTERED_DIRECTORY/source.txt" || return
    fi
    struo build filtered --sandbox off --quiet >/dev/null || return
    struo build filtered --sandbox off --quiet >/dev/null 2> "$SPEC_ROOT/unchanged.log" || return
    grep -q 'reused unchanged build receipt' "$SPEC_ROOT/unchanged.log" || {
      cat "$SPEC_ROOT/unchanged.log" >&2
      return 1
    }
    cat "$WORKSPACE/.struo/out/filtered/value.txt"
    printf '\n'
    printf 'second\n' > "$FILTERED_DIRECTORY/source.txt" || return
    struo build filtered --sandbox off --quiet >/dev/null 2> "$SPEC_ROOT/changed.log" || return
    expected='reused unchanged build receipt'
    if [ "$DIRECTORY_COMMAND" = opaque ]; then expected='reason="host path"'; fi
    grep -q "$expected" "$SPEC_ROOT/changed.log" || {
      cat "$SPEC_ROOT/changed.log" >&2
      return 1
    }
    cat "$WORKSPACE/.struo/out/filtered/value.txt"
  )

  It 'reuses typed-only receipts when an excluded entry appears'
    Skip if 'filesystem change tracker unavailable on this host' change_tracker_unavailable
    When call exercise_filtered_receipt typed
    The status should be success
    The output should equal 'keep.txt
keep.txt'
  End

  It 'revalidates opaque commands reading an excluded entry'
    Skip if 'filesystem change tracker unavailable on this host' change_tracker_unavailable
    When call exercise_filtered_receipt opaque
    The status should be success
    The output should equal 'keep.txt:first
keep.txt:second'
  End
End
