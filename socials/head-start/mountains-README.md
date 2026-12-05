# Helix mountain replay

This cut focuses on fresh-checkout cache restores: unchanged sources, a leaf
comment and a core comment. It keeps the separate already-built leaf loss and
the workspace-private mode control on the closing conditions card. The store
is a seeded same-orb filesystem provider, not cloud cache.

Cargo finishes first in all three measured restore scenes. The header reads
"cache benchmark", not an implied speedup. Each scene shows its verified
action hits: 845/845 unchanged, 841/845 leaf and 837/845 core. The unchanged
Struo median is 30.905 seconds despite zero spawned build commands, compared
with Cargo's 21.960 seconds. This cut presents that result, not a cache win.

## Source and evidence

The renderer is a source-derived reconstruction of Asmit's mountain style,
including the Alpine heightfield, terraces, climbers, flight camera and CRT
finish. The original source archive was unavailable because its thread was
archived. The reconstruction uses the runnable source recovered from the full
transcripts of these threads, rather than claiming a byte-identical recovery:

- https://ampcode.com/threads/T-01a21cc4-a5fd-73b5-a551-31bbc0178635
- https://ampcode.com/threads/T-01a235fe-deb8-7575-a774-805bd36aa784

The Helix JSON selects `accepted-summary.json` from the retained default-mode
fresh-checkout experiment on published main 9cbebd57. All six race durations
come directly from that summary, with five observations per tool per cell.
The measured executable is the retained recovery release build on its recorded
baseline plus patch, not a downloaded tagged release. The driver verifies
that runtime source and Cargo manifests remain unchanged through the main
pin. See the experiment README for binary hashes, commands, raw evidence and
the separately retained private-state population. Neither mode is pooled
with the older n=20 warm-edit comparison.

Each pair climbs to the same summit. Paths and movement are illustrative;
finish clocks represent measured end-to-end medians. All three scenes run
at four times measured time, with that scale visible. An unchanged-source
fresh restore is not a warm no-op. Comment edits can leave intermediate
metadata unchanged.

The closing conditions card discloses default shared-cache mode, empty local
outputs/compiler state, prefetched dependencies, the fixed original seed,
unflushed OS cache and the separately excluded seed cost. Cargo keeps native
incremental defaults. The opt-in workspace-private mode deliberately keeps
stateful results private; its fresh-checkout loss stays on the closing card,
alongside the older warm leaf-edit loss. The cut makes no cloud-cache,
cold-build parity or build-p95 claim.
The cut is silent; no original soundtrack was recovered.

## Render

Requires Node with native WebSocket support, agent-browser/Chromium and ffmpeg.
Run from the repository root. Do not render while measuring benchmarks.

```sh
amp orb service start helix-mountains \
  --command 'node socials/head-start/render-mountains.mjs --serve' \
  --port 8107 --portal
agent-browser --session mountain-0 open http://localhost:8107/socials/head-start/mountains.html
agent-browser --session mountain-0 set viewport 960 540 2
agent-browser --session mountain-0 wait --fn 'window.READY === true'
node socials/head-start/render-mountains.mjs --stills
node socials/head-start/render-mountains.mjs
agent-browser --session mountain-0 close
amp orb service stop helix-mountains
```

The allowlisted server exposes only the renderer, selected summary and its
fonts/mark, not the repository or raw benchmark logs. The render driver reads
the browser's CDP endpoint, evaluates exact numbered frames, and streams JPEGs
to ffmpeg without keeping thousands of intermediate image files.

Output is under `.amp/in/artifacts/helix-cache-mountains/`. `part-0.mp4`
is the complete video in the single-worker command above. `render-info.json`
records source hashes, frame count, playback scales and exact durations.
`clock-checks.json` checks that each climber finishes after, not before, its
expected deadline, and asserts all six medians and their sample counts against
the retained summary. Inspect stills and the finished video before use.

For faster rendering, open at most three sessions, named `mountain-0`,
`mountain-1`, `mountain-2`, on the same page with the same viewport and ready
check. Run three drivers concurrently with `--part=0/3`, `--part=1/3`,
`--part=2/3`, then concatenate their disjoint frame ranges in index order with
ffmpeg's concat demuxer and `-c copy`. Close all three sessions afterward.
The final file must contain exactly `render-info.json`'s frame count, decode
without errors, and show each scene's measured winner and conditions.

No social publication is authorized by a rendering request. Obtain approval
for both the video and post text before posting.
