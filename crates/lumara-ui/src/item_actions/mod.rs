//! The actions menu for a title: what the "More" button on a title's page and
//! a right-click, long press or Menu key on any card open.
//!
//! Every good Jellyfin client has this menu; Lumara's offers, depending on the
//! title and what the account may do:
//! - play, go to the show, mark watched or unwatched, favorite;
//! - add to a playlist or collection (and remove, when opened from one);
//! - Companion plugin lists: hide, remove from Continue watching, Spoiler Guard;
//! - for admins: identify, refresh details, edit details;
//! - delete, when the server allows it for this title (always confirmed).
//!
//! Screens open it with [`ItemActions::open`]; after anything changes, the
//! `revision` signal goes up so screens showing the title reload it.

mod edit;
mod identify;
mod pickers;

use std::time::Duration;

use dioxus::prelude::*;
use lumara_core::model::{ItemKind, MediaItem};

use crate::app::Route;
use crate::companion::use_companion;
use crate::components::{Button, Dialog, DialogAction};
use crate::i18n::t;
use crate::icons::Icon;
use crate::requests::report::{ReportDialog, ReportTarget};
use crate::session::use_connection;

/// Focus scope of the menu (see [`crate::components::Dialog`]).
const SCOPE: &str = "itemmenu";

/// Where the menu was opened from, for "Remove from ..." actions.
#[derive(Debug, Clone, PartialEq)]
pub enum Origin {
    /// A card or a title's page.
    Anywhere,
    /// A collection's page: (collection id, name).
    Collection(String, String),
    /// A playlist's page, for "Remove from" and "Move up/down".
    Playlist {
        /// Playlist id.
        id: String,
        /// This entry's id in the playlist (a title can appear twice).
        entry: String,
        /// Playlist name, for the menu's labels.
        name: String,
        /// The entry's position, from 0.
        pos: usize,
        /// How many entries the playlist has.
        len: usize,
    },
}

/// What the menu is open for.
#[derive(Debug, Clone, PartialEq)]
pub struct Target {
    /// The title.
    pub item: MediaItem,
    /// Where it was opened from.
    pub origin: Origin,
}

/// Shared state for the actions menu, provided by the app root.
#[derive(Clone, Copy)]
pub struct ItemActions {
    target: Signal<Option<Target>>,
    /// Goes up after any change made from the menu (watched, favorite,
    /// details, deleted...), so screens showing titles reload them.
    pub revision: Signal<u64>,
    toast: Signal<Option<String>>,
}

impl ItemActions {
    /// Nothing open.
    pub fn init() -> Self {
        Self {
            target: Signal::new(None),
            revision: Signal::new(0),
            toast: Signal::new(None),
        }
    }

    /// Opens the menu for a title.
    pub fn open(self, item: MediaItem) {
        self.open_from(item, Origin::Anywhere);
    }

    /// Opens the menu for a title shown inside a collection or playlist.
    pub fn open_from(mut self, item: MediaItem, origin: Origin) {
        self.target.set(Some(Target { item, origin }));
    }

    fn close(mut self) {
        self.target.set(None);
    }

    /// Something changed on the server: screens reload what they show.
    pub fn changed(mut self) {
        let next = *self.revision.peek() + 1;
        self.revision.set(next);
    }

    /// Shows a short message at the bottom of the screen.
    pub fn flash(mut self, text: String) {
        self.toast.set(Some(text.clone()));
        // Detached: the menu that asked for the toast usually closes right
        // away, and a task tied to it would be cancelled before clearing.
        dioxus::core::spawn_forever(async move {
            crate::time::sleep(Duration::from_millis(2400)).await;
            if self.toast.peek().as_deref() == Some(text.as_str()) {
                self.toast.set(None);
            }
        });
    }
}

/// Returns the actions menu state from context.
pub fn use_item_actions() -> ItemActions {
    use_context::<ItemActions>()
}

/// Renders the open menu (if any) and the toast. Placed once in the shell.
#[component]
pub fn ItemMenuHost() -> Element {
    let actions = use_item_actions();
    let target = actions.target.read().clone();
    rsx! {
        if let Some(t) = target {
            for key in [format!("{}-{:?}", t.item.id, t.origin)] {
                ItemMenu { key: "{key}", target: t.clone() }
            }
        }
        if let Some(msg) = actions.toast.read().clone() {
            div { class: "lm-toast", role: "status", "{msg}" }
        }
    }
}

