//! How the server looks on Lumara's sign-in screens: name, message, color and
//! two pictures, with a preview that follows what's typed.

use dioxus::prelude::*;
use lumara_core::admin::companion::{BrandForm, MAX_BANNER, MAX_BRAND_NAME, MAX_LOGO, MAX_MESSAGE};
use lumara_core::companion::BrandImage;
use lumara_core::http::Method;
use lumara_core::settings::ACCENT_SWATCHES;
use lumara_platform::file_pick::{self, Picked};

use super::{put, use_form};
use crate::components::Button;
use crate::focus::{Focusable, TextField};
use crate::form::FormFactor;
use crate::i18n::t;
use crate::screens::settings_color::{ColorMenu, ColorValue};
use crate::session::use_connection;

/// The sign-in look part.
#[component]
pub(super) fn Look() -> Element {
    let conn = use_connection();
    let companion = crate::companion::use_companion();
    let form = use_form::<BrandForm>("Branding", |s| s.branding.clone(), |s, v| s.branding = v);
    let edit = form.edit();
    let mut colors = use_signal(|| false);
    let Some(d) = form.now() else {
        return rsx! {};
    };
    let brand = companion
        .info
        .read()
        .as_ref()
        .map(|i| i.branding.clone())
        .unwrap_or_default();
    let picture = |which, version| {
        conn.server()
            .and_then(|s| s.branding_image_url(which, version))
    };
    let logo = picture(BrandImage::Logo, brand.logo_version);
    let banner = picture(BrandImage::Banner, brand.banner_version);
    let own = ACCENT_SWATCHES.first().copied().unwrap_or_default();
    let accent = if d.accent.is_empty() {
        own.to_string()
    } else {
        d.accent.clone()
    };
    let name = if d.name.trim().is_empty() {
        conn.active
            .read()
            .as_ref()
            .map(|a| a.server_name.clone())
            .unwrap_or_default()
    } else {
        d.name.clone()
    };
    let backdrop = banner
        .as_ref()
        .map(|b| format!("background-image: url(\"{b}\");"))
        .unwrap_or_default();
    rsx! {
        div { class: "lm-admin-form lm-admin-user-editor",
            h2 { class: "lm-row-title", "{t(\"companion.look\")}" }
            p { class: "lm-setting-help", "{t(\"companion.look_intro\")}" }
            div { class: "lm-brand-preview", role: "img", "aria-label": "{t(\"companion.preview\")}", style: "{backdrop}",
                div { class: "lm-brand-shade", "data-picture": if banner.is_some() { "true" } else { "false" },
                    img { class: "lm-brand-logo", src: logo.clone().unwrap_or_else(crate::brand::entry_mark), alt: "" }
                    strong { class: "lm-ellipsis", "{name}" }
                    if !d.message.trim().is_empty() { span { class: "lm-brand-message", "{d.message}" } }
                    span { class: "lm-brand-button", style: "background: {accent};", "{t(\"signin.title\")}" }
                }
            }
            div { class: "lm-plugin-text lm-setting lm-setting-static",
                TextField { id: "companion-brand-name", label: t("companion.brand_name").to_string(), value: d.name.clone(),
                    placeholder: name.clone(), maxlength: Some(MAX_BRAND_NAME as u32),
                    oninput: move |v: String| edit.call(Box::new(move |d| d.name = v)) }
            }
            div { class: "lm-plugin-text lm-setting lm-setting-static",
                TextField { id: "companion-brand-message", label: t("companion.brand_message").to_string(), value: d.message.clone(),
                    placeholder: t("companion.brand_message_example").to_string(), maxlength: Some(MAX_MESSAGE as u32),
                    oninput: move |v: String| edit.call(Box::new(move |d| d.message = v)) }
            }
            div { class: "lm-setting lm-setting-static",
                div { class: "lm-setting-line",
                    span { class: "lm-setting-label", "{t(\"companion.brand_color\")}" }
                    span { class: "lm-setting-value",
                        Focusable { id: "companion-brand-color", class: "lm-select lm-color-value", current: colors(),
                            label: format!("{}: {}", t("companion.brand_color"), crate::screens::settings_color::color_name(&accent)),
                            onactivate: move |_| colors.set(true),
                            ColorValue { value: accent.clone() }
                        }
                    }
                }
                div { class: "lm-setting-help", "{t(\"companion.brand_color_help\")}" }
            }
            Picture { which: BrandImage::Logo, now: logo.clone() }
            Picture { which: BrandImage::Banner, now: banner.clone() }
            {form.footer("companion-look", None)}
        }
        if colors() {
            // Lumara's own color is saved as "none", so a later version's
            // default reaches people too.
            ColorMenu { id: "companion-brand", title: t("companion.brand_color").to_string(), colors: ACCENT_SWATCHES, value: accent.clone(),
                onpick: move |c: String| { colors.set(false); let c = if c == own { String::new() } else { c }; edit.call(Box::new(move |d| d.accent = c)); },
                onclose: move |_| colors.set(false) }
        }
    }
}

