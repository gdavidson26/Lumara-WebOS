// Runs in the page. Watches the Home banner through its changes, one entry per
// drawn frame, and says how smooth they were. Used by viewing.mjs in Chrome
// and by hand on a real TV: `await watchBanner(20000)`.
window.watchBanner = function (ms) {
  return new Promise(function (resolve) {
    function all(s) { return [].slice.call(document.querySelectorAll(s)); }
    function opacity(e) { return +getComputedStyle(e).opacity; }
    // How solid several layers are together: 1 = nothing shows through.
    function solid(list) { return 1 - list.reduce(function (left, e) { return left * (1 - opacity(e)); }, 1); }
    var button = document.querySelector('[data-focus-id="hero-details"]');
    var began = performance.now(), last = began, frames = [], changes = [], previous = null;
    var overflow = 0;
    requestAnimationFrame(function step(now) {
      var active = document.querySelector('.lm-hero-layer[data-state="active"]');
      var layers = all('.lm-hero-layer');
      var picture = active && active.querySelector('img');
      if (active && previous && active !== previous) {
        changes.push({ at: now, ready: !!picture && picture.complete && picture.naturalWidth > 0, startsAt: opacity(active) });
      }
      previous = active || previous;
      overflow = Math.max(overflow, all('.lm-hero-text').reduce(function (n, e) { return Math.max(n, e.scrollWidth - e.clientWidth); }, 0));
      frames.push({ at: now, gap: now - last, solid: solid(layers.filter(function (l) { return l.dataset.state !== 'next'; })),
        backdrop: all('.lm-backdrop-image').reduce(function (n, e) { return n + opacity(e); }, 0),
        button: button.getBoundingClientRect().top, layers: layers.length });
      last = now;
      if (now - began < ms) return requestAnimationFrame(step);
      var worst = function (list, f) { return list.length ? list.map(f).sort(function (a, b) { return a - b; }) : [0]; };
      resolve({ overflow: overflow, changes: changes.map(function (c, i) {
        var fade = frames.filter(function (f) { return f.at >= c.at && f.at < c.at + 950; });
        var gaps = worst(fade, function (f) { return f.gap; });
        return { after: i ? Math.round(c.at - changes[i - 1].at) : null, ready: c.ready, startsAt: +c.startsAt.toFixed(2),
          leastSolid: +worst(fade, function (f) { return f.solid; })[0].toFixed(2),
          leastBackdrop: +worst(fade, function (f) { return f.backdrop; })[0].toFixed(2),
          buttonMoved: Math.round(worst(fade, function (f) { return f.button; }).pop() - worst(fade, function (f) { return f.button; })[0]),
          mostLayers: worst(fade, function (f) { return f.layers; }).pop(), frames: fade.length, worstGap: Math.round(gaps[gaps.length - 1]),
          late: gaps.filter(function (g) { return g > 34; }).length };
      }) });
    });
  });
};
