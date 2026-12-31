// The bar along the top, on a TV, a computer and a phone: icons that open up
// with their name, and the Library menu under it. Reads positions as it goes,
// because what goes wrong here is seen rather than thrown: a name that stays
// cut off, neighbors that slide out from under the pointer, a menu that hangs
// over the edge of the window.
//
// Start the mock server first, then run this:
//   cargo xtask mock-server --port 8096
//   node tests/compat/topbar.mjs <chrome-executable> [--mock URL] [--shots DIR]
//        [--only RUN]
//
// Exit code 0 = pass. Prints one line per check.
import { spawn } from 'node:child_process';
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
const only = option('--only', '');
const [chrome] = args;
if (!chrome) {
  console.error('usage: node topbar.mjs <chrome-executable> [--mock URL] [--shots DIR] [--only RUN]');
  process.exit(2);
}
const TV = 'Mozilla/5.0 (Web0S; Linux/SmartTV) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/68.0.3440.106 Safari/537.36 WebAppManager';
const PHONE = 'Mozilla/5.0 (Linux; Android 14; Pixel 8) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0.0.0 Mobile Safari/537.36';
// One of every kind the menu has an icon for, after the mock's own.
const MORE = [['Collections', 'boxsets'], ['Music', 'music'], ['Live TV', 'livetv'], ['Home videos and photos from every summer', 'homevideos'], ['Mixed', undefined]];

const port = await freePort();
const server = spawn(process.execPath, [join(here, 'serve.mjs'), join(here, '..', '..', 'target', 'lumara-tv', 'dist'), String(port)], { stdio: 'ignore' });
let failed = false;
const check = (name, ok, detail) => { if (!ok) failed = true; console.log(`${ok ? 'ok  ' : 'FAIL'} ${name}: ${detail}`); };

async function run(kind, { width, height, agent, touch = false, settings }, steps) {
  if (only && only !== kind) return;
  const result = { step: 'start' };
  const errors = [];
  const browser = await openBrowser(chrome, ['--mute-audio', `--window-size=${width},${height}`]);
  try {
    const { send, evaluate, on } = browser;
    const drive = driver(browser, result);
    on('Runtime.exceptionThrown', (p) => errors.push(p.exceptionDetails.text));
    on('Fetch.requestPaused', async ({ requestId, request, responseStatusCode }) => {
      if (request.method === 'OPTIONS' || responseStatusCode !== 200) return send('Fetch.continueRequest', { requestId });
      const got = (await send('Fetch.getResponseBody', { requestId })).result;
      const body = JSON.parse(got.base64Encoded ? Buffer.from(got.body, 'base64').toString() : got.body);
      MORE.forEach(([Name, CollectionType], i) => body.Items.push({ ...body.Items[0], Id: `lib-more-${i}`, Name, CollectionType, ImageTags: {} }));
      send('Fetch.fulfillRequest', { requestId, responseCode: 200, responseHeaders: [{ name: 'Content-Type', value: 'application/json' }, { name: 'Access-Control-Allow-Origin', value: '*' }],
        body: Buffer.from(JSON.stringify(body)).toString('base64') });
    });
    for (const domain of ['Page', 'Runtime']) await send(`${domain}.enable`);
    await send('Fetch.enable', { patterns: [{ urlPattern: '*/UserViews*', requestStage: 'Response' }] });
    await send('Emulation.setFocusEmulationEnabled', { enabled: true });
    await send('Emulation.setDeviceMetricsOverride', { width, height, deviceScaleFactor: 1, mobile: touch });
    if (touch) await send('Emulation.setTouchEmulationEnabled', { enabled: true, maxTouchPoints: 5 });
    if (agent) await send('Emulation.setUserAgentOverride', { userAgent: agent });
    if (settings) await send('Page.addScriptToEvaluateOnNewDocument', { source: `if (!localStorage.getItem('lumara.settings.v1')) localStorage.setItem('lumara.settings.v1', ${JSON.stringify(JSON.stringify(settings))});` });
    await send('Page.navigate', { url: `http://127.0.0.1:${port}/index.html` });
    await drive.signIn(mock);
    await drive.until('Home', `document.querySelectorAll('.lm-card').length > 6`);
    await drive.until('the libraries', `!!document.querySelector('[data-focus-id^="libraries-"]')`);
    const key = async (code, name) => {
      for (const type of ['rawKeyDown', 'keyUp']) await send('Input.dispatchKeyEvent', { type, key: name, windowsVirtualKeyCode: code });
      await sleep(300);
    };
    // Each place in the bar: where it is, and how much of its name shows.
    const places = () => evaluate(`[].map.call(document.querySelectorAll('.lm-nav-place'), function (e) {
      var r = e.getBoundingClientRect(), n = e.querySelector('.lm-nav-name'), w = n.getBoundingClientRect().width;
      return { id: e.getAttribute('data-focus-id'), x: r.left, w: r.width, h: r.height, name: Math.round(w), whole: w >= n.firstElementChild.scrollWidth - 1, says: e.getAttribute('aria-label') }; })`);
    const menu = () => evaluate(`(function () { var m = document.querySelector('.lm-dialog'); if (!m) return null; var r = m.getBoundingClientRect();
      return { left: r.left, right: r.right, top: r.top, bottom: r.bottom, role: m.getAttribute('role'), opacity: getComputedStyle(m).opacity, names: [].map.call(m.querySelectorAll('.lm-dialog-action-label'), function (e) { return e.innerText; }),
        icons: m.querySelectorAll('.lm-dialog-action-icon svg').length, wide: innerWidth, tall: innerHeight }; })()`);
    const focused = () => evaluate(`document.activeElement.getAttribute('data-focus-id') || document.activeElement.tagName`);
    await steps({ ...drive, send, evaluate, places, menu, focused, key,
      ok: () => key(13, 'Enter'), left: () => key(37, 'ArrowLeft'), up: () => key(38, 'ArrowUp'), right: () => key(39, 'ArrowRight'), down: () => key(40, 'ArrowDown'),
      back: () => (agent === TV ? key(461, 'GoBack') : key(27, 'Escape')),
      point: async (x, y, press) => {
        await send('Input.dispatchMouseEvent', { type: 'mouseMoved', x, y });
        if (press) for (const type of ['mousePressed', 'mouseReleased']) await send('Input.dispatchMouseEvent', { type, x, y, button: 'left', clickCount: 1 });
      },
      shot: async (name) => { if (shots) writeFileSync(join(shots, `${name}.png`), Buffer.from((await send('Page.captureScreenshot', { format: 'png' })).result.data, 'base64')); },
      is: (name, good, detail) => check(`${kind}: ${name}`, good, detail) });
    result.step = 'done';
  } catch (e) {
    errors.push(`${e.message} (${result.screen || result.step})`);
  }
  check(`${kind}: ran to the end`, result.step === 'done' && errors.length === 0, errors.join(' / ') || 'no script errors');
  await browser.close();
}

