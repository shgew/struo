// The remote executor: a Remote Execution API service inside a Web Worker.
import { createExecutor, serveWorker } from "../../lib/reapi-executor.mjs";

const decoder = new TextDecoder();
const read = (files, path) => decoder.decode(files.get(path) ?? new Uint8Array());

// Pretend each command is expensive, so a cached answer is easy to tell apart.
const work = (signal) => new Promise((resolve, reject) => {
  const timer = setTimeout(resolve, 900);
  signal.addEventListener("abort", () => {
    clearTimeout(timer);
    reject(signal.reason);
  }, { once: true });
});

serveWorker(createExecutor({
  commands: {
    async upper({ argv: [, input, output], files, signal }) {
      await work(signal);
      return { files: { [output]: read(files, input).toUpperCase() } };
    },
    async sort({ argv: [, input, output], files, signal }) {
      await work(signal);
      const lines = read(files, input).split("\n").filter(Boolean).sort((a, b) => a.localeCompare(b));
      return { files: { [output]: `${lines.join("\n")}\n` } };
    },
    async wc({ argv: [, input], files, signal }) {
      await work(signal);
      const content = read(files, input);
      const words = content.split(/\s+/).filter(Boolean).length;
      const lines = content.split("\n").filter(Boolean).length;
      return { stdout: `${lines} lines, ${words} words, ${files.get(input)?.length ?? 0} bytes\n` };
    },
  },
}));
