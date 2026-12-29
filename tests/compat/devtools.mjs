// Starts a Chrome or Chromium build and drives one page over the DevTools
// protocol, for the test scripts in this folder.
//
// It talks straight to the page (`/json/list`, one WebSocket per page), which
// every build since Chromium 60 supports. Modern Puppeteer needs newer
// protocol commands than the 2018 engines have. Needs Node 22 for WebSocket.
import { createServer } from 'node:net';
import { spawn } from 'node:child_process';
import { mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

export const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

/** A port nothing listens on. A made-up number can belong to another program. */
export const freePort = () => new Promise((resolve, reject) => {
  const probe = createServer().once('error', reject);
  probe.listen(0, '127.0.0.1', () => {
    const { port } = probe.address();
    probe.close(() => resolve(port));
  });
});

/**
 * Opens a headless browser with its own throwaway profile.
 * `flags` are extra command-line flags. The returned object has:
 * - `send(method, params)`: a DevTools command, resolves with the raw answer
 *   (`error` is set when the build doesn't know the command);
 * - `evaluate(expression)`: runs JavaScript in the page, returns its value;
 * - `on(method, handler)`: listens to a DevTools event;
 * - `close()`: ends the browser and deletes the profile.
 */
export async function openBrowser(chrome, flags = []) {
  const profile = mkdtempSync(join(tmpdir(), 'lumara-test-profile-'));
  const browser = spawn(chrome, [
    '--headless', '--disable-gpu', '--no-sandbox', '--no-first-run', '--mute-audio',
    '--window-size=1280,720', ...flags,
    `--user-data-dir=${profile}`, '--remote-debugging-port=0', 'about:blank',
  ], { stdio: ['ignore', 'ignore', 'pipe'] });
  // Kept for the error message: old builds say here why they didn't start.
  let said = '';
  // It picks a free port itself (several browsers can run at once) and says so.
  let port = 0;
  browser.stderr.on('data', (d) => {
    said = (said + d).slice(-600);
    port = port || Number((/DevTools listening on ws:\/\/[^\s/]*:(\d+)\//.exec(said) || [])[1] || 0);
  });
  browser.on('error', (e) => { said += e.message; });

  const close = async () => {
    browser.kill();
    await sleep(500);
    try {
      rmSync(profile, { recursive: true, force: true, maxRetries: 5, retryDelay: 300 });
    } catch { /* Windows can hold a file a little longer; it's in the temp folder */ }
  };

  try {
    let target;
    for (let i = 0; i < 100 && !target; i++) {
      try {
        if (!port) throw new Error('no port yet');
        const pages = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json();
        target = pages.find((p) => p.type === 'page');
      } catch { /* not listening yet */ }
      if (!target) await sleep(200);
    }
    if (!target) throw new Error(`the browser did not start: ${said.trim()}`);
    const ws = new WebSocket(target.webSocketDebuggerUrl);
    await new Promise((r, j) => { ws.onopen = r; ws.onerror = () => j(new Error('no DevTools connection')); });

    let id = 0;
    const waiting = new Map();
    const handlers = new Map();
    // A crashed browser would otherwise leave callers waiting forever.
    ws.onclose = () => {
      for (const answer of waiting.values()) answer({ error: { message: 'the browser closed' } });
      waiting.clear();
    };
    ws.onmessage = (ev) => {
      const m = JSON.parse(ev.data);
      if (m.id && waiting.has(m.id)) {
        waiting.get(m.id)(m);
        waiting.delete(m.id);
      } else if (handlers.has(m.method)) {
        handlers.get(m.method)(m.params);
      }
    };
    const send = (method, params = {}) => new Promise((r) => {
      if (ws.readyState !== WebSocket.OPEN) {
        r({ error: { message: 'the browser closed' } });
        return;
      }
      const i = ++id;
      waiting.set(i, r);
      ws.send(JSON.stringify({ id: i, method, params }));
    });
    const evaluate = async (expression) => {
      const r = await send('Runtime.evaluate', { expression, returnByValue: true, awaitPromise: true });
      return r.result && r.result.result ? r.result.result.value : undefined;
    };

    // A page opened over DevTools isn't focused, so focus events (which the
    // app's focus engine follows) never fire. Builds without this command
    // (before Chromium 77 or so) get the window focused instead.
    const focus = await send('Emulation.setFocusEmulationEnabled', { enabled: true });
    if (focus.error) await send('Page.bringToFront');
    return { send, evaluate, on: (method, handler) => handlers.set(method, handler), close };
  } catch (e) {
    await close();
    throw e;
  }
}
