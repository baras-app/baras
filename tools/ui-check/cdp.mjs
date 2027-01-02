// Headless Chromium over the DevTools protocol, with Node's own WebSocket: no packages.
import { spawn, spawnSync } from "node:child_process";
import { existsSync, mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

const CALL_TIMEOUT_MS = 15000;
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

/** $CHROMIUM when set (no fallback if that path is missing), else the first browser on PATH */
export function findChromium() {
  if (process.env.CHROMIUM) return existsSync(process.env.CHROMIUM) ? process.env.CHROMIUM : null;
  for (const name of ["chromium", "chromium-browser", "google-chrome"]) {
    const found = spawnSync("sh", ["-c", `command -v ${name}`], { encoding: "utf8" }).stdout.trim();
    if (found) return found;
  }
  return null;
}

export async function launch(binary) {
  const profile = mkdtempSync(join(tmpdir(), "ui-check-"));
  const port = 9300 + Math.floor(Math.random() * 600);
  const chrome = spawn(binary, [
    "--headless=new", "--no-sandbox", "--disable-gpu",
    `--remote-debugging-port=${port}`, `--user-data-dir=${profile}`, "about:blank",
  ], { stdio: "ignore" });

  let ws;
  for (let i = 0; i < 50 && !ws; i++) {
    try {
      const targets = await (await fetch(`http://127.0.0.1:${port}/json`)).json();
      const socket = new WebSocket(targets.find((t) => t.type === "page").webSocketDebuggerUrl);
      await new Promise((res, rej) => { socket.onopen = res; socket.onerror = rej; });
      ws = socket;
    } catch { await sleep(200); }
  }
  if (!ws) { chrome.kill(); throw new Error("Chromium did not open a debugging port"); }

  let id = 0;
  const pending = new Map();
  ws.onmessage = (m) => {
    const d = JSON.parse(m.data);
    const call = pending.get(d.id);
    if (!call) return;
    pending.delete(d.id);
    d.error ? call.rej(new Error(d.error.message)) : call.res(d.result);
  };

  const send = (method, params = {}) => Promise.race([
    new Promise((res, rej) => { pending.set(++id, { res, rej }); ws.send(JSON.stringify({ id, method, params })); }),
    new Promise((_, rej) => setTimeout(() => rej(new Error(`${method} timed out`)), CALL_TIMEOUT_MS)),
  ]);

  const evaluate = async (expression) => {
    const r = await send("Runtime.evaluate", { expression, returnByValue: true, awaitPromise: true });
    if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description ?? r.exceptionDetails.text);
    return r.result.value;
  };

  // Chromium keeps writing its profile until it has exited: wait, then remove it
  const close = async () => {
    ws.close();
    const exited = new Promise((res) => chrome.once("exit", res));
    chrome.kill();
    await exited;
    try { rmSync(profile, { recursive: true, force: true, maxRetries: 5, retryDelay: 100 }); } catch {}
  };

  await send("Page.enable");
  await send("Runtime.enable");
  return { send, evaluate, close, sleep };
}
