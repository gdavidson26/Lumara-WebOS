//! Opens the title a TV started Lumara with (see `lumara_platform::launch`).
//!
//! A request waits here until someone is signed in and past the "Who's
//! watching?" screen, then opens as that person: the title's page, or the
//! player at the place they left off. Two screens can act on it, because the
//! player sits outside the shell and has to close its session with the server
//! before anything else opens.

use dioxus::prelude::*;
use lumara_core::launch::LaunchRequest;
use lumara_core::model::ItemKind;
use lumara_core::server::MediaServer;

use crate::app::Route;

/// The request that hasn't been opened yet. A newer one replaces it.
#[derive(Clone, Copy)]
pub struct Launch {
    waiting: Signal<Option<LaunchRequest>>,
}

impl Launch {
    /// Starts listening. Call once, at the root. Runs inside
    /// `use_context_provider`, so no `use_*` hooks in here.
    pub fn init() -> Self {
        let mut waiting = Signal::new(None);
        spawn(async move {
            let mut requests = lumara_platform::launch::Launches::listen();
            while let Some(request) = requests.next().await {
                waiting.set(Some(request));
            }
        });
        Self { waiting }
    }

    /// Whether something is waiting. Reading it subscribes the caller.
    pub fn is_waiting(&self) -> bool {
        self.waiting.read().is_some()
    }

    /// Takes the request, so it opens once.
    pub fn take(mut self) -> Option<LaunchRequest> {
        let request = self.waiting.peek().clone();
        if request.is_some() {
            self.waiting.set(None);
        }
        request
    }
}

/// Where a request leads. Only something that plays by itself goes to the
/// player: a show, an album or a title that can't be read opens its page,
/// which also explains what's wrong with it.
pub async fn route_for(
    app: &crate::state::AppState,
    server: &dyn MediaServer,
    request: LaunchRequest,
) -> Route {
    if request.play
        && let Ok(item) = server.item(&request.item).await
        && item.kind.is_playable()
        && item.kind != ItemKind::Track
    {
        let start = item
            .user
            .resume_seconds
            .filter(|_| !item.user.played)
            .unwrap_or(0);
        let start = crate::viewing::resume_from(app, start);
        return Route::Player { id: item.id, start };
    }
    Route::Details { id: request.item }
}

/// Opens a waiting request from any screen inside the shell. `ready` is false
/// while a server, a profile or a password is still being asked for.
#[component]
pub fn OpenLaunched(ready: bool) -> Element {
    let launch = use_context::<Launch>();
    let conn = crate::session::use_connection();
    let app = crate::state::use_app();
    let nav = navigator();
    use_effect(use_reactive!(|ready| {
        if !ready || !launch.is_waiting() {
            return;
        }
        let Some(server) = conn.server() else { return };
        let Some(request) = launch.take() else { return };
        spawn(async move {
            nav.push(route_for(&app, server.as_ref(), request).await);
        });
    }));
    rsx! {}
}
