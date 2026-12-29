//! Scores from several sources and awards, from the Companion plugin. Drawn in
//! [`super::about`]. The plugin also says where a title is streaming; that isn't
//! shown, since everything with this page is on the person's own server.

use dioxus::prelude::*;
use lumara_core::companion::Ratings;

use crate::companion::use_companion;
use crate::session::use_connection;

/// Ratings and awards for a title (episodes use their show's); `None`
/// while loading, without the plugin, or when the admin set no source up.
pub fn use_ratings(item_id: &str) -> Option<Ratings> {
    let companion = use_companion();
    let conn = use_connection();
    let id = item_id.to_string();
    let loaded = use_resource(move || {
        let id = id.clone();
        // Refetches once the plugin check finishes.
        let available = *companion.available.read();
        async move {
            if !available {
                return None;
            }
            conn.server()?.ratings(&id).await.ok()
        }
    });
    loaded.read().clone().flatten()
}
