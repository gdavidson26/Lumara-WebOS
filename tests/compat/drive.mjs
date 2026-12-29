// Uses the app the way a person does, for the tests that sign in to the mock
// server (player.mjs, lifecycle.mjs). Works on `openBrowser`'s browser.
import { sleep } from './devtools.mjs';

/** `result.step` always names the last thing tried, for the failure report. */
export function driver({ evaluate }, result) {
  // Waits until `expression` is truthy and returns it.
  const until = async (step, expression, ms = 20000) => {
    result.step = step;
    const end = Date.now() + ms;
    while (Date.now() < end) {
      const v = await evaluate(expression);
      if (v) return v;
      await sleep(100);
    }
    Object.assign(result, await evaluate('window.__seen'));
    result.screen = await evaluate(`document.body.innerText.slice(0, 300) + ' | ' + location.href`);
    throw new Error(`timed out: ${step}`);
  };
  const find = (focusId) => `document.querySelector('[data-focus-id="${focusId}"]')`;
  const click = async (focusId) => {
    await until(`find ${focusId}`, `!!${find(focusId)}`);
    await evaluate(`${find(focusId)}.click()`);
  };
  const type = async (focusId, text) => {
    await until(`find ${focusId}`, `!!${find(focusId)}`);
    await evaluate(`(function () {
      var e = ${find(focusId)};
      if (e.tagName !== 'INPUT') e = e.querySelector('input');
      e.focus();
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(e, ${JSON.stringify(text)});
      e.dispatchEvent(new Event('input', { bubbles: true }));
    })()`);
  };
  // From the first screen to Home, as the mock server's `demo`.
  const signIn = async (mock) => {
    await type('connect-address', mock);
    await click('connect-continue');
    // Choose the person. A TV then offers Quick Connect first.
    await click('signin-user-user-demo');
    await until('sign-in screen', `!!${find('signin-method')}`);
    if (await evaluate(`!${find('signin-password')}`)) await click('signin-method');
    await type('signin-password', 'demo');
    await click('signin-submit');
  };
  return { until, find, click, type, signIn };
}
