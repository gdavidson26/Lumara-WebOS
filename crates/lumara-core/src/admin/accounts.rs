//! # Accounts: users, devices and API keys (admins)
//!
//! The types and rules behind the Server screen's Users, Devices and API keys
//! tabs, and the [`AccountAdmin`] trait a server adapter implements to provide
//! them. The trait is reached through
//! [`MediaServer::accounts`](crate::server::MediaServer::accounts) instead of
//! adding a dozen more methods to `MediaServer`.
//!
//! **Policies are saved whole.** Jellyfin replaces a user's whole policy on
//! every save (`POST /Users/{id}/Policy`), so [`AccountPolicy`] keeps every field
//! it doesn't model in [`AccountPolicy::extra`] and writes them back unchanged.
//! A newer server's fields (or an older server's) survive a save from Lumara.
//! The field names follow Jellyfin's `UserPolicy`; Emby (Phase 12) shares the
//! lineage and gets its own quirks layer if it drifts.
//!
//! **Nobody locks the server out.** [`check_change`] refuses deleting,
//! demoting or disabling yourself and removing the last enabled
//! administrator. The UI hides those actions; the rule is kept here so it's
//! tested once and every screen agrees.
//!
//! **Keys stay secret.** An [`ApiKey`] holds the key only so it can be shown
//! once after creation and revoked later; its `Debug` hides it, and screens
//! show [`ApiKey::masked`]. Device lists never carry access tokens (the
//! adapter doesn't read that field).

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::CoreResult;
use crate::http::BoxFuture;
use crate::model::PublicUser;

/// One user account, as the Users list shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct UserSummary {
    /// User id.
    pub id: String,
    /// User name (also what they type to sign in).
    pub name: String,
    /// Administrator.
    pub is_admin: bool,
    /// Can't sign in.
    pub is_disabled: bool,
    /// Left off the sign-in screen's list of people.
    pub is_hidden: bool,
    /// Signing in needs a password. Jellyfin 12 reports true for everyone
    /// (see CLAUDE.md §18, Phase 5), so the UI doesn't lean on it.
    pub has_password: bool,
    /// Last time they used the server, ISO 8601 UTC.
    pub last_active: Option<String>,
    /// Profile picture tag, if they have one.
    pub image_tag: Option<String>,
}

impl UserSummary {
    /// The same person as a [`PublicUser`], for the profile picture address
    /// (`MediaServer::user_image_url`).
    pub fn as_public(&self) -> PublicUser {
        PublicUser {
            id: self.id.clone(),
            name: self.name.clone(),
            has_password: self.has_password,
            image_tag: self.image_tag.clone(),
        }
    }
}

/// When someone may use the server: one day (or group of days) and hours.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct AccessSchedule {
    /// "Sunday".."Saturday", "Everyday", "Weekday" or "Weekend".
    pub day_of_week: String,
    /// Start hour, 0..24 (halves allowed: 7.5 = 07:30).
    pub start_hour: f64,
    /// End hour, 0..24.
    pub end_hour: f64,
    /// Fields Lumara doesn't edit (Id, UserId), sent back as they came.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl AccessSchedule {
    /// Days a schedule can name, in the order the UI offers them.
    pub const DAYS: [&'static str; 10] = [
        "Everyday",
        "Weekday",
        "Weekend",
        "Monday",
        "Tuesday",
        "Wednesday",
        "Thursday",
        "Friday",
        "Saturday",
        "Sunday",
    ];

    /// A new schedule. Hours are clamped to 0..24 and swapped if reversed.
    pub fn new(day: &str, start: f64, end: f64) -> Self {
        let (a, b) = (start.clamp(0.0, 24.0), end.clamp(0.0, 24.0));
        Self {
            day_of_week: day.to_string(),
            start_hour: a.min(b),
            end_hour: a.max(b),
            extra: Map::new(),
        }
    }
}

