//! Kid profiles on this device, behind a device PIN.
//!
//! A parent marks a saved account as a kid profile on this device. While that
//! account is active, Lumara hides Settings, Discover, Requests and the Server
//! screen, and asks for the PIN before anything that leaves the profile:
//! opening those screens, the Accounts screen (switching profiles, signing
//! out). The right PIN unlocks for [`UNLOCK_MINUTES`] or until another account
//! becomes active. While nobody is signed in (the profile screen at start-up),
//! a device with a kid profile asks for the PIN before anyone else's profile.
//!
//! Everything here is device-local (user decision 2026-11-23): Jellyfin 10.9+
//! has no server PIN, and what a kid can watch is set by the parental controls
//! on their Jellyfin account, which the server enforces whatever this lock
//! does. The PIN is stored as a salted hash ([`lumara_secure::pin`]); the
//! wrong-try back-off is stored with it, so reloading doesn't reset it.

use dioxus::prelude::*;
use lumara_secure::pin;
use serde::{Deserialize, Serialize};

use crate::session::{Account, Connection};

/// Where the kid-profile data lives in the device's key-value store.
const KEY: &str = "lumara.kids.v1";

/// How long the right PIN unlocks a kid profile.
pub const UNLOCK_MINUTES: i64 = 10;

/// The stored PIN: never the PIN itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct StoredPin {
    /// Random salt, hex.
    salt: String,
    /// PBKDF2-HMAC-SHA256 of the PIN, hex.
    hash: String,
    /// Rounds used (kept so a later change of [`pin::ITERATIONS`] still checks old PINs).
    iterations: u32,
}

/// Everything kept on the device.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Doc {
    #[serde(default)]
    pin: Option<StoredPin>,
    /// Kid profiles, by [`Account::key`].
    #[serde(default)]
    kids: Vec<String>,
    /// Wrong tries in a row.
    #[serde(default)]
    failures: u32,
    /// No tries until this time (Unix seconds).
    #[serde(default)]
    wait_until: i64,
}

/// What happened when someone entered a PIN.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unlock {
    /// Right PIN.
    Opened,
    /// Wrong PIN; this many tries are left before a wait (0 = the wait starts now).
    Wrong {
        /// Tries left before the next wait.
        left: u32,
    },
    /// Too many wrong tries: wait this many seconds.
    Wait(u64),
}

/// Why a new PIN wasn't saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PinError {
    /// Not 4 to 8 digits.
    Invalid,
    /// The device has no secure random source for a salt.
    NoRandom,
    /// Storage refused the write.
    NotSaved,
}

/// The kid-profile lock (a context, see [`use_kids`]).
#[derive(Clone, Copy)]
pub struct KidLock {
    doc: Signal<Doc>,
    /// The account unlocked with the PIN, and until when (Unix seconds).
    unlocked: Signal<Option<(String, i64)>>,
    conn: Connection,
}

impl KidLock {
    /// Loads what's stored on this device.
    pub fn init(conn: Connection) -> Self {
        let doc = lumara_platform::storage::default_store()
            .get(KEY)
            .and_then(|s| serde_json::from_str::<Doc>(&s).ok())
            .unwrap_or_default();
        Self {
            doc: Signal::new(doc),
            unlocked: Signal::new(None),
            conn,
        }
    }

    fn save(&self, doc: &Doc) -> bool {
        serde_json::to_string(doc)
            .map(|json| lumara_platform::storage::default_store().set(KEY, &json))
            .unwrap_or(false)
    }

    /// Whether `account` is a kid profile on this device.
    pub fn is_kid(&self, account: &Account) -> bool {
        self.doc.read().kids.contains(&account.key())
    }

    /// Whether a PIN is set on this device.
    pub fn has_pin(&self) -> bool {
        self.doc.read().pin.is_some()
    }

    /// What the PIN guards right now, as the key an unlock is stored under:
    /// the active kid profile, or, while nobody is signed in, a device that
    /// has one. Without the second, restarting Lumara and choosing a parent
    /// on the profile screen would be a way around the PIN.
    fn guarding(&self) -> Option<String> {
        match &*self.conn.active.read() {
            Some(active) => self.is_kid(active).then(|| active.key()),
            None => (self.has_pin() && self.conn.accounts.read().iter().any(|a| self.is_kid(a)))
                .then(String::new),
        }
    }

    /// Whether the PIN is needed right now: the screens behind it stay
    /// closed, and so do the other profiles.
    pub fn locked(&self) -> bool {
        let Some(guarding) = self.guarding() else {
            return false;
        };
        let now = crate::time::now_unix();
        !matches!(&*self.unlocked.read(), Some((key, until)) if *key == guarding && now < *until)
    }

