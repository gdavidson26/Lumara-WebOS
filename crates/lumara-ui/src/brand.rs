//! Lumara's logo files, by address (see `assets/brand/README.md`).
//!
//! Lumara Web fetches them from its own server through Dioxus' asset system.
//! A TV package holds copies instead, put there by `cargo xtask web-tv`, whose
//! `IMAGES` table must list every `PACKAGED_` path here (a test checks it).

use dioxus::prelude::*;
use lumara_platform::boot::SplashArt;

static MARK_96: Asset = asset!("/assets/brand/lumara-mark-96.png");
static MARK_192: Asset = asset!("/assets/brand/lumara-mark-192.webp");
static SPLASH_PLATE: Asset = asset!("/assets/brand/lumara-splash-plate.webp");
static PAGE_PLATE: Asset = asset!("/assets/brand/lumara-page-plate.webp");
static SPLASH_MARK: Asset = asset!("/assets/brand/lumara-splash-mark.webp");
static SPLASH_WORD: Asset = asset!("/assets/brand/lumara-splash-word.webp");

// Where a TV package has the same files.
const PACKAGED_MARK_96: &str = "brand/lumara-mark-96.png";
const PACKAGED_MARK_192: &str = "brand/lumara-mark-192.webp";
const PACKAGED_SPLASH_PLATE: &str = "brand/lumara-splash-plate.webp";
const PACKAGED_PAGE_PLATE: &str = "brand/lumara-page-plate.webp";
const PACKAGED_SPLASH_MARK: &str = "brand/lumara-splash-mark.webp";
const PACKAGED_SPLASH_WORD: &str = "brand/lumara-splash-word.webp";

fn address(asset: &Asset, packaged: &str) -> String {
    if lumara_platform::packaged::is_packaged() {
        packaged.to_string()
    } else {
        asset.to_string()
    }
}

/// The L beside the name in the top bar (96 px tall, shown at about 1.75rem).
pub fn topbar_mark() -> String {
    address(&MARK_96, PACKAGED_MARK_96)
}

/// The L above the server, profile and sign-in screens (sharp up to 3x).
pub fn entry_mark() -> String {
    address(&MARK_192, PACKAGED_MARK_192)
}

/// The splash art without the logo, also the background of those screens.
pub fn splash_plate() -> String {
    address(&SPLASH_PLATE, PACKAGED_SPLASH_PLATE)
}

/// The same art as faint as it is behind a page, on the Dark theme's color.
pub fn page_plate() -> String {
    address(&PAGE_PLATE, PACKAGED_PAGE_PLATE)
}

/// The splash in layers, for the animation that leaves it.
pub fn splash_art() -> SplashArt {
    SplashArt {
        plate: splash_plate(),
        mark: address(&SPLASH_MARK, PACKAGED_SPLASH_MARK),
        word: address(&SPLASH_WORD, PACKAGED_SPLASH_WORD),
    }
}
