// Lumara TV probe (see index.html). Plain script for Chromium 68: no optional
// chaining, no modules.
(function () {
  'use strict';

  // ---- Output -------------------------------------------------------------

  var facts = document.getElementById('facts');
  // The page says the script didn't run until this line proves it did.
  facts.textContent = '';
  // Adds a row; `good` colors it (true, false, or left out for plain facts).
  function fact(name, value, good) {
    var row = document.createElement('div');
    row.className = 'row';
    var b = document.createElement('b');
    b.textContent = name;
    var span = document.createElement('span');
    span.textContent = value;
    if (good !== undefined) span.className = good ? 'yes' : 'no';
    row.appendChild(b);
    row.appendChild(span);
    facts.appendChild(row);
  }

  // The event log outlives the app: the order of events around closing and
  // suspending can only be read on the next start.
  var LOG = 'probe.log';
  var lines = [];
  try { lines = JSON.parse(localStorage.getItem(LOG)) || []; } catch (e) { /* first start */ }
  function two(n) { return (n < 10 ? '0' : '') + n; }
  function log(text) {
    var d = new Date();
    lines.push(two(d.getHours()) + ':' + two(d.getMinutes()) + ':' + two(d.getSeconds()) + '.' +
      Math.floor(d.getMilliseconds() / 100) + ' ' + text);
    lines = lines.slice(-28);
    try { localStorage.setItem(LOG, JSON.stringify(lines)); } catch (e) { /* storage is one of the facts */ }
    document.getElementById('log').textContent = lines.join('\n');
  }

  function message(e) { return e && (e.message || e.name) ? (e.message || e.name) : String(e); }

  // ---- Remote and lifecycle -----------------------------------------------

  // LG's own object; PalmSystem is its name before webOS 5.
  var system = window.webOSSystem || window.PalmSystem;
  var held = {};
  var lastBack = 0;
  document.addEventListener('keydown', function (e) {
    var first = !held[e.keyCode];
    if (first) held[e.keyCode] = { at: Date.now(), repeats: 0 };
    else held[e.keyCode].repeats++;
    if (!first) return;
    log('down ' + e.keyCode + ' key=' + e.key + ' code=' + (e.code || '-'));
    if (e.keyCode === 461) {
      e.preventDefault();
      if (Date.now() - lastBack < 1500 && system && system.platformBack) system.platformBack();
      lastBack = Date.now();
    }
  });
  document.addEventListener('keyup', function (e) {
    var h = held[e.keyCode];
    delete held[e.keyCode];
    log('up   ' + e.keyCode + (h ? ' after ' + (Date.now() - h.at) + ' ms, repeats ' + h.repeats : ' (no down)'));
  });
  document.addEventListener('visibilitychange', function () { log('visibility ' + document.visibilityState); });
  document.addEventListener('webOSLaunch', function (e) { log('webOSLaunch ' + JSON.stringify(e.detail)); });
  document.addEventListener('webOSRelaunch', function (e) {
    log('webOSRelaunch ' + JSON.stringify(e.detail));
    // The manifest says we handle relaunch, so coming forward is our job.
    if (system && system.activate) system.activate();
  });
  document.addEventListener('cursorStateChange', function (e) {
    log('pointer ' + (e.detail && e.detail.visibility ? 'shown' : 'hidden'));
  });
  ['pagehide', 'beforeunload', 'focus', 'blur', 'online', 'offline'].forEach(function (n) {
    window.addEventListener(n, function () { log(n); });
  });
  document.addEventListener('wheel', function (e) { log('wheel ' + e.deltaY); });
  document.addEventListener('click', function (e) { log('click ' + e.clientX + ',' + e.clientY); });

  // ---- Checks -------------------------------------------------------------

  var chromium = /Chrome\/(\d+)/.exec(navigator.userAgent);
  fact('Engine', chromium ? 'Chromium ' + chromium[1] : navigator.userAgent);
  fact('Screen', window.innerWidth + 'x' + window.innerHeight + ', ratio ' + window.devicePixelRatio +
    ', ' + navigator.hardwareConcurrency + ' cores, ' + (navigator.deviceMemory || '?') + ' GB');
  fact('Address', location.protocol + '//' + location.host + ' (origin ' + window.origin + ')');
  fact('Secure context', String(window.isSecureContext), window.isSecureContext === true);

  // Asks one LG service and resolves with its answer.
  function luna(uri, params) {
    return new Promise(function (resolve, reject) {
      var Bridge = window.WebOSServiceBridge || window.PalmServiceBridge;
      if (!Bridge) { reject(new Error('no service bridge')); return; }
      var b = new Bridge();
      b.onservicecallback = function (text) {
        var r = JSON.parse(text);
        if (r.returnValue === false || r.errorCode) reject(new Error(r.errorText || 'error ' + r.errorCode));
        else resolve(r);
      };
      b.call(uri, JSON.stringify(params));
      setTimeout(function () { reject(new Error('no answer in 3 s')); }, 3000);
    });
  }
  function model() {
    return luna('luna://com.webos.service.tv.systemproperty/getSystemInfo',
      { keys: ['modelName', 'firmwareVersion', 'UHD', 'sdkVersion'] })
      .then(function (r) {
        fact('Model', r.modelName + ', webOS ' + r.sdkVersion + ', UHD ' + r.UHD, true);
      });
  }
  function settings() {
    return luna('luna://com.webos.settingsservice/getSystemSettings', { category: 'option', keys: ['audioGuidance'] })
      .then(function (r) { fact('Settings service', JSON.stringify(r.settings), true); });
  }

  // How boot.js loads the app. The big open question: may a packaged page read
  // its own files this way?
  // Compiling took 18 s on a 2020 set, so this check runs last and says so.
  function wasm() {
    fact('Compiling the app', 'can take half a minute, the result appears below');
    return new Promise(function (resolve, reject) {
      var t0 = performance.now();
      var xhr = new XMLHttpRequest();
      xhr.open('GET', 'lumara_bg.wasm', true);
      xhr.responseType = 'arraybuffer';
      xhr.onerror = function () { reject(new Error('XHR refused')); };
      xhr.onload = function () {
        if (!xhr.response || !xhr.response.byteLength) { reject(new Error('empty, status ' + xhr.status)); return; }
        var t1 = performance.now();
        WebAssembly.compile(xhr.response).then(function () {
          fact('App file by XHR', Math.round(xhr.response.byteLength / 1024) + ' KB read in ' + Math.round(t1 - t0) +
            ' ms, compiled in ' + Math.round(performance.now() - t1) + ' ms', true);
          resolve();
        }, reject);
      };
      xhr.send();
    });
  }

  function settled(r) {
    return new Promise(function (resolve, reject) {
      r.onsuccess = function () { resolve(r.result); };
      r.onerror = function () { reject(r.error); };
    });
  }
  // The token vault's recipe: a CryptoKey that can't be exported, kept in
  // IndexedDB. The first start stores the date; later ones must read it back.
  function vault() {
    if (!window.crypto || !crypto.subtle) return Promise.reject(new Error('no WebCrypto'));
    var opening = indexedDB.open('probe', 1);
    opening.onupgradeneeded = function () { opening.result.createObjectStore('kv'); };
    return settled(opening).then(function (db) {
      return settled(db.transaction('kv').objectStore('kv').get('saved')).then(function (saved) {
        if (saved) {
          return crypto.subtle.decrypt({ name: 'AES-GCM', iv: saved.iv }, saved.aes, saved.data).then(function (plain) {
            fact('Key storage', 'read back what was saved ' + new TextDecoder().decode(plain), true);
          });
        }
        var iv = crypto.getRandomValues(new Uint8Array(12));
        return crypto.subtle.generateKey({ name: 'AES-GCM', length: 256 }, false, ['encrypt', 'decrypt']).then(function (aes) {
          var text = new TextEncoder().encode(new Date().toLocaleString('en-US'));
          return crypto.subtle.encrypt({ name: 'AES-GCM', iv: iv }, aes, text).then(function (data) {
            return settled(db.transaction('kv', 'readwrite').objectStore('kv').put({ aes: aes, iv: iv, data: data }, 'saved'));
          });
        }).then(function () {
          fact('Key storage', 'saved now. Restart the TV and open this again', true);
        });
      });
    });
  }

  function loading() {
    var out = [];
    function note(name, promise) {
      return promise.then(function () { out.push(name + ' yes'); }, function () { out.push(name + ' no'); });
    }
    function worker(url) {
      return new Promise(function (resolve, reject) {
        var w = new Worker(url);
        w.onmessage = function () { w.terminate(); resolve(); };
        w.onerror = reject;
        setTimeout(reject, 2000);
      });
    }
    var blob = URL.createObjectURL(new Blob(['postMessage(1)'], { type: 'text/javascript' }));
    return note('blob worker', worker(blob))
      .then(function () { return note('module import', import('./module.js')); })
      .then(function () { return note('fetch', fetch('module.js').then(function (r) { return r.text(); })); })
      .then(function () { fact('Loading', out.join(', '), out[0] === 'blob worker yes'); });
  }

  function codecs() {
    var v = document.createElement('video');
    var ask = [
      ['HEVC 4K 10-bit', 'video/mp4; codecs="hvc1.2.4.L153.B0"'], ['HEVC level 6.1', 'video/mp4; codecs="hvc1.2.4.L183.B0"'],
      ['DV P5', 'video/mp4; codecs="dvh1.05.06"'], ['DV P8', 'video/mp4; codecs="dvh1.08.06"'],
      ['AV1', 'video/mp4; codecs="av01.0.13M.10"'], ['VP9 10-bit', 'video/webm; codecs="vp09.02.51.10"'],
      ['AC3', 'audio/mp4; codecs="ac-3"'], ['E-AC3', 'audio/mp4; codecs="ec-3"'], ['DTS', 'audio/mp4; codecs="dtsc"'],
      ['DTS-HD', 'audio/mp4; codecs="dtsh"'], ['TrueHD', 'audio/mp4; codecs="mlpa"'], ['AC-4', 'audio/mp4; codecs="ac-4.02.01.00"'],
      ['FLAC', 'audio/mp4; codecs="flac"'], ['Opus', 'audio/mp4; codecs="opus"'],
      ['MKV', 'video/x-matroska'], ['TS', 'video/mp2t'], ['HLS', 'application/vnd.apple.mpegurl'],
    ];
    fact('canPlayType', ask.map(function (a) { return a[0] + ': ' + (v.canPlayType(a[1]) || 'no'); }).join(', '));
    fact('HDR screen (CSS)', String(window.matchMedia('(dynamic-range: high)').matches));
    fact('audioTracks', String('audioTracks' in v));
    return Promise.resolve();
  }

  // One after the other, so the rows keep their order and one failure doesn't
  // hide the rest.
  [['Model', model], ['Settings service', settings], ['Key storage', vault],
    ['Loading', loading], ['Codecs', codecs], ['App file by XHR', wasm]].reduce(function (before, check) {
    return before.then(check[1]).catch(function (e) { fact(check[0], 'failed: ' + message(e), false); });
  }, Promise.resolve()).then(function () {
    log('--- started, launch parameters ' + ((system && system.launchParams) || '(none)'));
  });
})();
