//! Video playback bridge: the one place that drives the platform's player.
//!
//! The UI holds a [`Video`] handle and calls plain methods (load, play,
//! seek...). On the web it wraps an `HTMLVideoElement`:
//!
//! - **Files** go straight into `video.src`, and so does HLS on browsers
//!   without Media Source Extensions (older iPhones), which play it natively.
//! - **HLS everywhere else** goes through hls.js (preferred over the
//!   browser's own HLS player, which stalls on some HEVC/HDR streams), loaded
//!   on first use with a dynamic
//!   `import()` from a hashed asset URL the UI passes in. Its worker is loaded
//!   from a file (`workerPath`), not a blob URL, so the strict CSP
//!   (`script-src 'self'`, no `blob:` workers) still holds.
//! - **PGS subtitles** go through libpgs the same way.
//! - **Inside a TV package** neither `import()` nor a worker file can be loaded,
//!   so both libraries come as classic scripts there (see [`PlayerLibrary`]).
//!
//! Errors inside hls.js are reported by setting `data-lm-error` on the element
//! and firing an `error` event, so the UI's ordinary `onerror` handler sees
//! both native media errors and hls.js failures.
//!
//! TV players (webOS Starfish, Tizen AVPlay, Android Media3) implement the
//! same surface in their platform phases.

use lumara_playback::ListedTrack;

/// One vendored player library and how to load it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlayerLibrary {
    /// An ES module plus its worker file, as Lumara Web serves them.
    Module {
        /// The module's URL.
        url: String,
        /// The worker script's URL.
        worker: String,
    },
    /// A classic script for TV packages, made by `cargo xtask web-tv`. It adds
    /// `{ library, worker }` to `window.LumaraVendor`, where `worker` is the
    /// worker's source text; the worker then starts from a `blob:` URL.
    Script {
        /// The script's URL, relative to the page.
        url: String,
    },
}

#[cfg(target_arch = "wasm32")]
impl PlayerLibrary {
    /// The two arguments the JS loader takes: the URL, and the worker's URL
    /// (absent for a classic script, which carries its own).
    fn js_args(&self) -> (&str, Option<String>) {
        match self {
            PlayerLibrary::Module { url, worker } => (url, Some(worker.clone())),
            PlayerLibrary::Script { url } => (url, None),
        }
    }
}

/// Where the vendored player libraries live.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayerLibraries {
    /// hls.js, for converted streams.
    pub hls: PlayerLibrary,
    /// libpgs, for picture subtitles.
    pub pgs: PlayerLibrary,
}

/// What the player is doing right now, for the playback numbers.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct PlayerStats {
    /// Seconds loaded ahead of the picture.
    pub ahead: f64,
    /// Pictures dropped, and shown and dropped together, where the device
    /// counts them.
    pub frames: Option<(u64, u64)>,
    /// Size of the picture being decoded.
    pub picture: Option<(u32, u32)>,
    /// How fast the last parts of a converted stream came in, in bits per
    /// second.
    pub connection: Option<f64>,
}

/// What to load.
#[derive(Debug, Clone, PartialEq)]
pub struct VideoSource {
    /// Full URL (file or HLS playlist).
    pub url: String,
    /// The URL is an HLS playlist.
    pub hls: bool,
    /// Try the device's own HLS player before hls.js
    /// (`DeviceCapabilities::device_hls`).
    pub device_hls: bool,
    /// That player can open the stream at `start_seconds` itself
    /// (`DeviceCapabilities::opens_at_place`).
    pub opens_at_place: bool,
    /// Where to start, in seconds.
    pub start_seconds: f64,
}

/// A handle on the platform video element.
#[derive(Clone)]
pub struct Video {
    #[cfg(target_arch = "wasm32")]
    el: web_sys::HtmlVideoElement,
}

impl PartialEq for Video {
    fn eq(&self, other: &Self) -> bool {
        #[cfg(target_arch = "wasm32")]
        {
            self.el == other.el
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = other;
            true
        }
    }
}

#[cfg(target_arch = "wasm32")]
impl Video {
    /// Wraps a mounted `<video>` element. Returns `None` for anything else.
    pub fn from_element(el: web_sys::Element) -> Option<Video> {
        use wasm_bindgen::JsCast;
        el.dyn_into::<web_sys::HtmlVideoElement>()
            .ok()
            .map(|el| Video { el })
    }