/// Which part of the menu is showing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum View {
    Main,
    Collections,
    Playlists,
    Identify,
    Edit,
    Refresh,
    Delete,
    /// Telling the people who run the server that something is wrong with it.
    Report,
}

#[component]
fn ItemMenu(target: Target) -> Element {
    let actions = use_item_actions();
    let conn = use_connection();
    let mut view = use_signal(|| View::Main);
    // The card's copy may lack fields (can it be deleted?) or be stale, so
    // load the title fresh; the menu shows straight away with what it has.
    let id = target.item.id.clone();
    let fresh = use_resource(move || {
        let id = id.clone();
        async move { conn.server()?.item(&id).await.ok() }
    });
    let item = fresh
        .read()
        .clone()
        .flatten()
        .unwrap_or_else(|| target.item.clone());
    let title = match view() {
        View::Main => item.title.clone(),
        View::Collections => t("actions.collection_title").to_string(),
        View::Playlists => t("actions.playlist_title").to_string(),
        View::Identify => t("actions.identify_title").to_string(),
        View::Edit => t("actions.edit_title").to_string(),
        View::Refresh => t("actions.refresh_title").to_string(),
        View::Delete => t("actions.delete_title").to_string(),
        View::Report => String::new(),
    };
    // Focus the first action when the menu opens.
    let initial = Some(
        if item.kind.is_playable() {
            "itemmenu-play"
        } else if matches!(item.kind, ItemKind::Series | ItemKind::Season) {
            "itemmenu-watched"
        } else {
            "itemmenu-fav"
        }
        .to_string(),
    );
    let back_to = initial.clone().unwrap_or_default();
    let back = Callback::new(move |_: ()| {
        view.set(View::Main);
        focus_soon(back_to.clone());
    });
    let wide = matches!(view(), View::Identify | View::Edit);
    if view() == View::Report {
        // A dialog of its own, in place of the menu.
        let target = ReportTarget::Item {
            id: item.id.clone(),
            name: item.title.clone(),
        };
        return rsx! { ReportDialog { target, onclose: move |_| actions.close() } };
    }
    rsx! {
        // Back/Esc in a sub-view returns to the main menu, like a TV app's
        // Back key; on the main menu it closes.
        Dialog { scope: SCOPE.to_string(), title, wide, initial, onclose: move |_| actions.close(),
            onback: move |_| if view() == View::Main { actions.close() } else { back.call(()) },
            match view() {
                View::Main => rsx! { MainMenu { item: item.clone(), origin: target.origin.clone(), view } },
                View::Collections => rsx! { pickers::CollectionPicker { item: item.clone(), onback: back } },
                View::Playlists => rsx! { pickers::PlaylistPicker { item: item.clone(), onback: back } },
                View::Identify => rsx! { identify::Identify { item: item.clone(), onback: back } },
                View::Edit => rsx! { edit::EditDetails { item: item.clone(), onback: back } },
                View::Refresh => rsx! { RefreshMenu { item: item.clone() } },
                View::Delete => rsx! { DeleteConfirm { item: item.clone(), onback: back } },
                View::Report => rsx! {},
            }
        }
    }
}

/// Moves focus into a sub-view once it has rendered.
///
/// The timer runs with `spawn_forever`: the button that asked for it is
/// usually part of the view being replaced, and a plain `spawn` would be
/// cancelled along with that button before the timer fires.
pub fn focus_soon(id: impl Into<String>) {
    let id = id.into();
    let f = consume_context::<crate::focus::FocusManager>();
    dioxus::core::spawn_forever(async move {
        crate::time::sleep(Duration::from_millis(40)).await;
        f.focus(&id);
    });
}

/// "Move up" / "Move down" in a playlist: moves the entry to `to`.
#[component]
fn MoveAction(playlist: String, entry: String, to: usize, up: bool) -> Element {
    let label = t(if up {
        "actions.move_up"
    } else {
        "actions.move_down"
    });
    rsx! {
        DialogAction { id: if up { "itemmenu-move-up" } else { "itemmenu-move-down" }, group: SCOPE.to_string(),
            icon: Icon::Sort, label: label.to_string(),
            onactivate: move |_| {
                let (pid, entry) = (playlist.clone(), entry.clone());
                let server = consume_context::<crate::session::Connection>().server();
                run(async move {
                    match server {
                        Some(s) => s.move_playlist_entry(&pid, &entry, to as u32).await,
                        None => Ok(()),
                    }
                }, t("actions.done_moved").to_string());
            } }
    }
}

