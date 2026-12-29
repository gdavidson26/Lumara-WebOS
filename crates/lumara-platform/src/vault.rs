//! Platform secret storage behind `lumara_secure::vault::SecretStore`.
//!
//! **Web and TVs:** tokens are encrypted with AES-GCM-256 using a WebCrypto key
//! created with `extractable: false`. The key object lives in IndexedDB; the
//! browser can use it to encrypt/decrypt but no script (including ours) can
//! read its bytes, so copying localStorage off the device yields nothing
//! usable. Ciphertext + IV are stored in localStorage.
//!
//! WebCrypto only exists in *secure contexts* (https, localhost, and packaged
//! TV apps loaded from file://). On a plain-http page (e.g. a TV browser
//! testing a LAN build) [`default_vault`] falls back to memory-only storage, so
//! the user simply signs in again next time instead of the token being stored
//! unencrypted, unless the person opts in (below).
//!
//! **Opt-in plain storage (plain-http pages only):** a server reached as
//! `http://192.168.1.20:8096` is not a secure context, so there is no WebCrypto
//! and the vault above can't exist. Lumara used to make people sign in at every
//! visit there; the stock Jellyfin app instead keeps its token unencrypted in
//! localStorage. The sign-in screen now offers "Keep me signed in on this
//! device", off by default and explained in one line. Only when it's ticked
//! does the token go into [`PlainVault`], unencrypted. It never applies on
//! https: [`plain_vault`] returns `None` whenever the encrypted vault works.
//! (On plain http every request already carries the token in cleartext, so
//! storing it at rest adds less exposure than it would on https.)
//!
//! **Native:** memory only for now; the Android Keystore arrives in Phase 9.

use lumara_core::http::BoxFuture;
use lumara_secure::vault::{MemoryVault, SecretStore, VaultError};

use crate::storage::KeyValueStore;

/// The best available vault on this platform.
pub fn default_vault() -> Box<dyn SecretStore> {
    #[cfg(target_arch = "wasm32")]
    {
        if web::vault_available() {
            return Box::new(web::WebVault);
        }
    }
    Box::new(MemoryVault::default())
}

/// The opt-in unencrypted store, offered only where the encrypted vault is
/// unavailable (plain-http web pages). `None` everywhere else, so nothing can
/// write a plain token on https or on platforms with real secure storage.
pub fn plain_vault() -> Option<PlainVault> {
    #[cfg(target_arch = "wasm32")]
    {
        if !web::vault_available() {
            return Some(PlainVault::new(crate::storage::default_store()));
        }
    }
    None
}

/// Unencrypted secrets in the key-value store, for people who asked to stay
/// signed in on a plain-http page (see the module notes). Values sit under
/// `lumara.vault.plain.<name>`; an index of names lets "Forget saved sign-ins"
/// remove every one without enumerating localStorage.
pub struct PlainVault {
    store: Box<dyn KeyValueStore>,
}

/// Prefix for plain entries; distinct from the encrypted vault's `lumara.vault.`
/// ciphertext keys so the two can never be confused.
const PLAIN_PREFIX: &str = "lumara.vault.plain.";
/// The names currently stored, one per line (names are vault keys such as
/// `token:<server>:<user>`, which never contain a line break).
const PLAIN_INDEX: &str = "lumara.vault.plain-index";

impl PlainVault {
    /// Wraps a key-value store.
    pub fn new(store: Box<dyn KeyValueStore>) -> Self {
        Self { store }
    }