    /// Loads a source and resolves once it's ready to play (HLS manifest
    /// parsed or file metadata loaded).
    pub async fn load(&self, src: &VideoSource, libs: &PlayerLibraries) -> Result<(), String> {
        let (library, worker) = libs.hls.js_args();
        let p = web::lm_attach(
            &self.el,
            &src.url,
            src.hls,
            src.device_hls,
            src.opens_at_place,
            library,
            worker,
            src.start_seconds,
        );
        wasm_bindgen_futures::JsFuture::from(p)
            .await
            .map(|_| ())
            .map_err(js_message)
    }

    /// Stops loading and frees hls.js. Safe to call twice.
    pub fn unload(&self) {
        web::lm_detach(&self.el);
    }

    /// Starts playback. Browsers can refuse without a user gesture; the error
    /// is returned so the UI can show a play button instead.
    pub async fn play(&self) -> Result<(), String> {
        match self.el.play() {
            Ok(p) => wasm_bindgen_futures::JsFuture::from(p)
                .await
                .map(|_| ())
                .map_err(js_message),
            Err(e) => Err(js_message(e)),
        }
    }

    /// Pauses.
    pub fn pause(&self) {
        let _ = self.el.pause();
    }

    /// Paused right now.
    pub fn paused(&self) -> bool {
        self.el.paused()
    }

    /// Current position in seconds. While LG's player is still opening a
    /// stream somewhere, that place rather than the 0 it says.
    pub fn position(&self) -> f64 {
        web::lm_position(&self.el)
    }

    /// Seeks to `seconds`.
    pub fn seek(&self, seconds: f64) {
        web::lm_seek(&self.el, seconds.max(0.0));
    }

    /// Duration in seconds, if known (HLS reports it once the playlist loads).
    pub fn duration(&self) -> Option<f64> {
        let d = self.el.duration();
        (d.is_finite() && d > 0.0).then_some(d)
    }

    /// End of the buffered range that contains the playhead, in seconds.
    pub fn buffered_until(&self) -> f64 {
        let t = self.position();
        let b = self.el.buffered();
        (0..b.length())
            .filter_map(|i| Some((b.start(i).ok()?, b.end(i).ok()?)))
            .find(|(s, e)| *s <= t + 0.5 && t <= *e)
            .map(|(_, e)| e)
            .unwrap_or(t)
    }

    /// Volume 0.0–1.0.
    pub fn volume(&self) -> f64 {
        self.el.volume()
    }

    /// Sets volume 0.0–1.0.
    pub fn set_volume(&self, v: f64) {
        self.el.set_volume(v.clamp(0.0, 1.0));
    }

    /// Muted.
    pub fn muted(&self) -> bool {
        self.el.muted()
    }

    /// Mutes or unmutes.
    pub fn set_muted(&self, m: bool) {
        self.el.set_muted(m);
    }

    /// The sound tracks the device lists for the loaded file. Empty where the
    /// page can't see them (most browsers).
    pub fn audio_tracks(&self) -> Vec<ListedTrack> {
        web::lm_audio_tracks(&self.el)
            .iter()
            .filter_map(|t| t.as_string())
            .map(|t| ListedTrack {
                enabled: t.starts_with('1'),
                language: t.get(1..).unwrap_or_default().to_string(),
            })
            .collect()
    }

    /// Plays entry `at` of [`Self::audio_tracks`] and no other. Returns false
    /// when the device didn't take it.
    pub fn select_audio(&self, at: usize) -> bool {
        u32::try_from(at).is_ok_and(|at| web::lm_select_audio(&self.el, at))
    }

    /// Playback speed (1.0 = normal).
    pub fn set_rate(&self, rate: f64) {
        self.el.set_playback_rate(rate);
    }

    /// The last error: hls.js details or the native MediaError code.
    pub fn error_message(&self) -> Option<String> {
        if let Some(m) = self.el.get_attribute("data-lm-error") {
            return Some(m);
        }
        self.el.error().map(|e| format!("media error {}", e.code()))
    }

    /// Toggles full screen on the player's container (the element's parent),
    /// so overlays and subtitles stay visible. On an iPhone, which has no
    /// full screen for page elements, the video alone goes full screen in
    /// Apple's own player.
    pub fn toggle_fullscreen(&self) {
        web::lm_fullscreen(&self.el, 0);
    }