const inside = (m) => m && m.left >= 0 && m.right <= m.wide && m.top >= 0 && m.bottom <= m.tall && m.opacity === '1';
const open = (list) => list.filter((p) => p.name > 0).map((p) => p.id.slice(4)).join() || 'none';

try {
  await Promise.all([
    run('tv', { width: 1920, height: 1080, agent: TV }, async ({ evaluate, until, places, menu, focused, ok, up, down, left, right, back, shot, is }) => {
      for (let i = 0; i < 8 && !/^nav-/.test(await focused()); i++) await up();
      is('Up reaches the bar', /^nav-/.test(await focused()), await focused());
      for (let i = 0; i < 8 && (await focused()) !== 'nav-home'; i++) await left();
      // The places to the right start from where they were and slide over.
      await evaluate('document.activeElement.blur()');
      await sleep(400);
      await evaluate(`(function () {
        var places = document.querySelectorAll('.lm-nav-place'), last = places[places.length - 1], from = last.getBoundingClientRect().left, at = [];
        places[1].focus();
        requestAnimationFrame(function step() { at.push(Math.round(last.getBoundingClientRect().left)); if (at.length < 60) requestAnimationFrame(step); else window.lmGlide = { from: Math.round(from), at: at }; });
      })()`);
      // (The first sample is taken before the page is told to slide them.)
      const glide = await until('the glide', 'window.lmGlide');
      const stops = new Set(glide.at).size;
      is('its neighbors glide aside', Math.abs(glide.at[59] - glide.from) > 20 && stops >= 5 && Math.abs(glide.at[1] - glide.from) < 25, `from ${glide.from} to ${glide.at[59]}: ${glide.at.slice(1, 12).join(' ')}`);
      await left();
      const seen = [];
      for (;;) {
        await sleep(250);
        const at = await focused();
        const list = await places();
        const here = list.find((p) => p.id === at);
        if (!here || seen.includes(at)) break;
        seen.push(at);
        is(`${here.says} opens up, alone and whole`, open(list) === at.slice(4) && here.whole, `${here.name} px of name; open: ${open(list)}`);
        if (at === 'nav-search') await shot('tv-bar');
        await right();
      }
      is('every place was reached', seen.length === (await places()).length && seen.length >= 4, seen.join(' '));
      for (let i = 0; i < 9 && (await focused()) !== 'nav-library'; i++) await left();
      await ok();
      await until('the menu', `!!document.querySelector('.lm-dialog-under[data-placed="true"]')`);
      await sleep(400);
      const m = await menu();
      const button = (await places()).find((p) => p.id === 'nav-library');
      is('the menu lists every library with an icon', m.names.length === 8 && m.icons === 8 && m.role === 'menu', m.names.join(', '));
      is('it hangs under Library, inside the screen', inside(m) && Math.abs(m.left - button.x) < 3, `menu at ${Math.round(m.left)}, Library at ${Math.round(button.x)}, down to ${Math.round(m.bottom)}`);
      is('Library stays open above it', button.name > 0, `${button.name} px`);
      is('focus is on the first library', (await focused()) === 'library-menu-lib-movies', await focused());
      await shot('tv-menu');
      await up(); await left(); await right();
      is('the arrows stay in the menu', /^library-menu-/.test(await focused()), await focused());
      await back();
      await sleep(200);
      is('Back closes only the menu', !(await menu()) && (await focused()) === 'nav-library' && (await evaluate(`document.querySelectorAll('.lm-row .lm-card').length > 6`)), await focused());
      await ok();
      await sleep(300);
      await down();
      await ok();
      await until('the library', `document.querySelectorAll('.lm-grid-cell').length > 0`);
      await sleep(1200);
      is('choosing one opens it on its first title', /Shows/.test(await evaluate(`document.querySelector('main').innerText.slice(0, 60)`)) && !/^nav-|^BODY/.test(await focused()), await focused());
      for (let i = 0; i < 8 && !/^nav-/.test(await focused()); i++) await up();
      for (let i = 0; i < 8 && (await focused()) !== 'nav-library'; i++) await ((await focused()) === 'nav-account' ? left() : right());
      await ok();
      await sleep(400);
      is('the open library is marked and selected', (await focused()) === 'library-menu-lib-shows' && (await evaluate(`document.querySelectorAll('.lm-dialog-action-check').length`)) === 1, await focused());
      await shot('tv-library-menu');
      await up();
      await ok();
      await until('the other library', `/Movies/.test(document.querySelector('main').innerText.slice(0, 60))`);
      is('and another opens from there', true, 'Movies');
    }),

    run('desktop', { width: 1440, height: 900, settings: { version: 1, layers: { global: { 'appearance.theme': { type: 'choice', value: 'light' } } } } }, async ({ evaluate, places, menu, focused, point, back, shot, is, until }) => {
      let list = await places();
      is('only icons until pointed at', open(list) === 'none', open(list));
      await shot('desktop-bar');
      // Slowly across the whole bar, both ways: the place under the pointer must
      // be the open one, though its neighbors open and close beside it.
      const y = await evaluate(`(function () { var r = document.querySelector('.lm-nav').getBoundingClientRect(); return r.top + r.height / 2; })()`);
      const from = list[0].x + 4;
      const to = list[list.length - 1].x + list[list.length - 1].w + 60;
      let wrong = [];
      let changes = 0;
      let last = '';
      const sweep = async (a, b) => {
        for (let i = 0; i <= 60; i++) {
          const x = a + ((b - a) * i) / 60;
          await point(x, y);
          await sleep(35);
          const under = await evaluate(`(function () { var e = document.elementFromPoint(${x}, ${y}); e = e && e.closest('.lm-nav-place'); return e ? e.getAttribute('data-focus-id') : ''; })()`);
          const at = await focused();
          if (under && at !== under) wrong.push(`${Math.round(x)}: ${under}/${at}`);
          if (at !== last) { changes++; last = at; }
          if (i === 30 && a < b) await shot('desktop-sweep');
        }
      };
      await sweep(from, to);
      const bell = await evaluate(`(function () { var r = document.querySelector('[data-focus-id="nav-notices"]').getBoundingClientRect(); return { x: r.left + r.width / 2, y: r.top + r.height / 2 }; })()`);
      await point(bell.x, bell.y);
      await sleep(1200);
      await shot('desktop-bell');
      await sweep(to, from);
      is('the one under the pointer is the open one', wrong.length <= 3, wrong.join(' ') || 'always');
      is('and it does not flicker', changes <= list.length * 2 + 4, `${changes} changes for ${list.length} places, there and back`);
      const library = (await places()).find((p) => p.id === 'nav-library');
      await point(library.x + 12, y);
      await sleep(400);
      await point(library.x + 13, y, true);
      await sleep(500);
      is('a click opens the menu', inside(await menu()), JSON.stringify(await menu()));
      await shot('desktop-menu');
      await point(300, 800, true);
      await sleep(300);
      is('a click outside closes it', !(await menu()), 'closed');
      await point(300, 700);
      await sleep(400);
      is('and the bar is icons again', open(await places()) === 'none' || (await focused()) === 'nav-library', open(await places()));
      await back();
      await until('still on Home', `document.querySelectorAll('.lm-row .lm-card').length > 6`);
    }),

    run('narrow', { width: 640, height: 800 }, async ({ click, menu, places, evaluate, shot, is }) => {
      await click('nav-library');
      await sleep(500);
      const m = await menu();
      is('the menu stays inside a narrow window', inside(m), `${Math.round(m.left)} to ${Math.round(m.right)} of ${m.wide}`);
      is('the page does not scroll sideways', await evaluate(`document.documentElement.scrollWidth <= innerWidth`), `${(await places()).length} places`);
      await shot('narrow-menu');
    }),

    // The name at the right changes who's watching. Someone who signed in here
    // before is one press away, with no password and nobody signed out.
    run('people', { width: 1920, height: 1080, agent: TV }, async ({ evaluate, until, click, type, menu, focused, ok, up, right, down, back, send, shot, is }) => {
      const calls = (what) => evaluate(`performance.getEntriesByType('resource').filter(function (e) { return e.name.indexOf('${what}') > 0; }).length`);
      const name = () => evaluate(`(document.querySelector('.lm-account-name') || {}).innerText || ''`);
      const home = (who) => until(`${who}'s Home`, `(document.querySelector('.lm-account-name') || {}).innerText === '${who}' && document.querySelectorAll('.lm-row .lm-card').length > 6 && !document.querySelector('.lm-dialog')`);
      const toName = async () => {
        for (let i = 0; i < 12 && !/^nav-/.test(await focused()); i++) await up();
        for (let i = 0; i < 12 && (await focused()) !== 'nav-account'; i++) await right();
      };
      const openMenu = async () => {
        await toName();
        await ok();
        await until('the menu', `!!document.querySelector('.lm-dialog-under[data-placed="true"]')`);
        await sleep(500);
        return menu();
      };
      const rows = () => evaluate(`[].map.call(document.querySelectorAll('.lm-dialog-action'), function (e) { return e.querySelector('.lm-dialog-action-label').innerText + (e.querySelector('.lm-dialog-action-check') ? '*' : ''); }).join()`);

      let m = await openMenu();
      const chip = await evaluate(`document.querySelector('[data-focus-id="nav-account"]').getBoundingClientRect().right`);
      is('the menu hangs under the name, inside the screen', inside(m) && m.role === 'menu' && Math.abs(m.right - chip) < 3, `right edge ${Math.round(m.right)}, name ${Math.round(chip)}`);
      is('alone, it offers someone else', await rows() === 'demo*,Someone else,Manage accounts' && await focused() === 'profile-menu-others', `${await rows()} ${await focused()}`);
      await back();
      await sleep(300);
      is('Back closes only the menu', !(await menu()) && await focused() === 'nav-account' && await name() === 'demo', await focused());
      await ok();
      await sleep(500);
      await ok();
      await until("Who's watching?", `!!document.querySelector('[data-focus-id="signin-user-user-kids"]')`);
      await sleep(500);
      is('it starts on whoever is watching', await focused() === 'signin-user-user-demo', await focused());
      await shot('people-who');
      await click('signin-user-user-kids');
      await until('the sign-in screen', `!!document.querySelector('[data-focus-id="signin-method"]')`);
      if (await evaluate(`!document.querySelector('[data-focus-id="signin-password"]')`)) await click('signin-method');
      await type('signin-password', '');
      await click('signin-submit');
      await home('kids');
      const signIns = await calls('AuthenticateByName');

      m = await openMenu();
      is('both are there now, on the other one', await rows() === 'demo,kids*,Someone else,Manage accounts' && /user-demo$/.test(await focused()), `${await rows()} ${await focused()}`);
      await shot('people-menu');
      await ok();
      await home('demo');
      await sleep(900);
      is('one press switches', await calls('AuthenticateByName') === signIns && await calls('Sessions/Logout') === 0, `${await calls('AuthenticateByName')} sign-ins, ${await calls('Sessions/Logout')} sign-outs`);
      is('on their own Home, with something selected', /^hero-/.test(await focused()), await focused());

      await evaluate(`window.__lumaraGo('/library/lib-shows')`);
      await until('a library', `document.querySelectorAll('.lm-grid-cell').length > 0`);
      await sleep(900);
      await openMenu();
      await ok();
      await home('kids');
      is('from another screen it goes to Home too', await evaluate(`document.querySelectorAll('.lm-grid-cell').length`) === 0, await name());

      await send('Page.reload');
      await until("Who's watching? after a restart", `!!document.querySelector('[data-focus-id="signin-user-user-demo"]')`);
      await sleep(500);
      await click('signin-user-user-demo');
      await home('demo');
      is('and still after a restart, without a password', await calls('AuthenticateByName') === 0, `${await calls('AuthenticateByName')} sign-ins`);

      await openMenu();
      await down();
      await down();
      is('Manage accounts is last', await focused() === 'profile-menu-accounts', await focused());
      await ok();
      await until('Accounts', `!!document.querySelector('[data-focus-id="accounts-signout"]')`);
      await click('accounts-signout');
      await until('the question', `/Sign out demo/.test((document.querySelector('.lm-dialog') || {}).innerText || '')`);
      await sleep(500);
      await shot('people-signout');
      is('signing out asks first', await calls('Sessions/Logout') === 0 && await focused() === 'accounts-out-cancel', await focused());
      await ok();
      await sleep(300);
      is('and Cancel changes nothing', !(await menu()) && await name() === 'demo', await name());
      await click('accounts-signout');
      await click('accounts-out-go');
      await until("Who's watching? after signing out", `!!document.querySelector('[data-focus-id="signin-user-user-kids"]')`);
      await click('signin-user-user-kids');
      await home('kids');
      is('the other one is still signed in', await calls('AuthenticateByName') === 0 && await calls('Sessions/Logout') === 1, `${await calls('AuthenticateByName')} sign-ins, ${await calls('Sessions/Logout')} sign-out`);
      await openMenu();
      is('and the one who left is off the menu', await rows() === 'kids*,Someone else,Manage accounts', await rows());
    }),

    // A plain http page can't keep a sign-in over a reload unless asked to.
    run('people plain', { width: 1280, height: 720 }, async ({ evaluate, until, click, type, send, is }) => {
      await send('Page.addScriptToEvaluateOnNewDocument', { source: `Object.defineProperty(window, 'isSecureContext', { value: false });` });
      await send('Page.reload');
      await click('signin-user-user-kids');
      await type('signin-password', '');
      await click('signin-submit');
      await until("kids's Home", `(document.querySelector('.lm-account-name') || {}).innerText === 'kids' && document.querySelectorAll('.lm-row .lm-card').length > 6`);
      await click('nav-account');
      await click('profile-menu-mock0000000000000000000000000000-user-demo');
      await until('the sign-in screen', `!!document.querySelector('[data-focus-id="signin-password"]')`);
      is('a lost sign-in asks for that person', /demo/.test(await evaluate(`document.querySelector('.lm-entry h1').innerText`)) && !(await evaluate(`!!document.querySelector('.lm-dialog')`)), await evaluate(`document.querySelector('.lm-entry h1').innerText`));
      await type('signin-password', 'demo');
      await click('signin-submit');
      await until("demo's Home", `(document.querySelector('.lm-account-name') || {}).innerText === 'demo' && document.querySelectorAll('.lm-row .lm-card').length > 6`);
      await click('nav-account');
      await click('profile-menu-mock0000000000000000000000000000-user-kids');
      await until("kids's Home again", `(document.querySelector('.lm-account-name') || {}).innerText === 'kids' && document.querySelectorAll('.lm-row .lm-card').length > 6`);
      is('after that, both switch without a password', !(await evaluate(`!!document.querySelector('[data-focus-id="signin-password"]')`)), 'kids');
    }),

    ...[['people desktop', { width: 1280, height: 720, settings: { version: 1, layers: { global: { 'appearance.theme': { type: 'choice', value: 'light' } } } } }], ['people phone', { width: 375, height: 812, touch: true }]]
      .map(([kind, about]) => run(kind, about, async ({ click, menu, evaluate, shot, is }) => {
        await click('nav-account');
        await sleep(600);
        const m = await menu();
        is('the menu is inside the window', inside(m) && m.names.length === 3, `${Math.round(m.left)} to ${Math.round(m.right)} of ${m.wide}: ${m.names.join(', ')}`);
        is('the page does not scroll sideways', await evaluate(`document.documentElement.scrollWidth <= innerWidth`), 'no');
        await shot(kind.replace(' ', '-'));
      })),

    // Settings has its menu on the left, and the icon that opens it is at the
    // right: the way in must lead to the menu, and Left must lead back to it.
    run('settings', { width: 1920, height: 1080, agent: TV }, async ({ evaluate, until, click, focused, ok, up, down, left, right, back, shot, is }) => {
      const go = async (press, done, most = 40) => { for (let i = 0; i < most && !done(await focused()); i++) await press(); return focused(); };
      const saved = () => evaluate(`localStorage.getItem('lumara.settings.v1') || ''`);
      const seen = () => evaluate(`(function () { var r = document.activeElement.getBoundingClientRect(); return r.top >= 0 && r.bottom <= innerHeight; })()`);
      await go(up, (at) => /^nav-/.test(at));
      await go(right, (at) => at === 'nav-settings', 9);
      await go(left, (at) => at === 'nav-settings', 9);
      await ok();
      await until('Settings', `!!document.querySelector('.lm-settings')`);
      await sleep(600);
      is('opening it selects Appearance', (await focused()) === 'section-appearance', await focused());
      await shot('settings-open');
      const before = await saved();
      await right();
      is('Right goes to the settings', /^setting-/.test(await focused()), await focused());
      await go(up, (at) => at === 'setting-appearance.theme', 9);
      await left();
      is('Left on Theme goes back to the menu', (await focused()) === 'section-appearance' && (await saved()) === before, `${await focused()}, theme ${(await saved()) === before ? 'unchanged' : 'CHANGED'}`);
      await right();
      const reset = await go(down, (at) => at === 'reset-appearance');
      await left();
      is('and from the last row too, in view', reset === 'reset-appearance' && (await focused()) === 'section-appearance' && (await seen()) && (await saved()) === before, `${reset} to ${await focused()}`);
      await right();
      is('Right comes back to the row that was left', (await focused()) === reset, await focused());
      // Down past the last row stays there: the menu beside it is another place.
      await down(); await down();
      is('Down on the last row stays', (await focused()) === reset && (await seen()), await focused());
      await back();
      is('Back leads to the menu first', (await focused()) === 'section-appearance' && (await evaluate(`!!document.querySelector('.lm-settings')`)), await focused());
      const page = await evaluate(`(function () {
        var box = function (s) { var r = document.querySelector(s).getBoundingClientRect(); return { l: r.left, t: r.top, r: r.right, b: r.bottom }; };
        var menu = document.querySelector('.lm-settings-nav');
        return { page: document.documentElement.scrollHeight - innerHeight, menu: menu.scrollHeight - menu.clientHeight, a: box('.lm-settings-nav'), b: box('.lm-settings-panel'), c: box('.lm-settings-aside'), w: innerWidth, h: innerHeight, headings: document.querySelectorAll('.lm-settings-group h4').length }; })()`);
      is('menu, settings and explanation fit side by side', page.page <= 0 && page.menu <= 0 && page.a.r < page.b.l && page.b.r < page.c.l && page.c.r <= page.w && page.b.b <= page.h && page.headings >= 3, JSON.stringify(page));
      // From the bar, Down enters at the menu, whatever is under the icon.
      await go(up, (at) => /^nav-/.test(at), 9);
      await go(right, (at) => at === 'nav-settings', 9);
      await down();
      is('Down from the icon goes to the menu', (await focused()) === 'section-appearance', await focused());
      // The arrows only move. OK opens a choice's menu, and picks a slider up
      // for the arrows to move until OK (or Back) puts it down.
      // (Right returns to the row that was left, the last one.)
      await right();
      await go(up, (at) => at === 'setting-appearance.theme');
      const value = () => evaluate(`document.activeElement.querySelector('.lm-setting-value').innerText.trim()`);
      const theme = [await value()];
      await right(); theme.push(await value());
      is('Right does not change the theme', theme[0] === theme[1] && (await focused()) === 'setting-appearance.theme', theme.join(' > '));
      const says = () => evaluate(`document.querySelector('.lm-settings-aside').innerText`);
      is('the pane explains it and lists the themes', /Theme[^]*Dark[^]*Light/.test(await says()), (await says()).replace(/\n+/g, ' / '));
      await shot('settings-theme');
      await ok();
      await until('its menu', `!!document.querySelector('[data-focus-id="setting-appearance.theme-menu-light"]')`);
      await go(down, (at) => at === 'setting-appearance.theme-menu-light', 6);
      await ok();
      await sleep(400);
      is('OK opens a menu to pick one', (await value()) !== theme[0] && (await focused()) === 'setting-appearance.theme', `${theme[0]} > ${await value()}, ${await focused()}`);
      await shot('settings-light');
      await go(down, (at) => at === 'setting-appearance.glass_intensity');
      const slider = [await value()];
      await ok();
      const held = await evaluate(`document.activeElement.querySelector('.lm-slider-value').getAttribute('data-held')`);
      await left(); slider.push(await value());
      await shot('settings-slider');
      await right(); slider.push(await value());
      is('OK picks a slider up for both arrows', held === 'true' && slider[0] !== slider[1] && slider[0] === slider[2] && (await focused()) === 'setting-appearance.glass_intensity', slider.join(' > '));
      await back();
      is('Back puts it down first', (await focused()) === 'setting-appearance.glass_intensity' && !(await evaluate(`document.activeElement.querySelector('[data-held="true"]')`)), await focused());
      await left();
      is('and then Left leads to the menu again', (await focused()) === 'section-appearance' && (await value().catch(() => '')) !== slider[1], await focused());
      await right();
      // The rows of Home: Left must not hide one.
      await evaluate(`document.querySelector('[data-focus-id="section-home"]').focus()`);
      await ok();
      await until('the Home section', `!!document.querySelector('[data-focus-id^="list-"]')`);
      // In from the menu first: Down on the menu opens the next section.
      await right();
      const row = await go(down, (at) => /^list-/.test(at));
      const rows = await value();
      await left();
      is('Left on a Home row goes back, and hides nothing', (await focused()) === 'section-home' && rows === (await evaluate(`document.querySelector('[data-focus-id="${row}"] .lm-setting-value').innerText.trim()`)), `${row} (${rows}) to ${await focused()}`);
      await shot('settings-home');
      // Every section: Left from its last control finds the way back.
      const lost = [];
      for (const id of await evaluate(`[].map.call(document.querySelectorAll('.lm-section-link'), function (e) { return e.getAttribute('data-focus-id'); })`)) {
        await click(id);
        await sleep(400);
        const last = await evaluate(`(function () { var all = document.querySelectorAll('.lm-settings-panel .lm-focusable'), e = all[all.length - 1]; e.focus(); return e.getAttribute('data-focus-id'); })()`);
        await sleep(200);
        await go(left, (at) => /^section-/.test(at), 6);
        if ((await focused()) !== id) lost.push(`${id}: ${last} to ${await focused()}`);
      }
      // The page beside the menu follows the selection, and Right goes to its
      // first control: never into another section, never to Reset.
      const wrong = [];
      let rest = false;
      await evaluate(`document.querySelector('[data-focus-id="section-appearance"]').focus()`);
      await sleep(600);
      for (const id of (await evaluate(`[].map.call(document.querySelectorAll('.lm-section-link'), function (e) { return e.getAttribute('data-focus-id'); })`)).slice(1)) {
        await down();
        // Half of them opened by resting, half by going straight in.
        rest = !rest;
        if (rest) await until(`${id} open`, `document.querySelector('[data-focus-id="${id}"]').dataset.current === 'true'`, 4000);
        await right();
        await sleep(450);
        const [at, first, open] = JSON.parse(await evaluate(`JSON.stringify([document.activeElement.getAttribute('data-focus-id'), document.querySelector('.lm-settings-panel .lm-focusable').getAttribute('data-focus-id'), document.querySelector('.lm-section-link[data-current="true"]').getAttribute('data-focus-id')])`));
        if (at !== first || open !== id) wrong.push(`${id}: ${at} in ${open}, first ${first}`);
        await left();
        await sleep(150);
        if ((await focused()) !== id) wrong.push(`${id}: Left to ${await focused()}`);
      }
      await evaluate(`document.querySelector('.lm-settings-scroll').scrollTop = 9999`);
      await click('section-playback');
      await until('Playback open', `document.querySelector('[data-focus-id="section-playback"]').dataset.current === 'true'`, 4000);
      await evaluate(`document.querySelector('.lm-settings-scroll').scrollTop = 9999`);
      await click('section-subtitles');
      await until('Subtitles open', `document.querySelector('[data-focus-id="section-subtitles"]').dataset.current === 'true'`, 4000);
      await sleep(200);
      is('a section opens at its top', (await evaluate(`document.querySelector('.lm-settings-scroll').scrollTop`)) === 0, String(await evaluate(`document.querySelector('.lm-settings-scroll').scrollTop`)));
      is('Right goes into the selected section, to its first control', wrong.length === 0, wrong.join(' / ') || 'all of them');
      is('every section has a way back to the menu', lost.length === 0, lost.join(' / ') || 'all of them');
      await back();
      await until('Home again', `document.querySelectorAll('.lm-row .lm-card').length > 6`);
      await sleep(500);
      is('Back returns to the icon on Home', (await focused()) === 'nav-settings', await focused());
    }),

    run('settings-desktop', { width: 1440, height: 900 }, async ({ evaluate, until, click, focused, down, left, right, is }) => {
      await click('nav-settings');
      await until('Settings', `!!document.querySelector('.lm-settings')`);
      await evaluate(`document.querySelector('[data-focus-id="nav-settings"]').focus()`);
      await sleep(300);
      await down();
      is('Down from the icon goes to the menu', (await focused()) === 'section-appearance', await focused());
      await right();
      const row = await focused();
      await left();
      is('and Left comes back to it', /^setting-/.test(row) && (await focused()) === 'section-appearance', `${row} to ${await focused()}`);
    }),

    run('random', { width: 1920, height: 1080, agent: TV }, async ({ evaluate, until, click, places, focused, ok, back, up, left, right, shot, is }) => {
      const picked = () => evaluate(`(document.querySelector('.lm-pick-title') || { innerText: '' }).innerText`);
      const ids = (await places()).map((p) => p.id.slice(4));
      is('Random comes after Library', ids.indexOf('random') === ids.indexOf('library') + 1, ids.join(' '));
      // With the keys, as Back has to return to what was selected.
      const choose = async () => {
        for (let i = 0; i < 8 && !/^nav-/.test(await focused()); i++) await up();
        for (let i = 0; i < 8 && (await focused()) !== 'nav-home'; i++) await left();
        for (let i = 0; i < 8 && (await focused()) !== 'nav-random'; i++) await right();
        await ok();
      };
      await choose();
      await until('a suggestion', `!!document.querySelector('.lm-pick-title')`);
      await sleep(400);
      is('it suggests a title, ready to pick again', !!(await picked()) && (await focused()) === 'pick-again', `${await picked()}, ${await focused()}`);
      await shot('random');
      await evaluate(readFileSync(join(here, 'pick.js'), 'utf8'));
      const change = evaluate('window.watchPick(1600)');
      await sleep(100);
      await ok();
      const seen = await change;
      is('picking again keeps the dialog', !!(await picked()) && (await focused()) === 'pick-again', `${await picked()}, ${await focused()}`);
      is('it brings another title', seen.titles.length === 2, seen.titles.join(', '));
      is('nothing disappears or moves around it', seen.empty === 0 && seen.heights.length === 1 && seen.buttons.length === 1 && !/gone/.test(seen.buttons[0]), `heights ${seen.heights.join(' ')}, buttons ${seen.buttons.join(' | ')}`);
      is('the new poster slides in once it is there', seen.unready === 0 && seen.middle >= 4 && seen.gap <= 2, `${seen.middle} frames on the way, gap ${seen.gap.toFixed(1)} px, ${seen.unready} not ready`);
      // Pressing on doesn't queue up more of them.
      for (let i = 0; i < 4; i++) { await ok(); await sleep(60); }
      await sleep(1200);
      is('quick presses leave one title', (await evaluate(`document.querySelectorAll('.lm-pick-poster:not([data-state="next"]), .lm-pick-text').length`)) === 2 && !!(await picked()), await picked());
      await back();
      await sleep(400);
      is('Back closes it and returns to the button', !(await picked()) && (await focused()) === 'nav-random', await focused());
      await ok();
      await until('another suggestion', `!!document.querySelector('.lm-pick-title')`);
      const title = await picked();
      await click('pick-open');
      await until('its page', `!!document.querySelector('.lm-details')`);
      await sleep(700);
      is('Open shows its page, with something there selected', !/^nav-|^BODY|^pick-/.test(await focused()) && !(await picked()), `${title}: ${await focused()}`);
      await evaluate(`window.__lumaraGo('/')`);
      await until('Home', `document.querySelectorAll('.lm-card').length > 6`);
      await click('nav-random');
      await until('a third suggestion', `!!document.querySelector('[data-focus-id="pick-play"]')`);
      await click('pick-play');
      await until('the player', `!!document.querySelector('.lm-player')`, 8000);
      is('Play starts it', !(await picked()), 'playing');
      for (let i = 0; i < 6 && await evaluate(`!!document.querySelector('.lm-player')`); i++) { await back(); await sleep(500); }
      await evaluate(`window.__lumaraGo('/settings/navigation')`);
      await until('its setting', `!!document.querySelector('[data-focus-id="list-random"]')`);
      const bar = async () => (await places()).map((p) => p.id.slice(4)).join(' ');
      const all = await bar();
      const select = async (id) => { await evaluate(`document.querySelector('[data-focus-id="${id}"]').focus()`); await sleep(200); };
      await select('list-random');
      await sleep(300);
      await shot('random-setting');
      await right();
      is('Right alone changes nothing', (await bar()) === all && (await focused()) === 'list-random', await bar());
      await ok(); await up();
      is('OK picks it up to move it', ids.indexOf('random') - 1 === (await bar()).split(' ').indexOf('random') && (await focused()) === 'list-random', await bar());
      await shot('random-held');
      await right();
      is('and Right takes it out of the bar', !/random/.test(await bar()) && (await focused()) === 'list-random', await bar());
      await right();
      is('or puts it back', /random/.test(await bar()) && (await focused()) === 'list-random', await bar());
      await back();
      is('Back drops it', (await focused()) === 'list-random' && !(await evaluate(`!!document.querySelector('.lm-settings [data-held="true"]')`)), await focused());
      await select('list-settings');
      await ok(); await right(); await ok();
      is('Settings always stays', /settings/.test(await bar()), await bar());
    }),
    run('names', { width: 1280, height: 720, agent: TV, settings: { version: 1, layers: { global: { 'navigation.bar_names': { type: 'choice', value: 'always' } } } } }, async ({ places, shot, is }) => {
      const list = await places();
      is('Always keeps every name in view', list.every((p) => p.name > 0 && p.whole), open(list));
      await sleep(1500);
      await shot('names-always');
    }),

    run('phone', { width: 375, height: 812, agent: PHONE, touch: true }, async ({ click, places, menu, evaluate, until, shot, is }) => {
      const list = await places();
      is('the open place shows its name', open(list) === 'home', open(list));
      is('everything can be tapped', list.every((p) => p.h >= 43.5 && p.w >= 36), list.map((p) => `${Math.round(p.w)}x${Math.round(p.h)}`).join(' '));
      const end = await evaluate(`(function () { var n = document.querySelector('.lm-nav'), r = document.querySelector('.lm-topbar-end').getBoundingClientRect(); return { fits: n.scrollWidth <= n.clientWidth + 1, right: r.right, wide: innerWidth, page: document.documentElement.scrollWidth }; })()`);
      is('the bar fits', end.fits && end.right <= end.wide && end.page <= end.wide, JSON.stringify(end));
      await shot('phone-bar');
      await click('nav-library');
      await sleep(600);
      const m = await menu();
      is('Library opens a sheet from the bottom', inside(m) && m.left === 0 && Math.abs(m.bottom - m.tall) < 2, `${Math.round(m.top)} to ${Math.round(m.bottom)}`);
      await shot('phone-menu');
      await click('library-menu-lib-shows');
      await until('the library', `document.querySelectorAll('.lm-grid-cell').length > 0`);
      is('and the sheet is gone', !(await menu()), open(await places()));
      await shot('phone-library');
      // An admin with requests has eight places: the open one's name gives way.
      const many = await evaluate(`(function () {
        var nav = document.querySelector('.lm-nav'), extra = document.querySelector('[data-focus-id="nav-settings"]');
        for (var i = 0; i < 3; i++) nav.appendChild(extra.cloneNode(true));
        nav.setAttribute('data-many', 'most');
        return { fits: nav.scrollWidth <= nav.clientWidth + 1, needs: nav.scrollWidth, has: nav.clientWidth, narrowest: Math.round(Math.min.apply(null, [].map.call(nav.children, function (e) { return e.getBoundingClientRect().width; }))), right: document.querySelector('.lm-topbar-end').getBoundingClientRect().right, page: document.documentElement.scrollWidth }; })()`);
      is('eight places fit too', many.fits && many.page <= 375 && many.right <= 375, JSON.stringify(many));
      await shot('phone-many');
    }),
  ]);
} finally {
  server.kill();
}
process.exit(failed ? 1 : 0);
