#!/usr/bin/env bash
set -euo pipefail
repo=/workspace/amp/repo
project="$repo/benchmarks/head-start/helix"
source "$repo/benchmarks/head-start/helix/project.sh"
isolate_env
work="$repo/target/perf-helix"
results="$repo/target/perf-evidence/completed-readiness-live"
baseline=/tmp/struo-before-completed-readiness
patched="$repo/target/release/struo"
mkdir "$results"
mkdir "$results/raw"
cp "$0" "$results/run.sh"
export XDG_CONFIG_HOME="$repo/target/perf-home/config"
export XDG_CACHE_HOME="$repo/target/perf-home/cache"
export XDG_STATE_HOME="$repo/target/perf-home/state"
export STRUO_CACHE_PROVIDER=local
unset STRUO_CHANGE_TRACKER
cd "$work"
git diff HEAD --binary > "$results/initial-project.patch"
git rev-parse HEAD > "$results/project-revision.txt"
git -C "$repo" rev-parse HEAD > "$results/struo-base-revision.txt"
git -C "$repo" diff HEAD --binary -- crates > "$results/struo-source.patch"
while IFS= read -r -d '' file; do
  git -C "$repo" diff --no-index --binary -- /dev/null "$repo/$file" >> "$results/struo-source.patch" || [[ $? == 1 ]]
done < <(git -C "$repo" ls-files --others --exclude-standard -z -- crates)
cp struo.toml "$results/struo.toml"
sha256sum "$baseline" "$patched" > "$results/binary-sha256.txt"
cargo --version > "$results/cargo-version.txt"
rustc --version --verbose > "$results/rustc-version.txt"
lscpu > "$results/cpu.txt"
free -b > "$results/memory.txt"
date -u +%FT%TZ > "$results/date.txt"
printf 'scenario\tvariant\ttool\tround\twall\tuser\tsys\n' > "$results/samples.tsv"
measure() {
  local scenario=$1 variant=$2 tool=$3 round=$4 label="$1--$2--$3--$4" binary
  binary=$patched
  [[ $variant != baseline ]] || binary=$baseline
  TIMEFORMAT=$'%R\t%U\t%S'
  if [[ $tool == cargo ]]; then
    { time cargo build --locked --quiet -p helix-term --bin hx > "$results/raw/$label.stdout" 2> "$results/raw/$label.stderr"; } 2> "$results/raw/$label.time"
  else
    { time "$binary" build "$root_target" --quiet > "$results/raw/$label.stdout" 2> "$results/raw/$label.stderr"; } 2> "$results/raw/$label.time"
    local log="" candidate
    for candidate in "$XDG_STATE_HOME/struo/logs/"*.log; do
      if [[ -z $log || $candidate -nt $log ]]; then log=$candidate; fi
    done
    cp "$log" "$results/raw/$label.log"
  fi
  printf '%s\t%s\t%s\t%s\t%s\n' "$scenario" "$variant" "$tool" "$round" "$(cat "$results/raw/$label.time")" | tee -a "$results/samples.tsv"
}
measure seed baseline cargo 0
for variant in baseline patched; do
  measure seed "$variant" struo 0
done
for tool in cargo struo; do
  variants=(baseline patched)
  [[ $tool == struo ]] || variants=(native)
  for variant in "${variants[@]}"; do
    for ((round=1;round<=20;round++)); do measure no-op "$variant" "$tool" "$round"; done
  done
done
for scenario in leaf core; do
  file=helix-term/src/commands.rs
  [[ $scenario == leaf ]] || file=helix-core/src/lib.rs
  for ((round=1;round<=20;round++)); do
    variants=(baseline patched)
    ((round % 2)) || variants=(patched baseline)
    for variant in "${variants[@]}"; do
      printf '\n// completed readiness %s %s %s\n' "$scenario" "$variant" "$round" >> "$file"
      git diff HEAD --binary -- "$file" > "$results/raw/$scenario--$variant--$round.patch"
      tools=(cargo struo)
      ((round % 2)) || tools=(struo cargo)
      for tool in "${tools[@]}"; do
        measure "$scenario" "$variant" "$tool" "$round"
        measure "$scenario-no-op" "$variant" "$tool" "$round"
      done
    done
  done
done
date -u +%FT%TZ > "$results/finished.txt"
