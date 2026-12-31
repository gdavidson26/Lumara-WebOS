//! Data kept by the **Lumara Companion** server plugin for each person:
//! timeline bookmarks, hidden titles, the shows under Spoiler Guard, and
//! reviews shared with the household.
//!
//! The plugin stores these on the user's own server, so they follow a person
//! from the TV to the phone without any Lumara-run service. Lists travel as a
//! whole JSON document (`{"v":1,"items":[...]}`): they are small (the plugin
//! caps each at 256 KB) and replacing the whole document keeps the plugin
//! simple and free of merge logic. The plugin never interprets the items, so
//! the shapes here are the single source of truth.
//!
//! Servers without the plugin return [`crate::CoreError::NoCompanion`]; the
//! UI hides these features instead of showing errors.

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

/// What `GET /Lumara/Info` says about the plugin and the server. Public (the
/// sign-in screen reads it), so it never holds anything secret.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct CompanionInfo {
    /// Plugin version, e.g. "0.1.0.12".
    pub version: String,
    /// The admin's maintenance notice (older plugins don't send one).
    #[serde(default)]
    pub maintenance: MaintenanceNotice,
    /// How the admin wants the server presented.
    #[serde(default)]
    pub branding: Branding,
    /// The admin lets everyone see what others in the household are watching
    /// (plugin 1.1+).
    #[serde(default)]
    pub household: bool,
    /// The plugin can run other plugins' settings pages for Lumara Web
    /// (`/Lumara/PluginPage`, plugin 1.5+).
    #[serde(default)]
    pub plugin_pages: bool,
}

/// Someone in the household watching something (`GET /Lumara/Household`):
/// who and what, never the device or address. The plugin leaves out the
/// viewer, people who opted out, and titles the viewer isn't allowed to see.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct HouseholdEntry {
    /// Their user id.
    pub user_id: String,
    /// Their name.
    pub user_name: String,
    /// What they're watching.
    pub item_id: String,
    /// Its title.
    #[serde(default)]
    pub name: String,
    /// The show, for episodes.
    #[serde(default)]
    pub series_name: Option<String>,
    /// Playback is paused.
    #[serde(default)]
    pub paused: bool,
}

/// A Home row built from a public MDBList or TMDB list (`/Lumara/ListRows`).
/// Everyone gets `id` and `title`; admins also get the `link`
/// (`/Lumara/ListRows/Settings`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct ListRow {
    /// Row id, 8 hex characters (empty for a row not saved yet; the plugin
    /// gives it one).
    #[serde(default)]
    pub id: String,
    /// What the row is called.
    #[serde(default)]
    pub title: String,
    /// The list's address on mdblist.com or themoviedb.org (admins only).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub link: String,
}

/// Longest list-row title (the plugin's limit too).
pub const LIST_ROW_TITLE_MAX: usize = 60;
/// Most list rows (the plugin's limit too).
pub const LIST_ROWS_MAX: usize = 12;

/// Whether `link` is a list address the plugin accepts: an mdblist.com list
/// (`/lists/{user}/{slug}` or `/lists/{id}`), a themoviedb.org list
/// (`/list/{id}` or `/list/{id}-name`), or a bare TMDB list number. Mirrors the
/// plugin's `ListRowsService.Parse`, so the editor can say so before saving.
pub fn list_link_ok(link: &str) -> bool {
    let text = link.trim();
    if text.is_empty() || text.len() > 300 {
        return false;
    }
    let digits = |s: &str| (1..=12).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit());
    let word = |s: &str, max: usize| {
        (1..=max).contains(&s.len())
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    };
    if digits(text) {
        return true;
    }
    let with_scheme = if text.contains("://") {
        text.to_string()
    } else {
        format!("https://{text}")
    };
    let Ok(url) = url::Url::parse(&with_scheme) else {
        return false;
    };
    if !matches!(url.scheme(), "https" | "http") {
        return false;
    }
    let host = url.host_str().unwrap_or_default().to_ascii_lowercase();
    let parts: Vec<&str> = url
        .path()
        .trim_end_matches('/')
        .split('/')
        .skip(1)
        .collect();
    match (host.as_str(), parts.as_slice()) {
        ("mdblist.com" | "www.mdblist.com", ["lists", user, slug]) => {
            word(user, 64) && word(slug, 128)
        }
        ("mdblist.com" | "www.mdblist.com", ["lists", id]) => digits(id),
        ("themoviedb.org" | "www.themoviedb.org", ["list", id]) => {
            let (num, rest) = id.split_once('-').unwrap_or((id, ""));
            digits(num) && (rest.is_empty() || word(rest, 200))
        }
        _ => false,
    }
}

