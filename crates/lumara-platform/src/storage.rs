//! Key-value storage for **non-secret** data (settings, layout, caches).
//!
//! Never store tokens or passwords here. Those go through the encrypted vault
//! in `lumara-secure` (Phase 2). Browser localStorage in particular is readable
//! by anything running in the app's origin.

use std::cell::RefCell;
use std::collections::HashMap;

/// A simple string key-value store.
pub trait KeyValueStore {
    /// Reads a value.
    fn get(&self, key: &str) -> Option<String>;
    /// Writes a value. Returns `false` if the platform refused (e.g. quota full).
    fn set(&self, key: &str, value: &str) -> bool;
    /// Deletes a value.
    fn remove(&self, key: &str);
}

/// In-memory store. Used on native targets until each shell supplies real
/// persistence, and in tests.
#[derive(Debug, Default)]
pub struct MemoryStore(RefCell<HashMap<String, String>>);

impl KeyValueStore for MemoryStore {
    fn get(&self, key: &str) -> Option<String> {
        self.0.borrow().get(key).cloned()
    }
    fn set(&self, key: &str, value: &str) -> bool {
        self.0
            .borrow_mut()
            .insert(key.to_string(), value.to_string());
        true
    }
    fn remove(&self, key: &str) {
        self.0.borrow_mut().remove(key);
    }
}

/// Browser `localStorage`, used on webOS, Tizen, Vega and desktop browsers.
///
/// Packaged TV apps get their own storage area per app id, so Lumara's data is
/// not shared with other apps on the TV.
#[cfg(target_arch = "wasm32")]
#[derive(Debug, Default)]
pub struct LocalStorage;

#[cfg(target_arch = "wasm32")]
impl LocalStorage {
    fn storage() -> Option<web_sys::Storage> {
        web_sys::window()?.local_storage().ok().flatten()
    }
}

#[cfg(target_arch = "wasm32")]
impl KeyValueStore for LocalStorage {
    fn get(&self, key: &str) -> Option<String> {
        Self::storage()?.get_item(key).ok().flatten()
    }
    fn set(&self, key: &str, value: &str) -> bool {
        Self::storage().is_some_and(|s| s.set_item(key, value).is_ok())
    }
    fn remove(&self, key: &str) {
        if let Some(s) = Self::storage() {
            let _ = s.remove_item(key);
        }
    }
}

/// The default store for the current target.
pub fn default_store() -> Box<dyn KeyValueStore> {
    #[cfg(target_arch = "wasm32")]
    {
        Box::new(LocalStorage)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        Box::new(MemoryStore::default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_store_round_trip() {
        let s = MemoryStore::default();
        assert!(s.set("a", "1"));
        assert_eq!(s.get("a").as_deref(), Some("1"));
        s.remove("a");
        assert_eq!(s.get("a"), None);
    }
}