/// Runs a server call from the menu: on success, flash `done`, mark the
/// library changed and close; on failure, flash the error and stay open.
fn run<F>(fut: F, done: String)
where
    F: std::future::Future<Output = lumara_core::CoreResult<()>> + 'static,
{
    let actions = consume_context::<ItemActions>();
    spawn(async move {
        match fut.await {
            Ok(()) => {
                actions.changed();
                actions.flash(done);
                actions.close();
            }
            Err(e) => actions.flash(crate::fault::error_text(&e)),
        }
    });
}

#[component]
fn MainMenu(item: MediaItem, origin: Origin, view: Signal<View>) -> Element {
    let actions = use_item_actions();
    let conn = use_connection();
    let companion = use_companion();
    let nav = navigator();
    let policy = *conn.policy.read();
    let admin = *conn.admin.read();
    let plugin = *companion.available.read();
    let kind = item.kind;
    let g = SCOPE.to_string();

    let playable = kind.is_playable();
    let resume = item
        .user
        .resume_seconds
        .filter(|s| *s > 0 && !item.user.played);
    let watchable = matches!(
        kind,
        ItemKind::Movie | ItemKind::Episode | ItemKind::Series | ItemKind::Season
    );
    let playlistable = matches!(
        kind,
        ItemKind::Movie
            | ItemKind::Episode
            | ItemKind::Series
            | ItemKind::Season
            | ItemKind::Album
            | ItemKind::Track
    );
    let collectable = policy.can_manage_collections()
        && matches!(kind, ItemKind::Movie | ItemKind::Series | ItemKind::Album);
    let identifiable = admin
        && matches!(
            kind,
            ItemKind::Movie
                | ItemKind::Series
                | ItemKind::Collection
                | ItemKind::Album
                | ItemKind::Artist
                | ItemKind::Person
        );
    let hideable = plugin && matches!(kind, ItemKind::Movie | ItemKind::Series);
    let hidden = hideable && companion.is_hidden(&item.id);
    let resume_removable =
        plugin && !hidden && ((playable && resume.is_some()) || kind == ItemKind::Series);
    let removed = resume_removable && companion.is_removed_from_resume(&item.id);
    let guardable = plugin && kind == ItemKind::Series;
    let guarding = guardable && companion.is_guarded(&item.id);
    // Problem reports go to Seerr, through the plugin.
    let reportable = watchable && {
        let requests = crate::requests::use_requests();
        let f = requests.features.read();
        f.create_issues && f.can_discover()
    };

    let (played, favorite) = (item.user.played, item.user.favorite);
    let id = item.id.clone();
    let name = item.title.clone();
    let series = item.episode.as_ref().map(|e| e.series_id.clone());

    let play_item = item.clone();
    let watched_id = id.clone();
    let fav_id = id.clone();
    let fav_item = item.clone();
    let taste = crate::taste::use_taste();
    let (hide_id, hide_name) = (id.clone(), name.clone());
    let (res_id, res_name) = (id.clone(), name.clone());
    let (guard_id, guard_name) = (id.clone(), name.clone());
    let remove_ctx = origin.clone();
    let remove_id = id.clone();

    rsx! {
        div { role: "menu",
            if playable {
                DialogAction { id: "itemmenu-play", group: g.clone(), icon: Icon::Play,
                    label: match resume {
                        Some(at) => t("details.resume").replace("{t}", &crate::screens::player::session::format_time(at as f64)),
                        None => t("details.play").to_string(),
                    },
                    onactivate: move |_| {
                        actions.close();
                        consume_context::<crate::queue::PlayQueue>().play_item(play_item.clone(), resume.unwrap_or(0));
                    } }
            }
            if let Some(sid) = series {
                DialogAction { id: "itemmenu-show", group: g.clone(), icon: Icon::ChevronRight, label: t("actions.go_to_show").to_string(),
                    onactivate: move |_| { actions.close(); nav.push(Route::Details { id: sid.clone() }); } }
            }
            if watchable {
                DialogAction { id: "itemmenu-watched", group: g.clone(), icon: Icon::Check,
                    label: t(if played { "details.mark_unwatched" } else { "details.mark_watched" }).to_string(),
                    onactivate: move |_| {
                        let id = watched_id.clone();
                        let done = t(if played { "actions.done_unwatched" } else { "actions.done_watched" }).to_string();
                        let server = consume_context::<crate::session::Connection>().server();
                        run(async move {
                            match server {
                                Some(s) => s.set_played(&id, !played).await,
                                None => Ok(()),
                            }
                        }, done);
                    } }
            }
            DialogAction { id: "itemmenu-fav", group: g.clone(), icon: if favorite { Icon::HeartFilled } else { Icon::Heart },
                label: t(if favorite { "actions.unfavorite" } else { "actions.favorite" }).to_string(),
                onactivate: move |_| {
                    let id = fav_id.clone();
                    let done = t(if favorite { "actions.done_unfavorite" } else { "actions.done_favorite" }).to_string();
                    let server = consume_context::<crate::session::Connection>().server();
                    let fav_item = fav_item.clone();
                    run(async move {
                        let r = match server {
                            Some(s) => s.set_favorite(&id, !favorite).await,
                            None => Ok(()),
                        };
                        // On-device taste profile (films and shows only).
                        if r.is_ok() {
                            taste.favorite_changed(fav_item, !favorite);
                        }
                        r
                    }, done);
                } }
            if playlistable {
                DialogAction { id: "itemmenu-playlist", group: g.clone(), icon: Icon::Playlist, label: t("actions.add_playlist").to_string(),
                    onactivate: move |_| { let mut v = view; v.set(View::Playlists); focus_soon("itemmenu-pl-new"); } }
            }
            if collectable {
                DialogAction { id: "itemmenu-collection", group: g.clone(), icon: Icon::Stack, label: t("actions.add_collection").to_string(),
                    onactivate: move |_| { let mut v = view; v.set(View::Collections); focus_soon("itemmenu-col-new"); } }
            }
            match remove_ctx {
                Origin::Collection(cid, cname) if policy.can_manage_collections() => rsx! {
                    DialogAction { id: "itemmenu-uncollect", group: g.clone(), icon: Icon::Minus,
                        label: t("actions.remove_from").replace("{name}", &cname),
                        onactivate: move |_| {
                            let (cid, iid) = (cid.clone(), remove_id.clone());
                            let done = t("actions.done_removed").replace("{name}", &cname);
                            let server = consume_context::<crate::session::Connection>().server();
                            run(async move {
                                match server {
                                    Some(s) => s.remove_from_collection(&cid, &[iid]).await,
                                    None => Ok(()),
                                }
                            }, done);
                        } }
                },
                Origin::Playlist { id: pid, entry, name: pname, pos, len } => rsx! {
                    if pos > 0 {
                        MoveAction { playlist: pid.clone(), entry: entry.clone(), to: pos - 1, up: true }
                    }
                    if pos + 1 < len {
                        MoveAction { playlist: pid.clone(), entry: entry.clone(), to: pos + 1, up: false }
                    }
                    DialogAction { id: "itemmenu-unplaylist", group: g.clone(), icon: Icon::Minus,
                        label: t("actions.remove_from").replace("{name}", &pname),
                        onactivate: move |_| {
                            let (pid, entry) = (pid.clone(), entry.clone());
                            let done = t("actions.done_removed").replace("{name}", &pname);
                            let server = consume_context::<crate::session::Connection>().server();
                            run(async move {
                                match server {
                                    Some(s) => s.remove_from_playlist(&pid, &[entry]).await,
                                    None => Ok(()),
                                }
                            }, done);
                        } }
                },
                _ => rsx! {},
            }
            if hideable || resume_removable || guardable { div { class: "lm-dialog-divider" } }
            if hideable {
                DialogAction { id: "itemmenu-hide", group: g.clone(), icon: Icon::EyeOff,
                    label: t(if hidden { "details.unhide" } else { "details.hide" }).to_string(),
                    detail: if hidden { None } else { Some(t("actions.hide_detail").to_string()) },
                    onactivate: move |_| {
                        let now = companion.toggle_hidden(&hide_id, &hide_name);
                        actions.flash(t(if now { "actions.done_hidden" } else { "actions.done_unhidden" }).to_string());
                        actions.close();
                    } }
            }
            if resume_removable {
                DialogAction { id: "itemmenu-resume", group: g.clone(), icon: Icon::Minus,
                    label: t(if removed { "details.resume_restore" } else if kind == ItemKind::Series { "details.resume_remove_show" } else { "details.resume_remove" }).to_string(),
                    onactivate: move |_| {
                        if removed {
                            companion.restore_to_resume(&[res_id.as_str()]);
                        } else {
                            companion.remove_from_resume(&res_id, &res_name);
                        }
                        actions.close();
                    } }
            }
            if guardable {
                DialogAction { id: "itemmenu-guard", group: g.clone(), icon: Icon::Shield,
                    label: t(if guarding { "actions.guard_off" } else { "spoiler.start" }).to_string(),
                    checked: guarding,
                    onactivate: move |_| { companion.toggle_spoiler(&guard_id, &guard_name); actions.close(); } }
            }
            if reportable || identifiable || admin || item.can_delete { div { class: "lm-dialog-divider" } }
            if reportable {
                DialogAction { id: "itemmenu-report", group: g.clone(), icon: Icon::Flag, label: t("requests.issue.report").to_string(),
                    onactivate: move |_| { let mut v = view; v.set(View::Report); } }
            }
            if identifiable {
                DialogAction { id: "itemmenu-identify", group: g.clone(), icon: Icon::Search, label: t("actions.identify").to_string(),
                    onactivate: move |_| { let mut v = view; v.set(View::Identify); focus_soon("itemmenu-id-name"); } }
            }
            if admin {
                DialogAction { id: "itemmenu-refresh", group: g.clone(), icon: Icon::Refresh, label: t("actions.refresh").to_string(),
                    onactivate: move |_| { let mut v = view; v.set(View::Refresh); focus_soon("itemmenu-ref-missing"); } }
                DialogAction { id: "itemmenu-edit", group: g.clone(), icon: Icon::Pencil, label: t("actions.edit").to_string(),
                    onactivate: move |_| { let mut v = view; v.set(View::Edit); focus_soon("itemmenu-ed-name"); } }
            }
            if item.can_delete {
                DialogAction { id: "itemmenu-delete", group: g.clone(), icon: Icon::Trash, label: t("actions.delete").to_string(), danger: true,
                    onactivate: move |_| { let mut v = view; v.set(View::Delete); focus_soon("itemmenu-del-cancel"); } }
            }
        }
    }
}

