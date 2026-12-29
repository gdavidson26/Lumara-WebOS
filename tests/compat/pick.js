// Runs in the page (topbar.mjs, "random"): watches the dialog frame by frame
// while another title is picked. The old one has to stay until the new poster
// is there, and nothing around it may move.
window.watchPick = function (ms) {
  var out = { titles: [], heights: [], buttons: [], empty: 0, unready: 0, gap: 0, moved: 0, middle: 0, longest: 0, first: null, last: null };
  function add(list, value) { if (list.indexOf(value) < 0) list.push(value); }
  return new Promise(function (done) {
    var start = performance.now(), before = start;
    (function frame(now) {
      var dialog = document.querySelector('.lm-dialog'), art = document.querySelector('.lm-pick-art');
      if (now) { out.longest = Math.max(out.longest, now - before); before = now; }
      add(out.heights, Math.round(dialog.getBoundingClientRect().height));
      add(out.buttons, ['play', 'open', 'again', 'close'].map(function (id) {
        var b = document.querySelector('[data-focus-id="pick-' + id + '"]');
        // Its place on the page: the squeeze of a pressed button doesn't count.
        return b ? b.offsetLeft + '+' + b.offsetWidth : 'gone';
      }).join(' '));
      if (!art) out.empty++;
      else {
        var box = art.getBoundingClientRect(), a = art.querySelector('[data-state="out"]'), b = art.querySelector('[data-state="in"]');
        if (b) {
          var img = b.querySelector('img'), x = b.getBoundingClientRect().left - box.left;
          if (img && (!img.complete || parseFloat(getComputedStyle(img).opacity) < 1)) out.unready++;
          if (x > 2 && x < box.width - 2) out.middle++;
          out.moved = Math.max(out.moved, x);
          // Side by side all the way: no strip of the dialog between them.
          if (a) out.gap = Math.max(out.gap, Math.abs(a.getBoundingClientRect().right - b.getBoundingClientRect().left));
          if (out.first === null) out.first = now - start;
          out.last = now - start;
        }
      }
      document.querySelectorAll('.lm-pick-text:not([data-state="out"]) .lm-pick-title').forEach(function (t) { add(out.titles, t.innerText); });
      if (performance.now() - start < ms) requestAnimationFrame(frame); else done(out);
    })();
  });
};