/// The viewer's own household status (`GET/PUT /Lumara/Household/Me`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct HouseholdMe {
    /// The admin has the household view on.
    #[serde(default)]
    pub enabled: bool,
    /// The viewer shares what they watch.
    #[serde(default)]
    pub share: bool,
}

/// A maintenance notice as the plugin evaluates it right now.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct MaintenanceNotice {
    /// "None", "Scheduled" (countdown) or "Active".
    #[serde(default)]
    pub state: String,
    /// The admin's message (plain text).
    #[serde(default)]
    pub message: String,
    /// Start time, ISO 8601 UTC, if set.
    #[serde(default)]
    pub starts_utc: Option<String>,
    /// End time, ISO 8601 UTC, if set.
    #[serde(default)]
    pub ends_utc: Option<String>,
    /// Only admins can use the server while it's active.
    #[serde(default)]
    pub lock_out: bool,
}

impl MaintenanceNotice {
    /// Maintenance is happening now.
    pub fn is_active(&self) -> bool {
        self.state == "Active"
    }

    /// Maintenance starts soon (show the countdown).
    pub fn is_scheduled(&self) -> bool {
        self.state == "Scheduled"
    }
}

/// Server branding set by the admin. Empty fields mean "Lumara's default".
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Branding {
    /// Display name for the server.
    #[serde(default)]
    pub name: String,
    /// Short message on the sign-in screen.
    #[serde(default)]
    pub message: String,
    /// Accent colour (#RRGGBB) for people who haven't chosen their own.
    #[serde(default)]
    pub accent: String,
    /// Logo version; 0 means no logo.
    #[serde(default)]
    pub logo_version: u32,
    /// Sign-in banner version; 0 means no banner (plugins before 1.1 leave it out).
    #[serde(default)]
    pub banner_version: u32,
}

/// A branding image the plugin serves anonymously for the sign-in screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrandImage {
    /// The logo above the sign-in form.
    Logo,
    /// The wide picture behind the sign-in screen.
    Banner,
}

impl BrandImage {
    /// The name in the plugin's URL (`/Lumara/Branding/{name}`).
    pub fn path_name(self) -> &'static str {
        match self {
            Self::Logo => "Logo",
            Self::Banner => "Banner",
        }
    }
}

/// One score from one source, as the plugin formats it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct RatingEntry {
    /// Source id ("imdb", "tomatoes", ...).
    pub source: String,
    /// Display name ("IMDb", "Rotten Tomatoes", ...).
    pub label: String,
    /// Display value ("7.4", "92%", "81").
    pub value: String,
    /// Number of votes, if known.
    #[serde(default)]
    pub votes: Option<i64>,
}

/// Where a title can be watched in the server's country.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct WatchProviders {
    /// Two-letter country code.
    pub region: String,
    /// Subscription services.
    #[serde(default)]
    pub stream: Vec<String>,
    /// Rental services.
    #[serde(default)]
    pub rent: Vec<String>,
    /// Purchase services.
    #[serde(default)]
    pub buy: Vec<String>,
}

/// Ratings, awards and availability from the plugin's MDBList/TMDB/OMDb
/// gateway. The keys stay on the server; the app only ever sees these results.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Ratings {
    /// MDBList, TMDB or OMDb is set up on the server.
    #[serde(default)]
    pub configured: bool,
    /// Scores in display order.
    #[serde(default)]
    pub ratings: Vec<RatingEntry>,
    /// Where to watch, when known.
    #[serde(default)]
    pub providers: Option<WatchProviders>,
    /// OMDb's awards summary ("Won 6 Oscars. 174 wins & 403 nominations
    /// total"), when OMDb is set up and knows (plugin 1.1+).
    #[serde(default)]
    pub awards: Option<String>,
}

/// One of the per-user lists the plugin keeps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UserList {
    /// Timeline bookmarks ([`Bookmark`]).
    Bookmarks,
    /// Titles hidden from Home and libraries ([`ListedTitle`]).
    Hidden,
    /// Shows under Spoiler Guard ([`ListedTitle`]).
    Spoiler,
}

