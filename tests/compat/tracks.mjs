// Choosing another sound track of a film that plays as its original file.
//
// - On an LG TV the switch happens inside the file: no new request, no reload,
//   and the server is told the new track. The film also starts with the track
//   the server names, and keeps the choice after the app was hidden.
// - When the TV's list of tracks doesn't fit the file, and in every browser,
//   the server is asked for a stream with that track instead.
// - An LG TV of webOS 5 is told where to open that stream. If its player never
//   answers, it's opened the ordinary way. Newer sets are never told.
//
// The TV is played by desktop Chrome with LG's user agent and a stand-in for
// `video.audioTracks`, which Chrome doesn't have. Nothing here can tell what is
// heard: the sample clip is silent and Chrome runs muted.
//
// Start the mock server first, then run this:
//   cargo xtask mock-server --port 8096
//   node tests/compat/tracks.mjs <chrome-executable> [--mock URL]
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
  console.error('usage: node tracks.mjs <chrome-executable> [--mock URL]');
  process.exit(2);
}
const clip = readFileSync(join(here, '..', '..', 'tools', 'lumara-mock', 'media', 'clip.mp4'));
const TV = 'Mozilla/5.0 (Web0S; Linux/SmartTV) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/68.0.3440.106 Safari/537.36 WebAppManager';

// Main, French, commentary: the numbers a server gives them after the picture.
const TRACKS = [['eng', 'Main', true], ['fre', 'French', false], ['eng', 'Commentary', false]]
  .map(([Language, DisplayTitle, IsDefault], i) => ({ Index: i + 1, Type: 'Audio', Codec: 'aac', Channels: 2, Language, DisplayTitle, IsDefault }));

// LG's side: a new list for every source, with the first track on.
const stand_in = (languages) => `
  window.webOSSystem = { platformBack: function () {}, deviceInfo: '{"screenWidth":3840,"screenHeight":2160}' };
  window.__hidden = false;
  window.__places = [];
  var add = HTMLVideoElement.prototype.appendChild;
  HTMLVideoElement.prototype.appendChild = function (e) { if (e.tagName === 'SOURCE') { window.__places.push(decodeURI(e.type)); if (window.__hangs) e.src = 'data:,'; } return add.call(this, e); };
  Object.defineProperty(document, 'hidden', { get: function () { return window.__hidden; } });
  Object.defineProperty(document, 'visibilityState', { get: function () { return window.__hidden ? 'hidden' : 'visible'; } });
  window.__show = function (shown) { window.__hidden = !shown; document.dispatchEvent(new Event('visibilitychange')); };
  Object.defineProperty(HTMLMediaElement.prototype, 'audioTracks', { get: function () {
    if (this.__for !== this.src) {
      this.__for = this.src;
      this.__list = ${JSON.stringify(languages)}.map(function (l, i) { return { language: l, enabled: i === 0 }; });
    }
    return this.__list; } });`;

const port = await freePort();
const server = spawn(process.execPath, [join(here, 'serve.mjs'), join(here, '..', '..', 'target', 'lumara-tv', 'dist'), String(port)], { stdio: 'ignore' });
let failed = false;
const check = (name, ok, detail) => { if (!ok) failed = true; console.log(`${ok ? 'ok  ' : 'FAIL'} ${name}: ${detail}`); };

