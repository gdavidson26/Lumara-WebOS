//! Approving another device's Quick Connect code from its QR code.
//!
//! The QR code on a TV opens Lumara Web with the code in its address
//! (`crate::qr`). The code waits here until someone is signed in, then the
//! Accounts screen opens with it filled in. Nothing is approved by opening the
//! link: the person still presses Approve, because anyone could send them such
//! a link, and approving signs the other device in as them.

use dioxus::prelude::*;

use crate::app::Route;

/// The code from this page's address, until the Accounts screen takes it.
#[derive(Clone, Copy)]
pub struct Approval {
    code: Signal<Option<String>>,
}

impl Approval {
    /// Reads the page's address. Call once, at the root. Runs inside
    /// `use_context_provider`, so no `use_*` hooks in here.
    pub fn init() -> Self {
        Self {
            code: Signal::new(lumara_platform::hosted::take_quick_connect_code()),
        }
    }

    /// Takes the code, so it's filled in once.
    pub fn take(mut self) -> Option<String> {
        let code = self.code.peek().clone();
        if code.is_some() {
            self.code.set(None);
        }
        code
    }
}

/// Opens the Accounts screen for a waiting code. `ready` is false while a
/// profile or a password is still being asked for. On a kid profile the
/// Accounts screen asks for the PIN first, as it always does.
#[component]
pub fn OpenApproval(ready: bool) -> Element {
    let approval = use_context::<Approval>();
    let nav = navigator();
    use_effect(use_reactive!(|ready| {
        if ready && approval.code.read().is_some() {
            nav.push(Route::Accounts {});
        }
    }));
    rsx! {}
}