    fn index(&self) -> Vec<String> {
        self.store
            .get(PLAIN_INDEX)
            .map(|j| {
                j.lines()
                    .filter(|l| !l.is_empty())
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default()
    }

    fn write_index(&self, names: &[String]) {
        if names.is_empty() {
            self.store.remove(PLAIN_INDEX);
        } else {
            let _ = self.store.set(
                PLAIN_INDEX,
                &names.join(
                    "
",
                ),
            );
        }
    }

    /// Deletes every saved entry. Returns how many there were.
    pub fn clear(&self) -> usize {
        let names = self.index();
        for n in &names {
            self.store.remove(&format!("{PLAIN_PREFIX}{n}"));
        }
        self.store.remove(PLAIN_INDEX);
        names.len()
    }

    /// How many entries are saved.
    pub fn len(&self) -> usize {
        self.index().len()
    }

    /// Whether nothing is saved.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

// Deliberately no Debug derive: never print what's inside.
impl std::fmt::Debug for PlainVault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PlainVault(..)")
    }
}

impl SecretStore for PlainVault {
    fn put(&self, name: &str, secret: &str) -> BoxFuture<'_, Result<(), VaultError>> {
        let ok = self.store.set(&format!("{PLAIN_PREFIX}{name}"), secret);
        if ok {
            let mut names = self.index();
            if !names.iter().any(|n| n == name) {
                names.push(name.to_string());
                self.write_index(&names);
            }
        }
        Box::pin(async move {
            if ok {
                Ok(())
            } else {
                Err(VaultError::Failed("storage refused the write".into()))
            }
        })
    }
    fn get(&self, name: &str) -> BoxFuture<'_, Result<Option<String>, VaultError>> {
        let v = self.store.get(&format!("{PLAIN_PREFIX}{name}"));
        Box::pin(async move { Ok(v) })
    }
    fn delete(&self, name: &str) -> BoxFuture<'_, Result<(), VaultError>> {
        self.store.remove(&format!("{PLAIN_PREFIX}{name}"));
        let mut names = self.index();
        names.retain(|n| n != name);
        self.write_index(&names);
        Box::pin(async { Ok(()) })
    }
    fn is_persistent(&self) -> bool {
        true
    }
}

#[cfg(target_arch = "wasm32")]
mod web {
    use lumara_core::http::BoxFuture;
    use lumara_secure::vault::{SecretStore, VaultError};
    use wasm_bindgen::prelude::*;
    use wasm_bindgen_futures::JsFuture;

    // Thin JS shim over WebCrypto + IndexedDB (platform APIs Rust can't reach
    // without a lot of callback plumbing). Kept to the bare minimum; all policy
    // stays in Rust. esbuild lowers the syntax for Chromium 68.
    #[wasm_bindgen(inline_js = r#"
const DB = 'lumara-vault', STORE = 'keys', MASTER = 'master', PREFIX = 'lumara.vault.';
function openDb() {
  return new Promise(function (resolve, reject) {
    var r = indexedDB.open(DB, 1);
    r.onupgradeneeded = function () { r.result.createObjectStore(STORE); };
    r.onsuccess = function () { resolve(r.result); };
    r.onerror = function () { reject(r.error); };
  });
}
function idb(db, mode, fn) {
  return new Promise(function (resolve, reject) {
    var tx = db.transaction(STORE, mode);
    var req = fn(tx.objectStore(STORE));
    req.onsuccess = function () { resolve(req.result); };
    req.onerror = function () { reject(req.error); };
  });
}
async function masterKey() {
  var db = await openDb();
  var key = await idb(db, 'readonly', function (s) { return s.get(MASTER); });
  if (!key) {
    // extractable = false: the key can be used, never exported.
    key = await crypto.subtle.generateKey({ name: 'AES-GCM', length: 256 }, false, ['encrypt', 'decrypt']);
    await idb(db, 'readwrite', function (s) { return s.put(key, MASTER); });
  }
  return key;
}
function b64(bytes) { var s = ''; for (var i = 0; i < bytes.length; i++) s += String.fromCharCode(bytes[i]); return btoa(s); }
function unb64(text) { var s = atob(text); var out = new Uint8Array(s.length); for (var i = 0; i < s.length; i++) out[i] = s.charCodeAt(i); return out; }

export function vault_available() {
  return !!(self.isSecureContext && self.crypto && self.crypto.subtle && self.indexedDB && self.localStorage);
}
export async function vault_put(name, secret) {
  var key = await masterKey();
  var iv = crypto.getRandomValues(new Uint8Array(12));
  var ct = await crypto.subtle.encrypt({ name: 'AES-GCM', iv: iv }, key, new TextEncoder().encode(secret));
  localStorage.setItem(PREFIX + name, b64(iv) + '.' + b64(new Uint8Array(ct)));
}
export async function vault_get(name) {
  var stored = localStorage.getItem(PREFIX + name);
  if (!stored) return null;
  try {
    var parts = stored.split('.');
    var key = await masterKey();
    var pt = await crypto.subtle.decrypt({ name: 'AES-GCM', iv: unb64(parts[0]) }, key, unb64(parts[1]));
    return new TextDecoder().decode(pt);
  } catch (e) {
    // Key was cleared or data tampered with: treat as signed out.
    localStorage.removeItem(PREFIX + name);
    return null;
  }
}
export function vault_delete(name) {
  localStorage.removeItem(PREFIX + name);
}
"#)]
    extern "C" {
        pub(super) fn vault_available() -> bool;
        #[wasm_bindgen(catch)]
        fn vault_put(name: &str, secret: &str) -> Result<js_sys::Promise, JsValue>;
        #[wasm_bindgen(catch)]
        fn vault_get(name: &str) -> Result<js_sys::Promise, JsValue>;
        fn vault_delete(name: &str);
    }

