// Test-only script, added to a COPY of the TV bundle by perf.mjs (never part
// of a release). It measures what a 2020 TV owner would feel and writes the
// numbers onto <body data-perf="..."> for perf.mjs to read:
//   - start: ms from navigation to the first focused control (the app is
//     usable), and to the first card on screen;
//   - frames while the D-pad moves focus along rows: frame times, the share
//     over 20 ms (below 50 fps), the worst frame, long tasks (> 50 ms);
//   - heap: JS heap after start and after a long stretch of key presses.
// Written in ES5 so it runs on Chromium 68 unmodified.
(function () {
  // performance.now() counts from the start of navigation.
  var nav0 = 0;
  var out = { errors: [], longtasks: [] };
  window.addEventListener('error', function (e) { out.errors.push(String(e.message || e)); });

  // Long tasks (Chromium 58+): anything that blocks the main thread > 50 ms.
  try {
    new PerformanceObserver(function (list) {
      var entries = list.getEntries();
      for (var i = 0; i < entries.length; i++) {
        out.longtasks.push({ at: Math.round(entries[i].startTime), ms: Math.round(entries[i].duration) });
      }
    }).observe({ entryTypes: ['longtask'] });
  } catch (e) { out.longtasks = null; }

  function focusedId() {
    var a = document.activeElement;
    return a && a.getAttribute ? a.getAttribute('data-focus-id') : null;
  }
  function press(key) {
    var target = document.activeElement || document.body;
    target.dispatchEvent(new KeyboardEvent('keydown', { key: key, bubbles: true, cancelable: true }));
  }
  function heap() {
    return performance.memory ? Math.round(performance.memory.usedJSHeapSize / 1024) : null;
  }
  function write() {
    var app = document.querySelector('.lm-app');
    out.tier = app ? app.getAttribute('data-tier') : null;
    out.motion = app ? app.getAttribute('data-motion') : null;
    out.cards = document.querySelectorAll('.lm-card').length;
    document.body.setAttribute('data-perf', JSON.stringify(out));
  }

  // Frame times while `run` presses keys; `done(stats)` afterwards.
  function measureFrames(keys, gap, done) {
    var deltas = [];
    var last = 0;
    var recording = true;
    function frame(t) {
      if (last) deltas.push(t - last);
      last = t;
      if (recording) requestAnimationFrame(frame);
    }
    requestAnimationFrame(frame);
    var i = 0;
    var moved = {};
    function next() {
      if (i >= keys.length) {
        setTimeout(function () {
          recording = false;
          deltas.sort(function (a, b) { return a - b; });
          var slow = 0;
          for (var j = 0; j < deltas.length; j++) if (deltas[j] > 20) slow++;
          done({
            presses: keys.length,
            distinct: Object.keys(moved).length,
            frames: deltas.length,
            median: deltas.length ? Math.round(deltas[Math.floor(deltas.length / 2)] * 10) / 10 : null,
            p95: deltas.length ? Math.round(deltas[Math.floor(deltas.length * 0.95)] * 10) / 10 : null,
            worst: deltas.length ? Math.round(deltas[deltas.length - 1]) : null,
            slowShare: deltas.length ? Math.round((slow / deltas.length) * 1000) / 10 : null
          });
        }, 400);
        return;
      }
      press(keys[i++]);
      // Focus moves asynchronously: note where it is just before the next key.
      setTimeout(function () {
        var id = focusedId();
        if (id) moved[id] = true;
        next();
      }, gap);
    }
    next();
  }

  function row(n, dir) { var k = []; for (var i = 0; i < n; i++) k.push(dir); return k; }

  var tries = 0;
  function waitForStart() {
    if (!out.firstCard && document.querySelector('.lm-card')) out.firstCard = Math.round(performance.now() - nav0);
    if (focusedId()) {
      out.start = Math.round(performance.now() - nav0);
      out.firstFocus = focusedId();
      setTimeout(afterStart, 2000);
      return;
    }
    if (++tries > 1200) { out.errors.push('app did not start within 120 s'); write(); return; }
    setTimeout(waitForStart, 50);
  }
  function afterStart() {
    out.heapStart = heap();
    // Down into the rows, then along one and back: the move people make most.
    var keys = ['ArrowDown'].concat(row(12, 'ArrowRight'), row(12, 'ArrowLeft'), ['ArrowDown'], row(8, 'ArrowRight'));
    measureFrames(keys, 180, function (stats) {
      out.focus = stats;
      // A long stretch of browsing (down and up the rows, along each): heap growth.
      var long = [];
      for (var c = 0; c < 25; c++) {
        long = long.concat(['ArrowDown'], row(6, 'ArrowRight'), row(6, 'ArrowLeft'));
        if (c % 5 === 4) long = long.concat(row(5, 'ArrowUp'));
      }
      measureFrames(long, 120, function (s2) {
        out.browse = s2;
        setTimeout(function () {
          if (window.gc) window.gc();
          out.heapEnd = heap();
          write();
        }, 1500);
      });
    });
  }
  waitForStart();
})();
