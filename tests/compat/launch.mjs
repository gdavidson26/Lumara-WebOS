// A TV that opens Lumara with a title, at start-up and while it's running, and
// the other things only an installed LG app has: the setting to play on after
// coming back, no double speed, and the TV's facts in Settings > About.
//
// The TV is played by desktop Chrome with LG's user agent and a stand-in for
// LG's system object, like lifecycle.mjs.
//
// Start the mock server first, then run this:
//   cargo xtask mock-server --port 8096
//   node tests/compat/launch.mjs <chrome-executable> [--mock URL]
//
// Exit code 0 = pass. Prints one line per check.
import { spawn } from 'node:child_process';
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
  console.error('usage: node launch.mjs <chrome-executable> [--mock URL]');
  process.exit(2);
}
const TV = 'Mozilla/5.0 (Web0S; Linux/SmartTV) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/68.0.3440.106 Safari/537.36 WebAppManager';

// Runs before the page's own scripts. `launchParams` is a JSON text, as on LG.
const standIn = (params) => `
  window.__hidden = false;
  window.webOSSystem = { platformBack: function () {}, launchParams: ${JSON.stringify(params)},
    deviceInfo: '{"modelName":"65TEST0000","screenWidth":3840,"screenHeight":2160}' };
  Object.defineProperty(document, 'hidden', { get: function () { return window.__hidden; } });
  Object.defineProperty(document, 'visibilityState', { get: function () { return window.__hidden ? 'hidden' : 'visible'; } });
  window.__show = function (shown) { window.__hidden = !shown; document.dispatchEvent(new Event('visibilitychange')); };
  window.__relaunch = function (detail) { document.dispatchEvent(new CustomEvent('webOSRelaunch', { detail: detail })); };
  window.__key = function (type, key, repeat) {
    (document.activeElement || document.body).dispatchEvent(new KeyboardEvent(type, { key: key, code: key, repeat: !!repeat, bubbles: true, cancelable: true }));
  };`;

let failed = 0;
const check = (name, ok, detail = '') => {
  if (!ok) failed++;
  console.log(`${ok ? 'ok  ' : 'FAIL'} ${name}${detail === '' ? '' : `: ${detail}`}`);
};

const port = await freePort();
const server = spawn(process.execPath,
  [join(here, 'serve.mjs'), join(here, '..', '..', 'target', 'lumara-tv', 'dist'), String(port)], { stdio: 'ignore' });

/** Opens the app as an LG TV would, started with `params`, and runs `steps`. */
async function run(name, params, steps) {
  const result = { step: 'start' };
  const errors = [];
  const said = [];
  const browser = await openBrowser(chrome, ['--autoplay-policy=no-user-gesture-required']);
  try {
    const { send, evaluate, on } = browser;
    on('Runtime.exceptionThrown', (p) => errors.push(p.exceptionDetails.text));
    on('Network.requestWillBeSent', ({ request }) => {
      const report = /\/Sessions\/Playing(\/\w+)?$/.exec(new URL(request.url).pathname);
      if (report && request.method === 'POST') said.push({ what: (report[1] || '/Started').slice(1), ...JSON.parse(request.postData || '{}') });
    });
    for (const domain of ['Page', 'Runtime', 'Network']) await send(`${domain}.enable`);
    await send('Emulation.setUserAgentOverride', { userAgent: TV });
    await send('Page.addScriptToEvaluateOnNewDocument', { source: standIn(params) });
    await send('Page.navigate', { url: `http://127.0.0.1:${port}/index.html` });
    const drive = driver(browser, result);
    const title = () => evaluate(`(function () { var h = document.querySelector('.lm-details-name, .lm-logo-title, h1.lm-spotlight-title');
      var img = h && h.querySelector('img'); return document.querySelector('.lm-player') ? 'player' : h ? (img ? img.alt : h.innerText) : ''; })()`);
    const onPage = (text) => drive.until(`the page of ${text}`, `(function () {
      if (document.querySelector('.lm-player') || !${drive.find('details-primary')}) return false;
      return document.body.innerText.indexOf(${JSON.stringify(text)}) >= 0 || !!document.querySelector('img[alt=${JSON.stringify(text)}]'); })()`);
    const playing = (after = 1) => drive.until('film playing', `(function () { var v = document.querySelector('video.lm-player-video');
      return v && v.currentTime > ${after} && !v.paused; })()`, 30000);
    await steps({ ...drive, evaluate, said, title, onPage, playing });
  } catch (e) {
    check(`${name}: ${e.message}`, false, result.screen || result.step);
  } finally {
    await browser.close();
  }
  check(`${name}: no script errors`, errors.length === 0, errors.join(' | '));
}