#[component]
fn RefreshMenu(item: MediaItem) -> Element {
    let g = SCOPE.to_string();
    let (a, b) = (item.id.clone(), item.id.clone());
    rsx! {
        p { class: "lm-dialog-text", "{t(\"actions.refresh_text\")}" }
        DialogAction { id: "itemmenu-ref-missing", group: g.clone(), icon: Icon::Refresh,
            label: t("actions.refresh_missing").to_string(), detail: Some(t("actions.refresh_missing_detail").to_string()),
            onactivate: move |_| {
                let id = a.clone();
                let server = consume_context::<crate::session::Connection>().server();
                run(async move {
                    match server {
                        Some(s) => s.refresh_metadata(&id, false).await,
                        None => Ok(()),
                    }
                }, t("actions.done_refresh").to_string());
            } }
        DialogAction { id: "itemmenu-ref-all", group: g, icon: Icon::Refresh,
            label: t("actions.refresh_all").to_string(), detail: Some(t("actions.refresh_all_detail").to_string()),
            onactivate: move |_| {
                let id = b.clone();
                let server = consume_context::<crate::session::Connection>().server();
                run(async move {
                    match server {
                        Some(s) => s.refresh_metadata(&id, true).await,
                        None => Ok(()),
                    }
                }, t("actions.done_refresh").to_string());
            } }
    }
}

