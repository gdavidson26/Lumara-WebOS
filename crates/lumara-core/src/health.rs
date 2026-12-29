//! # Connection health
//!
//! Decides, from the outcome of every request to the active server, whether
//! the server is answering, can't be reached, or has stopped accepting this
//! device's sign-in. The UI draws the matching screen (a banner while the
//! network is gone, a full screen when the server is down, a sign-in sheet
//! when the session ended); this module only holds the rules, so they can be
//! tested without a browser.
//!
//! One failed request is not proof of anything (a request can fail for its
//! own reasons, and a plugin endpoint may pass on another service's 401), so a
//! failure only moves the state to [`Reach::Checking`]. The UI then asks the
//! server one cheap signed-in question (the probe) and the probe's answer
//! settles it.

use std::time::Duration;

/// What happened to one request, as the transport saw it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// The server answered with this HTTP status.
    Answered(u16),
    /// Nothing came back (offline, refused, DNS, TLS, timed out).
    NoAnswer,
}

impl Outcome {
    /// Whether this outcome means the server itself is out of reach.
    /// 502-504 come from a reverse proxy in front of a server that's down, or
    /// from Jellyfin while it's still starting.
    fn unreachable(self) -> bool {
        matches!(self, Self::NoAnswer | Self::Answered(502..=504))
    }
}

/// What the probe found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Probe {
    /// The server answered the signed-in question.
    Fine,
    /// No answer (or a proxy's "server unavailable").
    Unreachable,
    /// The server answered 401: this device's sign-in no longer works.
    SignedOut,
}

/// Where the connection stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reach {
    /// Requests are being answered.
    Ok,
    /// A request failed; the probe is deciding what it means. Nothing is
    /// shown yet, so a one-off failure never flashes a banner.
    Checking,
    /// The server isn't answering (or the device is offline).
    Unreachable,
    /// The server rejected the saved sign-in. Stays until a new sign-in.
    Expired,
}

/// What the UI should do after a change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Next {
    /// Nothing.
    Nothing,
    /// Run the probe now.
    Probe,
    /// The server is back after an outage: screens that failed meanwhile
    /// should load again.
    Recovered,
}

/// How long the server may stay unreachable, after something has loaded,
/// before the banner gives way to the full "server down" screen.
pub const FULL_SCREEN_AFTER: Duration = Duration::from_secs(15);

/// The health state for the active server. Times are milliseconds from any
/// fixed point (the UI passes `Date.now()`), so tests can use small numbers.
#[derive(Debug, Clone, PartialEq)]
pub struct Health {
    reach: Reach,
    /// When the current outage began.
    down_since: Option<f64>,
    /// Requests that failed since the outage began (so recovery knows whether
    /// anything on screen needs loading again).
    failed_while_down: u32,
    /// Probes that failed in a row (drives the retry delay).
    attempts: u32,
    /// Whether anything was answered for this session yet. If not, there's
    /// nothing on screen worth keeping and the full screen shows at once.
    ever_answered: bool,
}

impl Default for Health {
    fn default() -> Self {
        Self::new()
    }
}

impl Health {
    /// A fresh session: assumed fine until a request says otherwise.
    pub fn new() -> Self {
        Self {
            reach: Reach::Ok,
            down_since: None,
            failed_while_down: 0,
            attempts: 0,
            ever_answered: false,
        }
    }

    /// The current state.
    pub fn reach(&self) -> Reach {
        self.reach
    }

    /// Whether the server has answered anything this session.
    pub fn has_answered(&self) -> bool {
        self.ever_answered
    }

    /// Failed probes in a row.
    pub fn attempts(&self) -> u32 {
        self.attempts
    }

    /// Records one request's outcome.
    pub fn record(&mut self, outcome: Outcome, now: f64) -> Next {
        if self.reach == Reach::Expired {
            return Next::Nothing;
        }
        let failed = outcome.unreachable() || outcome == Outcome::Answered(401);
        if !failed {
            self.ever_answered = true;
            return match self.reach {
                Reach::Ok => Next::Nothing,
                // Something got through: the server is back.
                Reach::Checking | Reach::Unreachable => self.recover(),
                Reach::Expired => Next::Nothing,
            };
        }
        match self.reach {
            Reach::Ok => {
                self.reach = Reach::Checking;
                self.down_since = Some(now);
                self.failed_while_down = 1;
                Next::Probe
            }
            Reach::Checking | Reach::Unreachable => {
                self.failed_while_down += 1;
                Next::Nothing
            }
            Reach::Expired => Next::Nothing,
        }
    }

    /// Applies the probe's answer.
    pub fn probed(&mut self, probe: Probe, now: f64) -> Next {
        if self.reach == Reach::Expired {
            return Next::Nothing;
        }
        match probe {
            Probe::Fine => {
                self.ever_answered = true;
                if self.reach == Reach::Ok {
                    Next::Nothing
                } else {
                    self.recover()
                }
            }
            Probe::Unreachable => {
                self.reach = Reach::Unreachable;
                self.down_since.get_or_insert(now);
                self.attempts = self.attempts.saturating_add(1);
                Next::Nothing
            }
            Probe::SignedOut => {
                self.reach = Reach::Expired;
                self.down_since = None;
                self.attempts = 0;
                Next::Nothing
            }
        }
    }

    /// The device went offline (the browser said so): no need to ask.
    pub fn offline(&mut self, now: f64) {
        if matches!(self.reach, Reach::Ok | Reach::Checking) {
            self.reach = Reach::Unreachable;
            self.down_since.get_or_insert(now);
        }
    }

