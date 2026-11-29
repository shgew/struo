#!/usr/bin/env bash
set -euo pipefail

root="$(CDPATH= cd -- "$(dirname "$0")" && pwd)"
if [[ $# != 3 || ! -f "$root/$1/project.sh" ]]; then
  echo "usage: $0 <project> <disposable prepared checkout> <comparison results>" >&2
  exit 2
fi
project="$root/$1"
source "$project/project.sh"
isolate_env
work="$(realpath "$2")"
results="$(realpath "$3")"
if [[ -e "$results/native.json" || -e "$results/native-raw" ]]; then
  echo "Native baseline results already exist; move them before rerunning." >&2
  exit 2
fi
scratch="$(mktemp -d "$(dirname "$work")/native-baseline.XXXXXX")"
trap 'rm -rf "$scratch"' EXIT
mkdir "$results/native-raw"
git clone --quiet "$work" "$scratch/source"
measure() {
  local begin=$(date +%s%N)
  (cd "$work" && sh -c "$native_build") >"$results/native-raw/$1.stdout" 2>"$results/native-raw/$1.stderr"
  local end=$(date +%s%N)
  echo "$(((end-begin)/1000000))" >"$results/native-raw/$1.ms"
  echo "$1 $(((end-begin)/1000000)) ms"
}
rm -rf "$work"
git clone --quiet "$scratch/source" "$work"
measure seed
cp -a "$work" "$scratch/warm"
cases="fresh:"
for file in $edits; do cases="$cases incremental-edit-${file%%/*}:$file"; done
for i in $(seq "${RUNS:-3}"); do
  for scenario in $cases; do
    rm -rf "$work"
    file=${scenario#*:}
    if [[ -z "$file" ]]; then
      git clone --quiet "$scratch/source" "$work"
    else
      cp -a "$scratch/warm" "$work"
      printf '\n// comparison edit %s\n' "$i" >>"$work/$file"
    fi
    measure "${scenario%%:*}--$i"
  done
done
NATIVE_VERSION="$(sh -c "$native_version")" PREPARED_REVISION="$(git -C "$work" rev-parse HEAD)" node --input-type=module - "$results" <<'JS'
import fs from 'node:fs';
const root=process.argv[2];
const samples=fs.readdirSync(`${root}/native-raw`).filter(f=>f.endsWith('.ms')&&f!=='seed.ms').sort().map(f=>{
  const [scenario,round]=f.slice(0,-3).split('--');
  return {scenario,round:Number(round),seconds:Number(fs.readFileSync(`${root}/native-raw/${f}`))/1000};
});
const summary=Object.fromEntries([...new Set(samples.map(s=>s.scenario))].map(s=>{
  const times=samples.filter(x=>x.scenario===s).map(x=>x.seconds).sort((a,b)=>a-b);
  return [s,times[Math.max(0,Math.ceil(times.length/2)-1)]];
}));
const controls='Native phase follows the paired Struo matrix, not interleaved with it. Same prepared commit, working path, toolchain, dev profile and comment edits. Dependencies prefetched. Fresh builds have no native build artifacts; each edit restores the same native warm snapshot. Snapshot copies excluded from timing. Native incremental compilation remains enabled. Three runs do not establish build-time p95 or statistical equivalence.';
fs.writeFileSync(`${root}/native.json`,JSON.stringify({date:new Date().toISOString(),version:process.env.NATIVE_VERSION,prepared_revision:process.env.PREPARED_REVISION,controls,summary,samples},null,2)+'\n');
const {summary:struo}=JSON.parse(fs.readFileSync(`${root}/summary.json`));
const fmt=n=>`${n.toFixed(3)} s`;
fs.writeFileSync(`${root}/NATIVE.md`,['# Native performance bar','',controls,'','| Scenario | Profile | Native | Patched Struo | Struo / native |','| --- | --- | --- | --- | --- |',...struo.map(s=>`| ${s.scenario} | ${s.profile} | ${fmt(summary[s.scenario])} | ${fmt(s.patched.seconds)} | ${(s.patched.seconds/summary[s.scenario]).toFixed(2)}× |`),'','Below 1× favors Struo; above 1× favors the native tool. This repeats one native median across cache profiles because those profiles shape only cache traffic. See [native.json](native.json) for individual samples.',''].join('\n'));
JS
tar -czf "$results/native-raw.tar.gz" -C "$results" native-raw
rm -rf "$results/native-raw"
