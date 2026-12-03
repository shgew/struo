#shellcheck shell=bash

Describe 'Xcode resource directory probes'
  BeforeEach 'setup_workspace'
  AfterEach 'cleanup_workspace'

  xcode_unavailable() {
    [ "$(uname -s)" != Darwin ] || ! xcrun --find swiftc >/dev/null 2>&1
  }

  build_app() {
    (close_shellspec_fds; STRUO_CHANGE_TRACKER=0 STRUO_TARGET_OUTCOMES=0 struo build --format json App) > "$SPEC_ROOT/build.json" 2> "$SPEC_ROOT/build.err" || {
      cat "$SPEC_ROOT/build.err" >&2
      return 1
    }
  }

  rebuild_with_resource_directory_changes() {
    python3 "$REPO_ROOT/fixtures/xcode_resource_directory_probes/generate.py" "$WORKSPACE" --nibs 2 || return
    mkdir "$SPEC_ROOT/bin" || return
    cat > "$SPEC_ROOT/bin/find" <<'SH'
#!/bin/sh
if [ "$#" -eq 5 ] && [ "$2 $3 $4 $5" = '-maxdepth 0 -type d' ]; then
  echo 'resource classification must not use a find subprocess' >&2
  exit 72
fi
exec /usr/bin/find "$@"
SH
    chmod +x "$SPEC_ROOT/bin/find" || return
    PATH="$SPEC_ROOT/bin:$PATH"
    export PATH
    build_app || return
    app="$WORKSPACE/.struo/out/App/App.app"
    test -s "$app/Assets.car" || return 1
    test "$(plutil -extract hello raw "$app/en.lproj/Localizable.strings")" = Hello || return 1
    cat "$app/Folder/nested/payload.txt" "$app/Payload.bundle/payload.txt" "$app/View001.nib/runtime.nib" "$app/Switch.nib" || return

    rm "$WORKSPACE/Switch.nib" && mkdir "$WORKSPACE/Switch.nib" || return
    printf 'directory\n' > "$WORKSPACE/Switch.nib/runtime.nib"
    build_app && cat "$app/Switch.nib/runtime.nib" || return

    rm "$WORKSPACE/Switch.nib/runtime.nib" && rmdir "$WORKSPACE/Switch.nib" || return
    printf 'flat\n' > "$WORKSPACE/Switch.nib"
    build_app && cat "$app/Switch.nib" || return

    printf 'restored file\n' > "$WORKSPACE/Switch.nib"
    build_app && cat "$app/Switch.nib"
  }

  It 'bundles resources without directory subprocesses and refreshes the product when the resource type changes'
    Skip if 'requires Xcode' xcode_unavailable
    When call rebuild_with_resource_directory_changes
    The status should be success
    The output should equal "folder
bundle
view 1
flat
directory
flat
restored file"
  End
End