    /// Enters full screen when the browser allows it (it must follow a click
    /// or key press). Does nothing on an iPhone, where only Apple's own player
    /// can be full screen and Lumara's subtitles wouldn't show.
    pub fn enter_fullscreen(&self) {
        web::lm_fullscreen(&self.el, 1);
    }

    /// Leaves full screen if the page is in it.
    pub fn leave_fullscreen(&self) {
        web::lm_fullscreen(&self.el, 2);
    }

    /// The browser can show this video picture-in-picture (Chrome, Edge,
    /// Safari; not Firefox, which has its own button, or TV engines).
    pub fn pip_supported(&self) -> bool {
        web::lm_pip_supported(&self.el)
    }

    /// Opens or closes picture-in-picture. Must follow a click or key press.
    /// Lumara's own subtitles are drawn over the page, so they don't appear
    /// in the floating window.
    pub fn toggle_pip(&self) {
        web::lm_pip(&self.el);
    }

    /// The video is in picture-in-picture right now.
    pub fn pip_active(&self) -> bool {
        web::lm_pip_active(&self.el)
    }

    /// What the player is doing right now.
    pub fn stats(&self) -> PlayerStats {
        let raw = web::lm_stats(&self.el);
        let known = |i: usize| raw.get(i).copied().filter(|v| *v >= 0.0);
        let (w, h) = (self.el.video_width(), self.el.video_height());
        PlayerStats {
            ahead: self.buffered_until() - self.position(),
            frames: known(0)
                .zip(known(1))
                .map(|(dropped, total)| (dropped as u64, total as u64)),
            picture: (w > 0 && h > 0).then_some((w, h)),
            connection: known(2),
        }
    }

    /// Attaches a PGS renderer for an image subtitle file.
    pub async fn attach_pgs(&self, url: &str, libs: &PlayerLibraries) -> Result<(), String> {
        let (library, worker) = libs.pgs.js_args();
        let p = web::lm_pgs(&self.el, url, library, worker);
        wasm_bindgen_futures::JsFuture::from(p)
            .await
            .map(|_| ())
            .map_err(js_message)
    }

    /// Shows picture subtitles `seconds` later (negative = earlier). Kept for a
    /// renderer that's still loading.
    pub fn delay_pgs(&self, seconds: f64) {
        web::lm_pgs_delay(&self.el, seconds);
    }

    /// Removes the PGS renderer and its canvas, including one whose file is
    /// still loading. Does nothing when there is none.
    pub fn detach_pgs(&self) {
        web::lm_pgs_clear(&self.el);
    }
}

/// Native builds have no video element; every call is a no-op so shared UI
/// code compiles and unit tests run.
#[cfg(not(target_arch = "wasm32"))]
#[allow(missing_docs, clippy::unused_async)]
impl Video {
    pub async fn load(&self, _src: &VideoSource, _libs: &PlayerLibraries) -> Result<(), String> {
        Err("no video element outside a browser".into())
    }
    pub fn unload(&self) {}
    pub async fn play(&self) -> Result<(), String> {
        Ok(())
    }
    pub fn pause(&self) {}
    pub fn paused(&self) -> bool {
        true
    }
    pub fn position(&self) -> f64 {
        0.0
    }
    pub fn seek(&self, _seconds: f64) {}
    pub fn duration(&self) -> Option<f64> {
        None
    }
    pub fn buffered_until(&self) -> f64 {
        0.0
    }
    pub fn volume(&self) -> f64 {
        1.0
    }
    pub fn set_volume(&self, _v: f64) {}
    pub fn muted(&self) -> bool {
        false
    }
    pub fn set_muted(&self, _m: bool) {}
    pub fn audio_tracks(&self) -> Vec<ListedTrack> {
        Vec::new()
    }
    pub fn select_audio(&self, _at: usize) -> bool {
        false
    }
    pub fn set_rate(&self, _rate: f64) {}
    pub fn error_message(&self) -> Option<String> {
        None
    }
    pub fn toggle_fullscreen(&self) {}
    pub fn pip_supported(&self) -> bool {
        false
    }
    pub fn toggle_pip(&self) {}
    pub fn pip_active(&self) -> bool {
        false
    }
    pub fn stats(&self) -> PlayerStats {
        PlayerStats::default()
    }
    pub fn enter_fullscreen(&self) {}
    pub fn leave_fullscreen(&self) {}
    pub async fn attach_pgs(&self, _url: &str, _libs: &PlayerLibraries) -> Result<(), String> {
        Err("no video element outside a browser".into())
    }
    pub fn detach_pgs(&self) {}
    pub fn delay_pgs(&self, _seconds: f64) {}
}

