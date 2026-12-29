// TV boot loader for the WebAssembly build, bundled with the wasm-bindgen glue
// into one classic script by `cargo xtask web-tv`.
//
// Why not the usual ES-module loader: packaged TV apps run from file:// URLs,
// where Chromium blocks ES module imports (CORS origin "null") and fetch()
// can't read local files. A classic script plus an XMLHttpRequest for the
// .wasm bytes works on every TV Lumara supports.
// xtask copies the files in this folder next to wasm-bindgen's output in a
// staging folder before bundling, so these imports are siblings.
import './polyfills.js';
import { loadFile, showFailure } from './load.js';
import init from './lumara.js';

loadFile('lumara_bg.wasm', 'arraybuffer')
  .then(function (bytes) {
    return init({ module_or_path: bytes });
  })
  .catch(showFailure);
