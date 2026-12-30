//! # What Lumara shows when something goes wrong
//!
//! - [`error_text`]: the sentence for any `CoreError`, from the string
//!   catalogue (never the error's English `Display`).
//! - [`Health`]: the active server's connection health. Every request to the
//!   active server reports its outcome here (`GuardedClient`'s observer); the
//!   rules live in `lumara_core::health`. A failure starts a probe (one
//!   signed-in request, `/Users/Me`) that settles what it meant: a blip,
//!   the server being out of reach, or the sign-in having ended.
//! - [`screens`]: the banner while the network or server is gone, the full
//!   "can't reach the server" screen, the "sign in again" sheet and the
//!   loading line that says when the server is slow.
//!
//! Everything here runs in detached tasks (`spawn_forever`): requests come
//! from every screen and from background work, and a probe must outlive the
//! screen whose request failed.

pub mod screens;

use std::rc::Rc;
use std::time::Duration;

use dioxus::prelude::*;
use lumara_core::CoreError;
use lumara_core::health::{self, Next, Outcome, Probe, Reach};
use lumara_core::http::Observer;

use crate::i18n::t;
use crate::session::Server;

/// The sentence a person reads for an error.
pub fn error_text(e: &CoreError) -> String {
    let text = t(e.message_key());
    match e {
        CoreError::Http { status } => text.replace("{status}", &status.to_string()),
        _ => text.to_string(),
    }
}

/// How long the probe waits for an answer. A server that's switched off can
/// leave a browser request hanging for minutes.
const PROBE_TIMEOUT: Duration = Duration::from_secs(8);

/// Connection health of the active server, shared through context.
#[derive(Clone, Copy)]
pub struct Health {
    /// Where the connection stands (what screens react to).
    pub reach: Signal<Reach>,
    /// Show the full "can't reach the server" screen instead of the banner.
    pub full_screen: Signal<bool>,
    /// Seconds until the next try, while the server is out of reach.
    pub retry_in: Signal<Option<u64>>,
    /// Bumped when the server is back after an outage in which requests
    /// failed, and by "Try again" on a slow screen: the current screen loads
    /// again (the Shell keys its outlet with this).
    pub reload: Signal<u64>,
    /// The browser says there's a network (only "offline" is trustworthy).
    pub online: Signal<bool>,
    /// The admin restarted the server on purpose; its own screen shows the
    /// progress, so the banner and full screen stay out of the way until the
    /// server answers again.
    quiet: Signal<bool>,
    rules: CopyValue<health::Health>,
    server: CopyValue<Option<Server>>,
    /// Which client's reports count (see [`Health::observer`]); bumped on
    /// every account switch so a slow request to the old server can't
    /// change the new one's state.
    ticket: CopyValue<u64>,
    probing: CopyValue<bool>,
    wake: CopyValue<bool>,
}

impl Health {
    /// Starts with nothing known and listens for the browser going offline.
    pub fn init() -> Self {
        let mut this = Self {
            reach: Signal::new(Reach::Ok),
            full_screen: Signal::new(false),
            retry_in: Signal::new(None),
            reload: Signal::new(0),
            online: Signal::new(lumara_platform::net::is_online()),
            quiet: Signal::new(false),
            rules: CopyValue::new(health::Health::new()),
            server: CopyValue::new(None),
            ticket: CopyValue::new(0),
            probing: CopyValue::new(false),
            wake: CopyValue::new(false),
        };
        dioxus::core::spawn_forever(async move {
            let mut events = lumara_platform::net::OnlineEvents::listen();
            while let Some(online) = events.next().await {
                this.online.set(online);
                if online {
                    this.try_now();
                } else {
                    this.rules.write().offline(crate::time::now_ms());
                    this.sync();
                    this.start_probing();
                }
            }
        });
        this
    }

    /// A reporter for a new active-server client, and the ticket to pass to
    /// [`Health::attach`] with it.
    pub fn observer(self) -> (Observer, u64) {
        let ticket = *self.ticket.peek() + 1;
        let observer: Observer = Rc::new(move |o| self.record(ticket, o));
        (observer, ticket)
    }

    /// Makes `server` (built with the observer for `ticket`) the one being
    /// watched, starting from a clean state. `None` when signed out.
    pub fn attach(mut self, server: Option<Server>, ticket: u64) {
        self.ticket.set(ticket);
        self.server.set(server);
        self.rules.set(health::Health::new());
        self.retry_in.set(None);
        self.quiet.set(false);
        self.sync();
    }

    /// The server is about to restart on purpose (admin): keep quiet until
    /// it answers again.
    pub fn expect_outage(mut self) {
        self.quiet.set(true);
    }

    /// Whether the banner or full screen should be hidden right now.
    pub fn is_quiet(&self) -> bool {
        *self.quiet.read()
    }

    /// Probes now instead of waiting for the countdown ("Try now").
    pub fn try_now(mut self) {
        self.wake.set(true);
        self.start_probing();
    }