    fn fail(e: JsValue) -> VaultError {
        // Error text from the browser never contains the secret itself.
        VaultError::Failed(e.as_string().unwrap_or_else(|| "vault error".into()))
    }

    /// WebCrypto-backed vault.
    pub(super) struct WebVault;

    impl SecretStore for WebVault {
        fn put(&self, name: &str, secret: &str) -> BoxFuture<'_, Result<(), VaultError>> {
            let p = vault_put(name, secret);
            Box::pin(async move {
                JsFuture::from(p.map_err(fail)?).await.map_err(fail)?;
                Ok(())
            })
        }
        fn get(&self, name: &str) -> BoxFuture<'_, Result<Option<String>, VaultError>> {
            let p = vault_get(name);
            Box::pin(async move {
                let v = JsFuture::from(p.map_err(fail)?).await.map_err(fail)?;
                Ok(v.as_string())
            })
        }
        fn delete(&self, name: &str) -> BoxFuture<'_, Result<(), VaultError>> {
            vault_delete(name);
            Box::pin(async { Ok(()) })
        }
        fn is_persistent(&self) -> bool {
            true
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::MemoryStore;

    fn block_on<F: std::future::Future>(f: F) -> F::Output {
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
    fn plain_vault_round_trip_and_clear() {
        let v = PlainVault::new(Box::new(MemoryStore::default()));
        assert!(v.is_empty());
        block_on(v.put("token:s:a", "t1")).unwrap();
        block_on(v.put("token:s:b", "t2")).unwrap();
        block_on(v.put("token:s:a", "t3")).unwrap();
        assert_eq!(v.len(), 2);
        assert_eq!(block_on(v.get("token:s:a")).unwrap().as_deref(), Some("t3"));
        block_on(v.delete("token:s:a")).unwrap();
        assert_eq!(block_on(v.get("token:s:a")).unwrap(), None);
        assert_eq!(v.len(), 1);
        assert_eq!(v.clear(), 1);
        assert_eq!(block_on(v.get("token:s:b")).unwrap(), None);
        assert!(v.is_empty());
    }

    #[test]
    fn debug_hides_contents() {
        let v = PlainVault::new(Box::new(MemoryStore::default()));
        block_on(v.put("token:s:a", "secret-token")).unwrap();
        assert!(!format!("{v:?}").contains("secret"));
    }

    #[test]
    fn no_plain_vault_off_the_web() {
        assert!(plain_vault().is_none());
    }
}
