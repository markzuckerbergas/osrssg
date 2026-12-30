// Opens a page in headless Chrome and checks that it boots. No npm packages: Node 22 or newer
// has fetch and WebSocket built in.
//
// usage: node web/tools/cdp_run.mjs <url> [js expression to wait for] [timeout in seconds]
//
// Waits until the expression has a value (default: the loader page's boot report), prints it as
// `RESULT <json>`, and exits 0. Exits 1 if any load timed out or if the page logged any error: a
// console.error, an uncaught exception, a failed request such as a 404, or a Bevy ERROR line.
//
// Environment:
//   CHROME=<path>        Chrome binary (default: the macOS install location)
//   CHROME_FLAGS='...'   extra flags, e.g. '--disable-frame-rate-limit --disable-gpu-vsync'
//   SCREENSHOT=<png>     save a screenshot of the page before exiting
//   SETTLE_MS=<ms>       keep the page running this long after the value arrived, before the
//                        screenshot and the error count (default 3000). Errors after that are
//                        not seen, so 0 only checks that the page got as far as the value.
//   LOADS=<n>            navigate n times in one profile; loads 2+ show the HTTP and code caches
//   NO_CACHE=1           disable the HTTP cache
//   SHOW_LOGS=<n>        print the first n console lines, browser warnings included
import { spawn } from 'node:child_process';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

const [url, exprArg, timeoutArg] = process.argv.slice(2);
if (!url) {
  console.error('usage: node cdp_run.mjs <url> [js expression to wait for] [timeout in seconds]');
  process.exit(2);
}
const expr = exprArg || 'window.__BOOT__ && window.__BOOT__.report';
const timeoutMs = Number(timeoutArg || 60) * 1000;
const env = process.env;
const chromeBin = env.CHROME || '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome';
const profile = mkdtempSync(join(tmpdir(), 'chrome-prof-'));
const port = 9300 + Math.floor(Math.random() * 500);
const chrome = spawn(chromeBin, [
  '--headless=new', `--remote-debugging-port=${port}`, `--user-data-dir=${profile}`,
  '--no-first-run', '--no-default-browser-check', '--window-size=1280,720',
  '--enable-webgl', '--ignore-gpu-blocklist', '--enable-unsafe-swiftshader',
  ...(env.CHROME_FLAGS ? env.CHROME_FLAGS.split(' ') : []),
  'about:blank',
], { stdio: 'ignore' });

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
let exitCode = 1;
try {
  let target;
  for (let i = 0; i < 100 && !target; i++) {
    await sleep(100);
    try {
      const list = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json();
      target = list.find((t) => t.type === 'page');
    } catch {}
  }
  if (!target) throw new Error('Chrome did not expose a page target');
  const ws = new WebSocket(target.webSocketDebuggerUrl);
  await new Promise((res, rej) => { ws.onopen = res; ws.onerror = rej; });

  let id = 0;
  const pending = new Map();
  const logs = [];
  ws.onmessage = (ev) => {
    const m = JSON.parse(ev.data);
    if (m.id && pending.has(m.id)) { pending.get(m.id)(m); pending.delete(m.id); }
    if (m.method === 'Runtime.consoleAPICalled') logs.push(`[${m.params.type}] ` + m.params.args.map((a) => a.value ?? a.description ?? '').join(' '));
    if (m.method === 'Runtime.exceptionThrown') logs.push('[exception] ' + (m.params.exceptionDetails.exception?.description ?? m.params.exceptionDetails.text));
    // Failed requests (404, blocked, wrong MIME type) are reported here, not through the console API.
    // Other levels are kept for SHOW_LOGS; only `error` counts.
    if (m.method === 'Log.entryAdded') logs.push(`[${m.params.entry.level}] ${m.params.entry.text} ${m.params.entry.url ?? ''}`);
  };
  const send = (method, params = {}) => new Promise((res) => { const i = ++id; pending.set(i, res); ws.send(JSON.stringify({ id: i, method, params })); });
  // Bevy's wasm logger prints every level through console.log, so its ERROR lines are matched by text.
  const errors = () => logs.filter((l) => /^\[(error|assert|exception)\]|^\[\w+\] %cERROR%c/.test(l));

  await send('Runtime.enable'); await send('Log.enable'); await send('Page.enable'); await send('Network.enable');
  if (env.NO_CACHE) await send('Network.setCacheDisabled', { cacheDisabled: true });
  const loads = Number(env.LOADS || 1);
  const settleMs = Number(env.SETTLE_MS ?? 3000);
  let value;
  let allLoaded = true;
  for (let n = 1; n <= loads; n++) {
    value = undefined;
    await send('Page.navigate', { url });
    const t0 = Date.now();
    while (Date.now() - t0 < timeoutMs && errors().length === 0) {
      const r = await send('Runtime.evaluate', { expression: `JSON.stringify((${expr}) ?? null)`, returnByValue: true });
      const v = r.result?.result?.value;
      if (v && v !== 'null') { value = v; break; }
      await sleep(250);
    }
    if (loads > 1) console.log(`LOAD ${n} ` + (value ?? 'no value'));
    if (value) await sleep(settleMs);
    else allLoaded = false;
  }
  if (env.SCREENSHOT) {
    const shot = await send('Page.captureScreenshot', { format: 'png' });
    if (shot.result?.data) writeFileSync(env.SCREENSHOT, Buffer.from(shot.result.data, 'base64'));
    console.log(shot.result?.data ? `SCREENSHOT ${env.SCREENSHOT}` : 'SCREENSHOT failed');
  }
  const gl = await send('Runtime.evaluate', { returnByValue: true, expression: `(() => { try { const c = document.createElement('canvas').getContext('webgl2'); const e = c.getExtension('WEBGL_debug_renderer_info'); return c.getParameter(e ? e.UNMASKED_RENDERER_WEBGL : c.RENDERER); } catch (e) { return 'no webgl2: ' + e; } })()` });
  console.log('RENDERER ' + gl.result?.result?.value);
  if (env.SHOW_LOGS) for (const l of logs.slice(0, Number(env.SHOW_LOGS))) console.log('LOG ' + l.slice(0, 400));
  const errs = errors();
  console.log('ERRORS ' + errs.length);
  for (const l of errs.slice(0, 8)) console.log('  ' + l.slice(0, 600));
  if (value) console.log('RESULT ' + value);
  if (!allLoaded && errs.length === 0) console.log('TIMEOUT a load gave no value for ' + expr);
  if (allLoaded && errs.length === 0) exitCode = 0;
  ws.close();
} catch (e) {
  console.log('RUNNER_ERROR ' + e);
} finally {
  chrome.kill('SIGTERM');
  await sleep(500);
  try { rmSync(profile, { recursive: true, force: true }); } catch {}
  process.exit(exitCode);
}
