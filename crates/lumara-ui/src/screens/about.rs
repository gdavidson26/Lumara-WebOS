//! Settings > About: which versions are running, so people can tell what
//! they have when they report a problem or check for an update.
//!
//! - **Lumara Web:** the released version from `platforms/web/VERSION`
//!   (written by `cargo xtask release web`). The Cargo crate version stays
//!   0.0.0 across the workspace, so it can't be used here.
//!   An installed TV app has a version of its own and shows that one.
//! - **This TV:** model and system version, in an installed TV app.
//! - **Lumara Companion:** the plugin's own version, from `/Lumara/Info`
//!   ("1.0.2.12" is version 1.0.2, built for Jellyfin 12). "Not installed"
//!   when the server has no plugin.
//! - **Server:** name and Jellyfin version.
//! - **Updates:** the opt-in update check (`about_updates.rs`).
//!
//! In hosted mode (Lumara Web served by the plugin) it also offers the
//! deliberate, long-lasting switch to the standard Jellyfin app; the buttons
//! on the sign-in and Accounts screens only last until the browser closes.

use dioxus::prelude::*;

use crate::components::Button;
use crate::i18n::t;
use crate::session::use_connection;

/// The Lumara Web version, e.g. "0.1.0".
pub fn app_version() -> &'static str {
    // Path from this file to the repo root: screens -> src -> lumara-ui -> crates.
    include_str!("../../../../platforms/web/VERSION").trim()
}

/// "1.0.2.12" -> ("1.0.2", Some("12")): the plugin's fourth number names the
/// Jellyfin release it was built for (see CLAUDE.md §15d). Builds for 10.x
/// use the minor number (11 = Jellyfin 10.11), so it's turned back into the
/// version people know.
pub fn plugin_version(raw: &str) -> (String, Option<String>) {
    let parts: Vec<&str> = raw.trim().split('.').collect();
    if parts.len() != 4 {
        return (raw.trim().to_string(), None);
    }
    let jellyfin = parts[3].parse::<u32>().ok().map(|n| match n {
        // 10.9 to 10.11; 12 and later are plain majors.
        9..=11 => format!("10.{n}"),
        n => n.to_string(),
    });
    (parts[..3].join("."), jellyfin)
}

/// "65UN6950ZUA · webOS 5", or the half that's known.
fn tv_line(tv: &lumara_platform::tv::TvModel) -> Option<String> {
    let parts: Vec<&str> = [tv.model.trim(), tv.system.as_str()]
        .into_iter()
        .filter(|p| !p.is_empty())
        .collect();
    (!parts.is_empty()).then(|| parts.join(" · "))
}

/// The About panel.
#[component]
pub fn About() -> Element {
    let conn = use_connection();
    let hosted = use_hook(lumara_platform::hosted::hosted_server);
    // "1.0.1", or a test build's own number.
    let installed = use_hook(|| {
        lumara_platform::packaged::version()?;
        Some(crate::whats_new::named(&crate::whats_new::installed().stamp).name)
    });
    let tv = use_hook(|| lumara_platform::tv::tv_model().and_then(|m| tv_line(&m)));
    let mut confirm = use_signal(|| false);
    // Server facts and the plugin version, fetched once when the panel opens.
    let facts = use_resource(move || async move {
        let server = conn.server()?;
        let info = server.server_info().await.ok();
        let plugin = server.companion_info().await.ok().flatten();
        Some((info, plugin.map(|p| p.version)))
    });
    let (server_line, plugin_line) = match facts.read().clone() {
        None => (
            t("about.loading").to_string(),
            t("about.loading").to_string(),
        ),
        Some(None) => (t("about.not_signed_in").to_string(), "–".to_string()),
        Some(Some((info, plugin))) => {
            let server_line = info
                .map(|i| format!("{} · Jellyfin {}", i.name, i.version))
                .unwrap_or_else(|| t("about.unknown").to_string());
            let plugin_line = match plugin {
                None => t("about.plugin_missing").to_string(),
                Some(raw) => match plugin_version(&raw) {
                    (v, Some(jellyfin)) => t("about.plugin_build")
                        .replace("{v}", &v)
                        .replace("{jellyfin}", &jellyfin),
                    (v, None) => v,
                },
            };
            (server_line, plugin_line)
        }
    };

    rsx! {
        dl { class: "lm-about",
            div { class: "lm-about-row",
                if let Some(v) = installed {
                    dt { "{t(\"app.name\")}" }
                    dd { "{v}" }
                } else {
                    dt { "{t(\"about.app\")}" }
                    dd { "{app_version()}" }
                }
            }
            if let Some(line) = tv {
                div { class: "lm-about-row",
                    dt { "{t(\"about.tv\")}" }
                    dd { "{line}" }
                }
            }
            div { class: "lm-about-row",
                dt { "{t(\"about.plugin\")}" }
                dd { "{plugin_line}" }
            }
            div { class: "lm-about-row",
                dt { "{t(\"about.server\")}" }
                dd { "{server_line}" }
            }
        }
        crate::screens::about_updates::Updates {}
        p { class: "lm-setting-help", "{t(\"about.license\")}" }
        if let Some(server) = hosted {
            div { class: "lm-about-standard",
                h4 { class: "lm-setting-label", "{t(\"about.standard_title\")}" }
                p { class: "lm-setting-help", "{t(\"about.standard_help\")}" }
                if confirm() {
                    div { class: "lm-form-actions",
                        Button { id: "about-standard-confirm", primary: true, label: t("about.standard_confirm").to_string(),
                            onactivate: move |_| lumara_platform::hosted::open_standard_app(&server, true) }
                        Button { id: "about-standard-cancel", label: t("reviews.cancel").to_string(),
                            onactivate: move |_| confirm.set(false) }
                    }
                } else {
                    div { class: "lm-form-actions",
                        Button { id: "about-standard", label: t("about.standard_open").to_string(),
                            onactivate: move |_| confirm.set(true) }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_version_is_the_released_web_version() {
        let v = app_version();
        assert!(!v.is_empty());
        assert_eq!(v.split('.').count(), 3, "{v}");
        assert!(v.split('.').all(|p| p.parse::<u32>().is_ok()), "{v}");
    }

    #[test]
    fn the_tv_line_shows_what_is_known() {
        let tv = |model: &str, system: &str| {
            tv_line(&lumara_platform::tv::TvModel {
                model: model.into(),
                system: system.into(),
            })
        };
        assert_eq!(
            tv("65UN6950ZUA", "webOS 5").as_deref(),
            Some("65UN6950ZUA · webOS 5")
        );
        assert_eq!(tv("", "webOS 26").as_deref(), Some("webOS 26"));
        assert_eq!(tv("", ""), None);
    }

    #[test]
    fn plugin_version_splits_the_jellyfin_build() {
        assert_eq!(
            plugin_version("1.0.2.12"),
            ("1.0.2".into(), Some("12".into()))
        );
        assert_eq!(
            plugin_version("1.1.0.13"),
            ("1.1.0".into(), Some("13".into()))
        );
        // The 10.11 build is numbered 11; it must not read as "Jellyfin 11".
        assert_eq!(
            plugin_version("1.0.2.11"),
            ("1.0.2".into(), Some("10.11".into()))
        );
        assert_eq!(plugin_version("1.0.2"), ("1.0.2".into(), None));
    }
}
