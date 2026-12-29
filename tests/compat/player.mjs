// Player check for the TV bundle: signs in to the mock server, plays a film
// and looks at what a TV viewer would: does converted video (hls.js) move, and
// does the picture subtitle (libpgs) get drawn?
//
// Both libraries load differently inside a TV package than on Lumara Web (see
// crates/lumara-platform/src/packaged.rs), and when that breaks nothing fails
// at build time, so this drives the real app from the Connect screen on.
//
// Start the mock server first, then run this:
//   cargo xtask mock-server --port 8096
//   node tests/compat/player.mjs <chrome-executable> [label] [--file] [--mock URL] [--bundle DIR]
//
// --bundle checks another build instead of the TV bundle, such as Lumara Web's
// (the `public` folder `dx bundle` makes), whose libraries are ES modules.
//
// --file opens the bundle from disk, like an installed TV app, instead of over
// HTTP. Desktop Chrome then needs --allow-file-access-from-files to let the
// page read its own .wasm; TVs are expected to allow that for installed apps.
// The flag would also let import() and file workers through, so the check
// insists that workers came from blob: addresses.
//
// Exit code 0 = pass. Prints one JSON line.
import { spawn } from 'node:child_process';
import { dirname, join } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { freePort, openBrowser } from './devtools.mjs';
import { driver } from './drive.mjs';

const here = dirname(fileURLToPath(import.meta.url));
const args = process.argv.slice(2);
const option = (name, def) => {
  const i = args.indexOf(name);
  return i >= 0 ? args.splice(i, 2)[1] : def;
};
const mock = option('--mock', 'http://127.0.0.1:8096');
const dist = option('--bundle', join(here, '..', '..', 'target', 'lumara-tv', 'dist'));
const fromFile = args.includes('--file');
const [chrome, label = 'chrome'] = args.filter((a) => !a.startsWith('--'));
if (!chrome) {
  console.error('usage: node player.mjs <chrome-executable> [label] [--file] [--mock URL] [--bundle DIR]');
  process.exit(2);
}

// Runs before the page's own scripts: notes blocked resources and every
// worker, with how many messages it sent back (a worker that never answers
// didn't start).
const watch = `
  window.__seen = { blocked: [], workers: [] };
  document.addEventListener('securitypolicyviolation', function (e) {
    window.__seen.blocked.push(e.violatedDirective + ' ' + e.blockedURI);
  });
  (function (Native) {
    window.Worker = function (url) {
      var entry = { scheme: String(url).split(':')[0], answers: 0 };
      window.__seen.workers.push(entry);
      var w = new Native(url);
      w.addEventListener('message', function () { entry.answers++; });
      return w;
    };
  })(window.Worker);`;

const port = await freePort();
const server = fromFile ? null
  : spawn(process.execPath, [join(here, 'serve.mjs'), dist, String(port)], { stdio: 'ignore' });
const result = { label, from: fromFile ? 'file' : 'http', ok: false, step: 'start', errors: [] };
let browser;
try {
  browser = await openBrowser(chrome, [
    '--autoplay-policy=no-user-gesture-required',
    ...(fromFile ? ['--allow-file-access-from-files'] : []),
  ]);
  const { send, evaluate } = browser;
  browser.on('Runtime.exceptionThrown', (p) => result.errors.push(p.exceptionDetails.text));
  const { until, click, signIn } = driver(browser, result);

  await send('Page.enable');
  await send('Runtime.enable');
  await send('Page.addScriptToEvaluateOnNewDocument', { source: watch });
  await send('Page.navigate', {
    url: fromFile ? pathToFileURL(join(dist, 'index.html')).href : `http://127.0.0.1:${port}/index.html`,
  });

  await signIn(mock);
  result.logo = await until('top bar logo', `(function () {
    var i = document.querySelector('.lm-brand-mark'); return i && i.naturalWidth; })()`);
  // Any film will do: open the first card on Home, then press Play.
  // Placeholders are cards too, and clicking one does nothing.
  await until('a card on Home', `(function () {
    var card = [].find.call(document.querySelectorAll('.lm-card'), function (c) {
      return !c.querySelector('.lm-card-label.lm-skeleton'); });
    if (card) card.click();
    return !!card; })()`);
  await click('details-primary');
  await until('video element', `!!document.querySelector('video')`);
  result.played = await until('video moving for 2 s', `(function () {
    var v = document.querySelector('video');
    if (v && v.getAttribute('data-lm-error')) return 'error: ' + v.getAttribute('data-lm-error');
    return v && v.currentTime > 2 && v.videoWidth ? v.currentTime : 0; })()`, 30000);
  // The mock's subtitle is a white bar low on the picture. libpgs may have
  // handed its canvas to the worker, which makes it unreadable from here, so
  // it's copied onto a canvas of our own first.
  result.subtitlePixels = await until('picture subtitle drawn', `(function () {
    var c = document.querySelector('.lm-player canvas');
    if (!c || !c.width) return 0;
    var mine = document.createElement('canvas'), n = 0;
    mine.width = 320; mine.height = 180;
    var g = mine.getContext('2d');
    g.drawImage(c, 0, 0, 320, 180);
    var d = g.getImageData(0, 0, 320, 180).data;
    for (var i = 3; i < d.length; i += 4) if (d[i] > 200) n++;
    return n; })()`, 7000);
  Object.assign(result, await evaluate('window.__seen'));
  result.packaged = await evaluate(`!!document.querySelector('meta[name="lumara-shell"][content="packaged"]')`);
  result.step = 'done';
  result.ok = typeof result.played === 'number'
    && result.errors.length === 0
    && result.blocked.length === 0
    && result.workers.length >= 2
    && result.workers.every((w) => w.answers > 0 && (w.scheme === 'blob') === result.packaged);
} catch (e) {
  result.errors.push(e.message);
} finally {
  if (browser) await browser.close();
  if (server) server.kill();
}
console.log(JSON.stringify(result));
process.exit(result.ok ? 0 : 1);