const position = `document.querySelector('video.lm-player-video').currentTime`;

try {
  await Promise.all([
    run('started with a title', '{"itemId":"m-tos"}', async ({ signIn, onPage, evaluate, said, title, playing, until }) => {
      await signIn(mock);
      await onPage('Tears of Steel');
      check('opens that title once someone is signed in', true);
      // Things that must be ignored.
      for (const bad of ['{}', 'null', '"text"', '{itemId:"../x"}', '{itemId:"m-bbb",play:"yes"}', '{itemId:7}']) await evaluate(`window.__relaunch(${bad})`);
      await sleep(700);
      check('parameters that make no sense change nothing', /Tears of Steel/.test(await title()) || await evaluate(`document.body.innerText.indexOf('Tears of Steel') >= 0`), await title());

      await evaluate(`window.__relaunch({ itemId: 'm-bbb', play: true })`);
      await playing();
      const first = said.find((r) => r.what === 'Started');
      check('asked to play: starts that film', first?.ItemId === 'm-bbb', first?.ItemId);
      said.length = 0;
      await evaluate(`window.__relaunch({ itemId: 'm-bbb', play: true })`);
      await sleep(700);
      check("asking for the film that's playing changes nothing",
        await evaluate(`!!document.querySelector('.lm-player')`) && !said.some((r) => r.what !== 'Progress'), said.map((r) => r.what).join(', '));

      const was = await evaluate(position);
      await evaluate(`window.__relaunch({ itemId: 'm-sintel' })`);
      await onPage('Sintel');
      const stops = said.filter((r) => r.what === 'Stopped');
      check('another title during a film: the place is saved first, once',
        stops.length === 1 && stops[0].ItemId === 'm-bbb' && stops[0].PositionTicks / 1e7 >= was - 0.5,
        stops.map((r) => `${r.ItemId} ${(r.PositionTicks / 1e7).toFixed(1)} of ${was.toFixed(1)}`).join(', '));
      await evaluate(`window.__relaunch({ itemId: 's-cam', play: true })`);
      await until('the show', `!document.querySelector('.lm-player') && !!document.querySelector('.lm-app') && /Season|Episodes/.test(document.body.innerText)`);
      check('a show asked to play opens its page', true);
    }),
    run('started normally', '', async ({ signIn, click, until, find, evaluate, playing }) => {
      await signIn(mock);
      await until('Home', `!!document.querySelector('.lm-card') && document.querySelector('.lm-root').getAttribute('data-home') === 'true'`);
      check('no parameters: Home', true);
      await click('nav-settings');
      await click('section-about');
      await until('About', `!!document.querySelector('.lm-about')`);
      const about = await evaluate(`document.querySelector('.lm-about').innerText.replace(/\\s+/g, ' ')`);
      check('About names the TV', /This TV 65TEST0000 · webOS 5/.test(about), about);
      await click('section-tv');
      await until('the setting', `!!${find('setting-playback.continue_on_return')}`);
      const on = () => evaluate(`${find('setting-playback.continue_on_return')}.getAttribute('aria-checked')`);
      check('plays on after coming back: off unless chosen', await on() === 'false', await on());
      await click('setting-playback.continue_on_return');
      await until('it on', `${find('setting-playback.continue_on_return')}.getAttribute('aria-checked') === 'true'`);

      await evaluate(`window.__relaunch({ itemId: 'm-cosmos', play: true })`);
      await playing();
      const before = await evaluate(position);
      await evaluate('window.__show(false)');
      await sleep(600);
      await evaluate('window.__show(true)');
      await playing(before + 0.5);
      check('with it on, the film plays on by itself', true);

      // Controls away, then hold Right for a second.
      await until('controls hidden', `document.querySelector('.lm-player').getAttribute('data-controls') !== 'shown'`, 15000);
      // The sample is 12 seconds long: back to its start, so there's room to jump.
      await evaluate(`${position} = 0.2`);
      const from = 0.2;
      await evaluate(`window.__key('keydown', 'ArrowRight')`);
      const rates = [];
      for (let i = 0; i < 6; i++) {
        await sleep(100);
        rates.push(await evaluate(`document.querySelector('video.lm-player-video').playbackRate`));
      }
      await evaluate(`window.__key('keyup', 'ArrowRight')`);
      await sleep(300);
      check('Right never changes the speed on LG', rates.every((r) => r === 1), rates.join(' '));
      const to = await evaluate(position);
      check('Right jumps forward', to > from + 3, `${from.toFixed(1)} to ${to.toFixed(1)}`);
    }),
  ]);
} finally {
  server.kill();
}
process.exit(failed ? 1 : 0);