#[component]
fn DeleteConfirm(item: MediaItem, onback: Callback<()>) -> Element {
    let actions = use_item_actions();
    let route = use_route::<Route>();
    let mut busy = use_signal(|| false);
    let text = t("actions.delete_text").replace("{title}", &item.title);
    let id = item.id.clone();
    let delete = move |_| {
        if *busy.peek() {
            return;
        }
        busy.set(true);
        let id = id.clone();
        // If we're on this title's page, leave it once it's gone.
        let on_page = matches!(&route, Route::Details { id: rid } if *rid == id);
        let server = consume_context::<crate::session::Connection>().server();
        spawn(async move {
            let result = match server {
                Some(s) => s.delete_item(&id).await,
                None => Ok(()),
            };
            busy.set(false);
            match result {
                Ok(()) => {
                    actions.close();
                    actions.changed();
                    actions.flash(t("actions.done_deleted").to_string());
                    if on_page {
                        crate::app::go_back();
                    }
                }
                Err(e) => actions.flash(crate::fault::error_text(&e)),
            }
        });
    };
    rsx! {
        p { class: "lm-dialog-text", "{text}" }
        div { class: "lm-form-actions",
            Button { id: "itemmenu-del-cancel", group: SCOPE.to_string(), label: t("reviews.cancel").to_string(), onactivate: move |_| onback.call(()) }
            Button { id: "itemmenu-del-confirm", group: SCOPE.to_string(), danger: true, disabled: busy(), label: t("actions.delete_confirm").to_string(), onactivate: delete }
        }
    }
}
