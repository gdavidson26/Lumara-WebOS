//! A WebSocket to the person's own server (Jellyfin's `/socket`), for the
//! in-app notifications.
//!
//! Browsers can't set headers on a WebSocket, so the server's address carries
//! the access token in its query (`ApiKey`, as Jellyfin 12 expects for
//! sockets and streams). That address is built by the server adapter from
//! the signed-in server's own base address only, and is never logged or
//! shown. Off the web this does nothing yet (Android adds its own in Phase 11).
//!
//! Messages arrive in browser callbacks, outside the UI's runtime, so they go
//! through a channel: the callbacks only queue them, and the app reads them
//! with [`Socket::recv`] in its own task.

use std::pin::Pin;

use futures_channel::mpsc::{UnboundedReceiver, unbounded};
use futures_core::Stream;

/// An open socket. Dropping it closes the connection.
pub struct Socket {
    rx: UnboundedReceiver<String>,
    #[cfg(target_arch = "wasm32")]
    web: web::Open,
}

impl Socket {
    /// Opens `url` (ws:// or wss://). `None` when the browser refused at once
    /// (bad address, or a blocked scheme), and always off the web.
    pub fn open(url: &str) -> Option<Socket> {
        let (tx, rx) = unbounded::<String>();
        #[cfg(target_arch = "wasm32")]
        {
            web::open(url, tx).map(|web| Socket { rx, web })
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = (url, tx, rx);
            None
        }
    }

    /// The next text message, or `None` once the connection has ended (for
    /// any reason; the caller decides whether to reconnect).
    pub async fn recv(&mut self) -> Option<String> {
        std::future::poll_fn(|cx| Pin::new(&mut self.rx).poll_next(cx)).await
    }

    /// A handle that can send while another task waits in [`Socket::recv`]
    /// (the keep-alive).
    pub fn sender(&self) -> SocketSender {
        SocketSender {
            #[cfg(target_arch = "wasm32")]
            ws: self.web.handle(),
        }
    }
}

/// Sends on a [`Socket`] from another task. Sending after the socket closed
/// does nothing and returns false.
#[derive(Clone)]
pub struct SocketSender {
    #[cfg(target_arch = "wasm32")]
    ws: web_sys::WebSocket,
}

impl SocketSender {
    /// Sends a text message; false when the socket isn't open.
    pub fn send(&self, text: &str) -> bool {
        #[cfg(target_arch = "wasm32")]
        {
            self.ws.ready_state() == web_sys::WebSocket::OPEN && self.ws.send_with_str(text).is_ok()
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = text;
            false
        }
    }
}

#[cfg(target_arch = "wasm32")]
mod web {
    use std::cell::RefCell;
    use std::rc::Rc;

    use futures_channel::mpsc::UnboundedSender;
    use wasm_bindgen::JsCast;
    use wasm_bindgen::closure::Closure;
    use web_sys::{MessageEvent, WebSocket};

    /// The browser socket and the handlers it calls (kept alive with it).
    pub struct Open {
        ws: WebSocket,
        _message: Closure<dyn FnMut(MessageEvent)>,
        _close: Closure<dyn FnMut(web_sys::Event)>,
    }

    impl Open {
        /// Another reference to the same browser socket.
        pub fn handle(&self) -> WebSocket {
            self.ws.clone()
        }
    }

    impl Drop for Open {
        fn drop(&mut self) {
            self.ws.set_onmessage(None);
            self.ws.set_onclose(None);
            self.ws.set_onerror(None);
            let _ = self.ws.close();
        }
    }

    pub fn open(url: &str, tx: UnboundedSender<String>) -> Option<Open> {
        let ws = WebSocket::new(url).ok()?;
        // One sender shared by both handlers: closing it ends `recv`.
        let tx = Rc::new(RefCell::new(Some(tx)));
        let on_msg = tx.clone();
        let message = Closure::<dyn FnMut(MessageEvent)>::new(move |e: MessageEvent| {
            if let (Some(text), Some(tx)) = (e.data().as_string(), on_msg.borrow().as_ref()) {
                let _ = tx.unbounded_send(text);
            }
        });
        let close = Closure::<dyn FnMut(web_sys::Event)>::new(move |_: web_sys::Event| {
            // Error and close both end the connection.
            tx.borrow_mut().take();
        });
        ws.set_onmessage(Some(message.as_ref().unchecked_ref()));
        ws.set_onclose(Some(close.as_ref().unchecked_ref()));
        ws.set_onerror(Some(close.as_ref().unchecked_ref()));
        Some(Open {
            ws,
            _message: message,
            _close: close,
        })
    }
}
