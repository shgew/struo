# Initial warm-leaf profiling attempt

This capture is confounded and excluded from the warm-path diagnosis. Perf changed PATH and injected DEBUGINFOD_URLS, PERF_BUILDID_DIR and PREFIX. Struo's recorded host environment no longer matched, so graph replay/re-expansion replaced the intended settled-graph warm path. Ten builds succeed and their raw outputs remain; these timings are not a new warm benchmark. The adjacent stable-env run contains the corrected capture and analysis. Raw perf stack-memory files remain local, not in the exported evidence.