/// What a user may do, as Jellyfin's `UserPolicy`. Only the fields Lumara's
/// editor shows are typed; everything else rides along in `extra`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct AccountPolicy {
    /// Full control of the server.
    #[serde(default)]
    pub is_administrator: bool,
    /// Can't sign in.
    #[serde(default)]
    pub is_disabled: bool,
    /// Left off the sign-in screen's list.
    #[serde(default)]
    pub is_hidden: bool,
    /// May sign in from outside the home network.
    #[serde(default)]
    pub enable_remote_access: bool,
    /// May play anything at all.
    #[serde(default)]
    pub enable_media_playback: bool,
    /// The server may convert audio for them.
    #[serde(default)]
    pub enable_audio_playback_transcoding: bool,
    /// The server may convert video for them.
    #[serde(default)]
    pub enable_video_playback_transcoding: bool,
    /// The server may repackage files without converting them.
    #[serde(default)]
    pub enable_playback_remuxing: bool,
    /// May download files (the standard apps' Download button).
    #[serde(default)]
    pub enable_content_downloading: bool,
    /// May delete media from the server.
    #[serde(default)]
    pub enable_content_deletion: bool,
    /// May create and edit collections.
    #[serde(default)]
    pub enable_collection_management: bool,
    /// May download and delete subtitles.
    #[serde(default)]
    pub enable_subtitle_management: bool,
    /// May watch live TV.
    #[serde(default)]
    pub enable_live_tv_access: bool,
    /// May manage recordings and tuners.
    #[serde(default)]
    pub enable_live_tv_management: bool,
    /// May control other people's sessions (play, pause, send messages).
    #[serde(default)]
    pub enable_remote_control_of_other_users: bool,
    /// May control shared devices (ones nobody is signed in on).
    #[serde(default)]
    pub enable_shared_device_control: bool,
    /// Every library, including ones added later.
    #[serde(default)]
    pub enable_all_folders: bool,
    /// Library ids when `enable_all_folders` is off.
    #[serde(default)]
    pub enabled_folders: Vec<String>,
    /// Highest rating score they may see (`None` = no limit).
    #[serde(default)]
    pub max_parental_rating: Option<i32>,
    /// Kinds of unrated items hidden from them ("Movie", "Series"...).
    #[serde(default)]
    pub block_unrated_items: Vec<String>,
    /// Items with any of these tags are hidden.
    #[serde(default)]
    pub blocked_tags: Vec<String>,
    /// If any are set, only items with one of these tags are shown.
    #[serde(default)]
    pub allowed_tags: Vec<String>,
    /// When they may use the server (empty = any time).
    #[serde(default)]
    pub access_schedules: Vec<AccessSchedule>,
    /// Bitrate limit outside the home network, bits per second (0 = none).
    #[serde(default)]
    pub remote_client_bitrate_limit: i64,
    /// Most devices playing at once (0 = no limit).
    #[serde(default)]
    pub max_active_sessions: i32,
    /// Failed sign-ins before the account locks (-1 = server default, 0 =
    /// never).
    #[serde(default)]
    pub login_attempts_before_lockout: i32,
    /// SyncPlay: "CreateAndJoinGroups", "JoinGroups" or "None".
    #[serde(default)]
    pub sync_play_access: String,
    /// Every other field, written back unchanged.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Kinds of unrated items a policy can hide, in the UI's order.
pub const UNRATED_KINDS: [&str; 7] = [
    "Movie",
    "Series",
    "Music",
    "Book",
    "LiveTvChannel",
    "LiveTvProgram",
    "ChannelContent",
];

/// SyncPlay levels, most to least.
pub const SYNC_PLAY_LEVELS: [&str; 3] = ["CreateAndJoinGroups", "JoinGroups", "None"];

/// One rating level the server knows (several names can share a score:
/// "PG-13" and "12A" both mean 13 on Jellyfin 12).
#[derive(Debug, Clone, PartialEq)]
pub struct RatingLevel {
    /// The score the policy stores.
    pub score: i32,
    /// Rating names at this score, as the server lists them.
    pub names: Vec<String>,
}

