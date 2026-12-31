// Runs in the page (viewing.mjs, "scenes"): writes down, frame by frame, where
// a title's poster, picture and name are drawn while its page opens or its
// film starts. Nothing may jump, and the screen may never be left empty.
(function () {
  function box(e) { var r = e.getBoundingClientRect(); return [r.left, r.top, r.width, r.height].map(function (n) { return Math.round(n * 10) / 10; }); }
  function shown(e) { for (var o = 1; e && e.nodeType === 1; e = e.parentNode) o *= parseFloat(getComputedStyle(e).opacity); return Math.round(o * 1000) / 1000; }
  // Where the whole picture is drawn, parts cut off by its box included.
  function drawn(img) {
    var css = getComputedStyle(img), b = box(img), w = img.naturalWidth, h = img.naturalHeight, at = css.objectPosition.split(' ').map(parseFloat);
    if (!w) return b;
    var k = css.objectFit === 'cover' ? Math.max(b[2] / w, b[3] / h) : css.objectFit === 'contain' ? Math.min(b[2] / w, b[3] / h) : 0;
    return k ? [b[0] + (b[2] - w * k) * at[0] / 100, b[1] + (b[3] - h * k) * at[1] / 100, w * k, h * k] : b;
  }
  function look(selector, whole) {
    var e = document.querySelector(selector);
    if (!e) return null;
    return { box: whole && e.tagName === 'IMG' ? drawn(e) : box(e), shown: shown(e), ready: e.tagName !== 'IMG' || (e.complete && e.naturalWidth > 0), text: e.textContent };
  }
  // How far it's turned over, in degrees: 90 is seen from the edge.
  function angle(e) {
    var m = getComputedStyle(e).transform.match(/matrix3d\((.+)\)/), n = m && m[1].split(',').map(parseFloat);
    return n ? Math.round(Math.atan2(-n[2], n[0]) * 180 / Math.PI) : 0;
  }
  function turning(selector) { var o = look(selector), e = document.querySelector(selector); if (o) { o.angle = angle(e); o.whole = [].some.call(e.querySelectorAll('img'), function (i) { return i.complete && i.naturalWidth > 0 && parseFloat(getComputedStyle(i).opacity) > 0.99; }); } return o; }
  // Every name of the film that can be seen, for "never two". What lies under
  // the layer on top can't be, until that starts to fade.
  function names() {
    var top = document.querySelector('.lm-scene-over'), covered = top && parseFloat(getComputedStyle(top).opacity) > 0.99, out = [];
    [].forEach.call(document.querySelectorAll('.lm-lights-name, .lm-player-logo, .lm-player-title h1'), function (e) {
      var o = shown(e);
      if (o < 0.02 || getComputedStyle(e).visibility === 'hidden' || (covered && !top.contains(e))) return;
      out.push({ box: e.tagName === 'IMG' ? drawn(e) : box(e), shown: o, own: !e.classList.contains('lm-lights-name') });
    });
    return out;
  }
  // Chromium 68 (LG 2020) refuses an animation whose ends name different
  // properties. Newer browsers fill them in, which would hide it here.
  var animate = Element.prototype.animate;
  Element.prototype.animate = function (frames) {
    var names = [].map.call(frames, function (f) { return Object.keys(f).filter(function (k) { return k !== 'easing' && k !== 'offset'; }).sort().join(); });
    if (names[0] !== names[names.length - 1]) { window.partial = (window.partial || 0) + 1; throw new DOMException('Partial keyframes are not supported.'); }
    return animate.apply(this, arguments);
  };
  window.watchScene = function (ms) {
    var out = [], start = performance.now();
    return new Promise(function (done) {
      (function frame() {
        var line = document.querySelector('.lm-details .lm-loading, .lm-step-wait .lm-loading, main > .lm-loading');
        var over = document.querySelector('.lm-scene-over');
        if (over && getComputedStyle(over).opacity < 1 && document.querySelector('.lm-lights')) over = null;
        out.push({
          at: Math.round(performance.now() - start),
          poster: look('.lm-step-poster'), posterReady: !document.querySelector('.lm-step-poster') || document.querySelector('.lm-step-poster img').complete,
          wide: turning('.lm-step-wide'), turned: document.querySelector('.lm-step-poster') ? angle(document.querySelector('.lm-step-poster')) : 0, dim: look('.lm-step-dim'),
          words: [].map.call(document.querySelectorAll('.lm-details-body > *'), shown), art: look('.lm-details-banner img', true),
          banner: look('.lm-details-banner'), body: look('.lm-details-body'),
          // On top while it moves; the player's own once that fades away.
          over: !!over, picture: (over && look('.lm-scene-over .lm-opening-back', true)) || look('.lm-lights .lm-opening-back', true) || look('.lm-details-banner img', true) || look('.lm-hero-layer[data-state="active"] img', true),
          name: (over && look('.lm-scene-over .lm-lights-name', true)) || look('.lm-lights .lm-lights-name', true) || look('.lm-details-body .lm-logo, .lm-details-body h1.lm-spotlight-title', true) || look('.lm-hero-text[data-state="active"] .lm-logo', true),
          names: names(), player: !!document.querySelector('.lm-player'), loading: !!line && shown(line) > 0.05,
          sideways: document.documentElement.scrollWidth > window.innerWidth,
        });
        if (performance.now() - start < ms) requestAnimationFrame(frame); else done(out);
      })();
    });
  };
})();
