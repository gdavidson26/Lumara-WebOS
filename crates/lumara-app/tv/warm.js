// Gets the code Home needs ready while the splash or "Who's watching?" is up.
//
// The LG build loads each part of the app when it's first used (see
// xtask/src/tv_script.rs). Opening Home on a 2020 set needs well over a
// thousand parts at once, about 1.4 of its first 13 seconds. So the app notes
// which parts it used, and the next start prepares those in the browser's idle
// moments, before anyone has picked a profile.
//
// The note holds positions in this package's own code file and nothing about
// the person. It only counts for the exact build that wrote it.

var KEY = 'lumara.parts.v1';
// Home, a title and the player use about 3000 parts between them.
var MOST = 6000;
// Parts are noted for the first ten minutes, by when people are watching.
var NOTE_EVERY_MS = 20000;
var NOTES = 30;

function saved(build) {
  try {
    var note = JSON.parse(localStorage.getItem(KEY));
    return note && note.build === build && Array.isArray(note.parts) ? note.parts : [];
  } catch (e) {
    return []; // Nothing usable there: this start just isn't any quicker.
  }
}

function isPart(code, from, length) {
  // The build puts every part in parentheses. The note comes from storage, so
  // check it before running what it points at.
  return (
    from >= 0 && length > 2 && from % 1 === 0 && length % 1 === 0 &&
    code.charAt(from) === '(' && code.charAt(from + length - 1) === ')'
  );
}

export function warm(app) {
  var parts = saved(app.build);
  var known = {};
  for (var i = 0; i < parts.length; i += 2) known[parts[i]] = true;
  var at = 0;

  function prepare(deadline) {
    // The splash is moving, and a large part can take longer than a frame.
    if (document.getElementById('lm-boot')) {
      setTimeout(next, 200);
      return;
    }
    while (at < parts.length && deadline.timeRemaining() > 4) {
      if (isPart(app.code, parts[at], parts[at + 1])) app.prepare(parts[at], parts[at + 1]);
      at += 2;
    }
    if (at < parts.length) next();
  }
  function next() {
    requestIdleCallback(prepare);
  }
  if (parts.length) next();

  var notes = 0;
  var timer = setInterval(function () {
    var before = parts.length;
    for (var i = 0; i < app.used.length && parts.length < MOST * 2; i += 2) {
      if (known[app.used[i]]) continue;
      known[app.used[i]] = true;
      // `prepare` skips these: they're loaded already.
      parts.push(app.used[i], app.used[i + 1]);
    }
    app.used = [];
    if (parts.length > before) {
      try {
        localStorage.setItem(KEY, JSON.stringify({ build: app.build, parts: parts }));
      } catch (e) {
        clearInterval(timer); // Storage is full or off.
      }
    }
    if (++notes >= NOTES) clearInterval(timer);
  }, NOTE_EVERY_MS);
}
