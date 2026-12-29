//! A stable, random identifier for this installation.
//!
//! Jellyfin ties each access token to a device id, and only allows one token
//! per device id. So Lumara keeps one random id per installation (generated
//! once, stored in key-value storage), and derives a per-user id from it when
//! signing in, as Jellyfin's client guide recommends:
//! <https://gist.github.com/nielsvanvelzen/ea047d9028f676185832e51ffaf12a6f>
//!
//! The id is random, not derived from hardware, so it can't be used to
//! fingerprint the device and resets if app data is cleared.

use crate::storage::KeyValueStore;

const KEY: &str = "lumara.device_id";

/// Returns this installation's device id, creating it on first use.
pub fn device_id(store: &dyn KeyValueStore) -> String {
    if let Some(id) = store.get(KEY).filter(|s| s.len() == 32) {
        return id;
    }
    let id = random_hex_32();
    let _ = store.set(KEY, &id);
    id
}

/// Per-user device id: the installation id plus a hash of the user name, so
/// several people can sign in on one device. Hashing keeps quotes or other
/// header-breaking characters in user names out of the Authorization header.
pub fn user_device_id(device_id: &str, user_name: &str) -> String {
    format!(
        "{device_id}-{:016x}",
        fnv1a64(user_name.to_lowercase().as_bytes())
    )
}

/// FNV-1a: tiny, stable, non-cryptographic hash (good enough to separate user
/// names; it doesn't protect anything).
fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bytes {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

/// `N` random bytes from the platform's secure source (WebCrypto on the web),
/// or `None` if there is none. For salts; callers must not fall back to
/// anything weaker.
pub fn random_bytes<const N: usize>() -> Option<[u8; N]> {
    let mut bytes = [0u8; N];
    getrandom::fill(&mut bytes).ok()?;
    Some(bytes)
}

fn random_hex_32() -> String {
    let mut bytes = [0u8; 16];
    if getrandom::fill(&mut bytes).is_err() {
        // Extremely unlikely (no randomness source). Fall back to the clock so
        // the app still works; the id isn't security-sensitive.
        let t = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        bytes.copy_from_slice(&t.to_le_bytes());
    }
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::MemoryStore;

    #[test]
    fn device_id_is_stable_and_random_looking() {
        let s = MemoryStore::default();
        let a = device_id(&s);
        assert_eq!(a.len(), 32);
        assert_eq!(device_id(&s), a);
        assert_ne!(device_id(&MemoryStore::default()), a);
    }

    #[test]
    fn user_ids_differ_per_user_and_ignore_case() {
        let d = "0".repeat(32);
        assert_ne!(user_device_id(&d, "alice"), user_device_id(&d, "bob"));
        assert_eq!(user_device_id(&d, "Alice"), user_device_id(&d, "alice"));
        assert!(!user_device_id(&d, "a\"b").contains('"'));
    }
}
