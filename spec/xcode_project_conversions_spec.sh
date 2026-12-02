#shellcheck shell=bash

Describe 'Xcode workspace classic project conversion'
  BeforeEach 'setup_workspace'
  AfterEach 'cleanup_workspace'

  xcode_unavailable() {
    [ "$(uname -s)" != Darwin ] || ! xcrun --find clang >/dev/null 2>&1
  }

  project_query() {
    (close_shellspec_fds; STRUO_CHANGE_TRACKER=0 RUST_LOG=off struo --format json query 'MATCH (t:Target) RETURN t.id')
  }

  build_tools() {
    local fixture="$REPO_ROOT/fixtures/native_graphs/xcode-project-conversions"
    if [ "$#" -gt 1 ]; then
      cp -R "$fixture/Tools.xcworkspace" "$WORKSPACE/" || return
    fi
    local target native
    for target do
      mkdir "$WORKSPACE/$target.xcodeproj" || return
      sed "s/TARGET_NAME/$target/g" "$fixture/project.pbxproj.in" > "$WORKSPACE/$target.xcodeproj/project.pbxproj" || return
      sed "s/TARGET_MESSAGE/\"$target\"/g" "$fixture/tool.c" > "$WORKSPACE/$target.c" || return
      native="$SPEC_ROOT/native/$target"
      (close_shellspec_fds; xcodebuild -project "$WORKSPACE/$target.xcodeproj" -target "$target" -configuration Debug \
        CONFIGURATION_BUILD_DIR="$native" ARCHS="$(uname -m)" CODE_SIGNING_ALLOWED=NO) > "$SPEC_ROOT/native.log" 2>&1 || {
        cat "$SPEC_ROOT/native.log" >&2
        return 1
      }
      [ "$("$native/$target")" = "$target" ] || return 1
    done

    export CONVERSION_LOG="$SPEC_ROOT/conversions"
    : > "$CONVERSION_LOG"
    mkdir "$SPEC_ROOT/tools" || return
    cat > "$SPEC_ROOT/tools/plutil" <<'SH'
#!/bin/sh
for argument do
    case $argument in */project.pbxproj) printf '%s\n' convert >> "$CONVERSION_LOG"; break ;; esac
done
exec /usr/bin/plutil "$@"
SH
    chmod +x "$SPEC_ROOT/tools/plutil" || return
    PATH="$SPEC_ROOT/tools:$PATH" project_query \
      > "$SPEC_ROOT/query.json" 2> "$SPEC_ROOT/query.log" || { cat "$SPEC_ROOT/query.log" >&2; return 1; }
    jq -e '[.rows[][0] | select(. != "xcode")] | sort == ($ARGS.positional | sort)' \
      "$SPEC_ROOT/query.json" --args "$@" >/dev/null || {
      cat "$SPEC_ROOT/query.json" >&2
      return 1
    }

    for target do
      (close_shellspec_fds; STRUO_CHANGE_TRACKER=0 struo build "$target") \
        > "$SPEC_ROOT/build.log" 2>&1 || { cat "$SPEC_ROOT/build.log" >&2; return 1; }
      "$WORKSPACE/.struo/out/$target/$target" || return
    done
    if [ "$(wc -l < "$CONVERSION_LOG" | tr -d ' ')" -ne 1 ]; then
      printf 'The workspace converted classic project manifests in separate processes.\n' >&2
      return 1
    fi
  }

  check_diagnostic_order() {
    local fixture="$REPO_ROOT/fixtures/native_graphs/xcode-project-conversions"
    cp -R "$fixture/Tools.xcworkspace" "$WORKSPACE/" || return
    mkdir "$WORKSPACE/First.xcodeproj" "$WORKSPACE/Second.xcodeproj" || return
    printf '%s\n' '{"objects":{}}' > "$WORKSPACE/First.xcodeproj/project.pbxproj" || return
    if project_query > "$SPEC_ROOT/query.out" 2> "$SPEC_ROOT/first.err"; then
      printf 'The project with no root object unexpectedly resolved.\n' >&2
      return 1
    fi

    printf '%s\n' '{' > "$WORKSPACE/Second.xcodeproj/project.pbxproj" || return
    if project_query > "$SPEC_ROOT/query.out" 2> "$SPEC_ROOT/both.err"; then
      printf 'The malformed workspace unexpectedly resolved.\n' >&2
      return 1
    fi
    jq -e --slurpfile first "$SPEC_ROOT/first.err" '
      .error.code == "target_kind_analysis_failed" and
      .error.diagnostics == $first[0].error.diagnostics and
      (.error.diagnostics[0].message | contains("rootObject"))
    ' "$SPEC_ROOT/both.err" >/dev/null || {
      cat "$SPEC_ROOT/first.err" "$SPEC_ROOT/both.err" >&2
      return 1
    }
  }

  check_stderr_limit() {
    local fixture="$REPO_ROOT/fixtures/native_graphs/xcode-project-conversions"
    cp -R "$fixture/Tools.xcworkspace" "$WORKSPACE/" || return
    local target
    for target in First Second; do
      mkdir "$WORKSPACE/$target.xcodeproj" || return
      sed "s/TARGET_NAME/$target/g" "$fixture/project.pbxproj.in" > "$WORKSPACE/$target.xcodeproj/project.pbxproj" || return
      sed "s/TARGET_MESSAGE/\"$target\"/g" "$fixture/tool.c" > "$WORKSPACE/$target.c" || return
    done
    mkdir "$SPEC_ROOT/tools" || return
    cat > "$SPEC_ROOT/tools/plutil" <<'SH'
#!/bin/sh
for argument do
    case $argument in
        */First.xcodeproj/project.pbxproj)
            (/bin/dd if=/dev/zero bs=1048576 count=17 2>/dev/null) >&2
            break
            ;;
    esac
done
exec /usr/bin/plutil "$@"
SH
    chmod +x "$SPEC_ROOT/tools/plutil" || return
    if PATH="$SPEC_ROOT/tools:$PATH" project_query > "$SPEC_ROOT/query.out" 2> "$SPEC_ROOT/query.err"; then
      printf 'The project with oversized converter stderr unexpectedly resolved.\n' >&2
      return 1
    fi
    jq -e 'any(.error.diagnostics[]; .message | contains("host command output exceeds the 16 mebibyte analysis limit"))' \
      "$SPEC_ROOT/query.err" >/dev/null || { cat "$SPEC_ROOT/query.err" >&2; return 1; }
  }

  It 'converts both present classic projects together and builds the corresponding executables'
    Skip if 'requires Xcode' xcode_unavailable
    When call build_tools First Second
    The status should be success
    The line 1 of stdout should equal 'First'
    The line 2 of stdout should equal 'Second'
    The stderr should equal ''
  End

  It 'reports an earlier missing root object before a later plutil conversion failure'
    Skip if 'requires Xcode' xcode_unavailable
    When call check_diagnostic_order
    The status should be success
    The stderr should equal ''
  End

  It 'resolves a standalone classic project and builds its native product'
    Skip if 'requires Xcode' xcode_unavailable
    When call build_tools First
    The status should be success
    The stdout should equal 'First'
    The stderr should equal ''
  End

  It 'preserves the host output limit for classic converter diagnostics'
    Skip if 'requires Xcode' xcode_unavailable
    When call check_stderr_limit
    The status should be success
    The stderr should equal ''
  End
End
