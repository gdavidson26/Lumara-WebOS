//! The Overview tab: the server's name, version and platform with Restart and
//! Shut down, what's playing right now, the latest activity, and the drives
//! the server uses with their free space.
//!
//! Everything comes from the server's own API (`/System/Info`,
//! `/System/Info/Storage`, `/Sessions`, the activity log); the "See all"
//! links open the Now playing and Activity tabs for the full lists.

use dioxus::prelude::*;
use lumara_core::admin::system::{FolderKind, StorageFolder};
use lumara_core::admin::{ActivityEntry, LiveSession};

use super::activity::ActivityRow;
use super::sessions::{REFRESH, method_line};
use super::{Power, Tab, use_admin};
use crate::components::Button;
use crate::i18n::t;
use crate::screens::details::facts::file_size;
use crate::session::use_connection;

/// Activity lines on the Overview.
const RECENT: u32 = 6;

/// The Overview tab.
#[component]
pub(super) fn Overview() -> Element {
    rsx! {
        ServerCard {}
        Playing {}
        Recent {}
        Storage {}
    }
}

/// Name, version, platform, Restart and Shut down.
#[component]
fn ServerCard() -> Element {
    let ctx = use_admin();
    let mut confirm = ctx.confirm;
    let Some(o) = ctx.overview.read().clone() else {
        return rsx! { crate::fault::screens::Loading { } };
    };
    let facts: Vec<String> = [
        format!("Jellyfin {}", o.version),
        o.os.clone(),
        processor(&o.architecture),
    ]
    .into_iter()
    .filter(|s| !s.trim().is_empty() && s.trim() != "Jellyfin")
    .collect();
    let facts = facts.join(" · ");
    let busy = ctx
        .power
        .read()
        .is_some_and(|p| p == super::PowerState::Restarting);
    rsx! {
        section { class: "lm-admin-section lm-admin-server",
            h2 { class: "lm-admin-server-name", "{o.name}" }
            p { class: "lm-meta", "{facts}" }
            if !o.can_restart { p { class: "lm-hint", "{t(\"admin.no_self_restart\")}" } }
            div { class: "lm-form-actions",
                if o.can_restart {
                    Button { id: "admin-restart", label: t("admin.restart").to_string(), disabled: busy,
                        onactivate: move |_| confirm.set(Some(Power::Restart)) }
                }
                Button { id: "admin-shutdown", label: t("admin.shutdown").to_string(), disabled: busy,
                    onactivate: move |_| confirm.set(Some(Power::Shutdown)) }
            }
        }
    }
}

/// A section heading with an optional "See all" that opens another tab.
#[component]
fn SectionHead(title: String, #[props(default)] see_all: Option<(String, Tab)>) -> Element {
    let ctx = use_admin();
    let mut tab = ctx.tab;
    rsx! {
        div { class: "lm-admin-section-head",
            h2 { class: "lm-row-title", "{title}" }
            if let Some((id, to)) = see_all {
                Button { id, label: t("admin.see_all").to_string(), onactivate: move |_| tab.set(to) }
            }
        }
    }
}

/// The sessions playing something right now, refreshed every few seconds.
#[component]
fn Playing() -> Element {
    let conn = use_connection();
    let mut list = use_resource(move || async move { conn.server()?.live_sessions().await.ok() });
    use_future(move || async move {
        loop {
            crate::time::sleep(REFRESH).await;
            list.restart();
        }
    });
    let loaded = list.read().clone();
    let playing: Vec<LiveSession> = loaded
        .clone()
        .flatten()
        .unwrap_or_default()
        .into_iter()
        .filter(|s| s.now_playing.is_some())
        .collect();
    rsx! {
        section { class: "lm-admin-section",
            SectionHead { title: t("admin.sessions").to_string(), see_all: ("admin-see-sessions".to_string(), Tab::Sessions) }
            match loaded {
                None => rsx! { crate::fault::screens::Loading { } },
                Some(None) => rsx! { p { class: "lm-form-error", role: "alert", "{t(\"admin.load_failed\")}" } },
                Some(Some(_)) if playing.is_empty() => rsx! { p { class: "lm-hint", "{t(\"admin.nobody_watching\")}" } },
                Some(Some(_)) => rsx! {
                    div { class: "lm-admin-mini", role: "list",
                        for s in playing { PlayingLine { key: "{s.id}", session: s.clone() } }
                    }
                },
            }
        }
    }
}

/// "Sam · Living room TV" over "Severance · S1:E3 · Half Loop" and how it
/// plays.
#[component]
fn PlayingLine(session: LiveSession) -> Element {
    let Some(np) = session.now_playing.as_ref() else {
        return rsx! {};
    };
    let who = if session.user_name.is_empty() {
        t("reviews.someone").to_string()
    } else {
        session.user_name.clone()
    };
    let how = method_line(np.method, &np.reasons);
    let converting = np.method == lumara_core::admin::PlayMethod::Transcode;
    rsx! {
        div { class: "lm-admin-mini-row", role: "listitem",
            p { class: "lm-admin-title", "{np.title}" }
            p { class: "lm-admin-status",
                span { "{who} · {session.device}" }
                span { class: if converting { "lm-admin-method lm-admin-converting" } else { "lm-admin-method" }, "{how}" }
            }
        }
    }
}

