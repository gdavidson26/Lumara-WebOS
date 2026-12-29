// Test-only script, added to a COPY of the TV bundle by smoke.mjs (never part
// of a release). It waits for the app to start, presses D-pad keys, and writes
// the results onto <body data-selftest="...">, which smoke.mjs reads. Written in ES5 so it runs on Chromium 68 unmodified.
(function () {
  var result = { done: false, started: false, moves: [], libraries: {}, errors: [] };
  window.addEventListener('error', function (e) {
    result.errors.push(String(e.message || e));
  });
  window.addEventListener('unhandledrejection', function (e) {
    result.errors.push('unhandled rejection: ' + String(e.reason && e.reason.message ? e.reason.message : e.reason));
  });

  function focusedId() {
    var a = document.activeElement;
    return a && a.getAttribute ? a.getAttribute('data-focus-id') : null;
  }
  function press(key) {
    var target = document.activeElement || document.body;
    target.dispatchEvent(new KeyboardEvent('keydown', { key: key, bubbles: true, cancelable: true }));
  }
  function write(done) {
    result.done = !!done;
    var app = document.querySelector('.lm-app');
    result.tier = app ? app.getAttribute('data-tier') : null;
    document.body.setAttribute('data-selftest', JSON.stringify(result));
  }

  // Pictures that finished loading with nothing in them.
  function brokenImages() {
    return [].filter.call(document.images, function (i) { return i.complete && !i.naturalWidth; }).length;
  }

  // The first screen asks for a server: address field, Continue, Settings.
  var keys = ['ArrowDown', 'ArrowDown', 'ArrowUp', 'ArrowUp'];
  var tries = 0;
  // 30 s of real time: old Chromium on a CI runner compiles the 4.5 MB
  // WebAssembly module far slower than a desktop.
  var maxTries = 300;
  function waitForStart() {
    if (focusedId()) {
      result.started = true;
      result.moves.push(focusedId());
      step(0);
      return;
    }
    if (++tries > maxTries) {
      result.errors.push('app did not start within 30s');
      write(true);
      return;
    }
    setTimeout(waitForStart, 100);
  }
  // Runs before the player libraries as a control: a worker of one line. If that
  // fails, the engine or this test is at fault, not the libraries.
  function checkControl() {
    var w = new Worker(URL.createObjectURL(new Blob(['postMessage(1)'], { type: 'text/javascript' })));
    var timer = setTimeout(function () { over('even a one-line worker never answered'); }, 10000);
    function over(problem) {
      clearTimeout(timer);
      w.onmessage = w.onerror = null;
      w.terminate();
      if (problem) result.errors.push(problem);
      checkLibrary(0);
    }
    w.onmessage = function () { over(null); };
    w.onerror = function (e) { over('even a one-line worker failed: ' + (e.message || 'blocked')); };
  }

  // The player libraries only load when a video plays, so a script or worker an
  // old engine can't run would go unnoticed until then. Load each the way
  // lumara-platform/src/player.rs does, start its worker from a blob, and give
  // it a first message: any answer proves the whole script ran.
  var libraries = [
    // hls.js: the page part must also find the media support it needs.
    { name: 'hls.js', hello: { cmd: 'init', instanceNo: 0, typeSupported: {}, config: '{}', id: 'main' },
      ready: function (lib) { return lib.default.isSupported(); } },
    { name: 'libpgs.js', hello: { op: 'loadFromBuffer', buffer: new ArrayBuffer(0) },
      ready: function (lib) { return typeof lib.PgsRenderer === 'function'; } },
  ];
  function checkLibrary(i) {
    if (i >= libraries.length) {
      write(true);
      return;
    }
    var l = libraries[i];
    var over = false;
    function finish(problem) {
      if (over) return;
      over = true;
      result.libraries[l.name] = !problem;
      if (problem) result.errors.push(l.name + ': ' + problem);
      checkLibrary(i + 1);
    }
    var script = document.createElement('script');
    script.onerror = function () { finish('script did not load'); };
    script.onload = function () {
      try {
        var v = window.LumaraVendor[l.name];
        if (!l.ready(v.library)) return finish('not supported here');
        var w = new Worker(URL.createObjectURL(new Blob([v.worker], { type: 'text/javascript' })));
        w.onmessage = function () { w.terminate(); finish(null); };
        w.onerror = function (e) { finish('worker failed: ' + (e.message || 'blocked')); };
        w.postMessage(l.hello);
        setTimeout(function () { finish('worker never answered'); }, 10000);
      } catch (e) {
        finish(String(e && e.message ? e.message : e));
      }
    };
    script.src = 'vendor/' + l.name;
    document.head.appendChild(script);
  }

  function step(i) {
    if (i >= keys.length) {
      result.logo = brokenImages() === 0;
      if (!result.logo) result.errors.push('a packaged image is missing');
      checkControl();
      return;
    }
    press(keys[i]);
    setTimeout(function () {
      result.moves.push(focusedId());
      step(i + 1);
    }, 400);
  }
  write();
  setTimeout(waitForStart, 100);
})();
