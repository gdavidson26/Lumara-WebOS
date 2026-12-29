// Runs in the page (viewing.mjs, "screen saver"): watches the screen saver
// frame by frame. A picture that's fading lets through what's behind it, so
// what counts is how much of the black behind them all the pictures cover.
window.watchSaver = function (ms) {
  var texts = new Map();
  var out = { least: 1, most: 0, mostPictures: 0, unready: 0, cutOff: 0, jump: 0, titles: [], sides: [] };
  // How solid `el` is, with everything around it up to the screen saver.
  function solid(el) {
    var o = 1;
    for (; el && !el.classList.contains('lm-saver'); el = el.parentElement) o *= parseFloat(getComputedStyle(el).opacity);
    return o;
  }
  return new Promise(function (done) {
    var start = performance.now();
    (function frame() {
      var pictures = document.querySelectorAll('.lm-saver-picture'), open = 1, now = new Map();
      pictures.forEach(function (p) {
        var o = solid(p);
        if (o > 0.01 && !(p.complete && p.naturalWidth)) out.unready++;
        open *= 1 - o;
      });
      out.least = Math.min(out.least, 1 - open);
      out.most = Math.max(out.most, 1 - open);
      out.mostPictures = Math.max(out.mostPictures, pictures.length);
      document.querySelectorAll('.lm-saver-title').forEach(function (t) {
        var o = solid(t), before = texts.get(t);
        now.set(t, o);
        if (o > 0.9) {
          var name = t.querySelector('img') ? t.querySelector('img').alt : t.innerText.split('\n')[0];
          if (out.titles.indexOf(name) < 0) { out.titles.push(name); out.sides.push(t.getAttribute('data-side')); }
        }
        if (before !== undefined) out.jump = Math.max(out.jump, Math.abs(o - before));
      });
      // A title that was still there and is gone in the next frame blinks.
      texts.forEach(function (o, t) { if (!now.has(t) && o > 0.05) out.cutOff++; });
      texts = now;
      if (performance.now() - start < ms) requestAnimationFrame(frame);
      else done(out);
    })();
  });
};