    fn recover(&mut self) -> Next {
        // Only a real outage reloads screens. A single failure the probe
        // cleared (Checking) doesn't: an endpoint that always fails would
        // otherwise reload the screen, fail again, and loop.
        let failed = if self.reach == Reach::Unreachable {
            self.failed_while_down
        } else {
            0
        };
        self.reach = Reach::Ok;
        self.down_since = None;
        self.failed_while_down = 0;
        self.attempts = 0;
        if failed > 0 {
            Next::Recovered
        } else {
            Next::Nothing
        }
    }

    /// Whether the full "server down" screen should replace the banner.
    pub fn full_screen(&self, now: f64) -> bool {
        self.reach == Reach::Unreachable
            && (!self.ever_answered
                || self
                    .down_since
                    .is_some_and(|t| now - t >= FULL_SCREEN_AFTER.as_millis() as f64))
    }

    /// How long to wait before the next probe: quick at first (most outages
    /// are a blip or a restart), then every 10 seconds.
    pub fn retry_delay(&self) -> Duration {
        Duration::from_secs(match self.attempts {
            0 | 1 => 2,
            2 => 4,
            3 => 8,
            _ => 10,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answered_requests_keep_it_ok() {
        let mut h = Health::new();
        assert_eq!(h.record(Outcome::Answered(200), 0.0), Next::Nothing);
        assert_eq!(h.record(Outcome::Answered(404), 1.0), Next::Nothing);
        assert_eq!(h.record(Outcome::Answered(500), 2.0), Next::Nothing);
        assert_eq!(h.reach(), Reach::Ok);
    }

    #[test]
    fn one_failure_asks_before_telling() {
        let mut h = Health::new();
        h.record(Outcome::Answered(200), 0.0);
        assert_eq!(h.record(Outcome::NoAnswer, 10.0), Next::Probe);
        assert_eq!(h.reach(), Reach::Checking);
        // More failures while checking don't start another probe.
        assert_eq!(h.record(Outcome::NoAnswer, 11.0), Next::Nothing);
        // The probe got an answer: a blip. Nothing reloads (an endpoint that
        // always fails would loop).
        assert_eq!(h.probed(Probe::Fine, 12.0), Next::Nothing);
        assert_eq!(h.reach(), Reach::Ok);
    }

    #[test]
    fn outage_and_recovery() {
        let mut h = Health::new();
        h.record(Outcome::Answered(200), 0.0);
        h.record(Outcome::Answered(503), 1_000.0);
        h.probed(Probe::Unreachable, 1_100.0);
        assert_eq!(h.reach(), Reach::Unreachable);
        assert!(!h.full_screen(5_000.0), "banner first");
        assert!(h.full_screen(16_000.0), "full screen after 15 s");
        assert_eq!(h.retry_delay(), Duration::from_secs(2));
        h.probed(Probe::Unreachable, 3_000.0);
        h.probed(Probe::Unreachable, 7_000.0);
        assert_eq!(h.retry_delay(), Duration::from_secs(8));
        h.probed(Probe::Unreachable, 15_000.0);
        h.probed(Probe::Unreachable, 25_000.0);
        assert_eq!(h.retry_delay(), Duration::from_secs(10));
        // Any answered request ends it.
        assert_eq!(h.record(Outcome::Answered(200), 30_000.0), Next::Recovered);
        assert_eq!(h.attempts(), 0);
        assert!(!h.full_screen(40_000.0));
    }

    #[test]
    fn nothing_loaded_yet_goes_straight_to_full_screen() {
        let mut h = Health::new();
        h.record(Outcome::NoAnswer, 0.0);
        h.probed(Probe::Unreachable, 10.0);
        assert!(h.full_screen(20.0));
    }

    #[test]
    fn a_401_is_confirmed_by_the_probe() {
        let mut h = Health::new();
        h.record(Outcome::Answered(200), 0.0);
        assert_eq!(h.record(Outcome::Answered(401), 1.0), Next::Probe);
        // A plugin passing on another service's 401: the probe says fine.
        assert_eq!(h.probed(Probe::Fine, 2.0), Next::Nothing);
        assert_eq!(h.reach(), Reach::Ok);
        // The real thing: the probe is refused too.
        h.record(Outcome::Answered(401), 3.0);
        h.probed(Probe::SignedOut, 4.0);
        assert_eq!(h.reach(), Reach::Expired);
        // Sticky: later answers and probes don't clear it.
        assert_eq!(h.record(Outcome::Answered(200), 5.0), Next::Nothing);
        assert_eq!(h.probed(Probe::Fine, 6.0), Next::Nothing);
        assert_eq!(h.reach(), Reach::Expired);
    }

    #[test]
    fn offline_skips_the_probe() {
        let mut h = Health::new();
        h.record(Outcome::Answered(200), 0.0);
        h.offline(100.0);
        assert_eq!(h.reach(), Reach::Unreachable);
        // A failing request while offline counts for the reload on recovery.
        h.record(Outcome::NoAnswer, 200.0);
        assert_eq!(h.probed(Probe::Fine, 300.0), Next::Recovered);
    }

    #[test]
    fn recovery_without_failed_requests_reloads_nothing() {
        let mut h = Health::new();
        h.record(Outcome::Answered(200), 0.0);
        h.offline(10.0);
        assert_eq!(h.probed(Probe::Fine, 20.0), Next::Nothing);
        assert_eq!(h.reach(), Reach::Ok);
    }
}
