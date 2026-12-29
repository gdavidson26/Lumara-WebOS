// TV boot loader for the JavaScript build, which LG TVs get because a 2020 set
// needs 18 seconds to compile the WebAssembly one (see xtask/src/tv_script.rs,
// which makes the files loaded here). Bundled like boot.js.
//
// `glue` is wasm-bindgen's page side. `modules` is written by xtask: every
// module the app imports functions from, keyed by the name it uses.
import './polyfills.js';
import { loadFile, showFailure } from './load.js';
import { warm } from './warm.js';
import * as glue from './lumara_bg.js';
import modules from './modules.js';

function loadScript(url) {
  return new Promise(function (resolve, reject) {
    var script = document.createElement('script');
    script.onload = resolve;
    script.onerror = function () {
      reject(new Error('Could not load ' + url));
    };
    script.src = url;
    document.head.appendChild(script);
  });
}

// All three at once: reading takes less time than the engine needs for the script.
Promise.all([
  loadFile('lumara-code.txt', 'text'),
  loadFile('lumara-data.bin', 'arraybuffer'),
  loadScript('lumara-app.js'),
])
  .then(function (files) {
    var app = window.lumaraApp;
    app.code = files[0];
    app.data = new Uint8Array(files[1]);
    // What wasm-bindgen's own loader does once a module is ready.
    var exports = app.start(modules);
    glue.__wbg_set_wasm(exports);
    exports.__wbindgen_start();
    warm(app);
  })
  .catch(showFailure);