/// The logo or the banner: what's there, Choose and Remove. Saved at once,
/// apart from the form: a picture isn't something to discard later.
#[component]
fn Picture(which: BrandImage, now: Option<String>) -> Element {
    let conn = use_connection();
    let companion = crate::companion::use_companion();
    let app = crate::state::use_app();
    let mut busy = use_signal(|| false);
    let mut message = use_signal(|| None::<(&'static str, bool)>);
    let (id, title, help, path, max) = match which {
        BrandImage::Logo => (
            "companion-logo",
            "companion.logo",
            "companion.logo_help",
            "Branding/Logo",
            MAX_LOGO,
        ),
        BrandImage::Banner => (
            "companion-banner",
            "companion.banner",
            "companion.banner_help",
            "Branding/Banner",
            MAX_BANNER,
        ),
    };
    // Pictures come from a computer or a phone; older plugins can't take them
    // from here either.
    let can_add = app.form() != FormFactor::Tv
        && companion
            .info
            .read()
            .as_ref()
            .is_some_and(|i| i.plugin_pages);
    let choose = move |_| {
        if *busy.peek() {
            return;
        }
        message.set(None);
        spawn(async move {
            let data = match file_pick::picture(max).await {
                Picked::File(data) => data,
                Picked::Nothing => return,
                Picked::TooBig => {
                    message.set(Some(("companion.picture_too_big", false)));
                    return;
                }
                Picked::Failed => {
                    message.set(Some(("companion.picture_failed", false)));
                    return;
                }
            };
            busy.set(true);
            if put(conn, path, &serde_json::json!({ "Data": data })).await {
                companion.refresh_info();
                message.set(Some(("plugin.saved", true)));
            } else {
                message.set(Some(("companion.picture_failed", false)));
            }
            busy.set(false);
        });
    };
    let remove = move |_| {
        if *busy.peek() {
            return;
        }
        busy.set(true);
        spawn(async move {
            let done = match conn.server() {
                Some(server) => server
                    .companion_call(Method::Delete, path, None)
                    .await
                    .is_ok(),
                None => false,
            };
            companion.refresh_info();
            message.set((!done).then_some(("admin.change_failed", false)));
            busy.set(false);
        });
    };
    let has = now.is_some();
    rsx! {
        div { class: "lm-setting lm-setting-static lm-brand-picture",
            if let Some(src) = now { img { class: "lm-brand-thumb", src: "{src}", alt: "" } }
            div { class: "lm-brand-picture-text",
                span { class: "lm-setting-label", "{t(title)}" }
                div { class: "lm-setting-help", "{t(help)}" }
                if !can_add && !has { div { class: "lm-setting-help", "{t(\"companion.picture_elsewhere\")}" } }
                if let Some((key, ok)) = message() {
                    p { class: if ok { "lm-hint" } else { "lm-form-error" }, role: if ok { "status" } else { "alert" }, "{t(key)}" }
                }
            }
            div { class: "lm-form-actions",
                if can_add { Button { id: format!("{id}-choose"), disabled: busy(), label: t("companion.picture_choose").to_string(),
                    aria_label: format!("{}: {}", t(title), t("companion.picture_choose")), onactivate: choose } }
                if has { Button { id: format!("{id}-remove"), disabled: busy(), label: t("companion.picture_remove").to_string(),
                    aria_label: format!("{}: {}", t(title), t("companion.picture_remove")), onactivate: remove } }
            }
        }
    }
}
