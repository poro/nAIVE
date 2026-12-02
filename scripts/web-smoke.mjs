// Open nAIVE web pages one at a time in headless Chrome with WebGPU, let each
// run, screenshot it, and fail on anything the page or the GPU complains about.
// Run it through scripts/web-smoke.sh, which exports and serves the games.
//
// Usage: node scripts/web-smoke.mjs <out-dir> <base-url> <name>=<path> ...
//   CHROME        Chrome binary (default: Google Chrome on macOS, else google-chrome)
//   CHROME_FLAGS  extra flags, space-separated (for example a software WebGPU adapter)
//   SETTLE        milliseconds to let each page run before the screenshot (default 4000)
//   ANSWER_TIMEOUT  milliseconds Chrome gets to answer each request (default 20000)
import { spawn } from "node:child_process";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

const [outDir, baseUrl, ...pages] = process.argv.slice(2);
if (!outDir || !baseUrl || !pages.length) {
  console.error("usage: node scripts/web-smoke.mjs <out-dir> <base-url> <name>=<path> ...");
  process.exit(2);
}
const chrome = process.env.CHROME ||
  (process.platform === "darwin" ? "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome" : "google-chrome");
const extraFlags = (process.env.CHROME_FLAGS || "").split(" ").filter(Boolean);
const settle = Number(process.env.SETTLE || 4000);
// How long Chrome gets to answer any one request. A page that hangs its main
// thread or its GPU fails here instead of stalling the whole run.
const answerTimeout = Number(process.env.ANSWER_TIMEOUT || 20000);
const sleep = ms => new Promise(resolve => setTimeout(resolve, ms));

// Expected in every run: audio waits for the first input, and the demo
// project has a triangle.slang that the build doesn't precompile (the
// triangle is only drawn with no scene).
const harmless = [/AudioContext was not allowed to start/, /triangle\.slang/, /favicon\.ico/];

mkdirSync(outDir, { recursive: true });
const results = [];
let port = 9300 + Math.floor(Math.random() * 500);
for (const page of pages) {
  const split = page.indexOf("=");
  const name = page.slice(0, split);
  const url = new URL(page.slice(split + 1), baseUrl).href;
  const problems = [];
  const profile = mkdtempSync(join(tmpdir(), "naive-web-smoke-"));
  port += 1;
  const browser = spawn(chrome, [
    "--headless=new", "--enable-unsafe-webgpu", "--enable-logging=stderr", "--v=0",
    `--remote-debugging-port=${port}`, `--user-data-dir=${profile}`, "--window-size=1280,800",
    ...extraFlags, "about:blank",
  ], { stdio: ["ignore", "ignore", "pipe"] });
  let exited = false;
  browser.on("exit", () => { exited = true; });
  // Chrome prints GPU device errors here even when the page's console misses them.
  // The last lines are kept to explain a page that hangs.
  const recent = [];
  browser.stderr.on("data", data => {
    for (const line of String(data).split("\n")) {
      if (/gpu_device\.cc|panicked/.test(line)) problems.push(line.replace(/^\[[^\]]*\] /, ""));
      if (line.trim() && !line.startsWith("DevTools listening")) {
        recent.push(line.replace(/^\[[^\]]*\] /, ""));
        if (recent.length > 8) recent.shift();
      }
    }
  });
  let started = false;
  try {
    let target;
    for (let i = 0; i < 75 && !target; i++) {
      await sleep(200);
      try {
        target = (await (await fetch(`http://127.0.0.1:${port}/json`)).json()).find(t => t.type === "page");
      } catch {}
    }
    if (!target) throw new Error(`Chrome did not start (${chrome})`);
    const socket = new WebSocket(target.webSocketDebuggerUrl);
    await new Promise((resolve, reject) => {
      socket.addEventListener("open", resolve);
      socket.addEventListener("error", reject);
    });
    let id = 0;
    const pending = new Map();
    socket.addEventListener("message", event => {
      const message = JSON.parse(event.data);
      if (message.id && pending.has(message.id)) {
        pending.get(message.id)(message);
        pending.delete(message.id);
      } else if (message.method === "Runtime.consoleAPICalled" && ["error", "warning", "assert"].includes(message.params.type)) {
        problems.push(`console ${message.params.type}: ${message.params.args.map(a => a.value ?? a.description ?? "").join(" ")}`);
      } else if (message.method === "Runtime.exceptionThrown") {
        const details = message.params.exceptionDetails;
        problems.push(`exception: ${details.exception?.description || details.text}`);
      } else if (message.method === "Log.entryAdded" && ["error", "warning"].includes(message.params.entry.level)) {
        const entry = message.params.entry;
        problems.push(`${entry.source} ${entry.level}: ${entry.text}${entry.url ? ` (${entry.url})` : ""}`);
      }
    });
    let lost = null;
    socket.addEventListener("close", () => {
      lost = "Chrome closed the connection (it may have crashed)";
      for (const resolve of pending.values()) resolve({ lost });
      pending.clear();
    });
    const send = (method, params = {}) => new Promise((resolve, reject) => {
      if (lost) return reject(new Error(lost));
      const call = ++id;
      const timer = setTimeout(() => {
        pending.delete(call);
        reject(new Error(`${method} got no answer in ${answerTimeout / 1000} seconds; the page or its GPU is hung`));
      }, answerTimeout);
      pending.set(call, message => {
        clearTimeout(timer);
        if (message.lost) reject(new Error(message.lost));
        else resolve(message);
      });
      socket.send(JSON.stringify({ id: call, method, params }));
    });
    const evaluate = async expression =>
      (await send("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true })).result?.result?.value;
    await send("Runtime.enable");
    await send("Log.enable");
    await send("Page.enable");
    await send("Page.navigate", { url });
    for (let i = 0; i < 120 && !(await evaluate("!!window.naiveStarted || !!window.naiveError")); i++) await sleep(250);
    started = await evaluate("!!window.naiveStarted");
    const error = await evaluate("window.naiveError || null");
    if (error) problems.push(`page error: ${error}`);
    if (!started && !error) problems.push("did not start within 30 seconds");
    await sleep(settle);
    const shot = await send("Page.captureScreenshot", { format: "png" });
    writeFileSync(join(outDir, `${name}.png`), Buffer.from(shot.result.data, "base64"));
    socket.close();
  } catch (error) {
    problems.push(`harness: ${error.message || error}`);
    for (const line of recent) problems.push(`chrome: ${line}`);
  }
  // A hung GPU can keep Chrome from exiting on SIGTERM.
  browser.kill();
  for (let i = 0; i < 30 && !exited; i++) await sleep(100);
  if (!exited) browser.kill("SIGKILL");
  await sleep(300);
  rmSync(profile, { recursive: true, force: true });
  const real = [...new Set(problems.filter(p => !harmless.some(pattern => pattern.test(p))))];
  results.push({ name, url, started, problems: real });
  // Written after every page so a run that is cut short still says how far it got.
  writeFileSync(join(outDir, "results.json"), JSON.stringify(results, null, 1));
  console.log(`${real.length ? "FAIL" : "ok  "}  ${name}`);
  for (const problem of real.slice(0, 10)) console.log(`        ${problem.slice(0, 300).replace(/\n/g, " ")}`);
}
const failed = results.filter(r => r.problems.length).length;
console.log(`\n${results.length - failed} of ${results.length} pages ran cleanly; screenshots in ${outDir}`);
process.exit(failed ? 1 : 0);
