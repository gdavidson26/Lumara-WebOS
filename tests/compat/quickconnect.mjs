// Quick Connect, from both sides. The server signs in whoever approves a code,
// and the phone that scans it is often signed in as someone else: the TV must
// not quietly become them, and the phone must let you say who it's for.
//
// Start the mock server first, then run this:
//   cargo xtask mock-server --port 8096
//   node tests/compat/quickconnect.mjs <chrome-executable> [--mock URL] [--shots DIR]
//        [--only RUN]
//
// The mock approves a code as `demo` after four seconds, unless someone else
// did before. Exit code 0 = pass. Prints one line per check.
import { createServer, request } from 'node:http';
import { readFileSync, writeFileSync } from 'node:fs';
import { dirname, join, normalize } from 'node:path';
import { fileURLToPath } from 'node:url';
import { openBrowser, sleep } from './devtools.mjs';
import { driver } from './drive.mjs';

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
  console.error('usage: node quickconnect.mjs <chrome-executable> [--mock URL] [--shots DIR] [--only RUN]');
  process.exit(2);
}
const TV = 'Mozilla/5.0 (Web0S; Linux/SmartTV) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/68.0.3440.106 Safari/537.36 WebAppManager';
const PHONE = 'Mozilla/5.0 (Linux; Android 14; Pixel 8) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0.0.0 Mobile Safari/537.36';

// The page and the server at one address, as the plugin hosts Lumara Web:
// Lumara's own files, and everything else goes to the mock. The tag that says
// so is only on the phone's page (`/hosted`).
const dist = join(dirname(fileURLToPath(import.meta.url)), '..', '..', 'target', 'lumara-tv', 'dist');
const types = { html: 'text/html; charset=utf-8', js: 'text/javascript', wasm: 'application/wasm', css: 'text/css', png: 'image/png' };
const site = createServer((req, res) => {
  const path = decodeURIComponent(req.url.split('?')[0]);
  const file = normalize(join(dist, path === '/hosted' ? 'index.html' : path));
  if (file.startsWith(dist) && req.method === 'GET') {
    try {
      let body = readFileSync(file);
      if (path === '/hosted') body = String(body).replace('<head>', '<head><meta name="lumara-server" content="">');
      res.writeHead(200, { 'content-type': types[file.split('.').pop()] || 'application/octet-stream', 'cache-control': 'no-store' });
      return res.end(body);
    } catch { /* not one of ours */ }
  }
  const onward = request(mock + req.url, { method: req.method, headers: req.headers }, (answer) => {
    res.writeHead(answer.statusCode, answer.headers);
    answer.pipe(res);
  });
  onward.on('error', () => res.writeHead(502).end());
  req.pipe(onward);
});
await new Promise((done) => site.listen(0, '127.0.0.1', done));
const home = `http://127.0.0.1:${site.address().port}`;

let failed = false;
const check = (name, ok, detail) => { if (!ok) failed = true; console.log(`${ok ? 'ok  ' : 'FAIL'} ${name}: ${detail}`); };
const server = async (path, body) => (await fetch(mock + path, { method: 'POST', headers: { 'content-type': 'application/json' }, body: body && JSON.stringify(body) })).json();