/// The latest few activity lines.
#[component]
fn Recent() -> Element {
    let conn = use_connection();
    let page = use_resource(move || async move { conn.server()?.activity(0, RECENT).await.ok() });
    let loaded = page.read().clone();
    let entries: Vec<ActivityEntry> = loaded
        .clone()
        .flatten()
        .map(|p| p.entries)
        .unwrap_or_default();
    rsx! {
        section { class: "lm-admin-section",
            SectionHead { title: t("admin.recent_activity").to_string(), see_all: ("admin-see-activity".to_string(), Tab::Activity) }
            match loaded {
                None => rsx! { crate::fault::screens::Loading { } },
                Some(None) => rsx! { p { class: "lm-form-error", role: "alert", "{t(\"admin.load_failed\")}" } },
                Some(Some(_)) if entries.is_empty() => rsx! { p { class: "lm-hint", "{t(\"admin.no_activity\")}" } },
                Some(Some(_)) => rsx! {
                    div { class: "lm-admin-activity", role: "list",
                        for e in entries { ActivityRow { key: "{e.id}", entry: e.clone() } }
                    }
                },
            }
        }
    }
}

/// One card per drive: free space and the folders on it.
#[component]
fn Storage() -> Element {
    let conn = use_connection();
    let storage = use_resource(move || async move { conn.server()?.storage().await.ok() });
    let loaded = storage.read().clone();
    rsx! {
        section { class: "lm-admin-section",
            SectionHead { title: t("admin.storage").to_string() }
            match loaded {
                None => rsx! { crate::fault::screens::Loading { } },
                Some(None) => rsx! { p { class: "lm-form-error", role: "alert", "{t(\"admin.load_failed\")}" } },
                Some(Some(info)) => {
                    let drives: Vec<(StorageFolder, Vec<StorageFolder>)> = info
                        .by_device()
                        .into_iter()
                        .map(|(head, list)| (head.clone(), list.into_iter().cloned().collect()))
                        .collect();
                    rsx! {
                        div { class: "lm-admin-drives", role: "list",
                            for (n, (head, folders)) in drives.into_iter().enumerate() {
                                Drive { key: "{n}", head, folders }
                            }
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn Drive(head: StorageFolder, folders: Vec<StorageFolder>) -> Element {
    let name = if head.device.is_empty() {
        t("admin.drive").to_string()
    } else {
        head.device.clone()
    };
    let space = match (head.free, head.total()) {
        (Some(free), Some(total)) if total > 0 => Some((free, total)),
        _ => None,
    };
    let free_line = space.map(|(free, total)| {
        t("admin.free_of")
            .replace("{free}", &file_size(free))
            .replace("{total}", &file_size(total))
    });
    rsx! {
        article { class: "lm-admin-drive", role: "listitem",
            div { class: "lm-admin-card-head",
                strong { class: "lm-admin-drive-name", "{name}" }
                if let Some(f) = free_line { span { class: "lm-hint lm-admin-drive-free", "{f}" } }
            }
            if let Some((free, total)) = space {
                {
                    let used = 100.0 - free as f64 / total as f64 * 100.0;
                    let full = used >= 90.0;
                    rsx! {
                        div { class: "lm-meter", role: "meter", "aria-valuemin": "0", "aria-valuemax": "100",
                            "aria-valuenow": "{used:.0}", "aria-label": "{t(\"admin.used\")}", "data-full": "{full}",
                            div { class: "lm-meter-fill", style: "width: {used:.1}%;" }
                        }
                    }
                }
            } else {
                p { class: "lm-hint", "{t(\"admin.space_unknown\")}" }
            }
            dl { class: "lm-admin-folders",
                for (n, f) in folders.iter().enumerate() {
                    div { key: "{n}", class: "lm-admin-folder",
                        dt { "{folder_label(&f.kind)}" }
                        dd { "{f.path}" }
                    }
                }
            }
        }
    }
}

/// "Server data", "Cache", "Library: Films"...
fn folder_label(kind: &FolderKind) -> String {
    let key = match kind {
        FolderKind::ProgramData => "admin.folder.data",
        FolderKind::Web => "admin.folder.web",
        FolderKind::ImageCache => "admin.folder.images",
        FolderKind::Cache => "admin.folder.cache",
        FolderKind::Logs => "admin.folder.logs",
        FolderKind::Metadata => "admin.folder.metadata",
        FolderKind::Transcoding => "admin.folder.transcoding",
        FolderKind::Library(name) => return t("admin.folder.library").replace("{name}", name),
    };
    t(key).to_string()
}

/// The kind of processor, as people know it. Jellyfin sends .NET's names.
fn processor(name: &str) -> String {
    match name.to_ascii_lowercase().as_str() {
        "x64" => "64-bit".into(),
        "x86" => "32-bit".into(),
        "arm64" => "ARM 64-bit".into(),
        "arm" => "ARM 32-bit".into(),
        _ => name.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folder_labels() {
        assert_eq!(folder_label(&FolderKind::Cache), "Cache");
        assert_eq!(
            folder_label(&FolderKind::Library("Films".into())),
            "Library: Films"
        );
    }
}
