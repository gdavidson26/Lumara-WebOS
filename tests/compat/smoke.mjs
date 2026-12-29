// Compatibility smoke test: does the TV bundle start, respond to the D-pad and
// load its player libraries in a given (old) Chromium build?
//
// TVs keep the browser engine they shipped with, so CI runs this against
// Chromium snapshot builds matching each supported TV engine (matrix.json).
//
// How: copy the bundle, add selftest.js to the copy's index.html, serve it,
// open it (devtools.mjs) and read what the self-test wrote on the page. It
// runs in real time. An earlier version used --dump-dom with Chrome's virtual
// clock, which needed workarounds for slow starts, and under which the player
// libraries' workers never answered in any old build.
//
// Usage: node tests/compat/smoke.mjs <chrome-executable> [label] [--bundle DIR]
// Exit code 0 = pass. Prints one JSON line with the details.
import { spawn } from 'node:child_process';
import { cpSync, readFileSync, writeFileSync, mkdtempSync, rmSync, copyFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { freePort, openBrowser, sleep } from './devtools.mjs';

const here = dirname(fileURLToPath(import.meta.url));
const repo = join(here, '..', '..');
const args = process.argv.slice(2);
// Which bundle to test: the WebAssembly one unless told otherwise.
// `target/lumara-tv/dist-script` is the JavaScript one LG TVs get.
const at = args.indexOf('--bundle');
const bundle = at >= 0 ? args.splice(at, 2)[1] : join(repo, 'target', 'lumara-tv', 'dist');
const [chrome, label = 'chrome'] = args;
if (!chrome) {
  console.error('usage: node smoke.mjs <chrome-executable> [label] [--bundle DIR]');
  process.exit(2);
}

// 1. A test copy of the bundle with the self-test script injected.
const work = mkdtempSync(join(tmpdir(), 'lumara-compat-'));
cpSync(bundle, work, { recursive: true });
copyFileSync(join(here, 'selftest.js'), join(work, 'selftest.js'));
const html = readFileSync(join(work, 'index.html'), 'utf8').replace(
  '<script src="lumara.js"></script>',
  '<script src="selftest.js"></script><script src="lumara.js"></script>',
);
writeFileSync(join(work, 'index.html'), html);

// 2. Serve it over HTTP.
const port = await freePort();
const server = spawn(process.execPath, [join(here, 'serve.mjs'), work, String(port)], { stdio: 'ignore' });
await sleep(600);

// 3. Open it and wait for the self-test to say it's done. Its own limits add
// up to under a minute.
const result = { label, version: null, ok: false };
let browser;
try {
  browser = await openBrowser(chrome);
  const about = await browser.send('Browser.getVersion');
  result.version = about.result ? about.result.product : null;
  await browser.send('Page.navigate', { url: `http://127.0.0.1:${port}/index.html` });
  let seen = null;
  const end = Date.now() + 75000;
  while (!(seen && seen.done) && Date.now() < end) {
    await sleep(250);
    const text = await browser.evaluate('document.body && document.body.getAttribute("data-selftest")');
    if (text) seen = JSON.parse(text);
  }
  if (!seen) throw new Error('no self-test output');
  Object.assign(result, seen);
  const libraries = Object.values(result.libraries);
  const distinct = new Set(result.moves.filter(Boolean)).size;
  result.ok = result.done === true && result.started === true && distinct >= 3
    && libraries.length === 2 && libraries.every(Boolean) && result.errors.length === 0;
  if (result.ok && await browser.evaluate('!!window.lumaraApp')) {
    result.prepared = await secondStart(browser);
    result.ok = result.prepared.ok;
  }
} catch (e) {
  result.error = e.message;
} finally {
  if (browser) await browser.close();
  server.kill();
  rmSync(work, { recursive: true, force: true });
}

// The LG build notes which parts of its code it used and gets those ready early
// at the next start (crates/lumara-app/tv/warm.js). Start again with such a
// note, with one entry in it that points at nothing sensible, and once more
// with another build's note, which must be left alone.
async function secondStart({ send, evaluate }) {
  const parts = await evaluate(`(function () {
    var note = JSON.parse(localStorage.getItem('lumara.parts.v1') || '{"parts":[]}');
    return note.parts.concat(lumaraApp.used); })()`);
  const start = async (build) => {
    const note = `JSON.stringify({ build: ${build}, parts: [1, 7].concat(${JSON.stringify(parts)}) })`;
    await evaluate(`localStorage.setItem('lumara.parts.v1', ${note}); window.__before = true; 1`);
    await send('Page.reload');
    let now = null;
    const from = Date.now();
    while (Date.now() - from < 15000) {
      await sleep(250);
      now = await evaluate(`window.__before || !window.lumaraApp || !lumaraApp.build || document.getElementById('lm-boot') ? null
        : { ready: Object.keys(lumaraApp.ready).length, focus: !!document.activeElement.getAttribute('data-focus-id') }`);
      if (now && now.focus && (now.ready || Date.now() - from > 6000)) break;
    }
    return now || { ready: -1, focus: false };
  };
  const same = await start('lumaraApp.build');
  const other = await start('"another"');
  return { noted: parts.length / 2, same, other, ok: same.ready > 0 && same.focus && other.ready === 0 && other.focus };
}

console.log(JSON.stringify(result));
process.exit(result.ok ? 0 : 1);
