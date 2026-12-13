// Protocol-neutral TCP proxy that emulates a network path between a build tool
// and its cache server: each direction delays bytes by half the round trip and
// serializes them through a shared link of the given bandwidth, and a new
// connection pays one round trip before its first byte reaches the server.
// It runs at application level, so it does not model TCP congestion or loss.
//
// node tcp-delay.mjs LISTEN_PORT UPSTREAM_HOST:PORT RTT_MS MBITS LOG_FILE
import net from "node:net";
import fs from "node:fs";

const [listenPort, upstream, rttMs, mbits, logFile] = process.argv.slice(2);
const [upHost, upPort] = upstream.split(":");
const oneWay = Number(rttMs) / 2;
const bytesPerMs = Number(mbits) > 0 ? (Number(mbits) * 1e6) / 8 / 1000 : Infinity;
const stats = { connections: 0, up: 0, down: 0 };
const links = { up: 0, down: 0 };

// Chunks leave in arrival order: one timer per direction drains a FIFO queue,
// since separate timers round to whole milliseconds and could reorder bytes.
function pipe(from, to, dir, readyAt) {
  const queue = [];
  let timer = null;
  let ended = false;
  const drain = () => {
    timer = null;
    const now = performance.now();
    while (queue.length && queue[0].at <= now) to.write(queue.shift().chunk);
    if (queue.length) timer = setTimeout(drain, Math.max(1, queue[0].at - now));
    else if (ended) to.end();
  };
  // The link is shared by every connection, so a paused connection may have
  // nothing queued itself; it resumes on its own timer once the link's
  // backlog would have drained, never from another connection's traffic.
  let resumeTimer = null;
  const resumeLater = () => {
    const wait = links[dir] - performance.now() - 25;
    resumeTimer = setTimeout(() => {
      resumeTimer = null;
      if (links[dir] - performance.now() > 50) resumeLater();
      else from.resume();
    }, Math.max(1, wait));
  };
  from.on("data", (chunk) => {
    const now = performance.now();
    const start = Math.max(now, readyAt(), links[dir]);
    links[dir] = start + chunk.length / bytesPerMs;
    const at = Math.max(links[dir] + oneWay, queue.length ? queue[queue.length - 1].at : 0);
    queue.push({ at, chunk });
    stats[dir] += chunk.length;
    if (!timer) timer = setTimeout(drain, Math.max(1, at - now));
    if (links[dir] - now > 50 && !resumeTimer) {
      from.pause();
      resumeLater();
    }
  });
  from.on("end", () => {
    ended = true;
    if (!timer) drain();
  });
  from.on("error", () => to.destroy());
}

const server = net.createServer({ noDelay: true, allowHalfOpen: true }, (client) => {
  stats.connections += 1;
  const opened = performance.now();
  const target = net.connect({ host: upHost, port: Number(upPort), noDelay: true, allowHalfOpen: true });
  pipe(client, target, "up", () => opened + 2 * oneWay);
  pipe(target, client, "down", () => opened);
  target.on("error", () => client.destroy());
});

server.listen(Number(listenPort), "127.0.0.1");
const flush = () => fs.writeFileSync(logFile, JSON.stringify({ rtt_ms: Number(rttMs), mbits: Number(mbits), ...stats }) + "\n");
setInterval(flush, 1000).unref();
process.on("SIGUSR1", flush);
for (const signal of ["SIGTERM", "SIGINT"]) process.on(signal, () => { flush(); process.exit(0); });
