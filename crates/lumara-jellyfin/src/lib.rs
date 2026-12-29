//! # lumara-jellyfin
//!
//! Jellyfin 10.11 / 12.x adapter implementing `lumara_core::server::MediaServer`.
//!
//! - [`client::JellyfinClient`]: sign-in (password and Quick Connect),
//!   libraries, home rows, browse and search, item details, seasons and
//!   episodes, and image URLs with BlurHash placeholders.
//! - [`dto`]: Jellyfin's JSON types (only what Lumara reads).
//! - [`map`]: translation into Lumara's server-neutral model.
//!
//! All requests go through `lumara_core::http::GuardedClient`, so the client
//! can only ever talk to the server it was created for. Server discovery over
//! UDP is Android-only (Phase 9): web apps can't open UDP sockets.

pub mod client;
#[allow(missing_docs)] // Field names mirror the Jellyfin API one to one.
pub mod dto;
pub mod map;

pub use client::{ClientIdentity, JellyfinClient};
