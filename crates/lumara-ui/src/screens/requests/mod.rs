//! The Requests screen: Seerr requests, what's downloading, the calendar of
//! upcoming episodes and films, and problem reports, each a tab that only
//! appears when the server offers it (see `RequestFeatures`).

mod calendar;
mod downloads;
mod issues;
mod list;

use dioxus::prelude::*;
use lumara_core::requests::RequestFeatures;

use crate::app::{Route, use_initial_focus};
use crate::components::{Button, EmptyState};
use crate::focus::Focusable;
use crate::i18n::t;
use crate::icons::Icon;
use crate::requests::use_requests;

/// One tab of the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    /// Seerr requests.
    Requests,
    /// Downloads.
    Downloads,
    /// Calendar.
    Calendar,
    /// Problem reports.
    Issues,
}

impl Tab {
    const ALL: [Tab; 4] = [Tab::Requests, Tab::Downloads, Tab::Calendar, Tab::Issues];

    /// Route id ("requests", "downloads", "calendar", "issues").
    pub fn id(self) -> &'static str {
        match self {
            Tab::Requests => "requests",
            Tab::Downloads => "downloads",
            Tab::Calendar => "calendar",
            Tab::Issues => "issues",
        }
    }

    fn label(self) -> &'static str {
        t(&format!("requests.tab.{}", self.id()))
    }

    /// Whether this person gets the tab.
    pub fn available(self, f: &RequestFeatures) -> bool {
        match self {
            Tab::Requests => f.can_discover(),
            Tab::Downloads => f.downloads,
            Tab::Calendar => f.calendar,
            Tab::Issues => f.can_discover() && (f.create_issues || f.manage_issues),
        }
    }

    /// The first tab this person has, for the top bar's link.
    pub fn first(f: &RequestFeatures) -> Option<Tab> {
        Tab::ALL.into_iter().find(|t| t.available(f))
    }
}

/// The Requests screen (`/requests/:tab`).
#[component]
pub fn RequestsScreen(tab: String) -> Element {
    let requests = use_requests();
    let nav = navigator();
    use_initial_focus(format!("requests-tab-{tab}"));
    if !*requests.loaded.read() {
        return rsx! { crate::fault::screens::Loading { } };
    }
    let features = requests.features.read().clone();
    let tabs: Vec<Tab> = Tab::ALL
        .into_iter()
        .filter(|t| t.available(&features))
        .collect();
    let Some(current) = tabs
        .iter()
        .copied()
        .find(|t| t.id() == tab)
        .or(tabs.first().copied())
    else {
        return rsx! {
            section { class: "lm-admin",
                header { class: "lm-page-head", h1 { "{t(\"requests.title\")}" } }
                EmptyState { icon: Icon::Film, title: t("requests.none_available").to_string(), text: t("requests.none_available_text").to_string(),
                    Button { id: "requests-home", primary: true, label: t("common.go_home").to_string(), onactivate: move |_| { nav.push(Route::Home {}); } }
                }
                crate::app::FocusWhenReady { id: "requests-home" }
            }
        };
    };
    rsx! {
        crate::app::FocusWhenReady { id: format!("requests-tab-{}", current.id()) }
        section { class: "lm-requests",
            header { class: "lm-page-head", h1 { "{t(\"requests.title\")}" } }
            if tabs.len() > 1 {
                div { class: "lm-seasons", role: "tablist",
                    for tb in tabs.iter().copied() {
                        Focusable { key: "{tb.id()}", id: format!("requests-tab-{}", tb.id()), group: "requests-tabs".to_string(),
                            class: "lm-nav-item", current: tb == current, role: "tab",
                            // Replace, not push: switching tabs isn't a step Back should undo.
                            onactivate: move |_| { nav.replace(Route::Requests { tab: tb.id().to_string() }); },
                            "{tb.label()}"
                        }
                    }
                }
            }
            match current {
                Tab::Requests => rsx! { list::RequestList {} },
                Tab::Downloads => rsx! { downloads::DownloadList {} },
                Tab::Calendar => rsx! { calendar::Calendar {} },
                Tab::Issues => rsx! { issues::IssueList {} },
            }
        }
    }
}

/// "4 min", "2 h 5 min", "3 days".
pub fn duration_text(seconds: u64) -> String {
    let m = seconds.div_ceil(60);
    if m < 60 {
        return t("requests.min").replace("{n}", &m.max(1).to_string());
    }
    let h = m / 60;
    if h < 48 {
        return t("requests.h_min")
            .replace("{h}", &h.to_string())
            .replace("{m}", &(m % 60).to_string());
    }
    t("requests.days").replace("{n}", &(h / 24).to_string())
}

/// "1.2 GB", "340 MB".
pub fn size_text(bytes: u64) -> String {
    let b = bytes as f64;
    if b >= 1e9 {
        format!("{:.1} GB", b / 1e9)
    } else if b >= 1e6 {
        format!("{:.0} MB", b / 1e6)
    } else {
        format!("{:.0} KB", (b / 1e3).max(1.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_and_durations_read_well() {
        assert_eq!(size_text(2_320_000_000), "2.3 GB");
        assert_eq!(size_text(95_000_000), "95 MB");
        assert_eq!(size_text(10), "1 KB");
        assert!(duration_text(250).contains('5'));
    }

    #[test]
    fn tabs_follow_features() {
        let mut f = RequestFeatures::default();
        assert_eq!(Tab::first(&f), None);
        f.calendar = true;
        assert_eq!(Tab::first(&f), Some(Tab::Calendar));
        f.seerr = true;
        f.linked = true;
        assert_eq!(Tab::first(&f), Some(Tab::Requests));
        assert!(!Tab::Issues.available(&f));
        f.create_issues = true;
        assert!(Tab::Issues.available(&f));
    }
}