/// Groups the server's rating list (`/Localization/ParentalRatings`, one
/// entry per name) into levels by score, lowest first. Names keep the
/// server's order; duplicates are dropped.
pub fn rating_levels(list: &[(String, i32)]) -> Vec<RatingLevel> {
    let mut out: Vec<RatingLevel> = Vec::new();
    for (name, score) in list {
        match out.iter_mut().find(|l| l.score == *score) {
            Some(l) => {
                if !l.names.contains(name) {
                    l.names.push(name.clone());
                }
            }
            None => out.push(RatingLevel {
                score: *score,
                names: vec![name.clone()],
            }),
        }
    }
    out.sort_by_key(|l| l.score);
    out
}

/// A library, for the access list.
#[derive(Debug, Clone, PartialEq)]
pub struct LibraryRef {
    /// Library (folder) id, as `EnabledFolders` stores it.
    pub id: String,
    /// Library name.
    pub name: String,
}

/// A device that has signed in to the server.
#[derive(Debug, Clone, PartialEq)]
pub struct Device {
    /// Device id.
    pub id: String,
    /// The admin's name for it, else the device's own.
    pub name: String,
    /// The app, e.g. "Lumara" or "Jellyfin Android".
    pub app: String,
    /// App version.
    pub app_version: String,
    /// Who used it last.
    pub last_user: String,
    /// Their id.
    pub last_user_id: String,
    /// When, ISO 8601 UTC.
    pub last_active: Option<String>,
}

/// An API key (for scripts and other servers).
#[derive(Clone, PartialEq)]
pub struct ApiKey {
    /// The name it was created with ("App name" in the standard dashboard).
    pub app: String,
    /// Created, ISO 8601 UTC.
    pub created: Option<String>,
    /// Last used, ISO 8601 UTC.
    pub last_active: Option<String>,
    /// The key. Never logged; shown in full only right after creation.
    key: String,
}

impl ApiKey {
    /// Wraps a key read from the server.
    pub fn new(
        app: String,
        created: Option<String>,
        last_active: Option<String>,
        key: String,
    ) -> Self {
        Self {
            app,
            created,
            last_active,
            key,
        }
    }

    /// The full key, for the one-time display after creating it and for
    /// revoking it. Don't put it anywhere else.
    pub fn secret(&self) -> &str {
        &self.key
    }

    /// The last four characters, enough to tell keys apart.
    pub fn masked(&self) -> String {
        let n = self.key.chars().count();
        let tail: String = self.key.chars().skip(n.saturating_sub(4)).collect();
        format!("…{tail}")
    }
}

impl std::fmt::Debug for ApiKey {
    // Never print the key itself (logs, panics, dev panel).
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ApiKey")
            .field("app", &self.app)
            .field("created", &self.created)
            .field("key", &self.masked())
            .finish()
    }
}

/// A change to a user account that could lock people out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RiskyChange {
    /// Deleting the account.
    Delete,
    /// Taking away administrator.
    Demote,
    /// Disabling the account.
    Disable,
}

/// Why a [`RiskyChange`] is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// You can't do that to your own account.
    Yourself,
    /// It would leave no enabled administrator.
    LastAdmin,
}

/// Whether `change` to `target` is allowed when `me` is signed in. `users`
/// is the current user list.
pub fn check_change(
    users: &[UserSummary],
    me: &str,
    target: &str,
    change: RiskyChange,
) -> Result<(), Refusal> {
    if target == me {
        return Err(Refusal::Yourself);
    }
    let Some(t) = users.iter().find(|u| u.id == target) else {
        return Ok(());
    };
    let other_admins = users
        .iter()
        .filter(|u| u.id != target && u.is_admin && !u.is_disabled)
        .count();
    if t.is_admin && !t.is_disabled && other_admins == 0 {
        return Err(Refusal::LastAdmin);
    }
    let _ = change; // every risky change has the same two rules today
    Ok(())
}

