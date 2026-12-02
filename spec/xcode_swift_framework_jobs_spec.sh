#shellcheck shell=bash

Describe 'Native Xcode Swift framework jobs'
  BeforeEach 'setup_workspace'
  AfterEach 'cleanup_workspace'

  xcode_unavailable() {
    [ "$(uname -s)" != Darwin ] || ! xcrun --find swiftc >/dev/null 2>&1
  }

  build_frameworks() {
    local jobs=$1 framework
    shift
    "$SPEC_PYTHON3" "$REPO_ROOT/fixtures/xcode_swift_framework_jobs/generate.py" "$WORKSPACE" spec --platform macos "$@" || return
    STRUO_CHANGE_TRACKER=0 STRUO_LOG=struo_core::resources::pool=debug \
      struo --cpu-limit "$jobs" --memory-limit 16GiB -vv build Sample > "$SPEC_ROOT/build.out" 2> "$SPEC_ROOT/build.err" || {
        cat "$SPEC_ROOT/build.out" "$SPEC_ROOT/build.err" >&2
        return 1
      }
    DYLD_FRAMEWORK_PATH="$WORKSPACE/.struo/out/Catalog:$WORKSPACE/.struo/out/Metrics" \
      "$WORKSPACE/.struo/out/Sample/Sample" || return

    for framework in Catalog Metrics; do
      struo --format json query target "$framework" > "$SPEC_ROOT/$framework.json" || return
    done
    "$SPEC_PYTHON3" - "$SPEC_ROOT" "$WORKSPACE/.struo/out" "$jobs" "$(struo_log_dir)"/*.log <<'PY'
import json
from pathlib import Path
import sys

spec, output = map(Path, sys.argv[1:3])
catalog_jobs = int(sys.argv[3])
for module, jobs, count in [('Catalog', catalog_jobs, 33), ('Metrics', 1, 2)]:
    flags = json.loads((spec / f'{module}.json').read_text())['attrs']['swift_flags']
    assert [flag for flag in flags if flag.startswith('-j')] == [f'-j{jobs}'], (module, flags)
    objects = list((output / module / 'Objects/Swift').glob('*.o'))
    assert len(objects) == count, (module, objects)

reservations = []
for path in sys.argv[4:]:
    for line in Path(path).read_text().splitlines():
        fields = json.loads(line)['fields']
        if fields.get('message') == 'resource request acquired' and fields['request_memory_bytes'] == 4 * 1024**3:
            reservations.append(fields['request_cpu_slots'])
assert sorted(reservations) == [1, 1, catalog_jobs], reservations
PY
  }

  It 'builds the same framework-backed program while budgeting the larger target for two jobs'
    Skip if 'requires Xcode' xcode_unavailable
    When call build_frameworks 2
    The status should be success
    The output should equal '39'
    The stderr should equal ''
  End

  It 'honors a job count authored in Other Swift Flags'
    Skip if 'requires Xcode' xcode_unavailable
    When call build_frameworks 3 --catalog-jobs 3
    The status should be success
    The output should equal '39'
    The stderr should equal ''
  End
End
