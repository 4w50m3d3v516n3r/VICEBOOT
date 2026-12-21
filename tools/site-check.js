// Loads pages of the SDK's documentation site in headless Chrome and fails on any script error, console
// error or file that didn't load (ADR 0080, D6). Optionally takes a screenshot of each page.
//
//   node tools/site-check.js <chrome> <site folder> [--shots <folder>] [--dark] [--only <part of a path>]
//        [--may-stand <example,...>] [page ...]
//
// Without pages it checks every page that has an interactive tool (`data-tool=`), the front pages, the effect
// articles and some API pages. On each, the first animation must move, except one of the examples after `--may-stand`
// (the `--small` run: slower programs, recorded at another moment, ADR 0057 addendum 1). Needs Node 22 (WebSocket and fetch built in). Exit code 1 if a page had a problem.
'use strict';
const { spawn } = require('child_process');
const fs = require('fs');
const path = require('path');
const os = require('os');
const { pathToFileURL } = require('url');

const args = process.argv.slice(2);
const chrome = args.shift(), site = path.resolve(args.shift() || '');
let shots = null, dark = false, only = null;
const mayStand = new Set();
const pages = [];
while (args.length) {
  const a = args.shift();
  if (a === '--shots') shots = args.shift();
  else if (a === '--dark') dark = true;
  else if (a === '--only') only = args.shift();
  else if (a === '--may-stand') (args.shift() || '').split(',').filter(Boolean).forEach((n) => mayStand.add(n));
  else pages.push(a);
}
if (!chrome || !fs.existsSync(path.join(site, 'index.html'))) {
  console.error('usage: node tools/site-check.js <chrome> <site folder> [--shots <folder>] [--dark] [page ...]');
  process.exit(2);
}

function walk(dir, out) {
  for (const e of fs.readdirSync(dir, { withFileTypes: true })) {
    const p = path.join(dir, e.name);
    if (e.isDirectory()) walk(p, out);
    else if (e.name.endsWith('.html')) out.push(p);
  }
  return out;
}

if (!pages.length) {
  for (const p of walk(site, [])) {
    const rel = path.relative(site, p).split(path.sep).join('/');
    const html = fs.readFileSync(p, 'utf8');
    const front = /^(index|(en|de)\/(index|start|machine|graphics|effects\/[a-z]+)|(en|de)\/api\/index)\.html$/.test(rel);
    const sample = /^(en|de)\/api\/(c64_sys\/struct\.Sprite|c64_gfx\/struct\.Actor|c64_irq\/fn\.set_rasters)\.html$/.test(rel);
    if (html.includes('data-tool=') || front || sample) pages.push(rel);
  }
}
const list = pages.filter(p => !only || p.includes(only)).sort();
if (!list.length) { console.error('site-check: no pages'); process.exit(2); }

const sleep = ms => new Promise(r => setTimeout(r, ms));
const port = 9400 + Math.floor(Math.random() * 500);
const profile = fs.mkdtempSync(path.join(os.tmpdir(), 'site-check-'));
const browser = spawn(chrome, ['--headless=new', '--disable-gpu', '--hide-scrollbars', `--remote-debugging-port=${port}`,
  '--allow-file-access-from-files', '--window-size=1280,900', `--user-data-dir=${profile}`, 'about:blank'], { stdio: 'ignore' });

