// The things a person sets or presses while watching on a TV: languages,
// subtitle timing, the sleep timer, the remote's color buttons and "Still
// watching?". Also Back returning to the poster that was opened, and how the
// Home banner changes from one title to the next, and the patch notes after an
// update.
//
// The TV is played by desktop Chrome with LG's user agent and stand-ins for
// LG's system object and `video.audioTracks`, like tracks.mjs. Nothing here can
// tell what is heard: the sample clip is silent and Chrome runs muted.
//
// Start the mock server first, then run this:
//   cargo xtask mock-server --port 8096
//   node tests/compat/viewing.mjs <chrome-executable> [--mock URL] [--shots DIR]
//        [--only RUN]
//
// Exit code 0 = pass. Prints one line per check.
import { spawn } from 'node:child_process';
import { createServer, request as ask } from 'node:http';
import { readFileSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { freePort, openBrowser, sleep } from './devtools.mjs';
import { driver } from './drive.mjs';

const here = dirname(fileURLToPath(import.meta.url));
const args = process.argv.slice(2);
const option = (name, otherwise) => {
  const at = args.indexOf(name);
  return at >= 0 ? args.splice(at, 2)[1] : otherwise;
};
const mock = option('--mock', 'http://127.0.0.1:8096');
const shots = option('--shots', '');
// Only one of the runs, by name ("banner").
const only = option('--only', '');
const [chrome] = args;
if (!chrome) {
  console.error('usage: node viewing.mjs <chrome-executable> [--mock URL] [--shots DIR] [--only RUN]');
  process.exit(2);
}
const clip = readFileSync(join(here, '..', '..', 'tools', 'lumara-mock', 'media', 'clip.mp4'));
const TV = 'Mozilla/5.0 (Web0S; Linux/SmartTV) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/68.0.3440.106 Safari/537.36 WebAppManager';
const [RED, GREEN, YELLOW, BLUE] = [403, 404, 405, 406];

// English and French sound; French and English text subtitles.
const TRACKS = [
  { Index: 1, Type: 'Audio', Codec: 'aac', Channels: 2, Language: 'eng', DisplayTitle: 'English', IsDefault: true },
  { Index: 2, Type: 'Audio', Codec: 'aac', Channels: 2, Language: 'fre', DisplayTitle: 'French' },
  { Index: 3, Type: 'Subtitle', Codec: 'subrip', Language: 'fre', DisplayTitle: 'French', IsTextSubtitleStream: true, DeliveryUrl: '/test-subtitles/3.vtt' },
  { Index: 4, Type: 'Subtitle', Codec: 'subrip', Language: 'eng', DisplayTitle: 'English', IsTextSubtitleStream: true, DeliveryUrl: '/test-subtitles/4.vtt' },
];
// A line for every half second, naming the moment it belongs to.
const vtt = 'WEBVTT\n\n' + Array.from({ length: 24 }, (_, i) => {
  const at = (n) => `00:00:${String(Math.floor(n / 2)).padStart(2, '0')}.${n % 2 ? '500' : '000'}`;
  return `${at(i)} --> ${at(i + 1)}\nline ${i / 2}\n`;
}).join('\n');

const standIn = (settings) => `
  window.webOSSystem = { platformBack: function () {}, deviceInfo: '{"screenWidth":3840,"screenHeight":2160}' };
  if (!localStorage.getItem('lumara.settings.v1')) localStorage.setItem('lumara.settings.v1', ${JSON.stringify(JSON.stringify(settings))});
  Object.defineProperty(HTMLMediaElement.prototype, 'audioTracks', { get: function () {
    if (this.__for !== this.src) {
      this.__for = this.src;
      this.__list = ['en', 'fr'].map(function (l, i) { return { language: l, enabled: i === 0 }; });
    }
    return this.__list; } });`;
const choices = (values) => ({ version: 1, layers: { global: Object.fromEntries(
  Object.entries(values).map(([id, value]) => [id, { type: 'choice', value }])) } });

const port = await freePort();
const server = spawn(process.execPath, [join(here, 'serve.mjs'), join(here, '..', '..', 'target', 'lumara-tv', 'dist'), String(port)], { stdio: 'ignore' });
let failed = false;
const check = (name, ok, detail) => { if (!ok) failed = true; console.log(`${ok ? 'ok  ' : 'FAIL'} ${name}: ${detail}`); };

// The mock server behind a door that can hold pictures back: a real server takes
// seconds over ones it hasn't prepared yet, and the browser has only six
// connections to it.
const holding = { on: false, now: new Set(), most: 0 };
// And one that can be gone altogether, for one film.
let gone = false;
const forward = (req, res) => {
  const on = ask(mock + req.url, { method: req.method, headers: req.headers }, (got) => {
    res.writeHead(got.statusCode, got.headers);
    got.pipe(res);
  });
  on.on('error', () => res.destroy());
  req.pipe(on);
};
const vanishing = createServer((req, res) => (gone ? res.destroy() : forward(req, res)));
await new Promise((ready) => vanishing.listen(0, '127.0.0.1', ready));
// The mock server at the end of a line that's too thin for its film, and with
// films that have no logo.
const thin = { asked: [], tests: 0 };
const thinned = createServer((req, res) => {
  const chunks = [];
  req.on('data', (c) => chunks.push(c)).on('end', () => {
    const body = Buffer.concat(chunks), play = /PlaybackInfo/.test(req.url) && req.method === 'POST';
    if (play) thin.asked.push(JSON.parse(body.toString()));
    if (/BitrateTest/.test(req.url) && req.method === 'GET') thin.tests++;
    const headers = { ...req.headers };
    delete headers['accept-encoding'];
    const on = ask(mock + req.url, { method: req.method, headers }, (got) => {
      const back = [];
      got.on('data', (c) => back.push(c)).on('end', async () => {
        let out = Buffer.concat(back);
        if (/json/.test(got.headers['content-type'] || '')) {
          const text = out.toString().replace(/"Logo":"[^"]*",?/g, '').replace(/,}/g, '}');
          // An 8 Mbps film; 64 KB in two seconds is a quarter of a megabit.
          out = Buffer.from(play ? text.replace('"Bitrate":40000', '"Bitrate":8000000') : text);
        }
        if (/BitrateTest/.test(req.url) && req.method === 'GET') await sleep(2000);
        const h = { ...got.headers, 'content-length': out.length };
        delete h['transfer-encoding'];
        res.writeHead(got.statusCode, h);
        res.end(out);
      });
    });
    on.on('error', () => res.destroy());
    on.end(body);
  });
});
await new Promise((ready) => thinned.listen(0, '127.0.0.1', ready));
const slow = createServer((req, res) => {
  if (holding.on && /\/Images\//.test(req.url)) {
    holding.now.add(res);
    holding.most = Math.max(holding.most, holding.now.size);
    res.on('close', () => holding.now.delete(res));
    return;
  }
  forward(req, res);
});
await new Promise((ready) => slow.listen(0, '127.0.0.1', ready));

// The mock server with a Companion plugin that has Seerr: enough for Discover's
// genres, networks and studios. The last name is as long as translations get.
const GENRES = ['Action', 'Action & Adventure', 'Animation', 'Comedy', 'Documentary', 'Science Fiction', 'Programas de entrevistas y variedades'];
const named = (list) => list.map((Name, i) => ({ Id: i + 1, Name }));
const plugin = {
  'Requests/Features': { Seerr: true, Linked: true },
  'Requests/Genres/movie': named(GENRES),
  'Requests/Genres/tv': named(GENRES),
  'Requests/Companies/network': named(['Channel 4', 'A network without a logo']),
  'Requests/Companies/studio': named(['A studio without a logo']),
  Watchlist: [],
  'Requests/Quota': { Movie: { Limit: 5, Days: 7, Used: 1, Remaining: 4 }, Tv: { Limit: 0 } },
};
// One film that isn't in the library, as the plugin describes it before and
// after someone asks for it.
const film = { MediaType: 'movie', TmdbId: 900, Title: 'The Quiet Harbor', Year: 2026, Overview: 'A harbor.', Status: 'unknown', Status4k: 'unknown' };
const titlePage = (asked) => ({ Item: { ...film, Status: asked ? 'processing' : 'unknown' }, Tagline: '', Genres: ['Drama'], Runtime: 112,
  Companies: [], CompanyLinks: [], Seasons: [], Cast: [], CanRequest: !asked, CanRequest4k: false, OnWatchlist: false, OpenIssues: 0,
  Requests: asked ? [{ ...film, Id: 1, Status: 'pending', MediaStatus: 'pending', Is4k: false, Seasons: [], RequestedBy: 'demo', Mine: true,
    Created: '2026-12-28T17:12:36Z', CanApprove: false, CanCancel: true, Releases: [{ Date: '2098-11-20', Kind: 'cinema' }, { Date: '2099-02-09', Kind: 'digital' }] }] : [] });
// The list of requests: what Radarr and Sonarr know about the date, a film
// that's out, and one from a plugin that says nothing about dates.
const asked = (Id, Title, more) => ({ ...film, Id, TmdbId: 900 + Id, Title, Status: 'approved', MediaStatus: 'processing', Is4k: false, Seasons: [],
  RequestedBy: 'demo', Mine: true, Created: '2026-12-28T17:12:36Z', CanApprove: false, CanCancel: true, ...more });
plugin.Requests = { Page: 1, TotalPages: 1, Results: [
  asked(1, 'The Quiet Harbor', { Releases: [{ Date: '2098-11-20', Kind: 'cinema' }, { Date: '2099-02-09', Kind: 'digital' }] }),
  asked(2, 'A Lamp in the Fog', { MediaType: 'tv', Seasons: [2], Releases: [{ Date: '2099-03-04T12:00:00Z', Kind: 'episode' }] }),
  asked(3, 'The Long Way Down to the Very Last Station', { Status: 'pending', MediaStatus: 'pending', Releases: [{ Date: '2099-05-22', Kind: 'cinema' }] }),
  asked(4, 'Already Out', { Releases: [{ Date: '2019-10-04', Kind: 'cinema' }, { Date: '2020-01-31', Kind: 'digital' }] }),
  asked(5, 'No Date Yet', {}),
] };
plugin['Requests/Title/movie/900'] = titlePage(false);
plugin.Info = { Version: '1.4.0.12' };
plugin['Ratings/m-bbb'] = { Configured: true, Ratings: [{ Source: 'imdb', Label: 'IMDb', Value: '7.4' }, { Source: 'tomatoes', Label: 'Rotten Tomatoes', Value: '92%' }] };
const seerr = createServer((req, res) => {
  const path = (/^\/Lumara\/([^?]*)/.exec(req.url) || [])[1];
  if (path === 'Requests/1/cancel') {
    if (req.method === 'POST') { plugin['Requests/Title/movie/900'] = titlePage(false); plugin.canceled = (plugin.canceled || 0) + 1; }
    res.writeHead(200, { 'Content-Type': 'application/json', 'Access-Control-Allow-Origin': '*', 'Access-Control-Allow-Headers': '*, Authorization' });
    return res.end(JSON.stringify({ Ok: true, Message: 'Request withdrawn.' }));
  }
  if (path === 'Requests' && req.method === 'POST') {
    plugin['Requests/Title/movie/900'] = titlePage(true);
    res.writeHead(200, { 'Content-Type': 'application/json', 'Access-Control-Allow-Origin': '*' });
    return res.end(JSON.stringify({ Ok: true, Message: 'Requested.' }));
  }
  if (path && req.method === 'GET' && (path in plugin || path.startsWith('Requests/Discover'))) {
    res.writeHead(200, { 'Content-Type': 'application/json', 'Access-Control-Allow-Origin': '*' });
    return res.end(JSON.stringify(plugin[path] || { Page: 1, TotalPages: 1, Results: [] }));
  }
  const on = ask(mock + req.url, { method: req.method, headers: req.headers }, (got) => {
    res.writeHead(got.statusCode, got.headers);
    got.pipe(res);
  });
  on.on('error', () => res.destroy());
  req.pipe(on);
});
await new Promise((ready) => seerr.listen(0, '127.0.0.1', ready));

// Subtitles from a provider, as Jellyfin lists them, and the track the server
// adds after downloading one. It sorts first, so the others' numbers move.
const PROVIDED = [
  { Id: 'os_srt-spa-2', Name: 'Big.Film.WEB', ProviderName: 'Open Subtitles', DownloadCount: 9000, MachineTranslated: true },
  { Id: 'os_srt-spa-1', Name: 'Big.Film.2008.1080p.BluRay.x264-A.Very.Long.Release.Name.That.Goes.On', ProviderName: 'Open Subtitles', DownloadCount: 1200, IsHashMatch: true },
];
const ADDED = { Type: 'Subtitle', Codec: 'subrip', Language: 'spa', DisplayTitle: 'Spanish', IsExternal: true, IsTextSubtitleStream: true };

// A film whose sound has to be converted, and what the server says about it
// (as Jellyfin 12.4 does).
const HEAVY = { Index: 1, Type: 'Audio', Codec: 'truehd', Channels: 8, BitRate: 4500000, Language: 'eng', DisplayTitle: 'English - Dolby TrueHD', IsDefault: true };
const CONVERTING = [{ Id: 's', DeviceId: 'd', TranscodingInfo: { AudioCodec: 'aac', VideoCodec: 'h264', Container: 'ts', IsVideoDirect: true, IsAudioDirect: false,
  Bitrate: 4390000, Width: 1280, Height: 720, AudioChannels: 6, TranscodeReasons: ['AudioCodecNotSupported'] } }];

// `about.film`: more about its picture, `about.sound` about its first sound track. `about.desktop`: a computer with an HDR
// screen instead of a TV. `about.converted`: only the film's sound is converted. `about.hdr`: the film is HDR. `about.provider`: the server can fetch
// subtitles, and this account may ask it to.
async function run(kind, settings, steps, at = mock, about = {}) {
  if (only && only !== kind) return;
  const result = { step: 'start' };
  const errors = [];
  const asked = []; // every request for a way to play
  const browser = await openBrowser(chrome, ['--autoplay-policy=no-user-gesture-required', '--mute-audio', '--window-size=1920,1080']);
  try {
    const { send, evaluate, on } = browser;
    const drive = driver(browser, result);
    on('Runtime.exceptionThrown', (p) => errors.push(p.exceptionDetails.text));
    const answer = (requestId, type, body, code = 200, more = []) => send('Fetch.fulfillRequest', { requestId, responseCode: code,
      responseHeaders: [{ name: 'Content-Type', value: type }, { name: 'Access-Control-Allow-Origin', value: '*' },
        { name: 'Access-Control-Allow-Headers', value: '*, Authorization' }, ...more],
      body: Buffer.from(body).toString('base64') });
    on('Fetch.requestPaused', async ({ requestId, request, responseStatusCode }) => {
      // A server that lists a logo whose file is gone.
      if (about.provider && /\/Images\/Logo/.test(request.url)) return answer(requestId, 'text/plain', '', 404);
      // Reading a track out of a film for the first time takes a server a while.
      if (about.provider && /test-subtitles\/4/.test(request.url) && !about.read) { about.read = true; await sleep(2600); }
      if (/test-subtitles/.test(request.url)) return answer(requestId, 'text/vtt', vtt);
      if (/RemoteSearch\/Subtitles/.test(request.url)) {
        if (request.method === 'OPTIONS') return answer(requestId, 'text/plain', '');
        (about.searched = about.searched || []).push(`${request.method} ${new URL(request.url).pathname}`);
        if (request.method === 'GET') return answer(requestId, 'application/json', JSON.stringify(/\/spa$/.test(request.url) ? PROVIDED : []));
        // Downloading takes the server a moment after it has answered.
        setTimeout(() => { about.added = true; }, 1200);
        return answer(requestId, 'text/plain', '', 204);
      }
      if (/\/Sessions\?/.test(request.url)) {
        if (request.method === 'GET') about.told = (about.told || 0) + 1;
        return answer(requestId, 'application/json', request.method === 'GET' ? JSON.stringify(CONVERTING) : '');
      }
      const tracks = about.sound ? [{ ...TRACKS[0], ...about.sound }] : about.converted ? [HEAVY] : about.added
        ? [...TRACKS.slice(0, 2), { ...ADDED, Index: 3, DeliveryUrl: '/test-subtitles/3.vtt' }, ...TRACKS.slice(2).map((s) => ({ ...s, Index: s.Index + 1 }))]
        : TRACKS;
      // The mock server doesn't say what an account may do.
      if (/\/Users\/Me$/.test(request.url) && request.method === 'GET') {
        return answer(requestId, 'application/json', JSON.stringify({ Policy: { EnableSubtitleManagement: true } }));
      }
      if (about.provider && /\/(Users\/Me|Items\/m-bbb)(\?|$)/.test(request.url)) {
        if (request.method === 'OPTIONS' || responseStatusCode !== 200) return send('Fetch.continueRequest', { requestId });
        const got = (await send('Fetch.getResponseBody', { requestId })).result;
        const body = JSON.parse(got.base64Encoded ? Buffer.from(got.body, 'base64').toString() : got.body);
        body.MediaStreams = tracks;
        return answer(requestId, 'application/json', JSON.stringify(body));
      }
      if (/\/PlaybackInfo/.test(request.url)) {
        if (request.method === 'OPTIONS' || responseStatusCode !== 200) return send('Fetch.continueRequest', { requestId });
        asked.push(JSON.parse(request.postData || '{}'));
        const got = (await send('Fetch.getResponseBody', { requestId })).result;
        const body = JSON.parse(got.base64Encoded ? Buffer.from(got.body, 'base64').toString() : got.body);
        const source = body.MediaSources[0];
        source.MediaStreams = source.MediaStreams.filter((s) => s.Type === 'Video').concat(tracks);
        if (about.hdr) Object.assign(source.MediaStreams[0], { VideoRange: 'HDR', VideoRangeType: 'HDR10', BitDepth: 10, Codec: 'hevc', Profile: 'Main 10' });
        if (about.film) Object.assign(source.MediaStreams[0], about.film);
        Object.assign(source, { SupportsDirectPlay: true, SupportsDirectStream: true, Container: 'mp4', TranscodingUrl: undefined,
          DefaultAudioStreamIndex: 1, DefaultSubtitleStreamIndex: undefined });
        if (about.converted) {
          Object.assign(source.MediaStreams[0], { BitRate: 62340000 });
          Object.assign(source, { SupportsDirectPlay: false, Container: 'mkv', Bitrate: 66840000, TranscodingSubProtocol: 'hls', TranscodingContainer: 'ts',
            TranscodingUrl: '/videos/m-bbb/stream?static=true&VideoCodec=h264&AudioCodec=aac&VideoBitrate=199360000&AudioBitrate=640000&TranscodeReasons=AudioCodecNotSupported' });
        }
        return answer(requestId, 'application/json', JSON.stringify(body));
      }
      const range = /bytes=(\d+)-(\d*)/.exec(request.headers.Range || request.headers.range || 'bytes=0-');
      const from = Number(range[1]);
      const to = range[2] ? Number(range[2]) : clip.length - 1;
      return answer(requestId, 'video/mp4', clip.subarray(from, to + 1), 206,
        [{ name: 'Accept-Ranges', value: 'bytes' }, { name: 'Content-Range', value: `bytes ${from}-${to}/${clip.length}` }]);
    });
    for (const domain of ['Page', 'Runtime', 'Network']) await send(`${domain}.enable`);
    await send('Fetch.enable', { patterns: [
      { urlPattern: '*/PlaybackInfo*', requestStage: 'Response' }, { urlPattern: '*/stream?*static=true*' }, { urlPattern: '*test-subtitles*' },
      { urlPattern: '*/Sessions?deviceId=*' },
      ...(about.provider ? [{ urlPattern: '*RemoteSearch/Subtitles*' }, { urlPattern: '*/Users/Me*', requestStage: 'Response' }, { urlPattern: '*/Items/m-bbb*', requestStage: 'Response' }] : [])] });
    await send('Emulation.setFocusEmulationEnabled', { enabled: true });
    await send('Emulation.setDeviceMetricsOverride', { width: 1920, height: 1080, deviceScaleFactor: 1, mobile: false });
    if (!about.desktop) await send('Emulation.setUserAgentOverride', { userAgent: TV });
    await send('Page.addScriptToEvaluateOnNewDocument', { source: about.desktop
      ? `if (!localStorage.getItem('lumara.settings.v1')) localStorage.setItem('lumara.settings.v1', ${JSON.stringify(JSON.stringify(settings))});
        (function () { var ask = window.matchMedia.bind(window); window.matchMedia = function (q) { return ask(/dynamic-range: high/.test(q) ? 'all' : q); }; })();`
      : standIn(settings) });
    await send('Page.navigate', { url: `http://127.0.0.1:${port}/index.html` });
    await drive.signIn(at);
    await drive.until('Home', `document.querySelectorAll('.lm-card').length > 6`);
    // Keys as the TV sends them: a number, and a name only where there is one.
    const key = async (code, name = 'Unidentified') => {
      for (const type of ['rawKeyDown', 'keyUp']) await send('Input.dispatchKeyEvent', { type, key: name, windowsVirtualKeyCode: code });
      await sleep(250);
    };
    const v = `document.querySelector('video.lm-player-video')`;
    const text = (selector) => evaluate(`(document.querySelector(${JSON.stringify(selector)}) || {}).innerText || ''`);
    await steps({ ...drive, send, v, key, text, asked, evaluate,
      ok: () => key(13, 'Enter'), back: () => key(461), up: () => key(38, 'ArrowUp'), down: () => key(40, 'ArrowDown'), left: () => key(37, 'ArrowLeft'), right: () => key(39, 'ArrowRight'),
      focused: () => evaluate(`document.activeElement.getAttribute('data-focus-id') || document.activeElement.tagName`),
      playing: (step) => drive.until(step, `(function () { var v = ${v}; return v && v.currentTime > 0.3 && !v.paused && v.readyState > 2; })()`, 30000),
      shot: async (name) => { if (shots) writeFileSync(join(shots, `${name}.png`), Buffer.from((await send('Page.captureScreenshot', { format: 'png' })).result.data, 'base64')); },
      is: (name, good, detail) => check(`${kind}: ${name}`, good, detail) });
    result.step = 'done';
  } catch (e) {
    errors.push(`${e.message} (${result.screen || result.step})`);
  }
  check(`${kind}: ran to the end`, result.step === 'done' && errors.length === 0, errors.join(' / ') || 'no script errors');
  await browser.close();
}

const film2 = { hdr: true, provider: true };
const formatsTv = { hdr: true }, formatsPc = { hdr: true, desktop: true }, formatsOff = { hdr: true };
// Plays the film once per case and reads the badges: [name, picture, sound, badges].
const formats = (about, cases) => async ({ evaluate, until, playing, shot, key, is }) => {
  for (const [name, film, sound, want] of cases) {
    about.film = { Width: 3840, Height: 1600, ...film };
    about.sound = sound;
    await evaluate(`window.__lumaraGo('/')`);
    await until('Home again', `document.querySelectorAll('.lm-card').length > 6`);
    await evaluate(`window.__lumaraGo('/item/m-bbb')`);
    await until('Play', `document.activeElement.getAttribute('data-focus-id') === 'details-primary'`);
    await key(13, 'Enter');
    await playing(name);
    await key(38, 'ArrowUp');
    await sleep(700);
    const got = JSON.parse(await evaluate(`(function () {
      var box = function (s) { var e = document.querySelector(s); if (!e) return null; var b = e.getBoundingClientRect(); return { l: b.left, r: b.right, t: b.top, b: b.bottom }; };
      var name = box('.lm-player-title .lm-player-logo') || box('.lm-player-title h1');
      var all = [].map.call(document.querySelectorAll('.lm-player-format'), function (e) { var b = e.getBoundingClientRect(); return { text: e.innerText, l: b.left, r: b.right, t: b.top, b: b.bottom }; });
      return JSON.stringify({ name: name, all: all, wide: document.documentElement.scrollWidth - innerWidth }); })()`));
    await shot(`formats-${name.replace(/ /g, '-')}${about.desktop ? '-desktop' : ''}`);
    is(`${name}: the badges`, got.all.map((b) => b.text).join(', ') === want, got.all.map((b) => b.text).join(', ') || 'none');
    if (want) {
      is(`${name}: beside the title, in one line`, got.all.every((b, i) => b.l >= (i ? got.all[i - 1].r : got.name.r) + 4 && Math.abs((b.t + b.b) / 2 - (got.name.t + got.name.b) / 2) < 1.5) && got.wide <= 0, JSON.stringify([got.name, ...got.all.map((b) => [b.l, b.r, b.t, b.b].map(Math.round))]));
    }
    await key(461); await key(461); await key(27, 'Escape'); await key(27, 'Escape');
    await until('the player closed', `!document.querySelector('.lm-player')`);
  }
};
try {
  await Promise.all([
    run('player', choices({ 'playback.audio_language': 'fr', 'playback.subtitle_language': 'en', 'playback.subtitle_mode': 'always', 'tv.key_red': 'sleep' }),
      async ({ v, key, text, asked, evaluate, until, playing, shot, focused, ok, back, down, is }) => {
        await evaluate(`window.__lumaraGo('/play/m-bbb/0')`);
        await playing('film playing');
        const heard = await evaluate(`${v}.audioTracks.map(function (t) { return t.enabled ? 1 : 0; }).join('')`);
        is('starts in the language that was set', heard === '01' && asked.length === 1, `${heard}, asked ${asked.length} time(s)`);
        await until('subtitles', `/line/.test((document.querySelector('.lm-subs') || {}).innerText || '')`);
        is('subtitles are on', true, await text('.lm-subs'));

        await key(YELLOW);
        is('yellow opens the subtitles menu', /Subtitles/.test(await text('.lm-player-menu')), (await text('.lm-player-menu')).replace(/\s+/g, ' '));
        const marked = await text('.lm-player-menu [aria-checked="true"]');
        is('the menu marks the English subtitles', /English/.test(marked), marked);
        // Down past the tracks to the timing buttons, then OK on the last one.
        for (let i = 0; i < 6 && !/sub-(earlier|later)/.test(await focused()); i++) await down();
        is('the remote reaches the timing buttons', /sub-(earlier|later)/.test(await focused()), await focused());
        if (/earlier/.test(await focused())) await key(39, 'ArrowRight');
        for (let i = 0; i < 4; i++) await ok();
        is('timing says what it is', /1 s/.test(await text('.lm-sub-timing-now')), await text('.lm-sub-timing-now'));
        await shot('subtitle-timing');
        await evaluate(`${v}.pause(); ${v}.currentTime = 5.2`);
        await until('the later line', `(document.querySelector('.lm-subs') || {}).innerText.trim() === 'line 4'`);
        is('a second later shows the line from a second ago', true, '5.2 s shows line 4');
        await back();

        await key(GREEN);
        is('green opens the audio menu', /Audio/.test(await text('.lm-player-menu')) && /French/.test(await text('.lm-player-menu [aria-checked="true"]')), await text('.lm-player-menu [aria-checked="true"]'));
        await back();
        await key(RED);
        await until('the sleep timer message', `/15 min/.test((document.querySelector('.lm-player-toast') || {}).innerText || '')`);
        is('red sets the sleep timer', /15 min/.test(await text('.lm-player-toast')), await text('.lm-player-toast'));
        is('the controls say when it ends and what is left', /Ends at .+15/.test(await text('.lm-player-ends')), await text('.lm-player-ends'));
        const before = await evaluate(`document.querySelector('.lm-player').outerHTML.length`);
        await key(BLUE);
        is('blue does nothing until it is set', Math.abs(await evaluate(`document.querySelector('.lm-player').outerHTML.length`) - before) < 400, 'same screen');
        await evaluate(`document.querySelector('[data-focus-id="player-sleep"]').click()`);
        await until('sleep menu', `!!document.querySelector('[data-focus-id="player-sleep-end"]')`);
        await shot('sleep-menu');
        is('the sleep menu marks the choice', /15/.test(await text('.lm-player-menu [aria-checked="true"]')), await text('.lm-player-menu [aria-checked="true"]'));
      }),

    run('jumps', choices({ 'playback.seek_back': '5', 'playback.seek_step': '10', 'playback.controls_hide': '3' }),
      async ({ v, evaluate, send, until, playing, focused, ok, key, shot, is }) => {
        await evaluate(`window.__lumaraGo('/play/m-bbb/0')`);
        await playing('film playing');
        await until('the controls to hide', `document.querySelector('.lm-player').getAttribute('data-controls') === 'hidden'`);
        await evaluate(`window.__seeks = 0; ${v}.addEventListener('seeking', function () { window.__seeks += 1; })`);
        is('it plays on by itself for a while first', await evaluate(`${v}.currentTime`) > 3, String(await evaluate(`${v}.currentTime`)));
        // Left held down for a second, the way a remote sends it.
        const press = (type, more = {}) => send('Input.dispatchKeyEvent', { type, key: 'ArrowLeft', windowsVirtualKeyCode: 37, ...more });
        await press('rawKeyDown');
        await sleep(450);
        for (let i = 0; i < 8; i++) { await press('rawKeyDown', { autoRepeat: true }); await sleep(70); }
        await press('keyUp');
        is('holding Left stays on the bar', await focused() === 'player-scrub', await focused());
        await shot('jump');
        await sleep(700);
        const seeks = await evaluate(`window.__seeks`);
        is('and jumps no more than twice', seeks >= 1 && seeks <= 2, `${seeks} jump(s)`);
        is('to the start', await evaluate(`${v}.currentTime`) < 4, String(await evaluate(`${v}.currentTime`)));
        await ok();
        is('OK on the bar pauses', await evaluate(`${v}.paused`), await focused());
        await ok();
        await key(37, 'ArrowLeft');
        is('the button names both steps', /5/.test(await evaluate(`document.querySelector('[data-focus-id="player-rewind"]').getAttribute('aria-label')`))
          && /10/.test(await evaluate(`document.querySelector('[data-focus-id="player-forward"]').getAttribute('aria-label')`)), 'back 5, forward 10');
        // Buttons of their own on some remotes: Play never pauses, Pause never
        // plays, the other three do what they say.
        const film = () => evaluate(`(function () { var f = ${v}; return f ? { at: f.currentTime, paused: f.paused } : null; })()`);
        const press1 = async (code) => { await key(code); await sleep(500); return film(); };
        is('Play starts it', !(await press1(415)).paused, 'playing');
        is('Play again leaves it playing', !(await press1(415)).paused, 'playing');
        is('Pause pauses it', (await press1(19)).paused, 'paused');
        const still = await press1(19);
        is('Pause again leaves it paused', still.paused, 'paused');
        const ahead = await press1(417);
        is('Fast forward jumps ahead', Math.abs(ahead.at - still.at - 10) < 1.5, `${still.at} -> ${ahead.at}`);
        await sleep(700);
        const behind = await press1(412);
        is('Rewind jumps back', Math.abs(ahead.at - behind.at - 5) < 1.5, `${ahead.at} -> ${behind.at}`);
        await key(413);
        await until('Stop to leave the film', `!document.querySelector('.lm-player')`);
      }),

    // LG's player says "playing" a second before a resumed film moves. The
    // stand-in holds the clock still for 1.5 s after that, as traced on TVs.
    run('opening', choices({ 'playback.subtitle_language': 'en', 'playback.subtitle_mode': 'always' }),
      async ({ evaluate, until, back, shot, is }) => {
        await evaluate(`(function () {
          var P = HTMLMediaElement.prototype, clock = Object.getOwnPropertyDescriptor(P, 'currentTime'), says = 0, at = 0;
          window.__hold = 1500; window.__seen = [];
          window.addEventListener('playing', function (e) { if (!says) { says = performance.now(); at = clock.get.call(e.target); } }, true);
          Object.defineProperty(P, 'currentTime', { configurable: true, set: clock.set, get: function () {
            return says && performance.now() - says < window.__hold ? at : clock.get.call(this); } });
          (function look() {
            var c = document.querySelector('.lm-player-opening');
            if (c && says) window.__seen.push([Math.round(performance.now() - says), c.dataset.on === 'true' && getComputedStyle(c).opacity === '1',
              !!document.querySelector('.lm-player-status .lm-spinner'), [].some.call(document.querySelectorAll('.lm-subs'), function (e) { return e.innerText.trim() && getComputedStyle(e).visibility !== 'hidden'; })]);
            requestAnimationFrame(look); })();
          window.__lumaraGo('/play/m-bbb/4'); })()`);
        await until('the film to be said to play', 'window.__seen.length > 5');
        await sleep(700);
        await shot('opening');
        is('the artwork stands in for the picture', await evaluate(`(function () { var a = document.querySelector('.lm-opening-art'), i = a && a.querySelector('.lm-opening-back');
          return !!i && a.dataset.seen === 'true' && i.naturalWidth > 0; })()`), 'no artwork on the cover');
        await until('the film to run', `window.__seen[window.__seen.length - 1][0] > 2700`);
        const seen = JSON.parse(await evaluate('JSON.stringify(window.__seen)'));
        const held = seen.filter((x) => x[0] > 60 && x[0] < 1450), after = seen.filter((x) => x[0] > 2400);
        const gone = seen.find((x) => !x[1]);
        is('dark until the film moves', held.length > 10 && held.every((x) => x[1]), `${held.filter((x) => !x[1]).length} of ${held.length} looks showed the still picture`);
        is('one spinner that stays', held.every((x) => x[2]), `${held.filter((x) => !x[2]).length} of ${held.length} looks without it`);
        is('no dialogue over the dark', held.every((x) => !x[3]), 'subtitles');
        is('the picture comes as soon as it moves', gone && gone[0] >= 1450 && gone[0] < 2000, `uncovered ${gone && gone[0]} ms after "playing"`);
        is('and stays', after.length > 5 && after.every((x) => !x[1] && !x[2] && x[3]), `${after.length} looks later`);
        is('the artwork is put away', await evaluate(`!document.querySelector('.lm-opening-art')`), 'still there');
        await back(); await back();
      }),
    // OK, Space and the wheel while the controls are hidden, and the button they
    // come back on. Then the same with Left and Right set to go along them.
    ...['jump', 'buttons'].map((way) => run(`bare ${way}`, choices({ 'playback.controls_hide': '3', 'playback.left_right': way }), async ({ v, send, evaluate, until, playing, focused, ok, down, up, right, left, back, is }) => {
      const hidden = () => until('the controls to hide', `document.querySelector('.lm-player').getAttribute('data-controls') === 'hidden'`, 9000);
      const shown = () => evaluate(`document.querySelector('.lm-player').getAttribute('data-controls') === 'shown'`), paused = () => evaluate(`${v}.paused`);
      const go = async (id) => { for (let i = 0; i < 9 && await focused() !== id; i++) await right(); };
      const menu = () => evaluate(`!!document.querySelector('.lm-player-menu')`);
      const space = async () => { for (const type of ['rawKeyDown', 'char', 'keyUp']) await send('Input.dispatchKeyEvent', { type, key: ' ', code: 'Space', windowsVirtualKeyCode: 32, ...(type === 'char' ? { text: ' ' } : {}) }); await sleep(300); };
      await evaluate(`window.__lumaraGo('/play/m-bbb/0')`);
      await playing('film playing');
      await evaluate(`${v}.loop = true; window.__seeks = 0; ${v}.addEventListener('seeking', function () { if (${v}.currentTime > 0.3) window.__seeks += 1; })`);
      await until('Play selected', `document.activeElement.getAttribute('data-focus-id') === 'player-play'`, 5000);
      await go('player-subs');
      is('the subtitles are selected', await focused() === 'player-subs', await focused());
      await hidden();
      await sleep(800);
      await ok();
      await sleep(250);
      is('OK pauses, and opens nothing', await paused() && !(await menu()) && await shown(), `${await focused()}`);
      is('with Play selected', await focused() === 'player-play', await focused());
      await ok();
      await sleep(250);
      is('so OK plays again', !(await paused()) && !(await menu()), await focused());
      await hidden();
      await sleep(800);
      await down();
      is('Down shows the controls on the button used last', await shown() && await focused() === 'player-subs', await focused());
      await ok();
      await until('its menu', `!!document.querySelector('.lm-player-menu')`, 4000);
      is('where OK presses it', true, await focused());
      await back();
      await sleep(300);
      is('and Back leaves it selected', await focused() === 'player-subs', await focused());
      await hidden();
      await sleep(800);
      await space();
      is('Space pauses too', await paused() && !(await menu()) && await focused() === 'player-play', await focused());
      await space();
      is('and plays', !(await paused()), await focused());
      await hidden();
      await sleep(800);
      // The wheel of a Magic Remote: the pointer moves a little, then clicks.
      const on = JSON.parse(await evaluate(`(function (r) { return JSON.stringify([r.left + r.width / 2, r.top + r.height / 2]); })(document.querySelector('[data-focus-id="player-subs"]').getBoundingClientRect())`));
      const mouse = (type, x, y, more = {}) => send('Input.dispatchMouseEvent', { type, x, y, ...more });
      await mouse('mouseMoved', on[0] - 4, on[1]); await mouse('mouseMoved', on[0], on[1]); await sleep(40);
      await mouse('mousePressed', on[0], on[1], { button: 'left', clickCount: 1 }); await mouse('mouseReleased', on[0], on[1], { button: 'left', clickCount: 1 });
      await sleep(300);
      is('the wheel pauses as well, wherever the pointer is', await paused() && !(await menu()), `paused ${await paused()}`);
      await sleep(300);
      await mouse('mouseMoved', on[0] + 2, on[1]); await sleep(60);
      await mouse('mousePressed', on[0], on[1], { button: 'left', clickCount: 1 }); await mouse('mouseReleased', on[0], on[1], { button: 'left', clickCount: 1 });
      await sleep(300);
      is('and once the controls stand there it clicks the button', await menu(), await focused());
      await back();
      await sleep(300);
      await evaluate(`${v}.play()`);
      await hidden();
      await sleep(800);
      const seeks = await evaluate('window.__seeks');
      await right();
      await sleep(900);
      if (way === 'jump') {
        is('Right jumps, on the bar', await evaluate('window.__seeks') > seeks && await focused() === 'player-scrub', await focused());
        await down();
        is('and Down goes back to the button used last', await focused() === 'player-subs', await focused());
      } else {
        is('Right shows the controls and does not jump', await evaluate('window.__seeks') === seeks && await shown() && await focused() === 'player-subs', await focused());
        await left();
        is('then Left goes along the buttons', await focused() === 'player-audio' && await evaluate('window.__seeks') === seeks, await focused());
        await up();
        is('and Up reaches the bar', await focused() === 'player-scrub', await focused());
        await hidden();
        await sleep(800);
        await left();
        await sleep(600);
        is('from there Left shows the buttons again', await evaluate('window.__seeks') === seeks && await focused() === 'player-audio', await focused());
      }
    })),

    run('converted', choices({}), async ({ evaluate, until, playing, text, focused, ok, back, down, click, shot, is }) => {
      await evaluate(`window.__lumaraGo('/play/m-bbb/0')`);
      await playing('film playing');
      await click('player-info');
      const rows = '.lm-player-info .lm-info-how';
      const at = (sel) => evaluate(`Math.round(document.querySelector('${sel}').getBoundingClientRect().top - document.querySelector('.lm-player-info').getBoundingClientRect().top)`);
      await until('what the server says', `/AAC/.test([].map.call(document.querySelectorAll('${rows}'), function (e) { return e.innerText; }).join())`, 6000);
      const lines = JSON.parse(await evaluate(`JSON.stringify([].map.call(document.querySelectorAll('${rows}'), function (e) { return e.innerText + '|' + e.dataset.converted; }))`));
      is('the picture is the original', lines[0] === 'Original · 62.3 Mbps|false', lines[0]);
      const film = await evaluate(`(function (v) { return v.videoWidth + '×' + v.videoHeight; })(document.querySelector('video'))`);
      const facts = await text('.lm-player-info');
      is('the size of the picture is there once', facts.split(film).length === 2 && facts.includes('Picture size') !== facts.split('\n').some((l) => l.includes(film) && l.includes('-bit')), `${film}: ${facts.replace(/\s+/g, ' ').slice(0, 260)}`);
      is('the sound says what it becomes', lines[1] === 'Converted to AAC 5.1 · 640 kbps|true', lines[1]);
      const box = JSON.parse(await evaluate(`(function (e) { var r = e.getBoundingClientRect(); return JSON.stringify({ top: r.top, bottom: r.bottom, over: e.scrollHeight - e.clientHeight, wide: e.scrollWidth - e.clientWidth }); })(document.querySelector('.lm-player-info'))`));
      is('it fits on the screen', box.top >= 0 && box.bottom <= 1080 && box.wide <= 0, JSON.stringify(box));
      await shot('converted-panel');
      is('it opens at its top', await at('.lm-player-info .lm-info-row') > 0 && await focused() === 'player-info-keep', `${await at('.lm-player-info .lm-info-row')} px, ${await focused()}`);
      await down();
      await sleep(500);
      is('and Down shows the rest', await focused() === 'player-info-close' && await at('[data-focus-id="player-info-close"]') + 40 < box.bottom - box.top, `${await focused()} ${await at('[data-focus-id="player-info-close"]')} px`);
      await shot('converted-panel-end');
      await until('the panel has the selection', `/player-info-/.test(document.activeElement.getAttribute('data-focus-id'))`, 4000);
      if (await focused() !== 'player-info-keep') await evaluate(`document.querySelector('[data-focus-id="player-info-keep"]').focus()`);
      await ok();
      await back();
      await until('the corner', `/AAC/.test((document.querySelector('.lm-player-stats') || {}).innerText || '')`, 8000);
      await shot('converted-corner');
      const corner = (await text('.lm-player-stats')).replace(/\s+/g, ' ');
      is('the corner says the same', /Original · 62\.3 Mbps/.test(corner) && /Converted to AAC 5\.1 · 640 kbps/.test(corner), corner.slice(0, 200));
    }, mock, { converted: true }),

    // The bar and the buttons are one press apart. A thumb that slips must not
    // throw the film forward, nor lose the button that was selected.
    run('slips', choices({ 'playback.controls_hide': '3' }), async ({ v, send, evaluate, until, playing, focused, ok, back, up, down, left, right, shot, is }) => {
      // Two presses `gap` ms apart, whatever the test itself takes.
      const quick = async (first, second, gap = 90) => {
        const press = ([code, name], type) => send('Input.dispatchKeyEvent', { type, key: name, windowsVirtualKeyCode: code });
        await press(first, 'rawKeyDown'); await press(first, 'keyUp');
        await sleep(gap);
        await press(second, 'rawKeyDown'); await press(second, 'keyUp');
        await sleep(300);
      };
      const [LEFT, UP, RIGHT, DOWN] = [[37, 'ArrowLeft'], [38, 'ArrowUp'], [39, 'ArrowRight'], [40, 'ArrowDown']];
      const seeks = () => evaluate('window.__seeks');
      await evaluate(`window.__lumaraGo('/play/m-bbb/0')`);
      await playing('film playing');
      await evaluate(`window.__seeks = 0; ${v}.addEventListener('seeking', function () { window.__seeks += 1; })`);
      await until('Play selected', `document.activeElement.getAttribute('data-focus-id') === 'player-play'`, 5000);
      for (let i = 0; i < 6 && await focused() !== 'player-audio'; i++) await right();
      is('Right goes along the buttons', await focused() === 'player-audio', await focused());
      await quick(RIGHT, UP);
      is('Up right after Right stays on the buttons', await focused() === 'player-subs', await focused());
      await up();
      is('Up on its own goes to the bar', await focused() === 'player-scrub', await focused());
      await down();
      is('and Down back to the button it came from', await focused() === 'player-subs', await focused());
      await quick(UP, RIGHT);
      is('Right right after Up only selects the bar', await focused() === 'player-scrub' && await seeks() === 0, `${await focused()}, ${await seeks()} jump(s)`);
      // The clip is 12 seconds and Right jumps 10: rewound before and after,
      // or it ends and the player closes.
      const rewind = async () => { await evaluate(`${v}.currentTime = 0.2`); await sleep(300); };
      await rewind();
      const start = await seeks();
      await quick(RIGHT, DOWN);
      is('Down right after Right stays on the bar', await focused() === 'player-scrub', await focused());
      await until('the jump', `window.__seeks > ${start}`, 3000);
      is('where Right does jump', true, `${await seeks() - start} jump(s)`);
      await rewind();
      const after = await seeks();
      await down();
      for (let i = 0; i < 6 && await focused() !== 'player-audio'; i++) await left();
      await ok();
      await until('the audio menu', `/player-track/.test(document.activeElement.getAttribute('data-focus-id'))`, 4000);
      for (const step of [left, left, right, up, up, up, right]) await step();
      is('the arrows stay in the menu', await evaluate(`!!document.activeElement.closest('.lm-player-menu')`), await focused());
      await shot('slips-menu');
      await back();
      await sleep(300);
      is('Back returns to the button that opened it', await focused() === 'player-audio', await focused());
      await until('the controls to hide', `document.querySelector('.lm-player').getAttribute('data-controls') === 'hidden'`, 8000);
      await right();
      is('a press as they hide brings them back', await evaluate(`document.querySelector('.lm-player').getAttribute('data-controls')`) !== 'hidden' && await focused() === 'player-audio' && await seeks() === after,
        `${await focused()}, ${await seeks() - after} jump(s)`);
      const bar = JSON.parse(await evaluate(`(function (r) { return JSON.stringify([r.left + r.width / 2, r.top + r.height / 2]); })(document.querySelector('[data-focus-id="player-scrub"]').getBoundingClientRect())`));
      for (const y of [-60, -4, 2]) { await send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: bar[0] + y, y: bar[1] + y }); await sleep(60); }
      is('pointing across the bar does not select it', await focused() !== 'player-scrub', await focused());
    }),

    run('profiles', choices({}), async ({ evaluate, until, focused, click, send, back, shot, text, is }) => {
      const who = `[].map.call(document.querySelectorAll('.lm-entry-person'), function (e) { return e.getAttribute('data-focus-id'); }).join()`;
      const start = async () => {
        await send('Page.reload');
        await until("Who's watching?", `!!document.querySelector('[data-focus-id="signin-edit"]')`);
        await sleep(400);
      };
      await start();
      is('everyone is there at first', await evaluate(who) === 'signin-user-user-demo,signin-user-user-kids,signin-other', await evaluate(who));
      await click('signin-edit');
      await until('choosing', `/shown here/.test(document.querySelector('.lm-entry h1').innerText)`, 3000);
      await click('signin-user-user-kids');
      await until('marked hidden', `!!document.querySelector('.lm-entry-person-hidden')`, 3000);
      await sleep(1500);
      await shot('profiles-edit');
      is('someone hidden says so', /Hidden/.test(await text('.lm-entry-person-hidden')), (await text('.lm-entry-person-hidden')).replace(/\s+/g, ' '));
      await evaluate(`document.querySelector('[data-focus-id="signin-user-user-kids"]').focus()`);
      await back();
      is('Back ends the choosing, not the screen', /Who/.test(await text('.lm-entry h1')) && await focused() === 'signin-edit', `${await text('.lm-entry h1')} ${await focused()}`);
      is('they are gone from the list', await evaluate(who) === 'signin-user-user-demo,signin-other', await evaluate(who));
      await shot('profiles');
      await start();
      is('and still after a restart', await evaluate(who) === 'signin-user-user-demo,signin-other', await evaluate(who));
      is('with someone selected', await focused() === 'signin-user-user-demo', await focused());
      await click('signin-edit');
      await click('signin-user-user-demo');
      await until('both hidden', `document.querySelectorAll('.lm-entry-person-hidden').length === 2`, 3000);
      await start();
      is('with everyone hidden, Someone else is left', await evaluate(who) === 'signin-other' && await focused() === 'signin-other', `${await evaluate(who)} ${await focused()}`);
      await click('signin-edit');
      await click('signin-user-user-kids');
      await click('signin-edit');
      await until('one is back', `${who} === 'signin-user-user-kids,signin-other'`, 3000);
      is('someone can be shown again', true, await evaluate(who));
    }),

    run('two languages', choices({ 'playback.subtitle_language': 'en', 'playback.subtitle_mode': 'always', 'playback.second_subtitle': 'fr',
      'playback.subtitle_hdr_color': 'yellow', 'playback.subtitle_hdr_background': 'none', 'tv.screen_edge': 'large' }),
    async ({ v, evaluate, until, playing, text, focused, ok, back, down, key, shot, asked, is }) => {
      const edge = await evaluate(`getComputedStyle(document.querySelector('.lm-app')).getPropertyValue('--lm-safe-x').trim()`);
      is('the screen edge that was set', edge === '7vw', edge);
      await evaluate(`window.__lumaraGo('/settings/subtitles')`);
      const look = `document.querySelector('.lm-settings-aside .lm-subs').dataset.color`;
      await until('the subtitle preview', `!!document.querySelector('.lm-settings-aside .lm-subs') && !!document.querySelector('[data-focus-id="setting-playback.subtitle_hdr_color"]')`);
      const usual = await evaluate(look);
      await evaluate(`document.querySelector('[data-focus-id="setting-playback.subtitle_hdr_color"]').focus()`);
      await until('the HDR look', `${look} === 'yellow'`, 4000);
      await shot('settings-hdr');
      is('the preview shows the HDR look on an HDR option', usual === 'white', `${usual}, then yellow`);
      await evaluate(`window.__lumaraGo('/play/m-bbb/0')`);
      await playing('film playing');
      await until('both languages', `/line/.test((document.querySelector('.lm-sub-second') || {}).innerText || '') && document.querySelectorAll('.lm-subs .lm-sub-cue').length === 2`);
      const at = JSON.parse(await evaluate(`JSON.stringify([].map.call(document.querySelectorAll('.lm-sub-cue'), function (c) { var r = c.getBoundingClientRect(); return { top: r.top, bottom: r.bottom, high: r.height }; }))`));
      is('the second is above the first and smaller', at[0].bottom <= at[1].top + 1 && at[0].high < at[1].high, JSON.stringify(at));
      is('HDR subtitles have their own look', await evaluate(`(function (d) { return d.color + '/' + d.bg; })(document.querySelector('.lm-subs').dataset)`) === 'yellow/none',
        await evaluate(`(function (d) { return d.color + '/' + d.bg; })(document.querySelector('.lm-subs').dataset)`));
      await shot('two-languages');

      await key(YELLOW);
      for (let i = 0; i < 9 && await focused() !== 'player-sub-second'; i++) await down();
      await shot('subtitle-menu');
      is('a logo that is gone leaves the title', await evaluate(`!document.querySelector('.lm-player-title img') && document.querySelector('.lm-player-title h1').innerText`) === 'Big Buck Bunny', await text('.lm-player-title'));
      is('a track leads with its language', (await text('[data-focus-id="player-track-4"]')).split('\n').map((l) => l.trim()).join(' / ') === 'English / SRT', (await text('[data-focus-id="player-track-4"]')).replace(/\n/g, ' / '));
      is('the menu says which is second', /French/.test(await text('[data-focus-id="player-sub-second"]')), (await text('[data-focus-id="player-sub-second"]')).replace(/\s+/g, ' '));
      await ok();
      await until('its own menu', `document.activeElement.getAttribute('data-focus-id') === 'player-second-3'`, 4000);
      await back();
      await until('back in the subtitle menu', `!!document.querySelector('[data-focus-id="player-sub-find"]') && document.activeElement.getAttribute('data-focus-id') === 'player-track-4'`, 4000);
      is('Back goes to the menu it came from', true, await focused());

      for (let i = 0; i < 9 && await focused() !== 'player-sub-find'; i++) await down();
      await ok();
      await until('nothing in English', `/Nothing found in English/.test(document.querySelector('.lm-player-find').innerText)`);
      await shot('find-none');
      is('an empty answer says why', /plugin/.test(await text('.lm-find-note')), await text('.lm-find-note'));
      await ok();
      await until('the languages', `document.activeElement.getAttribute('data-focus-id') === 'player-find-en'`, 4000);
      await shot('find-languages');
      await evaluate(`document.querySelector('[data-focus-id="player-find-es"]').click()`);
      await until('results', `document.querySelectorAll('.lm-find-result').length === 2`);
      const best = await text('.lm-find-result');
      is('the one for this file comes first', /BluRay/.test(best) && /Made for this file/.test(best), best.replace(/\s+/g, ' '));
      await until('focus on the language', `document.activeElement.getAttribute('data-focus-id') === 'player-find-language'`, 4000);
      await shot('find-results');
      await down();
      const before = await evaluate(`${v}.currentTime`);
      await ok();
      await until('the message', `/Subtitles added/.test((document.querySelector('.lm-player-toast') || {}).innerText || '')`);
      await playing('the film again');
      const now = await evaluate(`${v}.currentTime`);
      is('it carries on where it was', now > before - 1, `${before.toFixed(1)} s, then ${now.toFixed(1)} s`);
      // The old picture can still be playing while the new request goes out.
      for (let i = 0; i < 80 && asked[asked.length - 1].SubtitleStreamIndex !== 3; i++) await sleep(100);
      is('the new track is asked for', asked[asked.length - 1].SubtitleStreamIndex === 3, `tracks asked for: ${asked.map((a) => ('SubtitleStreamIndex' in a ? a.SubtitleStreamIndex : `none of ${Object.keys(a).length} fields`)).join(', ')}`);
      is('one search per language, one download', JSON.stringify(film2.searched) === JSON.stringify(['GET /Items/m-bbb/RemoteSearch/Subtitles/eng', 'GET /Items/m-bbb/RemoteSearch/Subtitles/spa', 'POST /Items/m-bbb/RemoteSearch/Subtitles/os_srt-spa-1']), film2.searched.join(', '));

      await key(38, 'ArrowUp');
      await evaluate(`document.querySelector('[data-focus-id="player-info"]').click()`);
      // The clip is short: a slow run mustn't reach its end below.
      await playing('the film with its new subtitles');
      await evaluate(`${v}.currentTime = 0.5`);
      await until('the live numbers', `/Loaded ahead/.test(document.querySelector('.lm-player-menu').innerText)`);
      await shot('info');
      await evaluate(`document.querySelector('[data-focus-id="player-info-keep"]').click()`);
      await back();
      await until('numbers in the corner', `/Loaded ahead/.test((document.querySelector('.lm-player-stats') || {}).innerText || '')`);
      await sleep(3500);
      is('they stay when the controls go', await evaluate(`document.querySelector('.lm-player').getAttribute('data-controls')`) === 'hidden', (await text('.lm-player-stats')).replace(/\s+/g, ' '));
      await shot('corner');
    }, mock, film2),

    run('episodes', choices({ 'playback.still_watching': '3' }), async ({ v, text, evaluate, until, playing, shot, focused, ok, is }) => {
      // To the last second of an episode, as if it had been watched.
      const watch = async (id, start) => {
        if (start) await evaluate(`window.__lumaraGo('/play/${id}/0')`);
        await until(`${id} open`, `(function () { var v = ${v}; return v && v.currentTime < 6 && v.readyState > 2 && !v.paused; })()`, 30000);
        await playing(id);
        await evaluate(`${v}.currentTime = ${v}.duration - 0.6`);
        await sleep(1800);
      };
      await watch('e-cam-1', true);
      await watch('e-cam-2');
      is('two episodes: plays on without asking', !await evaluate(`!!document.querySelector('[data-focus-id="player-still-go"]')`), 'third is playing');
      await watch('e-cam-3'); // The last one: back to where it was opened from.
      await watch('e-cam-1', true);
      await until('the question', `!!document.querySelector('[data-focus-id="player-still-go"]')`);
      is('the third in a row asks', /Still watching/.test(await text('.lm-player')), (await text('.lm-player-problem')).replace(/\s+/g, ' '));
      await until('focus on Keep watching', `document.activeElement.getAttribute('data-focus-id') === 'player-still-go'`);
      await shot('still-watching');
      await sleep(1500);
      is('nothing plays until someone answers', await evaluate(`${v}.ended || ${v}.paused`), await focused());
      await ok();
      await playing('next episode');
      is('OK plays the next one', !await evaluate(`!!document.querySelector('[data-focus-id="player-still-go"]')`), 'playing');
    }),

    run('no banner', choices({ 'home.hero': 'off' }), async ({ evaluate, until, key, is }) => {
      // The cards arrive one by one, and the remote starts among them.
      const here = `(document.activeElement && document.activeElement.getAttribute('data-focus-id')) || ''`;
      await until('the first rows', `document.querySelectorAll('.lm-card:not([aria-hidden])').length > 12`);
      await until('a card is selected', `/^[a-z_]+-/.test(${here}) && !/-ph-/.test(${here})`, 3000);
      const first = await evaluate(here);
      is('Home starts on a card', /^[a-z_]+-/.test(first) && !/-ph-/.test(first) && !/^nav|^top/.test(first), first);
      await key(39, 'ArrowRight');
      await sleep(500);
      const second = await evaluate(here);
      is('Right goes to the next card', second !== first && second.split('-')[0] === first.split('-')[0], `${first} -> ${second}`);
      await key(40, 'ArrowDown');
      await sleep(500);
      is('Down goes to the next row', (await evaluate(here)).split('-')[0] !== first.split('-')[0], await evaluate(here));
      is('no place is left waiting', await evaluate(`!document.querySelector('.lm-card[aria-hidden]')`), 'a placeholder stayed');
    }),
    run('banner', choices({ 'home.hero_interval': '6' }), async ({ evaluate, until, is, shot }) => {
      await until('the banner', `!!document.querySelector('.lm-hero-layer[data-state="active"] img') && !!document.querySelector('.lm-hero-layer[data-state="next"]')`);
      await evaluate(readFileSync(join(here, 'banner.js'), 'utf8'));
      // Loaded isn't the same as seen: a box without height once hid every
      // picture here while all the checks below passed.
      const boxes = JSON.parse(await evaluate(`JSON.stringify(['.lm-hero-layer[data-state="active"] img', '.lm-spotlight-shade'].map(function (s) {
        var r = document.querySelector(s).getBoundingClientRect();
        return { top: Math.round(r.top + window.pageYOffset), wide: Math.round(r.width), high: Math.round(r.height) };
      }))`));
      const screen = await evaluate(`document.documentElement.clientWidth`);
      is('the picture and its shade fill the banner, up to the top of the screen', boxes.every((b) => b.top <= 0 && b.wide >= screen && b.high > 300), JSON.stringify(boxes));
      // The clock and the name have only the shade behind them, and LG's
      // typeface hangs lower than most under a clamped title.
      const look = JSON.parse(await evaluate(`(function () {
        var bar = document.querySelector('.lm-clock').getBoundingClientRect(), shade = document.querySelector('.lm-spotlight-shade');
        var title = document.createElement('h1'); title.className = 'lm-spotlight-title lm-clamp-2'; title.textContent = 'gypsy';
        document.querySelector('.lm-spotlight-body').appendChild(title);
        var t = getComputedStyle(title), room = (parseFloat(t.lineHeight) - parseFloat(t.fontSize)) / 2 + parseFloat(t.paddingBottom);
        var out = { room: room / parseFloat(t.fontSize), stops: getComputedStyle(shade).backgroundImage.split('linear-gradient')[1].match(/0\\.\\d+\\)/g).map(parseFloat),
          under: parseFloat(getComputedStyle(document.documentElement).fontSize) * 3.5 + innerHeight * 0.05 > bar.bottom };
        title.remove(); return JSON.stringify(out);
      })()`));
      is('the shade is dark down to under the clock', look.under && look.stops[1] >= 0.6, JSON.stringify(look));
      is('a title has room for its lowest letters', look.room > 0.2, look.room.toFixed(2));
      const seen = await evaluate(`window.watchBanner(20000)`);
      const list = seen.changes;
      is('it changes on time', list.length >= 2 && list.slice(1).every((c) => Math.abs(c.after - 6100) < 500), list.map((c) => c.after).join(', '));
      is('only to a picture that is ready', list.every((c) => c.ready), JSON.stringify(list.map((c) => c.ready)));
      is('fades in from nothing', list.every((c) => c.startsAt < 0.3), list.map((c) => c.startsAt).join(', '));
      is('nothing shows through halfway', list.every((c) => c.leastSolid > 0.98 && c.leastBackdrop > 0.25), list.map((c) => `${c.leastSolid}/${c.leastBackdrop}`).join(', '));
      is('the button stays where it is', list.every((c) => c.buttonMoved === 0), list.map((c) => c.buttonMoved).join(', '));
      is('no more than three pictures at once', list.every((c) => c.mostLayers <= 3), list.map((c) => c.mostLayers).join(', '));
      is('texts fit', seen.overflow <= 2, `${seen.overflow} px over`);
      // A dot goes straight to its title, also through the fade.
      const active = `document.querySelector('.lm-hero-layer[data-state="active"]')`;
      const dots = `document.querySelectorAll('.lm-hero-dot')`;
      const last = await evaluate(`${dots}[${dots}.length - 1].getAttribute('aria-label')`);
      await evaluate(`${dots}[${dots}.length - 1].click()`);
      await until('the last title', `(document.querySelector('.lm-hero-pill') || {getAttribute: function () {}}).getAttribute('aria-label') === ${JSON.stringify(last)}`, 6000);
      is('a dot opens its title, picture first', await evaluate(`(function () { var i = ${active}.querySelector('img'); return !!i && i.complete && i.naturalWidth > 0; })()`), last);
      await sleep(450);
      await shot('banner-halfway');
      await sleep(900);
      await shot('banner');
    }),

    // The clock is put forward instead of waiting for minutes. Each picture
    // stays 14 seconds, so this sees two changes.
    run('screen saver', choices({ 'tv.screensaver': '2' }), async ({ evaluate, until, is, shot }) => {
      await until('Home', `!!document.querySelector('.lm-hero-layer[data-state="active"] img')`);
      await evaluate(readFileSync(join(here, 'saver.js'), 'utf8'));
      await evaluate(`(function () { var now = Date.now; Date.now = function () { return now() + 600000; }; })()`);
      await until('the screen saver', `(function () { var p = document.querySelector('.lm-saver-picture'); return !!p && p.complete && p.naturalWidth > 0; })()`, 9000);
      await sleep(2500);
      const seen = await evaluate('window.watchSaver(31000)');
      await shot('screen-saver');
      is('it goes through the titles, from side to side', seen.titles.length >= 3 && seen.sides.every((s, i) => i === 0 || s !== seen.sides[i - 1]), `${seen.titles.join(', ')} (${seen.sides.join(', ')})`);
      is('it never gets darker while the picture changes', seen.least > seen.most * 0.98, `${seen.least.toFixed(3)} of ${seen.most.toFixed(3)}`);
      is('only pictures that are ready are shown', seen.unready === 0, `${seen.unready} frames`);
      is('titles and the clock fade, they never blink', seen.cutOff === 0 && seen.jump < 0.3, `${seen.cutOff} cut off, largest step ${seen.jump.toFixed(2)}`);
      is('no more than three pictures at once', seen.mostPictures <= 3, seen.mostPictures);
    }),

    // Over a film: only while it's paused, and the button that ends it does
    // nothing to the film. The clock is put forward again.
    run('saver paused', choices({ 'tv.screensaver': '2', 'playback.controls_hide': '3' }), async ({ v, evaluate, until, playing, focused, ok, is, shot, key }) => {
      const later = () => evaluate(`window.__later += 600000`), on = `!!document.querySelector('.lm-saver')`;
      const film = () => evaluate(`(function () { var f = ${v}; return { at: f.currentTime, paused: f.paused }; })()`);
      await evaluate(`(function () { var now = Date.now; window.__later = 0; Date.now = function () { return now() + window.__later; }; window.__lumaraGo('/play/m-bbb/0'); })()`);
      await playing('film playing');
      await evaluate(`${v}.loop = true`);
      await later();
      await sleep(7000);
      is('it stays away while the film plays', !(await evaluate(on)) && !(await film()).paused, 'over a playing film');
      await ok();
      await until('the pause', `${v}.paused`, 3000);
      await until('the pause screen', `!!document.querySelector('.lm-pause-screen')`, 9000);
      is('the pause screen comes first', !(await evaluate(on)), 'straight to the screen saver');
      const before = await focused();
      await later();
      await until('the screen saver', `(function () { var p = document.querySelector('.lm-saver-picture[data-state="active"]'); return !!p && p.complete && p.naturalWidth > 0; })()`, 12000);
      await sleep(2500);
      await shot('screen-saver-paused');
      is('it covers the player, paused long enough', await evaluate(`(function () { var top = document.elementFromPoint(innerWidth / 2, innerHeight / 2); return !!top.closest('.lm-saver, .lm-saver-catch'); })()`), 'something on top of it');
      const there = await film();
      await ok();
      await sleep(400);
      const back = await film();
      is('OK only ends it: the film is still paused in its place', !(await evaluate(on)) && back.paused && back.at === there.at, JSON.stringify([there, back]));
      is('with the same button selected', await focused() === before, `${before}, then ${await focused()}`);
      await sleep(7000);
      is('and it waits the full time again', !(await evaluate(on)), 'back within seconds');
      await later();
      await until('the screen saver again', on, 9000);
      // Play from another device.
      await evaluate(`${v}.play()`);
      await until('the film', `!(${on}) && !${v}.paused`, 4000);
      await sleep(400);
      is('a film that goes on by itself ends it too', await focused() === before, await focused());
      await key(19);
      is('the buttons work as before', (await film()).paused, 'Pause did nothing');
      await sleep(6500);
      is('a new pause counts from zero', !(await evaluate(on)), 'straight back');
    }),

    // A TV's keyboard is open over a text field: the letters it types arrive
    // without a key press, and the button that ends the screen saver has to count.
    run('saver typing', choices({ 'tv.screensaver': '2' }), async ({ evaluate, until, click, focused, key, ok, is }) => {
      const on = `!!document.querySelector('.lm-saver')`;
      const text = () => evaluate(`document.querySelector('[data-focus-id="search-input"]').value`);
      await until('Home', `!!document.querySelector('.lm-hero-layer[data-state="active"] img')`);
      await evaluate(`(function () { var now = Date.now; window.__later = 0; Date.now = function () { return now() + window.__later; }; window.__lumaraGo('/search'); })()`);
      await click('search-input');
      await evaluate(`(function () { document.querySelector('[data-focus-id="search-input"]').focus(); window.__later += 600000; document.execCommand('insertText', false, 'su'); })()`);
      await sleep(6500);
      is('typing on the TV keyboard keeps it away', !(await evaluate(on)) && await text() === 'su', await text());
      for (const [name, press] of [['OK', ok], ['Down', () => key(40)], ['Back', () => key(461)]]) {
        await evaluate(`window.__later += 600000`);
        await until('the screen saver', on, 9000);
        await sleep(500);
        await press();
        await sleep(300);
        is(`${name} ends it, back in the field`, !(await evaluate(on)) && await focused() === 'search-input' && await text() === 'su', `${await focused()} "${await text()}"`);
        await sleep(6500);
        is(`and after ${name} it stays away`, !(await evaluate(on)), 'back within seconds');
      }
    }),

    // One lost request must not leave the screen black until someone comes.
    run('saver retry', choices({ 'tv.screensaver': '2' }), async ({ evaluate, until, is }) => {
      await until('Home', `!!document.querySelector('.lm-hero-layer[data-state="active"] img')`);
      await evaluate(`(function () {
        var ask = window.fetch, now = Date.now;
        window.__lost = 0;
        window.fetch = function (what) {
          var url = String(what && what.url || what);
          if (/sortBy=random/i.test(url) && /limit=24/i.test(url) && window.__lost++ === 0) return Promise.reject(new TypeError('Failed to fetch'));
          return ask.apply(this, arguments);
        };
        Date.now = function () { return now() + 600000; };
      })()`);
      await until('the screen saver', `!!document.querySelector('.lm-saver')`, 9000);
      await sleep(1500);
      is('without titles it shows the time', await evaluate(`window.__lost === 1 && !document.querySelector('.lm-saver-picture') && document.querySelector('.lm-saver-clock').innerText.length > 3`), 'black, with a clock');
      const came = await until('a picture after all', `(function () { var p = document.querySelector('.lm-saver-picture[data-state="active"]'); return !!p && p.complete && p.naturalWidth > 0; })()`, 20000).then(() => true, () => false);
      is('it asks again and shows them', came, `${await evaluate('window.__lost')} requests`);
    }),

    run('updates', choices({}), async ({ evaluate, until, click, text, shot, focused, ok, back, down, up, is, send }) => {
      const kept = `Object.keys(localStorage).filter(function (k) { return k.indexOf('lumara.version.seen.') === 0; })`;
      await until('this version is noted', `${kept}.length === 1`);
      is('a first sign-in hears of no update', !await evaluate(`/was updated/.test(document.body.innerText)`), 'nothing said');
      // The same person, back after an update.
      await evaluate(`localStorage.setItem(${kept}[0], '0.0.1')`);
      await sleep(1500); // Chrome writes storage to disk with a delay.
      await send('Page.reload');
      await sleep(1000);
      await click('signin-user-user-demo');
      await until('Home again', `document.querySelectorAll('.lm-card').length > 6`);
      await evaluate(`window.__lumaraGo('/notifications')`);
      await until('the update in the list', `!!document.querySelector('[data-focus-id^="notice-updated-"]')`);
      const update = (await text('[data-focus-id^="notice-updated-"]')).replace(/\s+/g, ' ');
      is('the list says Lumara was updated', /Lumara was updated to/.test(await text('.lm-notices')), (await text('.lm-notices')).replace(/\s+/g, ' ').slice(0, 120));
      await until('the update selected', `/^notice-/.test(document.activeElement.getAttribute('data-focus-id') || '')`);
      await shot('update-notice');
      await ok();
      await until('its patch notes', `!!document.querySelector('.lm-notes-text li')`);
      await sleep(500);
      is('the version is selected', /^notes-version-/.test(await focused()), await focused());
      const whole = `(function () { var r = document.querySelector('.lm-notes').getBoundingClientRect(), t = document.querySelector('.lm-notes-text').getBoundingClientRect(); return JSON.stringify({ page: Math.round(window.scrollY), top: Math.round(r.top), bottom: Math.round(r.bottom), text: Math.round(t.height), high: window.innerHeight, fits: window.scrollY === 0 && r.bottom <= window.innerHeight && t.height > 150 }); })()`;
      const heading = () => evaluate(`document.querySelector('.lm-notes h1').innerText`);
      const said = (update.match(/updated to (?:test build )?([\d.]+)/) || [])[1];
      is('the notes are of that update, by number', !!said && (await heading()).endsWith(said), `${update.slice(0, 60)} / ${await heading()}`);
      await shot('patch-notes');
      await down();
      await sleep(600);
      is('down goes to the notes, and nothing is cut off', await focused() === 'notes-text' && JSON.parse(await evaluate(whole)).fits, `${await focused()} ${await evaluate(whole)}`);
      await up();
      is('up goes back to the version', /^notes-version-/.test(await focused()), await focused());
      await back();
      await until('the notifications again', `!!document.querySelector('.lm-notices') && !document.querySelector('.lm-notes-text')`);
      await sleep(400);
      is('back returns to the notification', /^notice-updated-/.test(await focused()), await focused());
      // Reading on needs notes longer than the box: test build 56, or 1.0.0 in
      // a build with version numbers.
      const long = /^test/.test((update.match(/updated to (test )?/) || [])[1] || '') ? '56' : '1.0.0';
      await evaluate(`window.__lumaraGo('/whats-new/${long}')`);
      await until('long notes', `document.querySelectorAll('.lm-notes-text li').length > 8 && /^notes-version-/.test(document.activeElement.getAttribute('data-focus-id') || '')`);
      await down();
      await sleep(600);
      is('long notes fit the screen too', JSON.parse(await evaluate(whole)).fits, await evaluate(whole));
      await shot('long-notes');
      const at = `Math.round(document.querySelector('.lm-notes-text').scrollTop)`;
      await down();
      await down();
      await sleep(600);
      const read = await evaluate(at);
      is('down reads on', read > 200, `${read} px`);
      await up();
      await up();
      await sleep(600);
      is('up goes back to the start', await evaluate(at) === 0 && await focused() === 'notes-text', `${await evaluate(at)} px, ${await focused()}`);
      is('texts fit', await evaluate(`(function () { var e = document.querySelector('.lm-notes-text'); return e.scrollWidth <= e.clientWidth + 1; })()`), 'no sideways scrolling');
      await evaluate(`window.__lumaraGo('/')`);
      await until('Home', `document.querySelectorAll('.lm-card').length > 6`);
      // Another version has other notes, and an older notification opens them.
      await evaluate(`window.__lumaraGo('/whats-new/newest')`);
      await until('the notes again', `!!document.querySelector('.lm-notes-text li')`);
      const notes = () => evaluate(`document.querySelector('.lm-notes h1').innerText + ': ' + document.querySelector('.lm-notes-text').innerText`);
      const tabs = await evaluate(`[].map.call(document.querySelectorAll('.lm-notes-versions .lm-focusable'), function (e) { return e.getAttribute('data-focus-id'); })`);
      const all = [];
      for (const tab of tabs) {
        await evaluate(`(function () { document.querySelector('[data-focus-id="${tab}"]').click(); return 1; })()`);
        await sleep(250);
        all.push(await notes());
      }
      is('every version has notes of its own', new Set(all).size === all.length && tabs.length <= 8, `${tabs.length} versions: ${tabs.map((id) => id.slice(14)).join(' ')}`);
      if (/^Test build/.test(await heading())) {
        // Written by a build from before they had numbers.
        const list = `Object.keys(localStorage).filter(function (k) { return k.indexOf('lumara.notices.') === 0; })[0]`;
        const was = await evaluate(`(function () { var k = ${list}, l = JSON.parse(localStorage.getItem(k)), n = JSON.parse(JSON.stringify(l[0])); n.id = 'updated-0.0.0+30000'; n.text = 'Lumara was updated to a new test build'; n.at -= 60; l.push(n); localStorage.setItem(k, JSON.stringify(l)); return l.length; })()`);
        await sleep(1500);
        await send('Page.reload');
        await sleep(1000);
        await click('signin-user-user-demo');
        await until('Home once more', `document.querySelectorAll('.lm-card').length > 6`);
        await evaluate(`window.__lumaraGo('/notifications')`);
        await until('both updates', `document.querySelectorAll('[data-focus-id^="notice-updated-"]').length === 2`);
        const older = (await text('[data-focus-id="notice-updated-0.0.0+30000"]')).replace(/\s+/g, ' ');
        const number = (older.match(/test build (\d+)/) || [])[1];
        is('an older notification has its own number', !!number && number !== said, `${older} (${was} in the list)`);
        await shot('update-notices');
        // Selected first, as a remote does it, so Back has a place to return to.
        await evaluate(`document.querySelector('[data-focus-id="notice-updated-0.0.0+30000"]').focus()`);
        await sleep(300);
        await ok();
        await until('its notes', `!!document.querySelector('.lm-notes-text li')`);
        await sleep(400);
        is('and opens its own notes', (await heading()) === `Test build ${number}` && (await evaluate(`document.querySelector('.lm-notes-versions [data-current="true"]').innerText`)) === number, await heading());
        await shot('older-notes');
        // The Back button, with the remote.
        for (let i = 0; i < 5 && (await focused()) !== 'notes-back'; i++) await up();
        is('up from the notes reaches Back', (await focused()) === 'notes-back', await focused());
        await ok();
        await until('the notifications, from Back', `!!document.querySelector('.lm-notices') && !document.querySelector('.lm-notes')`);
        await sleep(400);
        is('Back returns to that notification', (await focused()) === 'notice-updated-0.0.0+30000', await focused());
      }
      await evaluate(`window.__lumaraGo('/')`);
      await until('Home', `document.querySelectorAll('.lm-card').length > 6`);
      is('it is said once', await evaluate(`localStorage.getItem(${kept}[0])`) !== '0.0.1', 'this version is noted again');
    }),

    run('highlight', choices({}), async ({ evaluate, until, shot, focused, down, up, right, is }) => {
      // The glow around a selected poster is a shadow. Whatever scrolls cuts it
      // off in a straight line, which made the rounded highlight look square.
      const cut = `(function () {
        var card = document.activeElement, frame = card.querySelector('.lm-card-frame');
        if (!frame) return 'no poster selected';
        var glow = Math.max.apply(null, getComputedStyle(frame).boxShadow.split(/,(?![^(]*\\))/).map(function (s) {
          var px = s.match(/-?[\\d.]+px/g) || []; return parseFloat(px[2] || 0) + parseFloat(px[3] || 0); }));
        if (!(glow > 8)) return 'no glow';
        var f = frame.getBoundingClientRect(), t = card.closest('.lm-row-track').getBoundingClientRect(), out = [];
        [['left', f.left - t.left], ['right', t.right - f.right], ['top', f.top - Math.max(t.top, 0)], ['bottom', Math.min(t.bottom, innerHeight) - f.bottom]]
          .forEach(function (side) { if (side[1] < glow - 1) out.push(side[0] + ' ' + Math.round(side[1]) + ' of ' + glow); });
        return out.join(', ');
      })()`;
      await until('something focused', `/^(?!BODY)/.test(document.activeElement.tagName) && !!document.activeElement.getAttribute('data-focus-id')`);
      const seen = [], bad = [];
      const look = async () => {
        await sleep(200);
        const id = await focused(), c = await evaluate(cut);
        seen.push(id);
        if (c) bad.push(`${id}: ${c}`);
      };
      for (let row = 0; row < 3; row++) {
        await down();
        if (!await evaluate(`!!document.activeElement.querySelector('.lm-card-frame')`)) continue;
        await look();
        for (let i = 0; i < 9; i++) { await right(); await look(); }
        if (!row) await shot('highlight-end');
      }
      await shot('highlight');
      await up(); await look();
      is('the glow around posters is never cut off', seen.length > 10 && !bad.length, bad.slice(0, 4).join('; ') || `${new Set(seen).size} posters`);
      is('the page does not scroll sideways', await evaluate(`document.documentElement.scrollWidth <= innerWidth && scrollX === 0`), 'no');
    }),

    run('slow pictures', choices({}), async ({ evaluate, until, back, is }) => {
      const library = await until('a library card', `(function () { var c = document.querySelector('[data-focus-id^="libraries-"]'); return c && c.getAttribute('data-focus-id'); })()`);
      // Open a page full of pictures, none of which arrive.
      holding.on = true;
      await evaluate(`document.querySelector('[data-focus-id="${library}"]').focus()`);
      await evaluate(`document.querySelector('[data-focus-id="${library}"]').click()`);
      await until('a full grid', `document.querySelectorAll('.lm-grid-cell').length > 6`);
      await sleep(1500);
      const waiting = holding.now.size;
      is('a few pictures download at a time', waiting > 1 && holding.most <= 5, `${waiting} waiting, ${holding.most} at most`);
      const from = Date.now();
      await back();
      await until('Home again', `document.querySelectorAll('.lm-row .lm-card').length > 6 && !document.querySelector('.lm-grid-cell, [data-focus-id*="-ph-"]')`, 15000);
      is('the next page loads while pictures hang', Date.now() - from < 4000, `${Date.now() - from} ms`);
      await until('focus back', `document.activeElement.getAttribute('data-focus-id') === ${JSON.stringify(library)}`, 8000);
      is('and focus is on the library that was open', true, library);
      holding.on = false;
      holding.now.forEach((res) => res.destroy());
    }, `http://127.0.0.1:${slow.address().port}`),

    // A TV fetches a film by itself, and calls a server that went away a file
    // it can't decode. The film itself comes from the stand-in, not the server.
    run('server lost', choices({ 'playback.subtitle_language': 'en', 'playback.subtitle_mode': 'always' }), async ({ v, evaluate, until, playing, text, shot, focused, asked, is }) => {
      await evaluate(`window.__lumaraGo('/play/m-bbb/0')`);
      await playing('film playing');
      await sleep(3000);
      const broken = (code) => evaluate(`(function () { var f = ${v}; Object.defineProperty(f, 'error', { value: { code: ${code} }, configurable: true });
        f.pause(); f.dispatchEvent(new Event('error')); var at = f.currentTime; delete f.error; return at; })()`);
      gone = true;
      const at = await broken(3);
      await until('the card', `!!document.querySelector('.lm-player-problem')`, 12000);
      const said = await text('.lm-player-problem');
      is('it says the server is gone, not that the file is bad', /reach|offline/i.test(said) && !/damaged|decode/i.test(said), said.replace(/\n+/g, ' / '));
      await until('focus on trying again', `document.activeElement.getAttribute('data-focus-id') === 'player-problem-retry'`, 2000);
      await shot('server-lost');
      const before = asked.length;
      gone = false;
      await until('the card to go by itself', `!document.querySelector('.lm-player-problem')`, 20000);
      await playing('the film again');
      const now = await evaluate(`${v}.currentTime`);
      is('it goes on where it was', now >= at - 1 && now < at + 6, `${at} -> ${now}`);
      is('with the same file', asked.length === before, `${asked.length - before} new question(s)`);
      // With the server there, the film is to blame: a stream is asked for.
      await broken(3);
      for (let i = 0; i < 40 && asked.length === before; i++) await sleep(100);
      is('a film that fails by itself is asked for as a stream', asked.length > before && !asked[asked.length - 1].EnableDirectPlay, `${asked.length - before} new question(s)`);
    }, `http://127.0.0.1:${vanishing.address().port}`),

    run('genres', choices({}), async ({ evaluate, until, shot, focused, is }) => {
      // Every tile's size, and any name that is cut off or leaves its tile.
      // (Letters reach a little past a tight line; a name cut off lacks a whole one.)
      const tiles = (tile, box, name) => evaluate(`(function () {
        var sizes = {}, bad = [], all = [].slice.call(document.querySelectorAll(${JSON.stringify(tile)}));
        all.forEach(function (t) {
          var b = t.querySelector(${JSON.stringify(box)}) || t, r = b.getBoundingClientRect(), n = t.querySelector(${JSON.stringify(name)}), m = n.getBoundingClientRect();
          sizes[b.offsetWidth + 'x' + b.offsetHeight] = 1; // As laid out: the selected tile is drawn a little larger.
          if (n.scrollWidth > n.clientWidth + 1 || n.scrollHeight - n.clientHeight > parseFloat(getComputedStyle(n).fontSize) / 2 || m.left < r.left || m.right > r.right || m.top < r.top || m.bottom > r.bottom) bad.push(n.innerText);
        });
        return { count: all.length, sizes: Object.keys(sizes), bad: bad };
      })()`);
      await until('Discover in the bar', `!!document.querySelector('[data-focus-id="nav-discover"]')`);
      await evaluate(`window.__lumaraGo('/discover')`);
      await until('its genres', `document.querySelectorAll('[data-focus-id^="genres-tv-"]').length > 6 && !!document.querySelector('[data-focus-id^="companies-studio-"]')`);
      // The first thing selected was a card that stood in for one still loading.
      await sleep(500);
      is('a tile is selected once the page has loaded', /^genres-/.test(await focused()), await focused());
      await evaluate(`document.querySelector('[data-focus-id^="genres-movie-"]').scrollIntoView({ block: 'start' })`);
      await sleep(600);
      await shot('discover-genres');
      for (const [what, tile] of [['genre', '[data-focus-id^="genres-"]'], ['network and studio', '[data-focus-id^="companies-"]']]) {
        const seen = await tiles(tile, '.lm-card-frame', '.lm-genre-name');
        const [width, height] = (seen.sizes[0] || '0x0').split('x').map(Number);
        is(`${what} tiles are all one size, as wide as a landscape card`, seen.sizes.length === 1 && width === 360 && Math.abs(height - width * 9 / 16) < 2, JSON.stringify(seen));
        is(`${what} names are whole and inside their tiles`, seen.count > 0 && !seen.bad.length, seen.bad.join(', ') || `${seen.count} names`);
      }
      await evaluate(`window.__lumaraGo('/search')`);
      await until('the genres in Search', `document.querySelectorAll('[data-focus-id^="search-genre-"]').length > 2`);
      await sleep(400);
      await shot('search-genres');
      const seen = await tiles('[data-focus-id^="search-genre-"]', '.none', '.lm-search-genre-name, .lm-genre-name');
      is("Search's tiles are all one size, with whole names", seen.sizes.length === 1 && !seen.bad.length, JSON.stringify(seen));
    }, `http://127.0.0.1:${seerr.address().port}`),

    run('request', choices({}), async ({ evaluate, until, shot, focused, ok, right, is }) => {
      // The button that was pressed goes away with the answer. With a remote,
      // something has to be selected then.
      await until('Discover in the bar', `!!document.querySelector('[data-focus-id="nav-discover"]')`);
      await evaluate(`window.__lumaraGo('/title/movie/900')`);
      await until('Request', `document.activeElement.getAttribute('data-focus-id') === 'title-primary'`);
      await ok();
      await until('the dialog', `document.activeElement.getAttribute('data-focus-id') === 'request-send'`);
      await ok();
      await until('the answer', `!document.querySelector('.lm-dialog') && !document.querySelector('[data-focus-id="title-primary"]')`);
      await sleep(500);
      await shot('requested');
      const when = await evaluate(`[].map.call(document.querySelectorAll('.lm-request-release'), function (e) { return e.innerText; }).join(' + ')`);
      is('both dates are on its page', /^In cinemas .*2098 \+ Digital release .*2099$/.test(when), when);
      is('after asking, a button beside it is selected', /^title-/.test(await focused()), await focused());
      await right();
      is('and the arrows go on from there', /^title-/.test(await focused()), await focused());
      // Withdrawing asks first, on Cancel, so a stray OK changes nothing.
      await evaluate(`document.querySelector('[data-focus-id="title-withdraw"]').focus()`);
      await ok();
      await until('the question', `document.activeElement.getAttribute('data-focus-id') === 'title-end-cancel'`);
      await shot('withdraw');
      await ok();
      await until('it closed', `!document.querySelector('.lm-dialog')`);
      await sleep(300);
      is('withdrawing asks first, and OK there keeps the request', !plugin.canceled && (await focused()) === 'title-withdraw', `${plugin.canceled || 0} withdrawn, on ${await focused()}`);
      await ok();
      await until('the question again', `document.activeElement.getAttribute('data-focus-id') === 'title-end-cancel'`);
      await evaluate(`document.querySelector('[data-focus-id="title-end-go"]').focus()`);
      await ok();
      await until('Request again', `!!document.querySelector('[data-focus-id="title-primary"]')`);
      await sleep(600);
      is('confirming withdraws it, with something selected', plugin.canceled === 1 && /^title-/.test(await focused()), await focused());
    }, `http://127.0.0.1:${seerr.address().port}`),

    run('requests', choices({}), async ({ evaluate, until, shot, is }) => {
      await until('Discover in the bar', `!!document.querySelector('[data-focus-id="nav-discover"]')`);
      await evaluate(`window.__lumaraGo('/requests/all')`);
      await until('the list', `document.querySelectorAll('.lm-req-row').length === 5`);
      await sleep(700);
      const rows = JSON.parse(await evaluate(`JSON.stringify([].map.call(document.querySelectorAll('.lm-req-row'), function (r) {
        var pill = r.querySelector('.lm-status-pill'), dates = [].slice.call(r.querySelectorAll('.lm-req-release')), text = r.querySelector('.lm-req-text');
        var box = function (e) { return e.getBoundingClientRect(); }, p = box(pill), x = box(text);
        return { pill: pill.innerText, dates: dates.map(function (d) { return d.innerText; }), label: r.querySelector('.lm-req-main').getAttribute('aria-label'),
          under: dates.every(function (d, i) { return box(d).top >= box(i ? dates[i - 1] : pill).bottom - 0.5 && Math.abs(box(d).right - p.right) < 1.5; }),
          clear: dates.concat(pill).every(function (d) { return x.right <= box(d).left + 0.5; }) }; }))`));
      await shot('requests');
      is('approved ones say Requested', rows.filter((r) => r.pill === 'Requested').length === 4 && !/on its way/i.test(await evaluate('document.body.innerText')), rows.map((r) => r.pill).join(', '));
      const dated = [[/^In cinemas .*2098/, /^Digital release .*2099/], [/^Next episode .*2099/], [/^In cinemas .*2099/], [/^In cinemas .*2019/, /^Digital release .*2020/], []];
      is('films with their cinema and digital dates, shows with the next episode', rows.every((r, i) => r.dates.length === dated[i].length && r.dates.every((d, k) => dated[i][k].test(d))),
        rows.map((r) => r.dates.join(' + ')).join(' | '));
      is('under the status, clear of the title', rows.every((r) => r.under && r.clear), JSON.stringify(rows.map((r) => [r.under, r.clear])));
      const edge = JSON.parse(await evaluate(`JSON.stringify([].map.call(document.querySelectorAll('.lm-req-row .lm-status-pill'), function (p) { return Math.round(p.getBoundingClientRect().right); }))`));
      is('one straight column', Math.max(...edge) - Math.min(...edge) <= 1, edge.join(', '));
      is('and said aloud', rows[0].dates.every((d) => rows[0].label.includes(d)), rows[0].label);
    }, `http://127.0.0.1:${seerr.address().port}`),

    // Scores from the plugin, in the list under About.
    run('scores', choices({}), async ({ evaluate, until, shot, is }) => {
      await until('Discover in the bar', `!!document.querySelector('[data-focus-id="nav-discover"]')`);
      await evaluate(`window.__lumaraGo('/item/m-bbb')`);
      await until('the scores', `document.querySelectorAll('.lm-ratings .lm-rating').length === 2`);
      await evaluate(`document.querySelector('.lm-ratings').scrollIntoView({ block: 'center' })`);
      await sleep(500);
      await shot('scores');
      const at = JSON.parse(await evaluate(`(function () { var l = document.querySelector('.lm-ratings').getBoundingClientRect(), b = [].map.call(document.querySelectorAll('.lm-ratings .lm-rating'), function (e) { return e.getBoundingClientRect(); });
        return JSON.stringify({ inside: b.every(function (r) { return r.width > 0 && r.left >= l.left - 1 && r.right <= l.right + 1 && r.top >= l.top - 1 && r.bottom <= l.bottom + 1; }), apart: b[1].left >= b[0].right || b[1].top >= b[0].bottom }); })()`));
      is('the scores stand side by side in their own list', at.inside && at.apart, JSON.stringify(at));
    }, `http://127.0.0.1:${seerr.address().port}`),

    // The age rating, once the controls have gone for the first time.
    run('rating', choices({ 'playback.controls_hide': '3', 'appearance.motion': 'standard' }), async ({ v, evaluate, until, playing, shot, key, is }) => {
      const now = async () => JSON.parse(await evaluate(`(function () { var e = document.querySelector('.lm-age-rating'); if (!e) return 'null';
        var b = e.getBoundingClientRect(), l = e.querySelector('.lm-age-rating-line').getBoundingClientRect(), t = e.querySelector('.lm-age-rating-text');
        return JSON.stringify({ text: t.innerText, label: e.getAttribute('aria-label'), left: b.left, top: b.top, line: l.height, full: b.height, color: getComputedStyle(e.querySelector('.lm-age-rating-line')).backgroundColor,
          slid: new DOMMatrix(getComputedStyle(t).transform).m41, hidden: document.querySelector('.lm-player').getAttribute('data-controls'), op: +getComputedStyle(document.querySelector('.lm-player-chrome')).opacity }); })()`));
      // Every frame from its first to its last.
      const film = async (open, step) => {
        await open();
        await playing(step);
        const early = await now();
        await evaluate(`window.__seen = []; (function look() { var e = document.querySelector('.lm-age-rating'); if (e) { var l = e.querySelector('.lm-age-rating-line').getBoundingClientRect();
          window.__seen.push([performance.now(), l.height / e.getBoundingClientRect().height, new DOMMatrix(getComputedStyle(e.querySelector('.lm-age-rating-text')).transform).m41,
            Math.max(0, e.querySelector('.lm-age-rating-text').getBoundingClientRect().right - e.querySelector('.lm-age-rating-clip').getBoundingClientRect().left)]); } window.__looking = requestAnimationFrame(look); })()`);
        await until(`the rating of ${step}`, `!!document.querySelector('.lm-age-rating')`);
        await sleep(1200);
        return { early, at: await now() };
      };
      const first = await film(() => evaluate(`window.__lumaraGo('/play/m-bbb/0')`), 'the film');
      await shot('rating');
      is('not before the controls have gone', !first.early && first.at.hidden === 'hidden' && first.at.op < 0.02, `${first.at.hidden}, controls at ${first.at.op}`);
      is('its rating, said in full', first.at.text === 'PG' && first.at.label === 'Rated PG', `${first.at.text}, ${first.at.label}`);
      await until('it leaves', `!document.querySelector('.lm-age-rating')`, 6000);
      const seen = JSON.parse(await evaluate('JSON.stringify(window.__seen)'));
      const length = seen[seen.length - 1][0] - seen[0][0], peak = seen.findIndex((s) => s[1] > 0.99 && Math.abs(s[2]) < 0.5);
      is('the line grows, the rating slides out, both go back', seen[0][1] < 0.6 && seen[0][2] < -20 && peak > 0 && seen[seen.length - 1][1] < 0.3 && seen[seen.length - 1][2] < -20 && length > 4500 && length < 5600,
        `${seen.length} frames in ${Math.round(length)} ms, line ${seen[0][1].toFixed(2)} to 1 to ${seen[seen.length - 1][1].toFixed(2)}`);
      // Short ratings ("PG", "15") used to stop halfway and then vanish.
      is('all of it comes from behind the line and goes back there', seen[0][3] < 1 && seen[seen.length - 1][3] < 1, `${seen[0][3].toFixed(1)} px showing at first, ${seen[seen.length - 1][3].toFixed(1)} at the end`);
      // The clip is short: back to its beginning for a second look.
      await evaluate(`${v}.currentTime = 0.5`);
      await key(40, 'ArrowDown');
      await sleep(5200);
      const later = JSON.parse(await evaluate(`JSON.stringify({ controls: document.querySelector('.lm-player').getAttribute('data-controls'), at: ${v}.currentTime, of: ${v}.duration, paused: ${v}.paused })`));
      is('once only', !await now() && later.controls === 'hidden', JSON.stringify(later));
      // One episode runs into the next, which has no rating itself, but its show does.
      await key(461);
      await until('out of the film', `!document.querySelector('.lm-player')`);
      await evaluate(`window.__lumaraGo('/play/e-cam-1/0')`);
      await playing('the first episode');
      await evaluate(`${v}.currentTime = ${v}.duration - 0.6`);
      const second = await film(() => until('the next episode', `(function () { var v = ${v}; return v && v.currentTime < 5 && v.readyState > 2 && !v.paused; })()`, 15000), 'the next episode');
      is("an episode's from its show", second.at.text === 'G', second.at.text);
      await key(40, 'ArrowDown');
      await sleep(500);
      is('it makes way for the controls', !await now(), 'gone at once');
    }),
    run('rating off', { version: 1, layers: { global: { 'playback.controls_hide': { type: 'choice', value: '3' }, 'playback.rating_at_start': { type: 'bool', value: false } } } }, async ({ evaluate, until, playing, is }) => {
      await evaluate(`window.__lumaraGo('/play/m-bbb/0')`);
      await playing('the film');
      await until('the controls gone', `document.querySelector('.lm-player').getAttribute('data-controls') === 'hidden'`, 9000);
      await sleep(1500);
      is('nothing shows', !await evaluate(`!!document.querySelector('.lm-age-rating')`), 'no rating');
    }),

    // What's playing, in words beside the title: what the screen shows, not
    // what the file has.
    run('formats', choices({}), formats(formatsTv, [
      ['dolby vision', { VideoRangeType: 'DOVIWithHDR10Plus' }, { Codec: 'eac3', Channels: 6, Profile: 'Dolby Digital Plus + Dolby Atmos' }, '4K, HDR10, Dolby Atmos'],
      ['hdr10plus', { VideoRangeType: 'HDR10Plus' }, {}, '4K, HDR10'],
      ['plain', { VideoRangeType: 'SDR', Width: 1920, Height: 1080, Codec: 'h264', BitDepth: 8, Profile: 'High' }, {}, ''],
    ]), mock, formatsTv),
    // A monitor may well have HDR10+, and a browser can't say it doesn't.
    run('formats desktop', choices({}), formats(formatsPc, [
      ['hdr10plus', { VideoRangeType: 'HDR10Plus', Codec: 'av1', Profile: 'Main' }, {}, '4K, HDR10+'],
      ['dolby vision', { VideoRangeType: 'DOVIWithHDR10', Codec: 'av1', Profile: 'Main' }, {}, '4K, HDR10'],
    ]), mock, formatsPc),
    run('formats off', { version: 1, layers: { global: { 'playback.format_badges': { type: 'bool', value: false } } } },
      formats(formatsOff, [['off', { VideoRangeType: 'HDR10Plus' }, {}, '']]), mock, formatsOff),

    // A film without a logo: its title goes to the corner as text.
    run('words', choices({ 'appearance.motion': 'standard' }), async ({ evaluate, until, shot, ok, is }) => {
      await evaluate(readFileSync(join(here, 'scene.js'), 'utf8'));
      await evaluate(`window.__lumaraGo('/item/m-bbb')`);
      await until('Play', `document.activeElement.getAttribute('data-focus-id') === 'details-primary'`);
      await sleep(900);
      await evaluate(`(function () { var play = HTMLMediaElement.prototype.play;
        HTMLMediaElement.prototype.play = function () { var v = this; return new Promise(function (done) { window.__roll = function () { done(play.call(v)); }; }); }; })()`);
      // The letters themselves, whatever room their lines leave.
      const ink = (which) => `(function () { var e = document.querySelector(${JSON.stringify(which)}); if (!e) return null; var r = document.createRange(); r.selectNodeContents(e); var b = r.getBoundingClientRect(); return JSON.stringify([b.left, b.top + b.height / 2, b.width]); })()`;
      const page = JSON.parse(await evaluate(ink('.lm-details-body h1')));
      const seen = evaluate(`window.watchScene(1300).then(JSON.stringify)`);
      await sleep(100);
      await ok();
      const frames = JSON.parse(await seen), at = frames.findIndex((f) => f.over || f.player), after = frames.slice(at);
      is('one title all the way', after.every((f) => f.names.length > 0 && f.names.every((n) => Math.abs(n.box[0] - f.names[0].box[0]) < 1.5)), `${after.filter((f) => !f.names.length).length} of ${after.length} frames without`);
      is('it leaves from the page', Math.abs(after[0].names[0].box[0] - page[0]) < 30, `${Math.round(page[0])} to ${after[0].names[0].box[0]}`);
      await shot('words');
      const drawn = JSON.parse(await evaluate(ink('.lm-lights .lm-lights-name'))), own = JSON.parse(await evaluate(ink('.lm-player-title h1')));
      is("and lands on the player's own", drawn.every((n, i) => Math.abs(n - own[i]) < 1), `${drawn.map(Math.round)} and ${own.map(Math.round)}`);
      await evaluate(`window.__roll()`);
      await until("the player's own", `getComputedStyle(document.querySelector('.lm-player-title h1')).visibility === 'visible'`);
      await shot('words-rolling');
    }, `http://127.0.0.1:${thinned.address().port}`),

    // A film that never starts because the line is too thin.
    run('thin', choices({}), async ({ evaluate, until, shot, focused, ok, right, is }) => {
      await until('Home', `document.querySelectorAll('.lm-card').length > 6`);
      await evaluate(`(function () { var play = HTMLMediaElement.prototype.play;
        HTMLMediaElement.prototype.play = function () { var v = this; return new Promise(function (done) { window.__roll = function () { done(play.call(v)); }; }); }; })()`);
      await evaluate(`window.__lumaraGo('/play/m-bbb/4')`);
      await sleep(6000);
      is('no message for an ordinary wait', !(await evaluate(`!!document.querySelector('.lm-player-problem')`)), 'after 6 s');
      const card = `!!document.querySelector('[data-focus-id="player-slow-wait"]')`, words = `document.querySelector('.lm-player-problem').innerText`;
      await until('the message', card, 14000);
      await sleep(400);
      await shot('thin');
      is('it says how slow', /8\sMbps/.test(await evaluate(words)) && /2\d\d\skbps/.test(await evaluate(words)), (await evaluate(words)).replace(/\n+/g, ' / '));
      is('its buttons in one row', await evaluate(`new Set([].map.call(document.querySelectorAll('.lm-player-problem .lm-button'), function (b) { return b.offsetTop; })).size`) === 1, 'three of them');
      is('with Lower quality selected', (await focused()) === 'player-slow-lower', await focused());
      await right();
      is('and Keep waiting beside it', (await focused()) === 'player-slow-wait', await focused());
      await evaluate(`document.querySelector('[data-focus-id="player-slow-lower"]').focus()`);
      const before = thin.asked.length, first = thin.asked[0];
      await ok();
      await until('a new stream', `!(${card})`);
      await sleep(900);
      const now = thin.asked[before] || {};
      is('it asks for the lower one', now.MaxStreamingBitrate === 420000 && now.EnableDirectPlay === false && now.AllowVideoStreamCopy === false && now.DeviceProfile.MaxStreamingBitrate === 420000,
        `${now.MaxStreamingBitrate}, was ${first.MaxStreamingBitrate || first.DeviceProfile.MaxStreamingBitrate}`);
      is('from the same place', now.StartTimeTicks === 40000000, `${now.StartTimeTicks}`);
      is('the original was asked for first', first.EnableDirectPlay && first.AllowVideoStreamCopy, `${first.EnableDirectPlay}`);
      // Still stuck, at the lowest there is.
      await until('the message again', card, 34000);
      await sleep(300);
      await shot('thin-lowest');
      is('nothing lower is offered', !(await evaluate(`!!document.querySelector('[data-focus-id="player-slow-lower"]')`)) && (await focused()) === 'player-slow-wait', await focused());
      await evaluate(`(window.__roll(), 1)`);
      await until('it goes away by itself once the film runs', `!(${card})`, 9000);
      is('and the film plays', await evaluate(`(function () { var v = document.querySelector('video'); return !v.paused && v.currentTime > 5; })()`), `${thin.tests} tests of the line`);
      await shot('thin-plays');
    }, `http://127.0.0.1:${thinned.address().port}`),

    run('at once', { version: 1, layers: { global: { 'home.play_at_once': { type: 'bool', value: true } } } }, async ({ evaluate, until, playing, focused, back, is }) => {
      // (Next up, which starts at the beginning: the places saved in Continue
      // watching are past the end of the short clip that plays here.)
      const card = `document.querySelector('[data-focus-id^="next_up-"]:not([data-focus-id*="-ph-"])')`;
      await until('Next up', `!!${card}`);
      const id = await evaluate(`(${card}.focus(), ${card}.getAttribute('data-focus-id'))`);
      await evaluate(`${card}.click()`);
      await playing('the film');
      is('picking the next episode plays it', true, id);
      for (let i = 0; i < 4 && await evaluate(`!!document.querySelector('.lm-player')`); i++) await back();
      await until('Home', `!!${card}`);
      await until('the same card', `document.activeElement.getAttribute('data-focus-id') === ${JSON.stringify(id)}`, 6000);
      is('and Back returns to it, not to its page', true, await focused());
    }),

    // A poster steps in as its page opens, and Play dims that page's picture
    // while the film opens. Also without either, for people who want no motion.
    ...['standard', 'lite', 'off'].map((motion) => run(`scenes ${motion}`, choices({ 'appearance.motion': motion }),
      async ({ send, evaluate, until, shot, focused, ok, back, down, up, right, is }) => {
        const still = motion === 'off';
        await evaluate(readFileSync(join(here, 'scene.js'), 'utf8'));
        const watch = async (ms, act) => { const seen = evaluate(`window.watchScene(${ms}).then(JSON.stringify)`); await sleep(120); await act(); return JSON.parse(await seen); };
        const near = (a, b, by) => a.every((n, i) => Math.abs(n - b[i]) <= by);
        const round = (b) => b && b.map(Math.round).join(' ');
        const steps = (list) => list.slice(1).map((b, i) => Math.max(...b.map((n, k) => Math.abs(n - list[i][k]))));

        await until('something focused', `!!document.activeElement.getAttribute('data-focus-id')`);
        // An upright poster, with the keys: rows of wide cards come first.
        for (let i = 0; i < 12 && !await evaluate(`/-m-/.test(document.activeElement.getAttribute('data-focus-id')) && !document.activeElement.classList.contains('lm-card-landscape')`); i++) await down();
        await right();
        await until('its poster', `(function () { var i = document.activeElement.querySelector('.lm-card-art img'); return i && i.complete && i.naturalWidth > 0; })()`);
        await sleep(500);
        const card = JSON.parse(await evaluate(`(function () { var r = document.activeElement.querySelector('.lm-card-frame').getBoundingClientRect(); return JSON.stringify([r.left, r.top, r.width, r.height]); })()`));
        const open = await watch(2600, ok), last = open[open.length - 1], page = open.find((f) => f.body);
        // What every way of opening has in common, with the frames it's on
        // screen: it starts on the card and ends on the page's own picture.
        const lands = (from, seen, card, upright) => {
          if (process.env.FRAMES) for (const f of seen) if (f.poster || f.wide || f.body) console.log(f.at, JSON.stringify([f.poster && [round(f.poster.box), f.poster.shown], f.wide && [round(f.wide.box), f.wide.shown, f.wide.angle], f.dim && f.dim.shown, f.body && f.body.shown, f.words.map((o) => o).join(','), f.art && [round(f.art.box), f.art.shown]]));
          const way = seen.filter((f) => f.wide), end = seen[seen.length - 1], mid = way.map((f) => ({ x: f.wide.box[0] + f.wide.box[2] / 2, y: f.wide.box[1] + f.wide.box[3] / 2, w: f.wide.box[2], at: f.at, angle: f.wide.angle }));
          const first = seen.find((f) => f.poster);
          is(`${from}: it starts where the card was`, first && near(first.poster.box, card, 14), `card ${round(card)}, first ${first && round(first.poster.box)}`);
          // Drawn there a few times before it moves: a TV that's still preparing
          // it would skip the first half of the way.
          const waits = seen.filter((f) => f.poster && near(f.poster.box, card, 14)).length;
          is(`${from}: it sets off once it's drawn`, waits >= (motion === 'lite' ? 3 : 1), `${waits} frames at its place`);
          is(`${from}: its pictures are there`, seen.every((f) => f.posterReady) && way.some((f) => f.wide.whole), `${way.filter((f) => f.wide.whole).length} of ${way.length} frames with the page's`);
          // A card that turns over is a line for a moment, and only then.
          const edge = (f) => (f.poster && f.poster.shown > 0.35 && f.turned > 84) || (f.wide && f.wide.shown > 0.35 && f.wide.angle < -84);
          const empty = seen.filter((f) => f.at >= first.at && !(f.poster && f.poster.shown > 0.35) && !(f.wide && f.wide.shown > 0.35) && !(f.art && f.art.shown > 0.35)), thin = seen.filter(edge);
          is(`${from}: it can always be seen`, empty.length === 0 && (!thin.length || (upright && thin[thin.length - 1].at - thin[0].at < 50)), `${empty.length} frames without, ${thin.length} from the edge`);
          const resting = way.filter((f) => f.art && f.wide.shown > 0.99).pop();
          is(`${from}: it lands on the page's own picture`, resting && near(resting.wide.box, end.art.box, 6), `${resting && round(resting.wide.box)} on ${round(end.art.box)}`);
          is(`${from}: nothing is left of it`, !end.wide && !end.poster && !end.dim, `gone ${Math.round((way[way.length - 1] || first).at - first.at)} ms after it started`);
          is(`${from}: the old screen is gone before the page comes`, !seen.some((f) => f.body && f.body.shown > 0.02 && f.dim && f.dim.shown < 0.98 && f.wide && f.wide.shown > 0.99), 'nothing shows through');
          const early = seen.filter((f) => f.wide && f.wide.shown > 0.99 && f.words.some((o) => o > 0.02));
          is(`${from}: the words wait for it`, early.length === 0 && end.words.every((o) => o === 1), `${early.length} frames early`);
          if (upright) {
            const front = seen.filter((f) => f.poster && f.poster.shown > 0.5), behind = way.filter((f) => f.wide.shown > 0.5), rises = (list) => list.every((n, i) => !i || n >= list[i - 1] - 1);
            const fronts = front.map((f) => f.turned), backs = behind.map((f) => f.wide.angle);
            is(`${from}: it turns over`, fronts[0] < 25 && fronts[fronts.length - 1] > 35 && backs[0] < -25 && backs[backs.length - 1] === 0 && rises(fronts) && rises(backs), `${fronts[0]} to ${fronts[fronts.length - 1]}, then ${backs[0]} to ${backs[backs.length - 1]} degrees`);
            is(`${from}: one side at a time`, !seen.some((f) => f.poster && f.wide && f.poster.shown > 0.02 && f.wide.shown > 0.02), `${front.length} and ${behind.length} frames`);
            const tall = [front[front.length - 1].poster.box[3], behind[0].wide.box[3]];
            is(`${from}: both sides are equally high`, Math.abs(tall[0] / tall[1] - 1) < 0.25, tall.map(Math.round).join(' and '));
            const flat = mid.find((m, i) => m.angle > -2 && way[i].wide.shown > 0.5);
            is(`${from}: in the middle of the screen`, Math.abs(flat.x - 960) < 70 && Math.abs(flat.y - 540) < 90 && flat.w > 700 && flat.w < 1250, `${Math.round(flat.x)} ${Math.round(flat.y)}, ${Math.round(flat.w)} px wide`);
          } else {
            is(`${from}: it goes straight there`, seen.every((f) => !f.turned && !(f.wide && f.wide.angle)) && mid.every((m, i) => !i || m.w >= mid[i - 1].w - 1), `${way.length} frames, ${Math.round(mid[0].w)} to ${Math.round(mid[mid.length - 1].w)} px`);
          }
        };
        if (still) {
          is('nothing moves', !open.some((f) => f.poster || f.wide), 'the page is just there');
          is('the page is there at once', page && page.body.shown === 1 && page.banner.shown === 1, page && `${page.body.shown} and ${page.banner.shown}`);
        } else lands('poster', open, card, true);
        // Without motion the line shows as soon as the page is asked for.
        if (!still) is('no loading line flashes', !open.some((f) => f.loading), `${open.filter((f) => f.loading).length} frames`);
        is('the page ends up whole', last.body.shown === 1 && last.banner.shown === 1 && !last.sideways, `${last.body.shown} and ${last.banner.shown}`);
        await shot(`scene-page-${motion}`);
        is('a 2020 TV takes every animation', !(await evaluate('window.partial || 0')), `${await evaluate('window.partial || 0')} refused`);

        // Play. The clip is held for a moment, as a TV takes to open a film.
        await until('Play', `document.activeElement.getAttribute('data-focus-id') === 'details-primary'`);
        const lights = async (from) => {
          const seen = await watch(1300, ok), at = seen.findIndex((f) => f.over || f.player);
          const before = seen[at - 1], first = seen[at], dark = seen.slice(at).filter((f) => f.picture);
          if (still) {
            is(`${from}: nothing moves`, new Set(dark.map((f) => round(f.picture.box))).size <= 1, `${new Set(dark.map((f) => round(f.picture.box))).size} places`);
            return;
          }
          is(`${from}: the picture carries on`, first.picture && first.picture.ready && first.picture.shown > 0.85 && near(first.picture.box, before.picture.box, 14),
            `${round(before.picture.box)} to ${first.picture && round(first.picture.box)}, at ${first.picture && first.picture.shown}`);
          is(`${from}: never black`, seen.slice(at).every((f) => f.picture && f.picture.ready && f.picture.shown > 0.3) , `${seen.slice(at).filter((f) => !f.picture || !f.picture.ready || f.picture.shown <= 0.3).length} of ${seen.length - at} frames`);
          is(`${from}: the name carries on`, first.name && near(first.name.box, before.name.box, 30), `${round(before.name.box)} to ${first.name && round(first.name.box)}`);
          is(`${from}: the player is there in the end`, seen[seen.length - 1].player && !(await evaluate(`!!document.querySelector('.lm-scene-over')`)), 'nothing left on top');
          const end = seen[seen.length - 1];
          is(`${from}: and ends in the top corner`, end.names.length === 1 && end.name.box[0] < 400 && end.name.box[1] < 120 && end.name.box[3] <= 100, round(end.name.box));
          const way = seen.slice(at).map((f) => f.name.box), leap = Math.max(...steps(way));
          // The page is 1.2 s long at most; a frame that took 100 ms may cover more.
          is(`${from}: straight there`, way.every((b, i) => !i || (b[1] <= way[i - 1][1] + 0.6 && b[2] <= way[i - 1][2] + 0.6)) && leap < 220, `${way.length} frames, largest step ${Math.round(leap)} px`);
          is(`${from}: never two names`, seen.slice(at).every((f) => f.names.length > 0 && f.names.every((n) => near(n.box, f.names[0].box, 1))), `${seen.slice(at).filter((f) => !f.names.length || !f.names.every((n) => near(n.box, f.names[0].box, 1))).map((f) => `${f.at}: ${f.names.map((n) => `${round(n.box)} at ${n.shown.toFixed(2)}${n.own ? ' own' : ''}`).join(' and ') || 'none'}${f.over ? ' over' : ''}`).slice(0, 4).join('; ')}`);
          is(`${from}: dimmed`, Math.abs(end.picture.shown - 0.38) < 0.01, `${end.picture.shown}`);
          const jump = Math.max(...steps(dark.map((f) => f.picture.box)));
          is(`${from}: the picture glides`, jump < 40, `largest step ${Math.round(jump)} px`);
        };
        await evaluate(`(function () { var play = HTMLMediaElement.prototype.play;
          HTMLMediaElement.prototype.play = function () { var v = this; return new Promise(function (done) { window.__roll = function () { done(play.call(v)); }; }); }; })()`);
        await lights('page');
        await shot(`scene-lights-${motion}`);
        // The film starts: the controls' own name takes over on the spot.
        const roll = await watch(1300, () => evaluate(`(window.__roll(), 1)`)), own = roll.filter((f) => f.names.some((n) => n.own));
        const at0 = roll[0].names[0].box, lone = roll.filter((f) => f.names.length !== 1 || f.names[0].shown < 0.99 || !near(f.names[0].box, at0, 1));
        is('the name stays put as the film starts', lone.length === 0 && own.length > 10 && roll[roll.length - 1].names[0].own, `${lone.length} of ${roll.length} frames off, ${round(at0)} to ${round(roll[roll.length - 1].names[0].box)}`);
        await shot(`scene-rolling-${motion}`);
        await back();
        await until('the page again', `!document.querySelector('.lm-player') && !!document.querySelector('[data-focus-id="details-primary"]')`);
        is('Back shows the page at once', await evaluate(`getComputedStyle(document.querySelector('.lm-details-body')).opacity`) === '1' && !(await evaluate(`!!document.querySelector('[data-step]')`)), 'words at full strength, no entrance');
        await back();
        // Home goes back to the card first; then up with the remote, which
        // brings the whole banner into view.
        await until('the card again', `!!document.querySelector('[data-focus-id="hero-play"]') && document.activeElement.classList.contains('lm-card')`);
        for (let i = 0; i < 6 && !/^hero-/.test(await focused()); i++) { await sleep(300); await up(); }
        await evaluate(`document.querySelector('[data-focus-id="hero-play"]').focus()`);
        await until('the banner', `(function () { var i = document.querySelector('.lm-hero-layer[data-state="active"] img'), l = document.querySelector('.lm-hero-text[data-state="active"] .lm-logo'); return i && i.complete && i.naturalWidth > 0 && l && l.complete && l.naturalWidth > 0; })()`);
        await sleep(900);
        await lights('banner');
        if (motion === 'standard') {
          // A server that takes its time: the picture waits for the page.
          await back();
          await until('Home again', `document.querySelectorAll('.lm-card').length > 6 && !document.querySelector('.lm-player')`);
          await sleep(500);
          await evaluate(`[].find.call(document.querySelectorAll('.lm-card[data-focus-id*="-m-"]'), function (c) { var i = c.querySelector('img'), r = c.getBoundingClientRect(); return i && i.complete && i.naturalWidth > 0 && r.left >= 0 && r.right <= innerWidth; }).focus()`);
          await sleep(300);
          const net = (latency) => send('Network.emulateNetworkConditions', { offline: false, latency, downloadThroughput: -1, uploadThroughput: -1 });
          await net(1100);
          const slow = await watch(3000, ok);
          await net(0);
          const from = slow.findIndex((f) => f.poster), bare = slow.slice(from).filter((f) => !(f.poster && f.poster.shown > 0.35) && !(f.wide && f.wide.shown > 0.35) && !(f.art && f.art.shown > 0.35));
          is('slow server: the picture waits for the page', from >= 0 && bare.length === 0 && slow[slow.length - 1].body && !slow[slow.length - 1].wide, `${bare.length} frames with neither, page after ${(slow.find((f) => f.body) || {}).at} ms`);
          is('slow server: no loading line flashes', !slow.some((f) => f.loading), `${slow.filter((f) => f.loading).length} frames`);
          // Back while it's still on its way: nothing opens.
          await back();
          await until('Home to change your mind on', `document.querySelectorAll('.lm-card').length > 6 && document.activeElement.classList.contains('lm-card')`);
          // An upright poster, with the keys: a wide card's page is there almost at once.
          await sleep(500);
          for (let i = 0; i < 12 && await evaluate(`document.activeElement.classList.contains('lm-card-landscape')`); i++) { await down(); await sleep(250); }
          await until('an upright poster', `(function () { var c = document.activeElement, i = c.querySelector('img'); return !c.classList.contains('lm-card-landscape') && i && i.complete && i.naturalWidth > 0; })()`);
          await sleep(900);
          const kept = await focused(), stay = await watch(1500, async () => { await ok(); await sleep(40); await send('Input.dispatchKeyEvent', { type: 'rawKeyDown', key: 'Escape', windowsVirtualKeyCode: 27 }); });
          is('Back on the way stays where you were', stay.some((f) => f.poster) && !stay.some((f) => f.body) && !stay[stay.length - 1].wide && (await focused()) === kept && await evaluate(`getComputedStyle(document.activeElement.querySelector('.lm-card-frame')).visibility`) === 'visible', `${kept}, still ${await focused()}, ${stay.filter((f) => f.poster || f.wide).length} frames on its way, page in ${stay.filter((f) => f.body).length}, ${await evaluate(`getComputedStyle(document.activeElement.querySelector('.lm-card-frame')).visibility`)}`);
        }
        if (!still) {
          // A wide card (Continue watching) has nothing to turn.
          if (await evaluate(`!!document.querySelector('.lm-player')`)) { await back(); await until('the player is gone', `!document.querySelector('.lm-player')`); }
          await evaluate(`window.__lumaraGo('/')`);
          const pick = `[].find.call(document.querySelectorAll('.lm-card-landscape[data-focus-id]:not([data-focus-id*="-ph-"]):not(.lm-card-library)'), function (c) { var i = c.querySelector('img'); return i && i.complete && i.naturalWidth > 0; })`;
          await until('a wide card', `!!${pick}`);
          await evaluate(`${pick}.focus()`);
          await sleep(900);
          const at = JSON.parse(await evaluate(`(function () { var r = document.activeElement.querySelector('.lm-card-frame').getBoundingClientRect(); return JSON.stringify([r.left, r.top, r.width, r.height]); })()`));
          lands('wide card', await watch(2600, ok), at, false);
        }
        if (!shots || still) return;
        // Slowed down, for a look at the way there.
        if (await evaluate(`!!document.querySelector('.lm-player')`)) await back();
        await evaluate(`window.__lumaraGo('/')`);
        await send('Animation.enable'); await send('Animation.setPlaybackRate', { playbackRate: 0.08 });
        await until('Home once more', `!!document.querySelector('[data-focus-id="hero-play"]')`);
        await evaluate(`document.querySelector('[data-focus-id="${await evaluate(`[].find.call(document.querySelectorAll('.lm-card[data-focus-id*="-m-"]'), function (c) { var i = c.querySelector('img'); return i && i.complete && i.naturalWidth > 0; }).getAttribute('data-focus-id')`)}"]').focus()`);
        await sleep(400);
        await ok();
        for (const n of [1, 2, 3, 4, 5, 6]) { await sleep(n === 1 ? 900 : 1500); await shot(`way-step-${motion}-${n}`); }
        await until('Play', `document.activeElement.getAttribute('data-focus-id') === 'details-primary'`, 15000);
        await sleep(5000); await ok();
        for (const n of [1, 2, 3]) { await sleep(n === 1 ? 300 : 1500); await shot(`way-lights-${motion}-${n}`); }
      })),
    run('back', choices({}), async ({ evaluate, until, shot, focused, ok, back, down, right, is }) => {
      // Down to a row of posters, three to the right, open it, and back.
      await until('something focused', `/^(?!BODY)/.test(document.activeElement.tagName) && !!document.activeElement.getAttribute('data-focus-id')`);
      for (let i = 0; i < 3; i++) await down();
      await right();
      const card = await focused();
      const scrolled = await evaluate(`document.activeElement.getBoundingClientRect().top`);
      await ok();
      await until('a title page', `!!document.querySelector('[data-focus-id="details-primary"]')`);
      await sleep(600);
      await back();
      await until('Home again', `document.querySelectorAll('.lm-card').length > 6`);
      await until('the same poster', `document.activeElement.getAttribute('data-focus-id') === ${JSON.stringify(card)}`, 6000);
      const top = await evaluate(`document.activeElement.getBoundingClientRect().top`);
      is('Back returns to the poster that was opened', true, card);
      is('and it can be seen', top >= 0 && top < 1000, `was at ${Math.round(scrolled)}, now at ${Math.round(top)}`);

      // A long list of choices opens as a menu.
      await evaluate(`window.__lumaraGo('/settings/playback')`);
      const row = `document.querySelector('[data-focus-id="setting-playback.audio_language"]')`;
      await until('the language setting', `!!${row}`);
      await evaluate(`${row}.focus()`);
      await ok();
      await until('its menu', `!!document.querySelector('[data-focus-id="setting-playback.audio_language-menu-ja"]')`);
      await until('focus inside', `/language-menu-any/.test(document.activeElement.getAttribute('data-focus-id'))`, 4000);
      await shot('language-menu');
      await down(); await ok();
      await sleep(400);
      is('a language is picked from a menu', /Arabic/.test(await evaluate(`${row}.innerText`)), (await evaluate(`${row}.innerText`)).split('\n').pop());
      for (const section of ['playback', 'subtitles', 'tv']) {
        await evaluate(`window.__lumaraGo('/settings/${section}')`);
        await sleep(700);
        const cut = await evaluate(`[].filter.call(document.querySelectorAll('.lm-app *'), function (e) {
          return e.childNodes.length && [].some.call(e.childNodes, function (n) { return n.nodeType === 3 && n.textContent.trim(); })
            && e.scrollWidth > e.clientWidth + 2 && getComputedStyle(e).display !== 'inline' && getComputedStyle(e).overflow !== 'visible'; }).map(function (e) { return e.className; }).join()`);
        is(`settings: ${section} shows whole texts`, cut === '', cut || 'none cut');
        await shot(`settings-${section}`);
      }
    }),
  ]);
} finally {
  server.kill();
  slow.close();
  vanishing.close();
  seerr.close();
}
process.exit(failed ? 1 : 0);