    /// Asks the server whether it's there, for something that broke without
    /// Lumara's own requests noticing: the browser or the TV fetches a film by
    /// itself, and its error doesn't say whether the file or the network was
    /// to blame. When there's no answer, the usual banner and retries start.
    pub async fn still_answers(mut self) -> bool {
        let Some(server) = self.server.peek().clone() else {
            return false;
        };
        let ticket = *self.ticket.peek();
        if *self.online.peek() && probe(&server).await != Probe::Unreachable {
            return true;
        }
        if *self.ticket.peek() == ticket {
            // Said outright: a question that timed out reports nothing.
            self.rules.write().offline(crate::time::now_ms());
            self.sync();
            self.start_probing();
        }
        false
    }

    /// Loads the current screen again (a slow screen's "Try again").
    pub fn reload_screen(mut self) {
        let next = *self.reload.peek() + 1;
        self.reload.set(next);
    }

    fn record(mut self, ticket: u64, outcome: Outcome) {
        if *self.ticket.peek() != ticket {
            return;
        }
        let next = self.rules.write().record(outcome, crate::time::now_ms());
        self.after(next);
        if next == Next::Probe {
            self.start_probing();
        }
    }

    /// Applies a rules decision: copies the state into the signals and, when
    /// the server is back, reloads the screen.
    fn after(mut self, next: Next) {
        if next == Next::Recovered && !*self.quiet.peek() {
            self.reload_screen();
        }
        if self.rules.peek().reach() == Reach::Ok && *self.quiet.peek() {
            self.quiet.set(false);
        }
        self.sync();
    }

    /// Copies the rules' state into the signals (only what changed, so
    /// screens don't re-render on every request).
    fn sync(mut self) {
        let rules = self.rules.peek().clone();
        let reach = rules.reach();
        if *self.reach.peek() != reach {
            self.reach.set(reach);
        }
        // Offline keeps the content on screen (it'll be back); the full
        // screen is for a server that's gone, or when nothing has loaded.
        let full = rules.full_screen(crate::time::now_ms())
            && (*self.online.peek() || !rules.has_answered());
        if *self.full_screen.peek() != full {
            self.full_screen.set(full);
        }
        if reach != Reach::Unreachable && self.retry_in.peek().is_some() {
            self.retry_in.set(None);
        }
    }

    /// Runs probes until the server answers (or the sign-in turns out to
    /// have ended), waiting longer between tries. One loop at a time.
    fn start_probing(mut self) {
        if *self.probing.peek() {
            return;
        }
        self.probing.set(true);
        let ticket = *self.ticket.peek();
        dioxus::core::spawn_forever(async move {
            loop {
                let Some(server) = self.server.peek().clone() else {
                    break;
                };
                self.wake.set(false);
                let probe = probe(&server).await;
                if *self.ticket.peek() != ticket {
                    break;
                }
                let next = self.rules.write().probed(probe, crate::time::now_ms());
                self.after(next);
                if self.rules.peek().reach() != Reach::Unreachable {
                    break;
                }
                // Count down to the next try; "Try now" cuts it short.
                let mut left = self.rules.peek().retry_delay().as_secs();
                while left > 0 && !*self.wake.peek() && *self.ticket.peek() == ticket {
                    self.retry_in.set(Some(left));
                    for _ in 0..4 {
                        crate::time::sleep(Duration::from_millis(250)).await;
                        if *self.wake.peek() {
                            break;
                        }
                    }
                    left -= 1;
                    // The 15-second rule for the full screen is time-based.
                    self.sync();
                }
                if *self.ticket.peek() != ticket || self.rules.peek().reach() == Reach::Ok {
                    break;
                }
            }
            self.retry_in.set(None);
            self.probing.set(false);
        });
    }
}

/// One signed-in question: who am I? Answers tell a working sign-in from an
/// ended one; no answer means the server is out of reach.
async fn probe(server: &Server) -> Probe {
    match crate::time::with_timeout(PROBE_TIMEOUT, server.user_policy()).await {
        None => Probe::Unreachable,
        Some(Ok(_)) => Probe::Fine,
        Some(Err(CoreError::SessionExpired)) => Probe::SignedOut,
        Some(Err(CoreError::Network(_))) => Probe::Unreachable,
        Some(Err(CoreError::Http { status })) if (502..=504).contains(&status) => {
            Probe::Unreachable
        }
        // Anything else is an answer: the server is there and takes the sign-in.
        Some(Err(_)) => Probe::Fine,
    }
}

/// Returns the connection health from context.
pub fn use_health() -> Health {
    use_context::<Health>()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_error_has_text() {
        let all = [
            CoreError::EgressBlocked,
            CoreError::InvalidAddress,
            CoreError::InsecureTransport,
            CoreError::Network("x".into()),
            CoreError::Http { status: 500 },
            CoreError::Unauthorized,
            CoreError::SessionExpired,
            CoreError::Forbidden,
            CoreError::Decode("x".into()),
            CoreError::UnsupportedServer,
            CoreError::QuickConnectDisabled,
            CoreError::Playback("NoCompatibleStream".into()),
            CoreError::Playback("RateLimitExceeded".into()),
            CoreError::Playback("Other".into()),
            CoreError::InvalidSetting { id: "x".into() },
            CoreError::NoCompanion,
            CoreError::Unsupported { platform: "web" },
        ];
        for e in all {
            assert!(
                crate::i18n::has(e.message_key()),
                "missing text for {}",
                e.message_key()
            );
        }
        assert_eq!(
            error_text(&CoreError::Http { status: 502 }),
            "The server answered with an error (502)."
        );
    }
}
