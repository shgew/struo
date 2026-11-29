#!/usr/bin/env bash
set -euo pipefail
root=/workspace/amp/repo
project="$root/benchmarks/head-start/helix"
source "$root/benchmarks/head-start/helix/project.sh"
isolate_env
export XDG_CONFIG_HOME="$root/target/perf-home/config"
export XDG_CACHE_HOME="$root/target/perf-home/cache"
export XDG_STATE_HOME="$root/target/perf-home/state"
export STRUO_CACHE_PROVIDER=local
unset STRUO_CHANGE_TRACKER
binary="$root/target/release/struo"
results="$root/target/perf-evidence/live-profile"
mkdir "$results"
mkdir "$results/raw"
cp "$root/.amp/in/warm-profile.sh" "$results/run.sh"
git diff HEAD --binary > "$results/initial-project.patch"
git -C "$root" diff HEAD --binary > "$results/struo-source.patch"
while IFS= read -r -d '' file; do
  git -C "$root" diff --no-index --binary -- /dev/null "$root/$file" >> "$results/struo-source.patch" || [[ $? == 1 ]]
done < <(git -C "$root" ls-files --others --exclude-standard -z -- crates)
cp struo.toml "$results/struo.toml"
git rev-parse HEAD > "$results/project-revision.txt"
git -C "$root" rev-parse HEAD > "$results/struo-base-revision.txt"
sha256sum "$binary" > "$results/binary-sha256.txt"
cargo --version > "$results/cargo-version.txt"
rustc --version --verbose > "$results/rustc-version.txt"
date -u +%FT%TZ > "$results/date.txt"
printf 'scenario\ttool\tround\twall\tuser\tsys\n' > "$results/samples.tsv"
measure() {
  local tool=$1 scenario=$2 round=$3 label="$2--$1--$3"
  TIMEFORMAT=$'%R\t%U\t%S'
  if [[ $tool == cargo ]]; then
    { time cargo build --locked --quiet -p helix-term --bin hx > "$results/raw/$label.stdout" 2> "$results/raw/$label.stderr"; } 2> "$results/raw/$label.time"
  else
    { time "$binary" build "$root_target" --quiet > "$results/raw/$label.stdout" 2> "$results/raw/$label.stderr"; } 2> "$results/raw/$label.time"
    local log
    log=$(ls -t "$XDG_STATE_HOME/struo/logs/"*.log | head -1)
    cp "$log" "$results/raw/$label.log"
  fi
  printf '%s\t%s\t%s\t%s\n' "$scenario" "$tool" "$round" "$(cat "$results/raw/$label.time")" | tee -a "$results/samples.tsv"
}
for tool in cargo struo; do
  measure "$tool" seed 0
  for ((i=1;i<=20;i++)); do measure "$tool" no-op "$i"; done
done
for scenario in leaf core; do
  file=helix-term/src/commands.rs
  [[ $scenario == leaf ]] || file=helix-core/src/lib.rs
  for ((i=1;i<=20;i++)); do
    printf '\n// live profile %s %s\n' "$scenario" "$i" >> "$file"
    git diff HEAD --binary -- "$file" > "$results/raw/$scenario--$i.patch"
    order=(cargo struo)
    ((i % 2)) || order=(struo cargo)
    for tool in "${order[@]}"; do measure "$tool" "$scenario" "$i"; done
  done
done
date -u +%FT%TZ > "$results/finished.txt"