impl UserList {
    /// The name in the plugin's URL (`/Lumara/UserData/{name}`).
    pub fn path_name(self) -> &'static str {
        match self {
            Self::Bookmarks => "bookmarks",
            Self::Hidden => "hidden",
            Self::Spoiler => "spoiler",
        }
    }
}

/// Current version of the list document. Bump it (and migrate in
/// [`ListDoc::parse`]) if an item shape ever changes incompatibly.
pub const LIST_VERSION: u32 = 1;

/// A list document as stored by the plugin.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ListDoc<T> {
    /// Document version ([`LIST_VERSION`]).
    #[serde(default)]
    pub v: u32,
    /// The entries, oldest first.
    #[serde(default = "Vec::new")]
    pub items: Vec<T>,
}

impl<T> Default for ListDoc<T> {
    fn default() -> Self {
        Self {
            v: LIST_VERSION,
            items: Vec::new(),
        }
    }
}

impl<T: DeserializeOwned + Serialize> ListDoc<T> {
    /// Reads a document. Anything unreadable (an empty `{}` from a user who
    /// has no list yet, or a newer version this build doesn't know) becomes an
    /// empty list rather than an error, so one bad document can't break Home.
    pub fn parse(json: &str) -> Self {
        match serde_json::from_str::<Self>(json) {
            Ok(doc) if doc.v <= LIST_VERSION => Self {
                v: LIST_VERSION,
                items: doc.items,
            },
            _ => Self::default(),
        }
    }

    /// The document as JSON for the plugin.
    pub fn to_json(&self) -> String {
        // Serializing plain structs of strings and numbers can't fail; fall
        // back to an empty document rather than unwrap.
        serde_json::to_string(self).unwrap_or_else(|_| "{\"v\":1,\"items\":[]}".into())
    }
}

/// A title on the Hidden or Spoiler Guard list. The name is kept so the
/// Settings page can list them without asking the server for each one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListedTitle {
    /// Server item id (a series for Spoiler Guard).
    pub id: String,
    /// Display name when it was added.
    #[serde(default)]
    pub name: String,
    /// Where it's hidden: empty means everywhere; [`SCOPE_RESUME`] means only
    /// Continue watching and Next up (progress is kept either way).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub scope: String,
}

/// [`ListedTitle::scope`] for "removed from Continue watching and Next up".
pub const SCOPE_RESUME: &str = "resume";

/// A saved moment in a film or episode.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Bookmark {
    /// Server item id of the film or episode.
    pub item: String,
    /// Title shown in lists ("Severance S1:E3" style, built by the app).
    #[serde(default)]
    pub name: String,
    /// Position in seconds.
    pub t: f64,
    /// Optional note.
    #[serde(default)]
    pub label: String,
}

/// Lists where membership is by id: Hidden and Spoiler Guard.
impl ListDoc<ListedTitle> {
    /// Whether `id` is on the list everywhere (not just removed from
    /// Continue watching).
    pub fn contains(&self, id: &str) -> bool {
        self.items.iter().any(|t| t.id == id && t.scope.is_empty())
    }

    /// Whether `id` is kept out of Continue watching and Next up (hidden
    /// everywhere counts too).
    pub fn hides_from_resume(&self, id: &str) -> bool {
        self.items.iter().any(|t| t.id == id)
    }

    /// Whether `id` was removed from Continue watching only.
    pub fn removed_from_resume(&self, id: &str) -> bool {
        self.items
            .iter()
            .any(|t| t.id == id && t.scope == SCOPE_RESUME)
    }

    /// Adds or removes `id` everywhere; returns whether it is now hidden.
    pub fn toggle(&mut self, id: &str, name: &str) -> bool {
        if self.contains(id) {
            self.items.retain(|t| t.id != id);
            false
        } else {
            // Hiding everywhere replaces a Continue-watching-only entry.
            self.items.retain(|t| t.id != id);
            self.items.push(ListedTitle {
                id: id.to_string(),
                name: name.to_string(),
                scope: String::new(),
            });
            true
        }
    }

    /// Removes `id` from Continue watching and Next up (no change if it's
    /// already hidden everywhere). Returns whether the list changed.
    pub fn remove_from_resume(&mut self, id: &str, name: &str) -> bool {
        if self.hides_from_resume(id) {
            return false;
        }
        self.items.push(ListedTitle {
            id: id.to_string(),
            name: name.to_string(),
            scope: SCOPE_RESUME.to_string(),
        });
        true
    }

