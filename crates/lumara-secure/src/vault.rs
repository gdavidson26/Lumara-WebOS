//! The secret vault: where access tokens live.
//!
//! Rules (CLAUDE.md §9):
//! - Only access tokens go in here. Passwords are never stored anywhere.
//! - Platform implementations must encrypt at rest with a key the app can use
//!   but not read out. On the web that's a WebCrypto AES-GCM key created with
//!   `extractable: false` and kept in IndexedDB. If a platform can't do that
//!   (e.g. a TV browser opened over plain `http://`, which isn't a secure
//!   context), it must report [`VaultError::Unavailable`] so the app keeps the
//!   token in memory for the session only, instead of storing it weakly.
//! - The one exception is explicit consent: on a plain-http web page the
//!   sign-in screen offers "Keep me signed in on this device" (off by default,
//!   with a one-line warning). Only then does the platform's opt-in plain store
//!   (`lumara_platform::vault::PlainVault`) keep the token unencrypted, the way
//!   the stock Jellyfin web app always does. Never on https.

use std::cell::RefCell;
use std::collections::HashMap;

use lumara_core::http::BoxFuture;
use thiserror::Error;

/// Why a vault operation failed.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum VaultError {
    /// Secure storage isn't available here; tokens stay in memory only.
    #[error(
        "Secure storage isn't available on this device, so you'll need to sign in again next time."
    )]
    Unavailable,
    /// Storage exists but the operation failed (quota, corrupted data...).
    #[error("Couldn't access secure storage.")]
    Failed(String),
}

/// Stores small secrets (access tokens) by name.
pub trait SecretStore {
    /// Saves `secret` under `name`, replacing any previous value.
    fn put(&self, name: &str, secret: &str) -> BoxFuture<'_, Result<(), VaultError>>;
    /// Reads the secret saved under `name`.
    fn get(&self, name: &str) -> BoxFuture<'_, Result<Option<String>, VaultError>>;
    /// Deletes the secret saved under `name` (no-op if absent).
    fn delete(&self, name: &str) -> BoxFuture<'_, Result<(), VaultError>>;
    /// Whether secrets survive an app restart. `false` for the memory fallback.
    fn is_persistent(&self) -> bool;
}

/// Vault key for a user's token on a server.
pub fn token_key(server_id: &str, user_id: &str) -> String {
    format!("token:{server_id}:{user_id}")
}

/// In-memory secrets: lost when the app closes. Used when no secure store is
/// available, on native targets until their shells provide one, and in tests.
#[derive(Debug, Default)]
pub struct MemoryVault(RefCell<HashMap<String, String>>);

impl SecretStore for MemoryVault {
    fn put(&self, name: &str, secret: &str) -> BoxFuture<'_, Result<(), VaultError>> {
        self.0
            .borrow_mut()
            .insert(name.to_string(), secret.to_string());
        Box::pin(async { Ok(()) })
    }
    fn get(&self, name: &str) -> BoxFuture<'_, Result<Option<String>, VaultError>> {
        let v = self.0.borrow().get(name).cloned();
        Box::pin(async move { Ok(v) })
    }
    fn delete(&self, name: &str) -> BoxFuture<'_, Result<(), VaultError>> {
        self.0.borrow_mut().remove(name);
        Box::pin(async { Ok(()) })
    }
    fn is_persistent(&self) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Minimal executor for tests: the memory vault's futures are immediately ready.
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
    fn memory_vault_round_trip() {
        let v = MemoryVault::default();
        let k = token_key("srv", "usr");
        assert_eq!(block_on(v.put(&k, "t")), Ok(()));
        assert_eq!(block_on(v.get(&k)), Ok(Some("t".to_string())));
        assert_eq!(block_on(v.delete(&k)), Ok(()));
        assert_eq!(block_on(v.get(&k)), Ok(None));
        assert!(!v.is_persistent());
    }
}