    /// Whether the active account is a kid profile (locked or not).
    pub fn active_is_kid(&self) -> bool {
        self.conn
            .active
            .read()
            .as_ref()
            .is_some_and(|a| self.is_kid(a))
    }

    /// Checks `entered` and, if right, unlocks what the PIN guards.
    pub fn try_unlock(&mut self, entered: &str) -> Unlock {
        let now = crate::time::now_unix();
        let mut doc = self.doc.peek().clone();
        if doc.wait_until > now {
            return Unlock::Wait((doc.wait_until - now) as u64);
        }
        let Some(stored) = doc.pin.clone() else {
            // No PIN means nothing to guard with; a kid profile can't be set without one.
            return Unlock::Opened;
        };
        let ok = match (pin::from_hex(&stored.salt), pin::from_hex(&stored.hash)) {
            (Some(salt), Some(hash)) => {
                pin::valid_pin(entered) && pin::verify_pin(entered, &salt, stored.iterations, &hash)
            }
            _ => false,
        };
        if ok {
            doc.failures = 0;
            doc.wait_until = 0;
            self.save(&doc);
            self.doc.set(doc);
            if let Some(guarding) = self.guarding() {
                let until = now + UNLOCK_MINUTES * 60;
                self.unlocked.set(Some((guarding, until)));
                self.relock_at(until);
            }
            return Unlock::Opened;
        }
        doc.failures = doc.failures.saturating_add(1);
        let wait = pin::wait_after(doc.failures);
        doc.wait_until = if wait > 0 { now + wait as i64 } else { 0 };
        let left = pin::FREE_TRIES.saturating_sub(doc.failures);
        self.save(&doc);
        self.doc.set(doc);
        if wait > 0 {
            Unlock::Wait(wait)
        } else {
            Unlock::Wrong { left }
        }
    }

    /// Re-renders the guarded screens when the unlock runs out, so a parent
    /// who walks away doesn't leave Settings open for the kid. Runs outside
    /// any screen's scope, since the screen that unlocked may close first.
    fn relock_at(&self, until: i64) {
        let mut unlocked = self.unlocked;
        dioxus::core::spawn_forever(async move {
            let secs = (until - crate::time::now_unix()).max(0) as u64;
            crate::time::sleep(std::time::Duration::from_secs(secs + 1)).await;
            if matches!(&*unlocked.peek(), Some((_, u)) if *u == until) {
                unlocked.set(None);
            }
        });
    }

    /// Locks the active kid profile again now.
    pub fn lock_now(&mut self) {
        self.unlocked.set(None);
    }

    /// Sets or changes the PIN.
    pub fn set_pin(&mut self, new_pin: &str) -> Result<(), PinError> {
        if !pin::valid_pin(new_pin) {
            return Err(PinError::Invalid);
        }
        let salt = lumara_platform::device::random_bytes::<16>().ok_or(PinError::NoRandom)?;
        let hash = pin::hash_pin(new_pin, &salt, pin::ITERATIONS);
        let mut doc = self.doc.peek().clone();
        doc.pin = Some(StoredPin {
            salt: pin::to_hex(&salt),
            hash: pin::to_hex(&hash),
            iterations: pin::ITERATIONS,
        });
        doc.failures = 0;
        doc.wait_until = 0;
        if !self.save(&doc) {
            return Err(PinError::NotSaved);
        }
        self.doc.set(doc);
        Ok(())
    }

    /// Marks `account` as a kid profile on this device, or not. Turning it on
    /// needs a PIN first (returns `false` without one, or if storage refused).
    pub fn set_kid(&mut self, account: &Account, on: bool) -> bool {
        let mut doc = self.doc.peek().clone();
        if on && doc.pin.is_none() {
            return false;
        }
        let key = account.key();
        doc.kids.retain(|k| *k != key);
        if on {
            doc.kids.push(key);
        }
        if !self.save(&doc) {
            return false;
        }
        self.doc.set(doc);
        true
    }
}

/// The kid-profile lock from context.
pub fn use_kids() -> KidLock {
    use_context::<KidLock>()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stored_doc_round_trips_and_tolerates_old_shapes() {
        let doc = Doc {
            pin: Some(StoredPin {
                salt: "00ff".into(),
                hash: "abcd".into(),
                iterations: 10,
            }),
            kids: vec!["srv:user".into()],
            failures: 2,
            wait_until: 0,
        };
        let json = serde_json::to_string(&doc).unwrap();
        // Never the PIN, only salt and hash.
        assert!(!json.contains("pin\":\"") && json.contains("\"salt\":\"00ff\""));
        assert_eq!(serde_json::from_str::<Doc>(&json).unwrap(), doc);
        assert_eq!(serde_json::from_str::<Doc>("{}").unwrap(), Doc::default());
    }
}