async function run(kind, { width, height, agent, touch = false, path }, steps) {
  if (only && only !== kind) return;
  const result = { step: 'start' };
  const errors = [];
  const browser = await openBrowser(chrome, [`--window-size=${width},${height}`]);
  try {
    const { send, evaluate, on } = browser;
    const drive = driver(browser, result);
    on('Runtime.exceptionThrown', (p) => errors.push(p.exceptionDetails.text));
    for (const domain of ['Page', 'Runtime']) await send(`${domain}.enable`);
    await send('Emulation.setFocusEmulationEnabled', { enabled: true });
    await send('Emulation.setDeviceMetricsOverride', { width, height, deviceScaleFactor: 1, mobile: touch });
    if (touch) await send('Emulation.setTouchEmulationEnabled', { enabled: true, maxTouchPoints: 5 });
    await send('Emulation.setUserAgentOverride', { userAgent: agent });
    const open = (to) => send('Page.navigate', { url: home + to });
    if (path) await open(path);
    const press = async (code, name) => {
      for (const type of ['rawKeyDown', 'keyUp']) await send('Input.dispatchKeyEvent', { type, key: name, windowsVirtualKeyCode: code });
      await sleep(300);
    };
    await steps({
      ...drive, evaluate, open, ok: () => press(13, 'Enter'), back: () => press(461, 'Unidentified'),
      is: (name, ok, detail) => check(`${kind}: ${name}`, ok, detail),
      focused: () => evaluate(`document.activeElement.getAttribute('data-focus-id') || ''`),
      text: (selector) => evaluate(`((document.querySelector('${selector}') || {}).innerText || '').trim()`),
      calls: (what) => evaluate(`performance.getEntriesByType('resource').filter(function (e) { return e.name.indexOf('${what}') > 0; }).length`),
      atHome: (who) => drive.until(`${who}'s Home`, `(document.querySelector('.lm-account-chip .lm-avatar') || {}).innerText === '${who[0].toUpperCase()}' && document.querySelectorAll('.lm-row .lm-card').length > 6`),
      shot: async (name) => {
        if (!shots) return;
        const picture = (await send('Page.captureScreenshot', { format: 'png' })).result;
        if (picture) writeFileSync(join(shots, `${name}.png`), Buffer.from(picture.data, 'base64'));
      },
    });
    check(`${kind}: ran to the end`, errors.length === 0, errors.join(' | ') || 'no script errors');
  } catch (e) {
    check(kind, false, `${e.message} ${JSON.stringify(result)} ${errors.join(' | ')}`);
  } finally {
    await browser.close();
  }
}

// From the first screen to the code for `kids`.
const codeForKids = async ({ type, click, until }) => {
  await type('connect-address', mock);
  await click('connect-continue');
  await click('signin-user-user-kids');
  await until('a code', `/\\d{3}.\\d{3}/.test((document.querySelector('.lm-qc-code') || {}).innerText || '')`);
};
const stopped = `!!document.querySelector('[data-focus-id="signin-as-other"]')`;
const digits = (evaluate) => evaluate(`document.querySelector('.lm-qc-code [aria-hidden]').innerText.replace(/\\D/g, '')`);