/// Longest user name Lumara accepts.
pub const MAX_USER_NAME: usize = 64;

/// Whether `name` is a user name Jellyfin accepts: letters, digits and
/// `_ -'.@+` and spaces, not starting or ending with a space. Same rule as
/// Jellyfin's `UserManager` (`^(?!\s)[\w\ \-'._@+]+(?<!\s)$`,
/// <https://github.com/jellyfin/jellyfin/blob/master/Jellyfin.Server.Implementations/Users/UserManager.cs>).
pub fn valid_user_name(name: &str) -> bool {
    !name.is_empty()
        && name.chars().count() <= MAX_USER_NAME
        && name.trim() == name
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || " _-'.@+".contains(c))
}

/// User, device and API key management on a server (admins only; the server
/// refuses everyone else).
pub trait AccountAdmin {
    /// Every account, sorted by name.
    fn users(&self) -> BoxFuture<'_, CoreResult<Vec<UserSummary>>>;
    /// One account's policy.
    fn user_policy(&self, user_id: &str) -> BoxFuture<'_, CoreResult<AccountPolicy>>;
    /// Saves a whole policy (see the module notes).
    fn save_user_policy<'a>(
        &'a self,
        user_id: &'a str,
        policy: &'a AccountPolicy,
    ) -> BoxFuture<'a, CoreResult<()>>;
    /// Creates an account; an empty password means none.
    fn create_user<'a>(
        &'a self,
        name: &'a str,
        password: &'a str,
    ) -> BoxFuture<'a, CoreResult<UserSummary>>;
    /// Deletes an account and its watch history.
    fn delete_user<'a>(&'a self, user_id: &'a str) -> BoxFuture<'a, CoreResult<()>>;
    /// Renames an account.
    fn rename_user<'a>(&'a self, user_id: &'a str, name: &'a str) -> BoxFuture<'a, CoreResult<()>>;
    /// Sets a new password, or removes it with `None`.
    fn set_user_password<'a>(
        &'a self,
        user_id: &'a str,
        password: Option<&'a str>,
    ) -> BoxFuture<'a, CoreResult<()>>;
    /// Libraries, for the access list.
    fn libraries(&self) -> BoxFuture<'_, CoreResult<Vec<LibraryRef>>>;
    /// Rating levels the server knows, lowest first.
    fn rating_levels(&self) -> BoxFuture<'_, CoreResult<Vec<RatingLevel>>>;
    /// Devices that have signed in, most recent first.
    fn devices(&self) -> BoxFuture<'_, CoreResult<Vec<Device>>>;
    /// Gives a device a name of the admin's choosing ("" = its own name).
    fn rename_device<'a>(&'a self, id: &'a str, name: &'a str) -> BoxFuture<'a, CoreResult<()>>;
    /// Forgets a device, which signs it out.
    fn delete_device<'a>(&'a self, id: &'a str) -> BoxFuture<'a, CoreResult<()>>;
    /// API keys, newest first.
    fn api_keys(&self) -> BoxFuture<'_, CoreResult<Vec<ApiKey>>>;
    /// Creates a key named `app` and returns it.
    fn create_api_key<'a>(&'a self, app: &'a str) -> BoxFuture<'a, CoreResult<ApiKey>>;
    /// Revokes a key.
    fn revoke_api_key<'a>(&'a self, key: &'a ApiKey) -> BoxFuture<'a, CoreResult<()>>;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn user(id: &str, admin: bool, disabled: bool) -> UserSummary {
        UserSummary {
            id: id.into(),
            name: id.into(),
            is_admin: admin,
            is_disabled: disabled,
            is_hidden: false,
            has_password: true,
            last_active: None,
            image_tag: None,
        }
    }

    #[test]
    fn nobody_locks_the_server_out() {
        let users = vec![
            user("me", true, false),
            user("sam", true, false),
            user("kid", false, false),
        ];
        assert_eq!(
            check_change(&users, "me", "me", RiskyChange::Delete),
            Err(Refusal::Yourself)
        );
        assert_eq!(
            check_change(&users, "me", "sam", RiskyChange::Demote),
            Ok(())
        );
        assert_eq!(
            check_change(&users, "me", "kid", RiskyChange::Delete),
            Ok(())
        );
        // "me" is disabled somehow; sam is the last working admin.
        let users = vec![user("me", true, true), user("sam", true, false)];
        assert_eq!(
            check_change(&users, "me", "sam", RiskyChange::Disable),
            Err(Refusal::LastAdmin)
        );
        // Removing a disabled admin is fine while another works.
        let users = vec![user("me", true, false), user("old", true, true)];
        assert_eq!(
            check_change(&users, "me", "old", RiskyChange::Delete),
            Ok(())
        );
    }

    #[test]
    fn user_names() {
        for ok in ["sam", "Sam O'Neil", "kid.2", "ana@home", "Zoë", "a_b-c+d"] {
            assert!(valid_user_name(ok), "{ok}");
        }
        for bad in [
            "",
            " sam",
            "sam ",
            "a/b",
            "a<b>",
            "semi;colon",
            &"x".repeat(65),
        ] {
            assert!(!valid_user_name(bad), "{bad}");
        }
    }

    #[test]
    fn policy_keeps_unknown_fields() {
        let json = r#"{"IsAdministrator":false,"EnableAllFolders":false,"EnabledFolders":["a1"],
            "MaxParentalRating":13,"AccessSchedules":[{"Id":4,"UserId":"u","DayOfWeek":"Weekday","StartHour":7.5,"EndHour":20}],
            "AuthenticationProviderId":"Default","SomethingNew":{"x":1},"EnableLyricManagement":true}"#;
        let mut p: AccountPolicy = serde_json::from_str(json).unwrap();
        assert_eq!(p.max_parental_rating, Some(13));
        assert_eq!(p.access_schedules[0].start_hour, 7.5);
        p.enable_all_folders = true;
        let back: Value = serde_json::to_value(&p).unwrap();
        assert_eq!(back["AuthenticationProviderId"], "Default");
        assert_eq!(back["SomethingNew"]["x"], 1);
        assert_eq!(back["EnableLyricManagement"], true);
        assert_eq!(back["EnableAllFolders"], true);
        assert_eq!(back["AccessSchedules"][0]["Id"], 4);
        assert_eq!(back["AccessSchedules"][0]["DayOfWeek"], "Weekday");
    }

    #[test]
    fn ratings_group_by_score() {
        let list = vec![
            ("PG-13".to_string(), 13),
            ("G".to_string(), 0),
            ("12A".to_string(), 13),
            ("PG-13".to_string(), 13),
            ("R".to_string(), 17),
        ];
        let l = rating_levels(&list);
        assert_eq!(
            l.iter().map(|l| l.score).collect::<Vec<_>>(),
            vec![0, 13, 17]
        );
        assert_eq!(l[1].names, vec!["PG-13", "12A"]);
    }

    #[test]
    fn keys_never_print() {
        let k = ApiKey::new("Script".into(), None, None, "abcdef0123456789".into());
        assert_eq!(k.masked(), "…6789");
        assert!(!format!("{k:?}").contains("abcdef"));
        assert_eq!(k.secret(), "abcdef0123456789");
    }

    #[test]
    fn schedules_are_ordered_and_clamped() {
        let s = AccessSchedule::new("Weekend", 22.0, 30.0);
        assert_eq!((s.start_hour, s.end_hour), (22.0, 24.0));
        let s = AccessSchedule::new("Monday", 18.0, 6.0);
        assert_eq!((s.start_hour, s.end_hour), (6.0, 18.0));
    }
}
