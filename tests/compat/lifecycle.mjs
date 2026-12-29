// Leaving and coming back, as an LG TV does it: Back on the first screen, and
// the app being hidden in the middle of a film and shown again.
//
// What must hold, because the TV can stop a hidden app for good:
// - the video is let go, and the server already has the right position;
// - work on the server (a converted stream) is ended;
// - coming back brings the film back paused at the same spot;
// - for an original file that isn't a second viewing (one Started report).
//
// The TV is played by desktop Chrome with LG's user agent and a stand-in for
// LG's system object, so this says nothing about the TV's own video player.
//
// Start the mock server first, then run this:
//   cargo xtask mock-server --port 8096
//   node tests/compat/lifecycle.mjs <chrome-executable> [--mock URL]
//
// Exit code 0 = pass. Prints one line per check.
import { spawn } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { freePort, openBrowser, sleep } from './devtools.mjs';
import { driver } from './drive.mjs';

const here = dirname(fileURLToPath(import.meta.url));
const args = process.argv.slice(2);
const at = args.indexOf('--mock');
const mock = at >= 0 ? args.splice(at, 2)[1] : 'http://127.0.0.1:8096';
const [chrome] = args;
if (!chrome) {
  console.error('usage: node lifecycle.mjs <chrome-executable> [--mock URL]');
  process.exit(2);
}
const clip = readFileSync(join(here, '..', '..', 'tools', 'lumara-mock', 'media', 'clip.mp4'));
const TV = 'Mozilla/5.0 (Web0S; Linux/SmartTV) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/68.0.3440.106 Safari/537.36 WebAppManager';

// Runs before the page's own scripts.
const stand_in = `
  window.__backs = 0; window.__hidden = false;
  window.webOSSystem = { platformBack: function () { window.__backs++; }, deviceInfo: '{"screenWidth":3840,"screenHeight":2160}' };
  Object.defineProperty(document, 'hidden', { get: function () { return window.__hidden; } });
  Object.defineProperty(document, 'visibilityState', { get: function () { return window.__hidden ? 'hidden' : 'visible'; } });
  window.__show = function (shown) { window.__hidden = !shown; document.dispatchEvent(new Event('visibilitychange')); };
  // LG's Back: no usable name, only the code. Without focus it lands on <body>.
  window.__back = function (repeat) {
    var e = new KeyboardEvent('keydown', { key: 'Unidentified', repeat: !!repeat, bubbles: true, cancelable: true });
    Object.defineProperty(e, 'keyCode', { get: function () { return 461; } });
    (document.activeElement || document.body).dispatchEvent(e);
  };
  // LG's player opens a stream at the place its mediaOption names, and says 0
  // until it plays (webOS 5). Chrome ignores the option; tracks.mjs leaves it
  // that way, to check that the app copes.
  window.addEventListener('play', function (e) {
    var s = e.target.querySelector('source'), o = s && !s.__used && s.type.split('mediaOption=')[1];
    if (o) { s.__used = true; e.target.currentTime = JSON.parse(decodeURI(o)).option.transmission.playTime.start / 1000; }
  }, true);`;

let failed = 0;
const check = (name, ok, detail = '') => {
  if (!ok) failed++;
  console.log(`${ok ? 'ok  ' : 'FAIL'} ${name}${detail === '' ? '' : `: ${detail}`}`);
};

const port = await freePort();
const server = spawn(process.execPath,
  [join(here, 'serve.mjs'), join(here, '..', '..', 'target', 'lumara-tv', 'dist'), String(port)], { stdio: 'ignore' });