#[cfg(target_arch = "wasm32")]
fn js_message(v: wasm_bindgen::JsValue) -> String {
    use wasm_bindgen::JsCast;
    v.dyn_ref::<js_sys::Error>()
        .map(|e| String::from(e.message()))
        .or_else(|| v.as_string())
        .unwrap_or_else(|| "playback failed".into())
}

#[cfg(target_arch = "wasm32")]
mod web {
    use wasm_bindgen::prelude::*;

    // Kept small and dependency-free. Library modules are imported lazily so
    // nothing loads until someone presses play.
    #[wasm_bindgen(inline_js = r#"
// Libraries already loaded, by URL: { library, worker } where `library` is the
// module's exports and `worker` a URL a Worker can start from.
const loaded = {};

// Loads a vendored library once. With `worker` it's an ES module and `worker`
// is that script's URL. Without, it's a classic script from a TV package, which
// registers itself in window.LumaraVendor under its own file name and brings
// the worker's source along: packaged pages can't import() or start a worker
// from a file, but they can start one from a blob.
async function load_library(url, worker) {
  if (loaded[url]) return loaded[url];
  let entry;
  if (worker) {
    entry = { library: await import(url), worker };
  } else {
    await new Promise((resolve, reject) => {
      const s = document.createElement('script');
      s.onload = resolve;
      s.onerror = () => { s.remove(); reject(new Error('Part of the player is missing from this app.')); };
      s.src = url;
      document.head.appendChild(s);
    });
    const v = window.LumaraVendor[url.split('/').pop()];
    // Never revoked: the worker is started again for later videos.
    entry = { library: v.library, worker: URL.createObjectURL(new Blob([v.worker], { type: 'text/javascript' })) };
  }
  // Two callers can get here together; both must keep the same worker URL.
  if (!loaded[url]) loaded[url] = entry;
  return loaded[url];
}

function fail(video, message) {
  video.setAttribute('data-lm-error', message);
  video.dispatchEvent(new Event('error'));
}

export function lm_detach(video) {
  video.__lmTurn = (video.__lmTurn || 0) + 1;
  if (video.__lmHls) { video.__lmHls.destroy(); video.__lmHls = null; }
  video.removeAttribute('data-lm-error');
  video.__lmOpening = null;
  const sources = video.querySelectorAll('source');
  if (!sources.length && !video.getAttribute('src')) return;
  for (let i = 0; i < sources.length; i++) video.removeChild(sources[i]);
  video.removeAttribute('src');
  video.load();
}

// When Jellyfin copies an HDR or Dolby Vision picture as it is, its playlist
// also offers the same video converted to SDR H.264, marked with
// AllowVideoStreamCopy=false (DynamicHlsHelper, "SDR ... for backward
// compatibility"). Both claim the same bitrate, so hls.js took whichever came
// first: the converted one, which costs the server a full conversion and the
// viewer the HDR. hls.js has already dropped streams this browser can't decode,
// so when the original is still listed, the converted ones go.
export function lm_keep_original(hls) {
  const converted = (l) => /[?&]allowvideostreamcopy=false/i.test(l.uri || '');
  if (!hls.levels.some((l) => !converted(l))) return;
  for (let i = hls.levels.length - 1; i >= 0; i--) {
    if (converted(hls.levels[i])) hls.removeLevel(i);
  }
}

// The playlist to give the device's own HLS player. It chooses between the
// streams in a list by itself, so when the list also offers a converted copy
// (see lm_keep_original) it gets the original's address instead of the list.
export async function lm_original_playlist(url) {
  try {
    const answer = await fetch(url);
    if (!answer.ok) return url;
    const streams = (await answer.text()).split('\n').map((l) => l.trim()).filter((l) => l && l[0] !== '#');
    const original = streams.filter((s) => !/[?&]allowvideostreamcopy=false/i.test(s));
    if (original.length === 0 || original.length === streams.length) return url;
    return new URL(original[0], url).href;
  } catch (_) {
    return url;
  }
}

// Has LG's own player open a stream at `start` (seconds), with its
// `mediaOption`: https://webostv.developer.lge.com/develop/guides/resuming-media-with-mediaoption
// Otherwise it loads the start of the film and then jumps. The server begins
// converting at the opening, throws that away and begins again, and the player
// has to line the sound up with the picture a second time. LG's page only shows
// it for a file. For HLS it's used where it was seen working, webOS 5
// (`opens_at_place` in lumara-playback): the player goes straight to the right
// segment, and `currentTime` counts from the start of the film. It says 0 until
// it plays, though, so until then `lm_position` answers with the place.
function open_at(video, url, start) {
  const turn = video.__lmTurn;
  video.__lmOpening = start;
  // A player that ignored the place is moved, once it has had time to be there.
  // Only when it plays: asked earlier, the 0 would look like ignoring it.
  const check = () => {
    video.removeEventListener('playing', check);
    setTimeout(() => {
      if (video.__lmTurn === turn && lm_position(video) !== video.currentTime) lm_seek(video, start);
    }, ARRIVES_IN);
  };
  video.addEventListener('playing', check);
  const option = { option: { transmission: { playTime: { start: Math.round(start * 1000) } } } };
  const source = document.createElement('source');
  source.src = url;
  source.type = 'application/x-mpegurl;mediaOption=' + encodeURI(JSON.stringify(option));
  video.appendChild(source);
  video.load();
}

// How far from the wanted place still counts as there (seconds): a stream
// opens at the start of a segment. Less near the opening, where 0 isn't there.
const near = (start) => Math.min(15, start / 2);
// How long after it starts to play it gets to be there (ms).
const ARRIVES_IN = 1000;
// How long it gets to open at all (ms). It takes about 5 s when the server has
// to convert, and a webOS 26 set was seen waiting forever without an error.
const OPENS_IN = 15000;

export function lm_position(video) {
  const place = video.__lmOpening;
  if (typeof place !== 'number') return video.currentTime;
  if (Math.abs(video.currentTime - place) >= near(place)) return place;
  video.__lmOpening = null;
  return video.currentTime;
}

export function lm_seek(video, seconds) {
  video.__lmOpening = null;
  video.currentTime = seconds;
}

// Gives the element an address to play itself, and waits until it knows the
// video (or can't open it). With `quiet`, a failure stays in here, because
// there's something else to try: the page's own error handler doesn't hear it.
// With `direct`, the player opens it at `start` by itself.
function attach_native(video, url, start, quiet, direct) {
  const turn = video.__lmTurn;
  return new Promise((resolve, reject) => {
    const done = () => {
      cleanup();
      if (start > 0 && !direct) video.currentTime = start;
      resolve();
    };
    const bad = (e) => {
      // A stream opened at a place fails on its <source>, not on the video.
      if (e.target !== video && e.target.parentNode !== video) return;
      // The element has moved on to another source: not this one's error.
      if (video.__lmTurn !== turn) return cleanup();
      if (quiet) e.stopImmediatePropagation();
      const why = video.error ? 'media error ' + video.error.code : 'media error';
      cleanup();
      reject(new Error(why));
    };
    const late = direct && setTimeout(() => { cleanup(); reject(new Error('no answer')); }, OPENS_IN);
    // The window hears it before the element does (capture).
    const at = quiet ? window : video;
    const cleanup = () => {
      clearTimeout(late);
      video.removeEventListener('loadedmetadata', done);
      at.removeEventListener('error', bad, !!quiet);
    };
    video.addEventListener('loadedmetadata', done);
    at.addEventListener('error', bad, !!quiet);
    if (direct) open_at(video, url, start); else video.src = url;
  });
}

export async function lm_attach(video, url, isHls, deviceHls, opensAt, hlsUrl, hlsWorker, start) {
  lm_detach(video);
  if (isHls && deviceHls) {
    // A newer load or a closed player (lm_detach) takes over from this one.
    let turn = video.__lmTurn;
    const own = await lm_original_playlist(url);
    if (video.__lmTurn !== turn) return;
    for (const direct of opensAt && start > 0 ? [true, false] : [false]) {
      try {
        return await attach_native(video, own, start, true, direct);
      } catch (e) {
        if (video.__lmTurn !== turn) return;
        console.warn('The device could not open the stream' + (direct ? ' at its place' : '') + ', trying another way:', e.message);
        lm_detach(video);
        turn = video.__lmTurn;
      }
    }
  }
  // Prefer hls.js wherever Media Source Extensions exist: browsers' own HLS
  // players (Chrome's included) stall silently on some streams Jellyfin
  // sends, such as HEVC Dolby Vision in fMP4. Native HLS is the fallback for
  // browsers without MSE (older iPhones).
  const native = video.canPlayType('application/vnd.apple.mpegurl') !== '';
  const hasMse = !!(window.MediaSource || window.ManagedMediaSource);
  if (isHls && (hasMse || !native)) {
    const hlsJs = await load_library(hlsUrl, hlsWorker);
    const HlsClass = hlsJs.library.default;
    if (!HlsClass.isSupported()) throw new Error('This browser cannot play converted streams.');
    const hls = new HlsClass({
      workerPath: hlsJs.worker,
      enableWorker: true,
      startPosition: start > 0 ? start : -1,
      maxBufferLength: 30,
      backBufferLength: 30,
      // Jellyfin holds each segment request open until ffmpeg has made that
      // segment, so the first ones after a resume or seek into a converted
      // stream can take well over hls.js's default 10 s to start arriving
      // (seen on a 4K HDR film resumed at 57 min). Wait longer before
      // calling it a failure.
      manifestLoadPolicy: { default: {
        maxTimeToFirstByteMs: 30000, maxLoadTimeMs: 60000,
        timeoutRetry: { maxNumRetry: 2, retryDelayMs: 0, maxRetryDelayMs: 0 },
        errorRetry: { maxNumRetry: 2, retryDelayMs: 1000, maxRetryDelayMs: 4000 },
      } },
      fragLoadPolicy: { default: {
        maxTimeToFirstByteMs: 45000, maxLoadTimeMs: 120000,
        timeoutRetry: { maxNumRetry: 4, retryDelayMs: 0, maxRetryDelayMs: 0 },
        errorRetry: { maxNumRetry: 6, retryDelayMs: 1000, maxRetryDelayMs: 8000 },
      } },
    });
    video.__lmHls = hls;
    let recovered = false;
    await new Promise((resolve, reject) => {
      let ready = false;
      hls.on(HlsClass.Events.MANIFEST_PARSED, () => { lm_keep_original(hls); ready = true; resolve(); });
      hls.on(HlsClass.Events.ERROR, (_e, data) => {
        if (!data.fatal) return;
        // One media-error recovery attempt, as hls.js recommends, then give up.
        if (data.type === HlsClass.ErrorTypes.MEDIA_ERROR && !recovered) {
          recovered = true;
          hls.recoverMediaError();
          return;
        }
        const message = data.details || 'stream error';
        if (ready) fail(video, message); else reject(new Error(message));
      });
      hls.loadSource(url);
      hls.attachMedia(video);
    });
    return;
  }
  await attach_native(video, url, start);
}

// Picture subtitles: at most one renderer per video, owned here on the element
// rather than by the caller. libpgs draws while the file is still arriving, and
// the server can take over a minute to pull a track out of a large file, so
// "loaded" is far too late to learn there's something to remove: turning
// subtitles off during that time used to leave them on screen. Each clear
// starts a new turn, so a load that was overtaken never attaches.
export function lm_pgs_clear(video) {
  video.__lmPgsTurn = (video.__lmPgsTurn || 0) + 1;
  const r = video.__lmPgs;
  video.__lmPgs = null;
  if (r) r.dispose();
}

export async function lm_pgs(video, url, pgsUrl, pgsWorker) {
  lm_pgs_clear(video);
  const turn = video.__lmPgsTurn;
  const pgs = await load_library(pgsUrl, pgsWorker);
  if (video.__lmPgsTurn !== turn) return;
  const timeOffset = -(video.__lmPgsDelay || 0);
  const r = new pgs.library.PgsRenderer({ workerUrl: pgs.worker, video, subUrl: url, timeOffset });
  video.__lmPgs = r;
  await r.ready;
}

// libpgs draws what belongs to the video's time plus its offset, so later
// subtitles need a negative one.
export function lm_pgs_delay(video, seconds) {
  video.__lmPgsDelay = seconds;
  if (video.__lmPgs) video.__lmPgs.timeOffset = -seconds;
}

// mode 0 = toggle, 1 = enter, 2 = leave. Safari before 16.4 (and iPadOS)
// only has the webkit-prefixed calls; iPhone Safari has no element full
// screen at all, only the video's own (webkitEnterFullscreen).
export function lm_fullscreen(video, mode) {
  const d = document;
  const current = d.fullscreenElement || d.webkitFullscreenElement;
  if (mode === 2 || (mode === 0 && current)) {
    if (!current) return;
    try {
      if (d.exitFullscreen) d.exitFullscreen().catch(() => {});
      else if (d.webkitExitFullscreen) d.webkitExitFullscreen();
    } catch (e) {}
    return;
  }
  if (current) return;
  const box = video.parentElement;
  try {
    if (box && box.requestFullscreen) { box.requestFullscreen().catch(() => {}); return; }
    if (box && box.webkitRequestFullscreen) { box.webkitRequestFullscreen(); return; }
    if (mode === 0 && video.webkitEnterFullscreen) video.webkitEnterFullscreen();
  } catch (e) {}
}

// Picture-in-picture (Chrome, Edge, Safari; Firefox has its own button and no
// API). lm_pip_supported: the API exists, it's allowed, and this video isn't
// opted out. lm_pip: toggles; the promise is swallowed because a refusal
// (no user gesture, metadata not loaded) just means nothing happens.
export function lm_pip_supported(video) {
  return !!(document.pictureInPictureEnabled && video.requestPictureInPicture && !video.disablePictureInPicture);
}
export function lm_pip(video) {
  try {
    if (document.pictureInPictureElement === video) {
      document.exitPictureInPicture().catch(() => {});
    } else if (video.requestPictureInPicture) {
      video.requestPictureInPicture().catch(() => {});
    }
  } catch (e) {}
}
export function lm_pip_active(video) {
  return document.pictureInPictureElement === video;
}

// [frames dropped, frames in all, measured connection in bits per second],
// -1 for what isn't known. LG's own player reports no frames; only hls.js
// measures the connection.
export function lm_stats(video) {
  const out = [-1, -1, -1];
  try {
    const q = video.getVideoPlaybackQuality && video.getVideoPlaybackQuality();
    if (q && q.totalVideoFrames > 0) { out[0] = q.droppedVideoFrames; out[1] = q.totalVideoFrames; }
    const h = video.__lmHls;
    if (h && h.bandwidthEstimate > 0) out[2] = h.bandwidthEstimate;
  } catch (e) {}
  return out;
}

// The sound tracks inside the loaded file, as "1en": is it on, then its
// language. Only LG TVs and Safari have this list.
export function lm_audio_tracks(video) {
  const list = video.audioTracks, out = [];
  for (let i = 0; list && i < list.length; i++) out.push((list[i].enabled ? '1' : '0') + (list[i].language || ''));
  return out;
}

// Turns one of them on and the others off, then reads the list back: setting
// `enabled` never throws, even when the player ignores it.
export function lm_select_audio(video, at) {
  const list = video.audioTracks;
  if (!list || at >= list.length) return false;
  for (let i = 0; i < list.length; i++) list[i].enabled = i === at;
  for (let i = 0; i < list.length; i++) if (list[i].enabled !== (i === at)) return false;
  return true;
}

"#)]
    extern "C" {
        pub fn lm_attach(
            video: &web_sys::HtmlVideoElement,
            url: &str,
            is_hls: bool,
            device_hls: bool,
            opens_at_place: bool,
            hls_url: &str,
            hls_worker: Option<String>,
            start: f64,
        ) -> js_sys::Promise;
        pub fn lm_detach(video: &web_sys::HtmlVideoElement);
        pub fn lm_position(video: &web_sys::HtmlVideoElement) -> f64;
        pub fn lm_seek(video: &web_sys::HtmlVideoElement, seconds: f64);
        pub fn lm_fullscreen(video: &web_sys::HtmlVideoElement, mode: u8);
        pub fn lm_pip_supported(video: &web_sys::HtmlVideoElement) -> bool;
        pub fn lm_pip(video: &web_sys::HtmlVideoElement);
        pub fn lm_pip_active(video: &web_sys::HtmlVideoElement) -> bool;
        pub fn lm_stats(video: &web_sys::HtmlVideoElement) -> Vec<f64>;
        pub fn lm_audio_tracks(video: &web_sys::HtmlVideoElement) -> js_sys::Array;
        pub fn lm_select_audio(video: &web_sys::HtmlVideoElement, at: u32) -> bool;
        pub fn lm_pgs(
            video: &web_sys::HtmlVideoElement,
            url: &str,
            pgs_url: &str,
            pgs_worker: Option<String>,
        ) -> js_sys::Promise;
        pub fn lm_pgs_clear(video: &web_sys::HtmlVideoElement);
        pub fn lm_pgs_delay(video: &web_sys::HtmlVideoElement, seconds: f64);
    }
}
