// Shared by the two TV boot scripts, boot.js and boot-script.js.

// Reads a file from the package. Packaged apps run from file://, where fetch()
// doesn't work, but XMLHttpRequest does on every webOS and Tizen version
// Lumara supports. `type` is 'arraybuffer' or 'text'.
export function loadFile(url, type) {
  return new Promise(function (resolve, reject) {
    var xhr = new XMLHttpRequest();
    xhr.open('GET', url, true);
    xhr.responseType = type;
    xhr.onload = function () {
      // file:// requests report status 0 on success.
      if (xhr.status === 200 || xhr.status === 0) {
        resolve(xhr.response);
      } else {
        reject(new Error('Could not load ' + url + ' (HTTP ' + xhr.status + ')'));
      }
    };
    xhr.onerror = function () {
      reject(new Error('Could not load ' + url));
    };
    xhr.send();
  });
}

// Last-resort message if the app can't start at all (e.g. a TV engine we don't
// support). Plain DOM, no styling dependencies.
export function showFailure(err) {
  var el = document.getElementById('main');
  if (el) {
    el.textContent = 'Lumara could not start on this TV. ' + (err && err.message ? err.message : '');
    el.style.cssText = 'color:#f4f2ee;font:24px sans-serif;padding:48px;';
  }
  throw err;
}