/** `listed`: the TV's list, or null for an ordinary browser. `last`: the track the server names when none is asked for. */
async function run(kind, listed, last, steps, agent = TV) {
  const result = { step: 'start' };
  const errors = [];
  const asked = []; // every request for a way to play
  const said = []; // playback reports
  const browser = await openBrowser(chrome, ['--autoplay-policy=no-user-gesture-required', '--mute-audio']);
  try {
    const { send, evaluate, on } = browser;
    const { until, find, click, signIn } = driver(browser, result);
    on('Runtime.exceptionThrown', (p) => errors.push(p.exceptionDetails.text));
    on('Network.requestWillBeSent', ({ request }) => {
      if (request.method === 'POST' && /\/Sessions\/Playing/.test(request.url)) said.push(JSON.parse(request.postData || '{}'));
    });
    on('Fetch.requestPaused', async ({ requestId, request, responseStatusCode }) => {
      if (/\/PlaybackInfo/.test(request.url)) {
        if (request.method === 'OPTIONS' || responseStatusCode !== 200) return send('Fetch.continueRequest', { requestId });
        const want = JSON.parse(request.postData || '{}');
        asked.push(want);
        const got = (await send('Fetch.getResponseBody', { requestId })).result;
        const body = JSON.parse(got.base64Encoded ? Buffer.from(got.body, 'base64').toString() : got.body);
        const source = body.MediaSources[0];
        source.MediaStreams = source.MediaStreams.filter((s) => s.Type === 'Video').concat(TRACKS);
        // As Jellyfin does: the asked-for track comes back as the default.
        source.DefaultAudioStreamIndex = want.AudioStreamIndex ?? last;
        if (want.EnableDirectPlay !== false) {
          Object.assign(source, { SupportsDirectPlay: true, SupportsDirectStream: true, Container: 'mp4', TranscodingUrl: undefined });
        }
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
    await send('Fetch.enable', { patterns: [
      { urlPattern: '*/PlaybackInfo*', requestStage: 'Response' }, { urlPattern: '*/stream?*static=true*' }] });
    await send('Emulation.setFocusEmulationEnabled', { enabled: true });
    if (listed) {
      await send('Emulation.setUserAgentOverride', { userAgent: agent });
      await send('Page.addScriptToEvaluateOnNewDocument', { source: stand_in(listed) });
    }
    await send('Page.navigate', { url: `http://127.0.0.1:${port}/index.html` });
    await signIn(mock);
    await until('Home', `!!document.querySelector('.lm-card')`);
    await evaluate(`window.__lumaraGo('/play/m-bbb/0')`);

    const v = `document.querySelector('video.lm-player-video')`;
    const playing = (step) => until(step, `(function () { var v = ${v}; return v && v.currentTime > 0.5 && !v.paused && v.readyState > 2; })()`, 30000);
    const heard = () => evaluate(`(${v}.audioTracks || []).map(function (t) { return t.enabled ? 1 : 0; }).join('')`);
    const original = () => evaluate(`/static=true/.test(${v}.currentSrc)`);
    // Through the menu, as with the remote. Returns the track it had marked.
    const pick = async (index) => {
      await evaluate(`document.querySelector('.lm-player').dispatchEvent(new MouseEvent('mousemove', { bubbles: true, screenX: ${10 + index * 9}, clientX: ${10 + index * 9}, clientY: 9 }))`);
      await click('player-audio');
      await until('tracks', `!!${find(`player-track-${index}`)}`);
      const marked = await evaluate(`(document.querySelector('.lm-player-menu [aria-checked="true"]') || {}).innerText || ''`);
      await click(`player-track-${index}`);
      return marked;
    };
    await playing('film playing');
    await steps({ v, asked, said, heard, original, pick, playing, evaluate, until, is: (name, ok, detail) => check(`${kind}: ${name}`, ok, detail) });
    result.step = 'done';
  } catch (e) {
    errors.push(e.message);
  }
  check(`${kind}: ran to the end`, result.step === 'done' && errors.length === 0, errors.join(' / ') || 'no script errors');
  await browser.close();
}

try {
  await Promise.all([
    run('LG', ['en', 'fr', 'en'], 3, async ({ v, asked, said, heard, original, pick, playing, evaluate, until, is }) => {
      is('starts with the track the server names', await heard() === '001' && await original(), await heard());
      const requests = asked.length;
      await evaluate(`${v}.__same = true; ${v}.currentTime = 2`);
      const marked = await pick(2);
      await sleep(400);
      is('the menu marks the track in use', /Commentary/.test(marked), marked);
      is('switches inside the file', await heard() === '010' && await original(), await heard());
      is('asks the server for nothing', asked.length === requests, asked.length - requests);
      is('keeps playing', await evaluate(`${v}.currentTime >= 2 && !${v}.paused`), await evaluate(`${v}.currentTime`));
      said.length = 0;
      await evaluate('window.__show(false)');
      await sleep(600);
      is('tells the server the new track', said.length > 0 && said.every((r) => r.AudioStreamIndex === 2), said.map((r) => r.AudioStreamIndex).join());
      await evaluate('window.__show(true)');
      await until('film back', `${v}.readyState >= 2`);
      await sleep(300);
      is('has the same track after coming back', await heard() === '010' && await original(), await heard());
    }),
    run('LG, list that does not fit', ['en', 'fr'], 1, async ({ v, asked, heard, original, pick, playing, evaluate, until, is }) => {
      is('the original file still plays', await original() && asked.length === 1, asked.length);
      await evaluate(`${v}.currentTime = 4`);
      await pick(3);
      await sleep(800);
      await playing('stream playing');
      const last = asked[asked.length - 1];
      is('another track comes as a stream', !await original() && last.EnableDirectPlay === false && last.AudioStreamIndex === 3, `track ${last.AudioStreamIndex}`);
      // Chrome begins at 0 and is moved a second later.
      await until('at its place', `${v}.currentTime >= 3.9`);
      is('from the same place', await evaluate(`${v}.currentTime`) >= 3.9, await evaluate(`${v}.currentTime`));
      const places = JSON.parse(await evaluate('JSON.stringify(window.__places)'));
      const start = places.map((t) => JSON.parse(t.split('mediaOption=')[1]).option.transmission.playTime.start);
      is('LG opens it at that place', start.length > 0 && start.every((ms) => ms >= 3900 && ms < 9000), start.join() || 'never asked');
    }),
    run('LG, player that never opens at a place', ['en', 'fr'], 1, async ({ v, asked, original, pick, evaluate, until, is }) => {
      // An empty address would fail at once. A hang says nothing at all.
      await evaluate(`window.__hangs = true; window.addEventListener('error', function (e) { if (e.target.tagName === 'SOURCE') e.stopImmediatePropagation(); }, true); ${v}.currentTime = 4`);
      await pick(3);
      await sleep(2500);
      const requests = asked.length;
      await until('stream playing after all', `(function () { var v = ${v}; return !v.querySelector('source') && !/static=true/.test(v.currentSrc) && v.currentTime > 3.9 && !v.paused && v.readyState > 2; })()`, 40000);
      is('opened the ordinary way', !await original() && asked.length === requests, `${asked.length - requests} more requests`);
      is('was told the place first', await evaluate('window.__places.length') === 1, await evaluate('window.__places.length'));
    }),
    run('newer LG', ['en', 'fr'], 1, async ({ v, original, pick, playing, evaluate, is }) => {
      await evaluate(`${v}.currentTime = 4`);
      await pick(3);
      await sleep(800);
      await playing('stream playing');
      is('another track comes as a stream', !await original(), '');
      is('is never told the place', await evaluate('window.__places.length') === 0, await evaluate('window.__places.length'));
      is('from the same place', await evaluate(`${v}.currentTime`) >= 3.9, await evaluate(`${v}.currentTime`));
    }, TV.replace('Chrome/68.0.3440.106', 'Chrome/132.0.6834.207')),
    run('browser', null, 1, async ({ asked, original, pick, playing, is }) => {
      is('the original file plays', await original() && asked.length === 1, asked.length);
      await pick(2);
      await sleep(800);
      await playing('stream playing');
      const last = asked[asked.length - 1];
      is('another track comes as a stream', !await original() && last.EnableDirectPlay === false && last.AudioStreamIndex === 2, `track ${last.AudioStreamIndex}`);
    }),
    run('browser, second track used last', null, 2, async ({ asked, original, is }) => {
      const last = asked[asked.length - 1];
      is('that track comes as a stream', !await original() && last.EnableDirectPlay === false, `asked ${asked.length} times`);
    }),
  ]);
} finally {
  server.kill();
}
process.exit(failed ? 1 : 0);
