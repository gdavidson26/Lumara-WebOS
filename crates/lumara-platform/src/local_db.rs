//! On-device document store for data that must never leave the device and
//! may be larger than `localStorage` likes (the taste engine's profile).
//!
//! **Web and TVs:** IndexedDB, database `lumara-local`, object store `docs`,
//! one string value per key. IndexedDB is per origin (per app id on packaged
//! TV apps), survives restarts, and allows far more than localStorage's ~5 MB
//! shared limit; it also works on plain-http pages, unlike WebCrypto.
//!
//! **Native / tests:** an in-memory map, until Android adds SQLite (Phase 11).
//!
//! If IndexedDB can't be opened (some private-browsing modes refuse it), the
//! same in-memory map is used for the session, so the app keeps working and
//! simply forgets on reload. Nothing here ever touches the network.

use std::cell::RefCell;
use std::collections::BTreeMap;

thread_local! {
    /// Fallback storage (native targets, tests, IndexedDB refused).
    static MEMORY: RefCell<BTreeMap<String, String>> = const { RefCell::new(BTreeMap::new()) };
}

fn mem_get(key: &str) -> Option<String> {
    MEMORY.with(|m| m.borrow().get(key).cloned())
}

fn mem_put(key: &str, value: &str) {
    MEMORY.with(|m| m.borrow_mut().insert(key.to_string(), value.to_string()));
}

fn mem_delete_prefix(prefix: &str) {
    MEMORY.with(|m| m.borrow_mut().retain(|k, _| !k.starts_with(prefix)));
}

/// Reads a document.
pub async fn get(key: &str) -> Option<String> {
    #[cfg(target_arch = "wasm32")]
    {
        if let Some(v) = web::get(key).await {
            return v;
        }
    }
    mem_get(key)
}

/// Writes a document. Returns `false` when it could only be kept in memory
/// for this session (IndexedDB refused or full).
pub async fn put(key: &str, value: &str) -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        if web::put(key, value).await {
            return true;
        }
    }
    mem_put(key, value);
    cfg!(not(target_arch = "wasm32"))
}

/// Deletes one document.
pub async fn delete(key: &str) {
    delete_prefix_exact(key, true).await;
}

/// Deletes every document whose key starts with `prefix` (erasing a kind
/// of data for every account on the device).
pub async fn delete_prefix(prefix: &str) {
    delete_prefix_exact(prefix, false).await;
}

async fn delete_prefix_exact(key: &str, exact: bool) {
    #[cfg(target_arch = "wasm32")]
    web::delete(key, exact).await;
    if exact {
        MEMORY.with(|m| m.borrow_mut().remove(key));
    } else {
        mem_delete_prefix(key);
    }
}

#[cfg(target_arch = "wasm32")]
mod web {
    use wasm_bindgen::prelude::*;
    use wasm_bindgen_futures::JsFuture;

    // Thin shim: IndexedDB's request/callback API wrapped in promises. All
    // decisions stay in Rust. esbuild lowers it for Chromium 68.
    #[wasm_bindgen(inline_js = r#"
const DB = 'lumara-local', STORE = 'docs';
var opened = null;
function openDb() {
  if (!opened) {
    opened = new Promise(function (resolve, reject) {
      if (!self.indexedDB) { reject(new Error('no indexedDB')); return; }
      var r = indexedDB.open(DB, 1);
      r.onupgradeneeded = function () { r.result.createObjectStore(STORE); };
      r.onsuccess = function () { resolve(r.result); };
      r.onerror = function () { reject(r.error); };
    });
    // A failed open is retried next time (e.g. after a blocked upgrade).
    opened.catch(function () { opened = null; });
  }
  return opened;
}
function run(mode, fn) {
  return openDb().then(function (db) {
    return new Promise(function (resolve, reject) {
      var tx = db.transaction(STORE, mode);
      var req = fn(tx.objectStore(STORE));
      tx.oncomplete = function () { resolve(req ? req.result : undefined); };
      tx.onerror = function () { reject(tx.error); };
      tx.onabort = function () { reject(tx.error); };
    });
  });
}
export function ldb_get(key) {
  return run('readonly', function (s) { return s.get(key); })
    .then(function (v) { return typeof v === 'string' ? v : null; });
}
export function ldb_put(key, value) {
  return run('readwrite', function (s) { return s.put(value, key); });
}
export function ldb_delete(key, exact) {
  return run('readwrite', function (s) {
    // '￿' sorts after every character a key can hold.
    return s.delete(exact ? key : IDBKeyRange.bound(key, key + '￿'));
  });
}
"#)]
    extern "C" {
        #[wasm_bindgen(catch)]
        fn ldb_get(key: &str) -> Result<js_sys::Promise, JsValue>;
        #[wasm_bindgen(catch)]
        fn ldb_put(key: &str, value: &str) -> Result<js_sys::Promise, JsValue>;
        #[wasm_bindgen(catch)]
        fn ldb_delete(key: &str, exact: bool) -> Result<js_sys::Promise, JsValue>;
    }

    /// `None` = IndexedDB unusable (use the fallback); `Some(v)` = its answer.
    pub(super) async fn get(key: &str) -> Option<Option<String>> {
        let p = ldb_get(key).ok()?;
        let v = JsFuture::from(p).await.ok()?;
        Some(v.as_string())
    }

    pub(super) async fn put(key: &str, value: &str) -> bool {
        match ldb_put(key, value) {
            Ok(p) => JsFuture::from(p).await.is_ok(),
            Err(_) => false,
        }
    }

    pub(super) async fn delete(key: &str, exact: bool) {
        if let Ok(p) = ldb_delete(key, exact) {
            let _ = JsFuture::from(p).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Polls a future that never actually waits (the native store is sync).
    fn block<F: std::future::Future>(f: F) -> F::Output {
        use std::task::{Context, Poll, Waker};
        let mut f = std::pin::pin!(f);
        let mut cx = Context::from_waker(Waker::noop());
        loop {
            if let Poll::Ready(v) = f.as_mut().poll(&mut cx) {
                return v;
            }
        }
    }

    #[test]
    fn round_trip_and_prefix_delete() {
        block(async {
            assert!(put("taste.v1.a", "1").await);
            assert!(put("taste.v1.b", "2").await);
            assert!(put("other", "3").await);
            assert_eq!(get("taste.v1.a").await.as_deref(), Some("1"));
            delete("taste.v1.a").await;
            assert_eq!(get("taste.v1.a").await, None);
            delete_prefix("taste.").await;
            assert_eq!(get("taste.v1.b").await, None);
            assert_eq!(get("other").await.as_deref(), Some("3"));
        });
    }
}