await Promise.all([
  run('tv', { width: 1920, height: 1080, agent: TV, path: '/index.html' }, async (p) => {
    const { until, click, back, evaluate, ok, focused, text, calls, atHome, is, shot } = p;
    await codeForKids(p);
    is('it says who should approve', / as kids[,.]/.test(await text('.lm-entry-pair')), await text('.lm-entry-pair p'));
    await until('demo approved it', stopped);
    await sleep(300);
    is('someone else approving signs nobody in', /demo approved the code/.test(await text('[role="alert"] h2')) && await calls('/UserViews') === 0, await text('[role="alert"]'));
    is('a new code is the first choice', await focused() === 'signin-new-code', await focused());
    await shot('qc-tv-other');
    const old = await calls('/QuickConnect/Initiate');
    await ok();
    await until('the new code', `!(${stopped}) && /\\d{3}.\\d{3}/.test((document.querySelector('.lm-qc-code') || {}).innerText || '')`);
    is('the server forgets that sign-in', await calls('/Sessions/Logout') === 1 && await calls('/QuickConnect/Initiate') === old + 1, `${await calls('/Sessions/Logout')} sign-outs`);
    await server(`/QuickConnect/Authorize?code=${await digits(evaluate)}&userId=user-kids`);
    await atHome('kids');
    is('approved by the right person, it goes in', true, 'kids');

    // Now demo is chosen, but kids, who is saved here, approves.
    await click('nav-account');
    await click('profile-menu-others');
    await click('signin-user-user-demo');
    await until('a code', `/\\d{3}.\\d{3}/.test((document.querySelector('.lm-qc-code') || {}).innerText || '')`);
    await server(`/QuickConnect/Authorize?code=${await digits(evaluate)}&userId=user-kids`);
    await until('kids approved it', stopped);
    // The server ended their earlier sign-in here when it made this one.
    await back();
    await back();
    await atHome('kids');
    await click('nav-search');
    await sleep(1500);
    is('the person behind it is still signed in', await evaluate(`!document.querySelector('.lm-locked')`) && await calls('/Sessions/Logout') === 1, await text('.lm-locked') || 'no question');
    await click('nav-account');
    await click('profile-menu-others');
    await click('signin-user-user-demo');
    await until('a code', `/\\d{3}.\\d{3}/.test((document.querySelector('.lm-qc-code') || {}).innerText || '')`);
    await server(`/QuickConnect/Authorize?code=${await digits(evaluate)}&userId=user-kids`);
    await until('kids approved it again', stopped);
    await click('signin-new-code');
    await until('demo approves', `(document.querySelector('.lm-account-name') || {}).innerText === 'demo'`);
    await atHome('demo');
    is('declining a saved person keeps their sign-in', await calls('/Sessions/Logout') === 1, `${await calls('/Sessions/Logout')} sign-outs`);
    await click('nav-account');
    await click('profile-menu-mock0000000000000000000000000000-user-kids');
    await atHome('kids');
    is('and they can still switch without a password', await calls('AuthenticateByName') === 0, 'kids');
  }),

  run('tv anyway', { width: 1920, height: 1080, agent: TV, path: '/index.html' }, async (p) => {
    const { until, click, back, calls, atHome, is } = p;
    await codeForKids(p);
    await until('demo approved it', stopped);
    await back();
    await until("Who's watching?", `!!document.querySelector('[data-focus-id="signin-user-user-kids"]')`);
    await sleep(400);
    is('leaving gives the sign-in back too', await calls('/Sessions/Logout') === 1, `${await calls('/Sessions/Logout')} sign-outs`);
    await click('signin-user-user-kids');
    await until('demo approved it again', stopped);
    await click('signin-as-other');
    await atHome('demo');
    is('or it can go on as them', true, 'demo');
  }),

  run('phone', { width: 375, height: 812, agent: PHONE, touch: true }, async (p) => {
    const { until, click, type, text, open, evaluate, atHome, is, shot } = p;
    const { Secret, Code } = await server('/QuickConnect/Initiate');
    const people = () => evaluate(`[].map.call(document.querySelectorAll('.lm-approve-as [role="radio"]'), function (e) { return e.querySelector('.lm-dialog-action-label').innerText + (e.getAttribute('aria-checked') === 'true' ? '*' : ''); }).join()`);
    const password = async (word) => {
      await until('a password', `!!document.querySelector('[data-focus-id="signin-password"]')`);
      await type('signin-password', word);
      await click('signin-submit');
    };
    const offers = (who) => until(`approve as ${who}`, `(document.querySelector('[data-focus-id="accounts-qc-approve"]') || {}).innerText === 'Approve as ${who}'`);
    await open(`/hosted#/quickconnect?code=${Code}`);
    await click('signin-user-user-demo');
    await password('demo');
    await offers('demo');
    is('it asks who the code is for', await people() === 'demo*' && /Who is it for/i.test(await text('.lm-approve-as')), await people());
    is('with the code filled in', await evaluate(`document.querySelector('[data-focus-id="accounts-qc-code"]').value`) === Code, Code);
    await click('accounts-qc-as-other');
    await click('signin-user-user-kids');
    await password('');
    await offers('kids');
    is('someone else signs in and comes back to it', await people() === 'demo,kids*' && await evaluate(`document.querySelector('[data-focus-id="accounts-qc-code"]').value`) === Code, await people());
    await sleep(400);
    await shot('qc-phone');
    is('nothing hangs over the edge', await evaluate('document.documentElement.scrollWidth <= innerWidth'), 'no');
    await click('accounts-qc-as-user-demo');
    await offers('demo');
    await click('accounts-qc-as-user-kids');
    await offers('kids');
    await click('accounts-qc-approve');
    await until('the answer', `/Approved/.test(document.querySelector('.lm-accounts').innerText)`);
    const signedIn = await server('/Users/AuthenticateWithQuickConnect', { Secret });
    is('the other device gets the person chosen', signedIn.User.Name === 'kids', signedIn.User.Name);
    await shot('qc-phone-done');
    await click('accounts-done');
    await atHome('kids');
  }),
]);
site.close();
process.exit(failed ? 1 : 0);
