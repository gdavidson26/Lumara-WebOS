//! The "Reviews" section on a title's page: what people on this server
//! thought, with a rating out of 10 and a few optional lines, and a way to
//! write or change your own.
//!
//! Reviews are kept by the Companion plugin on the user's own server and are
//! only ever seen by people signed in to that server. Without the plugin the
//! section isn't shown at all.

use dioxus::prelude::*;
use lumara_core::companion::{MAX_REVIEW_TEXT, Review};
use lumara_core::model::MediaItem;

use crate::companion::use_companion;
use crate::components::Button;
use crate::focus::{Focusable, TextField};
use crate::i18n::t;
use crate::screens::details::long_date;
use crate::session::use_connection;

/// Reviews of `item`, plus the editor for the signed-in user's own.
#[component]
pub fn Reviews(item: MediaItem) -> Element {
    let companion = use_companion();
    let conn = use_connection();
    let item_id = item.id.clone();
    let mut list = use_resource(move || {
        let id = item_id.clone();
        // Reading `available` here refetches once the plugin check finishes.
        let available = *companion.available.read();
        async move {
            if !available {
                return None;
            }
            conn.server()?.reviews(&id).await.ok()
        }
    });
    let mut editing = use_signal(|| false);
    let mut rating = use_signal(|| 0u8);
    let mut text = use_signal(String::new);
    let mut busy = use_signal(|| false);
    let mut error = use_signal(|| None::<String>);
    let taste = crate::taste::use_taste();

    let Some(Some(reviews)) = list.read().clone() else {
        return rsx! {};
    };
    let me = conn
        .active
        .read()
        .as_ref()
        .map(|a| a.user_id.clone())
        .unwrap_or_default();
    let mine = reviews.iter().find(|r| r.is_by(&me)).cloned();
    let summary = average_line(&reviews);

    let save_id = item.id.clone();
    let save_item = item.clone();
    let delete_item = item.clone();
    let save = move |_| {
        if *busy.peek() || *rating.peek() == 0 {
            return;
        }
        let (id, r) = (save_id.clone(), *rating.peek());
        let rated = save_item.clone();
        // The plugin also enforces the limit; trimming here avoids a refusal.
        let body: String = text.peek().trim().chars().take(MAX_REVIEW_TEXT).collect();
        busy.set(true);
        spawn(async move {
            let result = match conn.server() {
                Some(server) => server.save_review(&id, r, &body).await.map(|_| ()),
                None => Ok(()),
            };
            busy.set(false);
            match result {
                Ok(()) => {
                    // A score is the strongest signal for the taste engine.
                    taste.review_changed(rated, Some(r));
                    editing.set(false);
                    error.set(None);
                    list.restart();
                }
                Err(e) => error.set(Some(crate::fault::error_text(&e))),
            }
        });
    };
    let delete_id = item.id.clone();
    let delete = move |_| {
        if *busy.peek() {
            return;
        }
        let id = delete_id.clone();
        let unrated = delete_item.clone();
        busy.set(true);
        spawn(async move {
            let result = match conn.server() {
                Some(server) => server.delete_review(&id).await,
                None => Ok(()),
            };
            busy.set(false);
            match result {
                Ok(()) => {
                    taste.review_changed(unrated, None);
                    editing.set(false);
                    error.set(None);
                    list.restart();
                }
                Err(e) => error.set(Some(crate::fault::error_text(&e))),
            }
        });
    };
    let mine_for_edit = mine.clone();
    let start_editing = move |_| {
        rating.set(mine_for_edit.as_ref().map_or(0, |r| r.rating));
        text.set(
            mine_for_edit
                .as_ref()
                .map(|r| r.text.clone())
                .unwrap_or_default(),
        );
        error.set(None);
        editing.set(true);
    };
    let write_label = t(if mine.is_some() {
        "reviews.edit"
    } else {
        "reviews.write"
    });

    rsx! {
        section { class: "lm-detail-section lm-reviews", "aria-label": "{t(\"reviews.title\")}",
            h2 { class: "lm-row-title", "{t(\"reviews.title\")}" }
            if let Some(s) = summary { p { class: "lm-meta", "{s}" } }
            if editing() {
                div { class: "lm-review-editor",
                    p { class: "lm-field-label", id: "review-rating-label", "{t(\"reviews.rating\")}" }
                    div { class: "lm-rating-picker", role: "radiogroup", "aria-labelledby": "review-rating-label",
                        for n in 1..=10u8 {
                            Focusable { key: "{n}", id: format!("review-rate-{n}"), group: "review-rating".to_string(),
                                class: "lm-rating-pick", role: "radio", current: rating() == n,
                                label: t("reviews.rating_n").replace("{n}", &n.to_string()),
                                onactivate: move |_| rating.set(n),
                                "{n}"
                            }
                        }
                    }
                    TextField { id: "review-text", label: t("reviews.text").to_string(), value: text(),
                        placeholder: t("reviews.text_hint").to_string(), oninput: move |v: String| text.set(v) }
                    if let Some(e) = error() { p { class: "lm-form-error", role: "alert", "{e}" } }
                    div { class: "lm-form-actions",
                        Button { id: "review-save", primary: true, label: t("reviews.save").to_string(),
                            disabled: rating() == 0 || busy(), onactivate: save }
                        if mine.is_some() {
                            Button { id: "review-delete", label: t("reviews.delete").to_string(), disabled: busy(), onactivate: delete }
                        }
                        Button { id: "review-cancel", label: t("reviews.cancel").to_string(), onactivate: move |_| editing.set(false) }
                    }
                }
            } else {
                if reviews.is_empty() { p { class: "lm-hint", "{t(\"reviews.none\")}" } }
                div { class: "lm-form-actions",
                    Button { id: "review-write", label: write_label.to_string(), onactivate: start_editing }
                }
            }
            for r in reviews.iter() {
                ReviewCard { key: "{r.user_id}", review: r.clone() }
            }
        }
    }
}

