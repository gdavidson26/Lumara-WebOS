//! # lumara-emby
//!
//! Adapter that implements `lumara_core`'s `MediaServer` trait for **Emby**.
//! Built in **Phase 6**, after Jellyfin.
//!
//! Emby and Jellyfin share an API ancestry, so most request shapes match. The
//! differences live in a small, explicit quirks layer here rather than as
//! `if emby { .. }` branches inside the Jellyfin adapter. Known example: Emby
//! still expects the `api_key` query parameter where Jellyfin 12 uses `ApiKey`.