(async () => {
  let targets;
  for (let i = 0; i < 100 && !targets; i++) {
    try { targets = await (await fetch(`http://127.0.0.1:${port}/json`)).json(); } catch { await sleep(200); }
  }
  if (!targets) throw new Error('Chrome did not answer');
  const ws = new WebSocket(targets.find(t => t.type === 'page').webSocketDebuggerUrl);
  await new Promise((ok, no) => { ws.onopen = ok; ws.onerror = no; });
  let id = 0;
  const wait = {}, events = [];
  ws.onmessage = m => {
    const d = JSON.parse(m.data);
    if (d.id && wait[d.id]) { wait[d.id](d); delete wait[d.id]; } else if (d.method) events.push(d);
  };
  const call = async (method, params = {}) => {
    const d = await new Promise(r => { wait[++id] = r; ws.send(JSON.stringify({ id, method, params })); });
    if (d.error) throw new Error(`${method}: ${d.error.message}`);
    return d.result;
  };
  await call('Page.enable');
  await call('Runtime.enable');
  await call('Log.enable');
  await call('Network.enable');
  if (dark) await call('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-color-scheme', value: 'dark' }] });

  let bad = 0, moving = 0, standing = 0;
  for (const rel of list) {
    events.length = 0;
    const url = pathToFileURL(path.join(site, rel)).href; // also for \\wsl.localhost\... folders
    await call('Page.navigate', { url });
    for (let i = 0; i < 50 && !events.some(e => e.method === 'Page.loadEventFired'); i++) await sleep(100);
    await sleep(400); // the tools draw after load
    const problems = [];
    for (const e of events) {
      const p = e.params;
      if (e.method === 'Runtime.exceptionThrown') problems.push('exception: ' + (p.exceptionDetails.exception?.description || p.exceptionDetails.text));
      if (e.method === 'Runtime.consoleAPICalled' && (p.type === 'error' || p.type === 'assert'))
        problems.push('console: ' + p.args.map(a => a.value ?? a.description).join(' '));
      if (e.method === 'Log.entryAdded' && p.entry.level === 'error') problems.push('log: ' + p.entry.text + (p.entry.url ? ' ' + p.entry.url : ''));
      if (e.method === 'Network.loadingFailed' && !p.canceled) problems.push('not loaded: ' + p.errorText);
    }
    // Every tool must have drawn something.
    const empty = (await call('Runtime.evaluate', {
      expression: '[...document.querySelectorAll(".tool[data-tool]")].filter(t => t.children.length <= 1).map(t => t.dataset.tool).join(",")',
      returnByValue: true,
    })).result.value;
    if (empty) problems.push('tool not built: ' + empty);
    // An example that moves (APNG) must move in the browser too: a picture of it within 1.8 s differs from the first.
    // (They are loaded lazily: scrolled to, and given a moment.)
    const find = (src) => `(() => { const i = document.querySelector('img[src*="pictures/anim/"]'); if (!i) return null;
        i.scrollIntoView({ block: "center" }); const r = i.getBoundingClientRect();
        return i.complete && i.naturalWidth && r.width ? { x: r.x + scrollX, y: r.y + scrollY, width: r.width, height: r.height, src: i.getAttribute("src") } : { src: i.getAttribute("src") }; })()`;
    let box = null;
    for (let i = 0; i < 30; i++) {
      box = (await call('Runtime.evaluate', { expression: find(), returnByValue: true })).result.value;
      if (!box || box.width) break;
      await sleep(100);
    }
    if (box && !box.width) problems.push('animation not shown: ' + box.src);
    else if (box) {
      const clip = { x: box.x, y: box.y, width: box.width, height: box.height, scale: 1 };
      // At uneven times: a movement that repeats (a bounce) can look the same after a whole period.
      const shot = async () => (await call('Page.captureScreenshot', { clip, captureBeyondViewport: true })).data;
      const a = await shot();
      let moved = false;
      for (const wait of [370, 530, 910]) {
        await sleep(wait);
        if ((await shot()) !== a) { moved = true; break; }
      }
      if (moved) moving++;
      else if (mayStand.has(path.basename(box.src, '.png'))) standing++;
      else problems.push('animation does not move: ' + box.src);
    }
    if (shots) {
      const { cssContentSize } = await call('Page.getLayoutMetrics');
      const height = Math.min(Math.ceil(cssContentSize.height), 6000);
      await call('Emulation.setDeviceMetricsOverride', { width: 1280, height, deviceScaleFactor: 1, mobile: false });
      const { data } = await call('Page.captureScreenshot');
      await call('Emulation.clearDeviceMetricsOverride');
      fs.mkdirSync(shots, { recursive: true });
      fs.writeFileSync(path.join(shots, rel.replace(/[\/\\]/g, '_').replace(/\.html$/, '') + (dark ? '-dark' : '') + '.png'), Buffer.from(data, 'base64'));
    }
    if (problems.length) { bad++; console.log(`FAIL ${rel}\n  ` + problems.join('\n  ')); } else console.log(`ok   ${rel}`);
  }
  console.log(`site-check: ${list.length} pages, ${bad} with problems, ${moving} animations move` + (standing ? `, ${standing} may stand and do` : ''));
  ws.close();
  const ended = new Promise(r => browser.once('exit', r));
  browser.kill();
  await Promise.race([ended, sleep(5000)]);
  try { fs.rmSync(profile, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 }); } catch { /* Chrome's leftovers */ }
  process.exit(bad ? 1 : 0);
})().catch(e => { console.error('site-check: ' + e.message); browser.kill(); process.exit(2); });
