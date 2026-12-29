// Performance check for the TV bundle: how fast it starts, how smoothly focus
// moves along rows, and whether memory grows, in a given Chrome or Chromium
// build with the CPU slowed down to approximate a 2020 TV.
//
// It drives the page through devtools.mjs, so the same script works on the old
// snapshot builds in matrix.json and on current Chrome. perfprobe.js (added to
// a copy of the bundle) does the measuring and writes the numbers onto the page.
//
// Start time and memory are still valid. The numbers for moving along rows are
// not: they used the sample rows of the signed-out Home, which the full-screen
// sign-in replaced (2026-12-26). Until this script signs in to the mock server
// first, compare only start times with perf-baseline.json.
//
// Usage: node tests/compat/perf.mjs <chrome-executable> [label] [--throttle N] [--runs N]
// Prints one JSON line per run and a summary line. Targets (ROADMAP Phase 8
// part 5): start < 2500 ms, focus moves at 60 fps on Standard (few frames
// over 20 ms, no long tasks over 50 ms), no heap growth from browsing.
import { spawn } from 'node:child_process';
import { cpSync, readFileSync, writeFileSync, mkdtempSync, rmSync, copyFileSync, readdirSync, statSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { gzipSync } from 'node:zlib';
import { freePort, openBrowser, sleep } from './devtools.mjs';

const here = dirname(fileURLToPath(import.meta.url));
const repo = join(here, '..', '..');
const args = process.argv.slice(2);
const flag = (name, def) => {
  const i = args.indexOf(name);
  return i >= 0 ? Number(args[i + 1]) : def;
};
const [chrome, label = 'chrome'] = args.filter((a, i) => !a.startsWith('--') && !(args[i - 1] || '').startsWith('--'));
const throttle = flag('--throttle', 4);
const runs = flag('--runs', 3);
if (!chrome) {
  console.error('usage: node perf.mjs <chrome-executable> [label] [--throttle N] [--runs N]');
  process.exit(2);
}

// Bundle size: what a TV downloads and compiles.
const dist = join(repo, 'target', 'lumara-tv', 'dist');
const sizes = {};
for (const f of readdirSync(dist)) {
  if (/\.(wasm|js|css)$/.test(f)) {
    const bytes = readFileSync(join(dist, f));
    sizes[f] = { kb: Math.round(statSync(join(dist, f)).size / 1024), gzipKb: Math.round(gzipSync(bytes).length / 1024) };
  }
}

// A copy of the bundle with the probe injected, served over HTTP.
const work = mkdtempSync(join(tmpdir(), 'lumara-perf-'));
cpSync(dist, work, { recursive: true });
copyFileSync(join(here, 'perfprobe.js'), join(work, 'perfprobe.js'));
writeFileSync(join(work, 'index.html'), readFileSync(join(work, 'index.html'), 'utf8').replace(
  '<script src="lumara.js"></script>',
  '<script src="perfprobe.js"></script><script src="lumara.js"></script>',
));
const port = await freePort();
const server = spawn(process.execPath, [join(here, 'serve.mjs'), work, String(port)], { stdio: 'ignore' });
await sleep(600);

async function once(n) {
  const browser = await openBrowser(chrome, ['--enable-precise-memory-info', '--js-flags=--expose-gc']);
  try {
    const { send, evaluate } = browser;
    // Older builds may not know this; the run is then unthrottled and says so.
    const t = await send('Emulation.setCPUThrottlingRate', { rate: throttle });
    const throttled = !t.error;
    await send('Page.navigate', { url: `http://127.0.0.1:${port}/index.html` });
    const end = Date.now() + 240000;
    let perf = null;
    while (!perf && Date.now() < end) {
      await sleep(1000);
      const v = await evaluate('document.body && document.body.getAttribute("data-perf")');
      if (v) perf = JSON.parse(v);
    }
    return { run: n, throttled: throttled ? throttle : 1, ...(perf || { error: 'no result within 240 s' }) };
  } finally {
    await browser.close();
  }
}

const results = [];
for (let n = 1; n <= runs; n++) {
  const r = await once(n);
  results.push(r);
  console.log(JSON.stringify({ label, ...r, longtasks: r.longtasks && r.longtasks.length, worstLongtask: r.longtasks && r.longtasks.reduce((a, b) => Math.max(a, b.ms), 0) }));
}
server.kill();
rmSync(work, { recursive: true, force: true });

const ok = results.filter((r) => r.start);
const median = (xs) => { const s = [...xs].sort((a, b) => a - b); return s.length ? s[Math.floor(s.length / 2)] : null; };
console.log(JSON.stringify({
  label, summary: true, throttle, runs: ok.length,
  startMs: median(ok.map((r) => r.start)),
  focusSlowShare: median(ok.map((r) => r.focus && r.focus.slowShare)),
  focusP95: median(ok.map((r) => r.focus && r.focus.p95)),
  browseSlowShare: median(ok.map((r) => r.browse && r.browse.slowShare)),
  heapStartKb: median(ok.map((r) => r.heapStart)), heapEndKb: median(ok.map((r) => r.heapEnd)),
  sizes,
}));