    /// Lets `ids` back into Continue watching (called when one starts
    /// playing again). Returns whether the list changed.
    pub fn restore_to_resume(&mut self, ids: &[&str]) -> bool {
        let before = self.items.len();
        self.items
            .retain(|t| !(t.scope == SCOPE_RESUME && ids.contains(&t.id.as_str())));
        self.items.len() != before
    }
}

/// Bookmarks are capped so the document stays well under the plugin's limit.
pub const MAX_BOOKMARKS: usize = 500;

impl ListDoc<Bookmark> {
    /// Bookmarks in one item, in time order.
    pub fn for_item(&self, item: &str) -> Vec<Bookmark> {
        let mut out: Vec<Bookmark> = self
            .items
            .iter()
            .filter(|b| b.item == item)
            .cloned()
            .collect();
        out.sort_by(|a, b| a.t.total_cmp(&b.t));
        out
    }

    /// Adds a bookmark unless one already sits within two seconds of it (a
    /// double press). Drops the oldest once the cap is reached.
    pub fn add(&mut self, bookmark: Bookmark) -> bool {
        let near = self
            .items
            .iter()
            .any(|b| b.item == bookmark.item && (b.t - bookmark.t).abs() < 2.0);
        if near {
            return false;
        }
        self.items.push(bookmark);
        if self.items.len() > MAX_BOOKMARKS {
            self.items.remove(0);
        }
        true
    }

    /// Removes the bookmark at `t` in `item`.
    pub fn remove(&mut self, item: &str, t: f64) {
        self.items
            .retain(|b| !(b.item == item && (b.t - t).abs() < 0.01));
    }
}

/// One person's review of a title, as the plugin returns it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Review {
    /// Reviewer's user id (32 hex digits, no dashes).
    pub user_id: String,
    /// Reviewer's name when they wrote it.
    pub user_name: String,
    /// Rating, 1 to 10.
    pub rating: u8,
    /// Text (may be empty).
    #[serde(default)]
    pub text: String,
    /// When it was last saved, ISO 8601 UTC.
    #[serde(default)]
    pub updated: String,
}

impl Review {
    /// Whether this review was written by `user_id` (Jellyfin ids come with or
    /// without dashes depending on the endpoint).
    pub fn is_by(&self, user_id: &str) -> bool {
        self.user_id.eq_ignore_ascii_case(&user_id.replace('-', ""))
    }
}

