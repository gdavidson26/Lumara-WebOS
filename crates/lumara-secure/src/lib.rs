//! # lumara-secure
//!
//! Security building blocks shared by every platform.
//!
//! - [`vault`]: the [`vault::SecretStore`] trait for access tokens. Platforms
//!   provide the backing store (`lumara-platform`): WebCrypto AES-GCM with a
//!   *non-extractable* key on the web and TVs, Android Keystore later. Only
//!   access tokens are stored, never passwords.
//! - [`pin`]: the device PIN behind kid profiles (salted PBKDF2 hash, wrong-try
//!   back-off). It guards the device only; content limits stay on the server.
//! - [`redact`]: masks tokens, API keys, passwords and server addresses before
//!   anything is logged, shown in the dev panel or exported, in dev builds too.
//!
//! The transport policy (HTTPS for public hosts, HTTP only on the LAN, and the
//! egress allowlist) lives in `lumara_core::http`, next to the client it guards.

pub mod pin;
pub mod redact;
pub mod vault;
