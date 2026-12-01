#!/usr/bin/env bash
set -euo pipefail

root="$(CDPATH= cd -- "$(dirname "$0")" && pwd)"
if [[ $# != 3 || ! -f "$root/$1/project.sh" ]]; then
  echo "usage: $0 <project> <baseline binary> <patched binary>" >&2
  exit 2
fi
project="$root/$1"
source "$project/project.sh"
isolate_env
unset STRUO_CACHE_PROVIDER STRUO_CACHE_READ_ONLY
export STRUO_CHANGE_TRACKER=0
state="$root/.state/compare-$1"
results="$project/cache-optimization"
if [[ -e "$state" || -e "$results" ]]; then
  echo "Comparison state or results already exist; move them before rerunning." >&2
  exit 2
fi
mkdir -p "$state/bin" "$state/config/struo" "$state/server" "$results/raw"
cp "$2" "$state/bin/baseline"
cp "$3" "$state/bin/patched"
if cmp -s "$state/bin/baseline" "$state/bin/patched"; then
  echo "The executables are identical; rebuild before comparing." >&2
  exit 2
fi
binary="$state/bin/struo"
work="$state/work"
runs="${RUNS:-3}"
profiles="${PROFILES:-loopback:0:0 rtt-50ms:50:0 rtt-150ms:150:0}"
port="${PORT:-18293}"
git clone --quiet "$repository" "$work"
git -C "$work" -c advice.detachedHead=false checkout --quiet "$revision"
(cd "$work" && setup && sh -c "$native_fetch")
git -C "$work" diff --binary >"$results/setup.patch"
git -C "$work" -c user.name=benchmark -c user.email=benchmark@struo.run \
  -c commit.gpgsign=false commit --quiet --all --allow-empty --message "benchmark setup"
printf '{"token":"%s"}\n' "$(openssl rand -hex 24)" >"$state/token.json"
chmod 600 "$state/token.json"
export BENCHMARK_CACHE_TOKEN
BENCHMARK_CACHE_TOKEN="$(node -p "JSON.parse(require('fs').readFileSync('$state/token.json')).token")"
cat >"$state/config/struo/config.toml" <<EOF
[infrastructures.benchmark]
kind = "http_cache"
url = "http://127.0.0.1:$((port + 1))"
token_env = "BENCHMARK_CACHE_TOKEN"
[infrastructure.cache]
provider = "benchmark"
EOF
export XDG_CONFIG_HOME="$state/config" XDG_CACHE_HOME="$state/local"
server=
proxy=
trap 'kill ${server:-} ${proxy:-} 2>/dev/null || true' EXIT
start() {
  "$binary" --memory-limit 512MiB cache serve --listen "127.0.0.1:$port" \
    --data-dir "$state/server" --token-file "$state/token.json" --max-size 8GiB \
    >>"$state/server.log" 2>&1 &
  server=$!
  node "$root/proxy.mjs" --listen "$((port + 1))" --upstream "$port" \
    --log "$results/raw/$1.jsonl" --rtt-ms "$2" --mbit "$3" &
  proxy=$!
  sleep 0.5
}
stop() {
  kill "$proxy" "$server"
  wait "$proxy" 2>/dev/null || true
  wait "$server" 2>/dev/null || true
  proxy=
  server=
}
measure() {
  local label=$1
  rm -rf "$state/logs"
  local begin=$(date +%s%N)
  XDG_STATE_HOME="$state/logs" "$binary" -C "$work" build "$root_target" --quiet \
    >"$results/raw/$label.stdout" 2>"$results/raw/$label.stderr"
  local end=$(date +%s%N)
  echo "$(((end-begin)/1000000))" >"$results/raw/$label.ms"
  cp "$(ls -S "$state"/logs/struo/logs/*.log | head -1)" "$results/raw/$label.log"
  printf '%s %s ms\n' "$label" "$(((end-begin)/1000000))"
}
cp "$state/bin/baseline" "$binary"
"$binary" -C "$work" query targets --format json >"$results/targets.json"
start seed 0 0
measure seed
stop
cp -a "$state/server" "$state/seed-server"
cp -a "$state/local" "$state/seed-local"
cp -a "$work/.struo" "$state/seed-work"
cases="fresh:"
for file in $edits; do cases="$cases incremental-edit-${file%%/*}:$file"; done
for i in $(seq "$runs"); do
  for scenario in $cases; do
    for profile in $profiles; do
      rest=${profile#*:}
      # Alternate the first binary to balance drift within each pair.
      variants="baseline patched"
      if (( i % 2 == 0 )); then variants="patched baseline"; fi
      for variant in $variants; do
        git -C "$work" restore .
        rm -rf "$work/.struo" "$state/local" "$state/server"
        cp -a "$state/seed-server" "$state/server"
        file=${scenario#*:}
        if [[ -n "$file" ]]; then
          cp -a "$state/seed-work" "$work/.struo"
          cp -a "$state/seed-local" "$state/local"
          printf '\n// comparison edit %s\n' "$i" >>"$work/$file"
        fi
        cp "$state/bin/$variant" "$binary"
        label="${scenario%%:*}--${profile%%:*}--$variant--$i"
        start "$label" "${rest%%:*}" "${rest#*:}"
        measure "$label"
        stop
      done
    done
  done
done
node "$root/compare-summary.mjs" "$results" "$state/bin" "$root_target" \
  "$name_display" "$repository" "$revision" "$runs" "$profiles" "$setup_notes" \
  "$(git -C "$work" rev-parse HEAD)"
tar -czf "$results/raw.tar.gz" -C "$results" raw
rm -rf "$results/raw"
rm -rf "$state/seed-server" "$state/seed-local" "$state/seed-work" "$state/server" "$state/local"
RUNS="$runs" bash "$root/native-baseline.sh" "$1" "$work" "$results"
echo "Results: $results/RESULTS.md"
