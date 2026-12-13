import { Compute } from "../../lib/compute.mjs";
import { workerFetch } from "../../lib/reapi-executor.mjs";

const $ = (id) => document.getElementById(id);
const decoder = new TextDecoder();
let worker;
let compute;
let running;
const stats = { executed: 0, cached: 0 };

function startWorker() {
  worker?.terminate();
  worker = new Worker(new URL("./worker.mjs", import.meta.url), { type: "module" });
  compute = new Compute({ url: "https://executor.worker", fetch: workerFetch(worker) });
  stats.executed = 0;
  stats.cached = 0;
  $("log").replaceChildren();
  log("Executor started in a Web Worker. Its cache is empty.");
  render();
}

function log(message) {
  const item = document.createElement("li");
  item.textContent = message;
  $("log").prepend(item);
}

function render() {
  $("executed").textContent = stats.executed;
  $("cached").textContent = stats.cached;
}

function action(command, input) {
  const base = { inputs: { "input.txt": input }, timeoutMs: 10_000 };
  if (command === "wc") return { ...base, argv: ["wc", "input.txt"] };
  return { ...base, argv: [command, "input.txt", "out/result.txt"], outputs: ["out/result.txt"] };
}

async function run() {
  const command = $("command").value;
  const controller = new AbortController();
  running = controller;
  $("run").disabled = true;
  $("cancel").disabled = false;
  $("result").dataset.state = "running";
  $("status").textContent = "Running…";
  $("output").textContent = "";
  const started = performance.now();
  try {
    const run = await compute.run(action(command, $("input").value), { signal: controller.signal });
    const elapsed = Math.round(performance.now() - started);
    const digest = run.result.outputs["out/result.txt"] ?? run.result.stdout;
    $("output").textContent = digest ? decoder.decode(await compute.getBlob(digest)) : "";
    $("result").dataset.state = run.cached ? "cached" : "executed";
    $("status").textContent = run.cached
      ? `Cached result in ${elapsed} ms. The worker did not run the command.`
      : `Executed by the worker in ${elapsed} ms.`;
    $("digest").textContent = `action ${run.actionDigest.hash.slice(0, 16)}…`;
    stats[run.cached ? "cached" : "executed"]++;
    log(run.cached ? `Answered ${command} from the action cache.` : `Ran ${command} in the worker.`);
  } catch (error) {
    $("result").dataset.state = "failed";
    $("status").textContent = controller.signal.aborted ? "Cancelled." : `Failed: ${error.message}`;
    log(controller.signal.aborted ? `Cancelled ${command}.` : `Failed ${command}.`);
  } finally {
    running = undefined;
    $("run").disabled = false;
    $("cancel").disabled = true;
    render();
  }
}

$("run").addEventListener("click", run);
$("cancel").addEventListener("click", () => running?.abort(new Error("cancelled")));
$("restart").addEventListener("click", startWorker);
startWorker();
