import fs from "node:fs";
import path from "node:path";
import crypto from "node:crypto";
import os from "node:os";
import { execFileSync } from "node:child_process";

const [results, bins, root, project, repository, revision, runs, profiles, setup, preparedRevision] = process.argv.slice(2);
const read = (file) => fs.readFileSync(path.join(results, file), "utf8");
const jsonl = (file) => read(file).split("\n").filter(Boolean).map(JSON.parse);
const percentile = (xs, p) => [...xs].sort((a, b) => a - b)[Math.max(0, Math.ceil(xs.length * p) - 1)] ?? null;
const targets = new Map(JSON.parse(read("targets.json")).map((target) => [target.id, target]));
const graph = new Set();
function visit(id) {
  if (graph.has(id) || !targets.has(id)) return;
  graph.add(id);
  targets.get(id).deps.forEach(visit);
}
visit(root);
const samples = fs.readdirSync(path.join(results, "raw")).filter((file) => file.endsWith(".ms") && file !== "seed.ms").sort().map((file) => {
  const label = file.slice(0, -3);
  const [scenario, profile, variant, round] = label.split("--");
  const requests = jsonl(`raw/${label}.jsonl`);
  const compiled = new Set(jsonl(`raw/${label}.log`).filter((record) => record.fields?.message === "completed cacheable declared graph action" && record.fields.cache !== "hit" && graph.has(record.fields.target)).map((record) => record.fields.target));
  return { scenario, profile, variant, round: Number(round), seconds: Number(read(`raw/${file}`)) / 1000,
    requests: requests.length, methods: Object.fromEntries(["GET", "HEAD", "PUT"].map((method) => [method, requests.filter((r) => r.method === method).length])),
    failed_requests: requests.filter((r) => r.status >= 500).length,
    request_p95_ms: percentile(requests.map((r) => r.ms), 0.95),
    downloaded_bytes: requests.reduce((sum, r) => sum + r.down, 0), uploaded_bytes: requests.reduce((sum, r) => sum + r.up, 0), compiled_targets: compiled.size };
});
const summary = [];
for (const scenario of [...new Set(samples.map((s) => s.scenario))]) {
  for (const profile of [...new Set(samples.map((s) => s.profile))]) {
    const entry = { scenario, profile };
    for (const variant of ["baseline", "patched"]) {
      const group = samples.filter((s) => s.scenario === scenario && s.profile === profile && s.variant === variant);
      entry[variant] = Object.fromEntries(["seconds", "requests", "request_p95_ms", "downloaded_bytes", "uploaded_bytes", "compiled_targets"].map((field) => [field, percentile(group.map((s) => s[field]), 0.5)]));
    }
    entry.improvement_percent = (1 - entry.patched.seconds / entry.baseline.seconds) * 100;
    summary.push(entry);
  }
}
const binary = (variant) => ({ sha256: crypto.createHash("sha256").update(fs.readFileSync(path.join(bins, variant))).digest("hex"), version: execFileSync(path.join(bins, variant), ["--version"], { encoding: "utf8" }).trim() });
const meta = { date: new Date().toISOString(), project, repository, revision, root_target: root, runs: Number(runs), profiles, setup,
  prepared_revision: preparedRevision,
  machine: { os: os.release(), architecture: os.arch(), cpus: os.cpus().length, memory_bytes: os.totalmem() },
  toolchain: execFileSync("rustc", ["--version"], { encoding: "utf8" }).trim(),
  baseline: { ...binary("baseline"), source: process.env.BASELINE_REVISION ?? "unspecified" },
  patched: { ...binary("patched"), source: process.env.PATCHED_REVISION ?? "unspecified" },
  build_notes: process.env.BUILD_NOTES ?? "unspecified",
  controls: "Same working and executable paths; byte-identical baseline remote seed restored before every build. Edits restore the same warm local and target cache snapshots. Snapshot copies and server/proxy startup excluded from time. Change tracker disabled for both to avoid stale watcher subscriptions after snapshot restore. Read-write caching; tools alternate within pairs. Application-level shaping, one RTT per request and new connection; bytes exclude headers. p95 is request latency, not build latency." };
fs.writeFileSync(path.join(results, "summary.json"), JSON.stringify({ meta, summary, samples }, null, 2) + "\n");
const seconds = (n) => `${n.toFixed(3)} s`;
const lines = [`# ${project}: cache optimization comparison`, "", `Unpublished local builds, measured ${meta.date}. Median of ${runs} runs per cell.`, "", meta.controls, "", `Build settings: ${meta.build_notes}.`, "", "| Scenario | Profile | Baseline | Patched | Change | Requests, before → after |", "| --- | --- | --- | --- | --- | --- |",
  ...summary.map((s) => `| ${s.scenario} | ${s.profile} | ${seconds(s.baseline.seconds)} | ${seconds(s.patched.seconds)} | ${Math.abs(s.improvement_percent).toFixed(1)}% ${s.improvement_percent >= 0 ? "faster" : "slower"} | ${s.baseline.requests} → ${s.patched.requests} |`), "", "Full provenance, per-run timings, request p95, transferred bytes and compiled target counts: [summary.json](summary.json). Raw logs: [raw.tar.gz](raw.tar.gz).", "", "The subsequent native baseline phase writes [the native performance comparison](NATIVE.md), including scenarios where Struo loses.", ""];
fs.writeFileSync(path.join(results, "RESULTS.md"), lines.join("\n"));
