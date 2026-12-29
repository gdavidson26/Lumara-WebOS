//! LAN log receiver for maintainer dev builds (`cargo xtask devlog`).
//!
//! Dev builds (devtools feature only) open a WebSocket to this server and
//! send each redacted log line as a text message; the server prints them
//! with a timestamp. It binds to the address given (normally the PC's LAN
//! IP), never to anything on the internet, and keeps nothing on disk.

// A terminal tool: printing is its whole job.
#![allow(clippy::print_stdout)]

use axum::Router;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::response::IntoResponse;
use axum::routing::get;

/// Router with a single `/devlog` WebSocket endpoint.
pub fn router() -> Router {
    Router::new().route("/devlog", get(upgrade))
}

async fn upgrade(ws: WebSocketUpgrade) -> impl IntoResponse {
    ws.on_upgrade(handle)
}

async fn handle(mut socket: WebSocket) {
    println!("● dev build connected");
    while let Some(Ok(msg)) = socket.recv().await {
        if let Message::Text(text) = msg {
            let secs = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs() % 86_400)
                .unwrap_or(0);
            println!(
                "{:02}:{:02}:{:02}  {}",
                secs / 3600,
                (secs / 60) % 60,
                secs % 60,
                text.as_str()
            );
        }
    }
    println!("○ dev build disconnected");
}