/// Longest review text the plugin accepts.
pub const MAX_REVIEW_TEXT: usize = 2000;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_and_unknown_documents_read_as_empty() {
        assert!(ListDoc::<ListedTitle>::parse("{}").items.is_empty());
        assert!(ListDoc::<ListedTitle>::parse("nope").items.is_empty());
        assert!(
            ListDoc::<ListedTitle>::parse(r#"{"v":9,"items":[{"id":"a"}]}"#)
                .items
                .is_empty()
        );
        let doc = ListDoc::<ListedTitle>::parse(r#"{"v":1,"items":[{"id":"a"}]}"#);
        assert!(doc.contains("a"));
    }

    #[test]
    fn toggle_round_trips() {
        let mut doc = ListDoc::<ListedTitle>::default();
        assert!(doc.toggle("a", "Alien"));
        assert!(!doc.toggle("a", "Alien"));
        assert!(doc.items.is_empty());
        doc.toggle("b", "Brazil");
        let back = ListDoc::<ListedTitle>::parse(&doc.to_json());
        assert_eq!(back, doc);
    }

    #[test]
    fn continue_watching_removal_is_separate_from_hiding() {
        let mut doc = ListDoc::<ListedTitle>::default();
        assert!(doc.remove_from_resume("ep", "Ep"));
        assert!(!doc.remove_from_resume("ep", "Ep"));
        assert!(doc.hides_from_resume("ep"));
        assert!(!doc.contains("ep"));
        assert!(doc.removed_from_resume("ep"));
        // Hiding everywhere replaces it; unhiding clears it entirely.
        assert!(doc.toggle("ep", "Ep"));
        assert_eq!(doc.items.len(), 1);
        assert!(!doc.removed_from_resume("ep"));
        assert!(!doc.toggle("ep", "Ep"));
        assert!(doc.items.is_empty());
        doc.remove_from_resume("a", "A");
        doc.remove_from_resume("b", "B");
        assert!(doc.restore_to_resume(&["a", "zzz"]));
        assert!(!doc.hides_from_resume("a"));
        assert!(doc.hides_from_resume("b"));
        // Old documents without a scope still mean "everywhere".
        let old = ListDoc::<ListedTitle>::parse(r#"{"v":1,"items":[{"id":"x","name":"X"}]}"#);
        assert!(old.contains("x"));
        assert!(!old.to_json().contains("scope"));
    }

    #[test]
    fn list_links_match_the_plugin() {
        for ok in [
            "https://mdblist.com/lists/garycrawfordgc/latest-tv-shows",
            "mdblist.com/lists/linaspurinis/top-watched-movies-of-the-week/",
            "https://mdblist.com/lists/14",
            "https://www.themoviedb.org/list/8136-best-picture",
            "https://themoviedb.org/list/28",
            " 8136 ",
        ] {
            assert!(list_link_ok(ok), "{ok}");
        }
        for bad in [
            "",
            "https://example.com/lists/a/b",
            "https://mdblist.com/lists/a/b/../../admin",
            "https://mdblist.com/lists/a%2F..%2Fx/b",
            "ftp://mdblist.com/lists/a/b",
            "https://www.themoviedb.org/movie/603",
            "https://mdblist.com.evil.test/lists/a/b",
        ] {
            assert!(!list_link_ok(bad), "{bad}");
        }
        // Links stay out of what non-admins are sent back.
        let json = serde_json::to_string(&ListRow {
            id: "0a1b2c3d".into(),
            title: "Oscars".into(),
            link: String::new(),
        })
        .unwrap();
        assert!(!json.contains("Link"));
    }

    #[test]
    fn info_parses_with_and_without_extras() {
        let old: CompanionInfo = serde_json::from_str(r#"{"Version":"0.1.0.12"}"#).unwrap();
        assert!(!old.maintenance.is_active());
        assert_eq!(old.branding.logo_version, 0);
        assert_eq!(old.branding.banner_version, 0);
        let new: CompanionInfo = serde_json::from_str(
            r##"{"Version":"0.2.0.12","Maintenance":{"State":"Active","Message":"Disk swap","StartsUtc":null,"EndsUtc":"2026-10-16T22:00:00Z","LockOut":true},
                "Branding":{"Name":"Home","Message":"","Accent":"#7DB8E8","LogoVersion":2,"BannerVersion":3}}"##,
        )
        .unwrap();
        assert!(new.maintenance.is_active() && new.maintenance.lock_out);
        assert_eq!(new.branding.accent, "#7DB8E8");
        assert_eq!(new.branding.banner_version, 3);
        assert_eq!(BrandImage::Banner.path_name(), "Banner");
    }

    #[test]
    fn bookmarks_skip_double_presses_and_sort() {
        let mut doc = ListDoc::<Bookmark>::default();
        let mk = |t| Bookmark {
            item: "x".into(),
            name: String::new(),
            t,
            label: String::new(),
        };
        assert!(doc.add(mk(90.0)));
        assert!(!doc.add(mk(91.5)));
        assert!(doc.add(mk(10.0)));
        let times: Vec<f64> = doc.for_item("x").iter().map(|b| b.t).collect();
        assert_eq!(times, vec![10.0, 90.0]);
        doc.remove("x", 90.0);
        assert_eq!(doc.for_item("x").len(), 1);
        assert!(doc.for_item("y").is_empty());
    }

    #[test]
    fn bookmarks_are_capped() {
        let mut doc = ListDoc::<Bookmark>::default();
        for i in 0..(MAX_BOOKMARKS + 3) {
            doc.add(Bookmark {
                item: "x".into(),
                name: String::new(),
                t: i as f64 * 10.0,
                label: String::new(),
            });
        }
        assert_eq!(doc.items.len(), MAX_BOOKMARKS);
        assert_eq!(doc.items[0].t, 30.0);
    }

    #[test]
    fn review_matches_dashed_ids() {
        let r: Review = serde_json::from_str(
            r#"{"UserId":"0a1b2c3d4e5f60718293a4b5c6d7e8f9","UserName":"Sam","Rating":8,"Text":"","Updated":"2026-10-16T10:00:00Z"}"#,
        )
        .unwrap();
        assert!(r.is_by("0a1b2c3d-4e5f-6071-8293-a4b5c6d7e8f9"));
        assert!(!r.is_by("ffffffff-4e5f-6071-8293-a4b5c6d7e8f9"));
    }
}