#[component]
fn ReviewCard(review: Review) -> Element {
    let when = review
        .updated
        .get(..10)
        .and_then(long_date)
        .unwrap_or_default();
    let name = if review.user_name.is_empty() {
        t("reviews.someone").to_string()
    } else {
        review.user_name.clone()
    };
    rsx! {
        article { class: "lm-review",
            header { class: "lm-review-head",
                span { class: "lm-review-name", "{name}" }
                span { class: "lm-review-score", "aria-label": t("reviews.rating_n").replace("{n}", &review.rating.to_string()), "{review.rating}/10" }
                if !when.is_empty() { span { class: "lm-review-date", "{when}" } }
            }
            if !review.text.is_empty() { p { class: "lm-review-text", "{review.text}" } }
        }
    }
}

/// "Average 7.5 from 3 people", or `None` with no reviews.
fn average_line(reviews: &[Review]) -> Option<String> {
    if reviews.is_empty() {
        return None;
    }
    let avg = reviews.iter().map(|r| f64::from(r.rating)).sum::<f64>() / reviews.len() as f64;
    let key = if reviews.len() == 1 {
        "reviews.average_one"
    } else {
        "reviews.average"
    };
    Some(
        t(key)
            // "8", not "8.0"; one decimal only when there is one.
            .replace("{avg}", &crate::i18n::decimal(avg, 0, 1))
            .replace("{n}", &reviews.len().to_string()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(rating: u8) -> Review {
        Review {
            user_id: String::new(),
            user_name: String::new(),
            rating,
            text: String::new(),
            updated: String::new(),
        }
    }

    #[test]
    fn average_wording() {
        assert_eq!(average_line(&[]), None);
        assert_eq!(
            average_line(&[r(8)]).as_deref(),
            Some("Rated 8 by 1 person")
        );
        assert_eq!(
            average_line(&[r(8), r(7)]).as_deref(),
            Some("Average 7.5 from 2 people")
        );
    }
}