async function run(direct) {
  const kind = direct ? 'original file' : 'converted';
  const result = { step: 'start' };
  const errors = [];
  const said = []; // playback reports and stopped conversions, in order
  const browser = await openBrowser(chrome, ['--autoplay-policy=no-user-gesture-required']);
  try {
    const { send, evaluate, on } = browser;
    const { until, find, click, signIn } = driver(browser, result);
    on('Runtime.exceptionThrown', (p) => errors.push(p.exceptionDetails.text));
    on('Network.requestWillBeSent', ({ request }) => {
      if (request.method === 'OPTIONS') return;
      const path = new URL(request.url).pathname;
      const report = /\/Sessions\/Playing(\/\w+)?$/.exec(path);
      if (report) said.push({ what: (report[1] || '/Started').slice(1), ...JSON.parse(request.postData || '{}') });
      else if (request.method === 'DELETE' && /ActiveEncodings/.test(path)) said.push({ what: 'EndConversion' });
    });
    // The mock only offers a converted stream; for the original file its
    // answer is changed and the clip served from here.
    on('Fetch.requestPaused', async ({ requestId, request, responseStatusCode }) => {
      if (/\/PlaybackInfo/.test(request.url)) {
        if (request.method === 'OPTIONS' || responseStatusCode !== 200) return send('Fetch.continueRequest', { requestId });
        const got = (await send('Fetch.getResponseBody', { requestId })).result;
        const body = JSON.parse(got.base64Encoded ? Buffer.from(got.body, 'base64').toString() : got.body);
        Object.assign(body.MediaSources[0], { SupportsDirectPlay: true, SupportsDirectStream: true, Container: 'mp4', TranscodingUrl: undefined });
        return send('Fetch.fulfillRequest', { requestId, responseCode: 200,
          responseHeaders: [{ name: 'Content-Type', value: 'application/json' }, { name: 'Access-Control-Allow-Origin', value: '*' }],
          body: Buffer.from(JSON.stringify(body)).toString('base64') });
      }
      const range = /bytes=(\d+)-(\d*)/.exec(request.headers.Range || request.headers.range || 'bytes=0-');
      const from = Number(range[1]);
      const to = range[2] ? Number(range[2]) : clip.length - 1;
      return send('Fetch.fulfillRequest', { requestId, responseCode: 206,
        responseHeaders: [{ name: 'Content-Type', value: 'video/mp4' }, { name: 'Accept-Ranges', value: 'bytes' },
          { name: 'Content-Range', value: `bytes ${from}-${to}/${clip.length}` }],
        body: clip.subarray(from, to + 1).toString('base64') });
    });
    await send('Page.enable');
    await send('Runtime.enable');
    await send('Network.enable');
    if (direct) {
      await send('Fetch.enable', { patterns: [
        { urlPattern: '*/PlaybackInfo*', requestStage: 'Response' }, { urlPattern: '*/stream?*static=true*' }] });
    }
    await send('Emulation.setFocusEmulationEnabled', { enabled: true });
    await send('Emulation.setUserAgentOverride', { userAgent: TV });
    await send('Page.addScriptToEvaluateOnNewDocument', { source: stand_in });
    await send('Page.navigate', { url: `http://127.0.0.1:${port}/index.html` });

    const backs = () => evaluate('window.__backs');
    if (!direct) {
      await until('address screen', `!!${find('connect-address')} && !document.getElementById('lm-boot')`);
      await evaluate('window.__back()');
      check('Back on the very first screen leaves the app', await backs() === 1, await backs());
      await evaluate('window.__backs = 0');
    }
    await signIn(mock);
    await until('a card on Home', `(function () {
      var card = [].find.call(document.querySelectorAll('.lm-card'), function (c) { return !c.querySelector('.lm-card-label.lm-skeleton'); });
      if (card) card.click();
      return !!card; })()`);
    // The sample clip is short, so not from the mock's made-up resume point.
    await until('Play', `!!${find('details-primary')}`);
    await evaluate(`(function () {
      var again = [].find.call(document.querySelectorAll('[data-focus-id^="details-"]'), function (e) { return /From the beginning/.test(e.innerText); });
      (again || ${find('details-primary')}).click(); })()`);
    await until('film playing', `(function () { var v = document.querySelector('video.lm-player-video'); return v && v.currentTime > 2 && !v.paused; })()`, 30000);

    const state = () => evaluate(`(function () { var v = document.querySelector('video.lm-player-video');
      // What a person sees: the player itself says 0 until it plays.
      var clock = document.querySelector('.lm-player-times span').innerText.split(':');
      return { t: v.currentTime || clock[0] * 60 + +clock[1], paused: v.paused, src: !!(v.getAttribute('src') || v.querySelector('source')), ready: v.readyState,
        shown: document.querySelector('.lm-player').getAttribute('data-controls'),
        problem: !!document.querySelector('.lm-player [role="alert"]') }; })()`);
    const before = await state();
    said.length = 0;
    await evaluate('window.__show(false)');
    await sleep(700);
    const gone = await state();
    check(`${kind}: hidden lets go of the video`, !gone.src && gone.ready === 0, JSON.stringify(gone));
    const last = said.filter((r) => r.PositionTicks !== undefined).pop();
    const told = last ? last.PositionTicks / 1e7 : -1;
    check(`${kind}: the server has the position`, Math.abs(told - before.t) < 1, `${told.toFixed(1)} s of ${before.t.toFixed(1)} s`);
    check(`${kind}: ${direct ? 'the session stays open, paused' : 'the conversion is ended'}`, direct
      ? last?.what === 'Progress' && last.IsPaused === true && !said.some((r) => r.what === 'Stopped')
      : last?.what === 'Stopped' && said.some((r) => r.what === 'EndConversion'), said.map((r) => r.what).join(', '));

    said.length = 0;
    await sleep(1300);
    check(`${kind}: nothing is sent while hidden`, said.length === 0, said.length);
    await evaluate('window.__show(true)');
    await until('film back', `(function () { var v = document.querySelector('video.lm-player-video'); return v.readyState >= 2; })()`);
    await sleep(900);
    const back = await state();
    check(`${kind}: back at the same spot, paused, with the controls`,
      back.src && back.paused && Math.abs(back.t - before.t) < 1 && back.shown === 'shown' && !back.problem, JSON.stringify(back));
    check(`${kind}: ${direct ? "doesn't count as a second viewing" : 'a new stream is announced once'}`,
      said.filter((r) => r.what === 'Started').length === (direct ? 0 : 1), said.map((r) => r.what).join(', '));
    check(`${kind}: no report lost the position`, said.every((r) => r.PositionTicks === undefined || Math.abs(r.PositionTicks / 1e7 - before.t) < 1),
      said.map((r) => (r.PositionTicks / 1e7).toFixed(1)).join(', '));

    await click('player-play');
    await until('playing again', `document.querySelector('video.lm-player-video').currentTime > ${back.t + 1}`);
    check(`${kind}: plays on after pressing play`, (await state()).t < back.t + 5, (await state()).t);

    // Hidden, shown, and left again without ever pressing play. A converted
    // film was already closed when it was hidden, so if the new stream isn't
    // ready yet, that report is the last word and leaving adds nothing.
    said.length = 0;
    const where = (await state()).t;
    await evaluate('window.__show(false)');
    await sleep(300);
    await evaluate('window.__show(true)');
    await until('back on the title', `(function () { if (!document.querySelector('.lm-player')) return true; window.__back(); return false; })()`);
    await sleep(800);
    const stop = said.filter((r) => r.what === 'Stopped').pop();
    check(`${kind}: leaving straight after keeps the position`, !!stop && Math.abs(stop.PositionTicks / 1e7 - where) < 1,
      `${said.filter((r) => r.PositionTicks !== undefined).map((r) => `${r.what} ${(r.PositionTicks / 1e7).toFixed(1)}`).join(', ')} of ${where.toFixed(1)}`);

    // An ordinary viewing, left after a while. One Stopped, from where it is:
    // a second one from where it began would throw the new position away.
    said.length = 0;
    await until('Play again', `(function () {
      var again = [].find.call(document.querySelectorAll('[data-focus-id^="details-"]'), function (e) { return /From the beginning|^\\s*Play/.test(e.innerText); });
      if (again) again.click();
      return !!again; })()`);
    await until('second viewing', `(function () { var v = document.querySelector('video.lm-player-video'); return v && v.currentTime > 2 && !v.paused; })()`, 30000);
    const left = (await state()).t;
    await until('left it', `(function () { if (!document.querySelector('.lm-player')) return true; window.__back(); return false; })()`);
    await sleep(1200);
    const stops = said.filter((r) => r.what === 'Stopped').map((r) => r.PositionTicks / 1e7);
    check(`${kind}: leaving reports the position once`, stops.length === 1 && stops[0] >= left - 0.5,
      `${stops.map((s) => s.toFixed(1)).join(', ') || 'none'}, left at ${left.toFixed(1)}`);

    check(`${kind}: Back never left the app on the way`, await backs() === 0, await backs());
    await until('Home', `(function () { if (document.querySelector('.lm-root').getAttribute('data-home') === 'true') return true; window.__back(); return false; })()`);
    await sleep(300);
    await evaluate('window.__back(true)');
    check(`${kind}: holding Back stops at Home`, await backs() === 0, await backs());
    await evaluate('document.activeElement.blur(); window.__back()');
    check(`${kind}: a fresh Back on Home leaves, even with nothing focused`, await backs() === 1, await backs());
  } catch (e) {
    check(`${kind}: ${e.message}`, false, result.screen || result.step);
  } finally {
    await browser.close();
  }
  check(`${kind}: no script errors`, errors.length === 0, errors.join(' | '));
}

try {
  await Promise.all([run(false), run(true)]);
} finally {
  server.kill();
}
process.exit(failed ? 1 : 0);
