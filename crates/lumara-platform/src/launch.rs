//! Titles the TV asks Lumara to open, at start-up and while it's running.
//!
//! LG hands the parameters over twice: as `webOSSystem.launchParams` when the
//! app starts, and in a `webOSRelaunch` event when it's opened again while
//! still running. `appinfo.json` leaves `handlesRelaunch` off, so the TV brings
//! the app to the front by itself and Lumara only has to change the screen.
//! <https://webostv.developer.lge.com/develop/guides/app-lifecycle-management>
//!
//! What a request may contain is decided in [`lumara_core::launch`]. Only an
//! installed TV app has LG's system object, so nothing here runs in a browser.

use futures_channel::mpsc::UnboundedReceiver;
use lumara_core::launch::LaunchRequest;

/// The requests, oldest first, until it's dropped.
pub struct Launches {
    rx: UnboundedReceiver<LaunchRequest>,
    #[cfg(target_arch = "wasm32")]
    _listener: Option<web::Listener>,
}

impl Launches {
    /// Starts listening, beginning with the request the app was started with.
    pub fn listen() -> Self {
        let (tx, rx) = futures_channel::mpsc::unbounded::<LaunchRequest>();
        #[cfg(not(target_arch = "wasm32"))]
        drop(tx);
        Self {
            rx,
            #[cfg(target_arch = "wasm32")]
            _listener: web::Listener::new(tx),
        }
    }

    /// The next request, or `None` where the platform never sends any.
    pub async fn next(&mut self) -> Option<LaunchRequest> {
        use futures_core::Stream;
        std::future::poll_fn(|cx| std::pin::Pin::new(&mut self.rx).poll_next(cx)).await
    }
}

#[cfg(target_arch = "wasm32")]
mod web {
    use futures_channel::mpsc::UnboundedSender;
    use js_sys::Reflect;
    use lumara_core::launch::LaunchRequest;
    use wasm_bindgen::closure::Closure;
    use wasm_bindgen::{JsCast, JsValue};

    const EVENT: &str = "webOSRelaunch";

    /// The parameters as text: LG gives a JSON string at start-up and an
    /// object in the event.
    fn read(value: &JsValue) -> Option<LaunchRequest> {
        let json = match value.as_string() {
            Some(text) => text,
            None => js_sys::JSON::stringify(value).ok()?.as_string()?,
        };
        LaunchRequest::parse(&json)
    }

    /// The page's relaunch listener, removed when dropped.
    pub struct Listener {
        document: web_sys::Document,
        callback: Closure<dyn Fn(web_sys::Event)>,
    }

    impl Listener {
        pub fn new(tx: UnboundedSender<LaunchRequest>) -> Option<Self> {
            let system = crate::lifecycle::webos_system()?;
            let document = web_sys::window()?.document()?;
            let first = Reflect::get(&system, &JsValue::from_str("launchParams")).ok();
            if let Some(request) = first.as_ref().and_then(read) {
                let _ = tx.unbounded_send(request);
            }
            let callback = Closure::<dyn Fn(web_sys::Event)>::new(move |event: web_sys::Event| {
                let detail = Reflect::get(&event, &JsValue::from_str("detail")).ok();
                if let Some(request) = detail.as_ref().and_then(read) {
                    let _ = tx.unbounded_send(request);
                }
            });
            document
                .add_event_listener_with_callback(EVENT, callback.as_ref().unchecked_ref())
                .ok()?;
            Some(Self { document, callback })
        }
    }

    impl Drop for Listener {
        fn drop(&mut self) {
            let _ = self
                .document
                .remove_event_listener_with_callback(EVENT, self.callback.as_ref().unchecked_ref());
        }
    }
}
