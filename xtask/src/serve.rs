//! `cargo xtask mock-server` and `cargo xtask devlog`: dev servers.
//!
//! - **mock-server** serves the mock Jellyfin API (`tools/lumara-mock`) so the
//!   dev build can sign in and browse without a real server.
//!   Options: `--port <n>` (default 8096), `--host <ip>` (default 127.0.0.1;
//!   use your PC's LAN IP to reach it from a TV), `--latency <ms>`.
//! - **devlog** receives redacted log lines from maintainer dev builds over a
//!   LAN WebSocket and prints them. Options: `--port <n>` (default 7979),
//!   `--host <ip>` (default 127.0.0.1).
//!
//! Both bind to 127.0.0.1 unless told otherwise, so nothing is exposed to the
//! network by accident.

use std::net::SocketAddr;
use std::time::Duration;

fn arg(args: &[String], name: &str) -> Option<String> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .cloned()
}

fn addr(args: &[String], default_port: u16) -> Result<SocketAddr, String> {
    let host = arg(args, "--host").unwrap_or_else(|| "127.0.0.1".into());
    let port = arg(args, "--port")
        .map(|p| p.parse::<u16>().map_err(|_| format!("bad --port {p}")))
        .transpose()?
        .unwrap_or(default_port);
    format!("{host}:{port}")
        .parse()
        .map_err(|_| format!("bad --host {host}"))
}

fn runtime() -> Result<tokio::runtime::Runtime, String> {
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())
}

/// Runs the mock Jellyfin server until Ctrl+C.
pub fn mock_server(args: &[String]) -> Result<(), String> {
    let addr = addr(args, 8096)?;
    let latency = arg(args, "--latency")
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(0);
    runtime()?.block_on(async move {
        let app = lumara_mock::router(lumara_mock::MockOptions {
            latency: Duration::from_millis(latency),
        });
        let listener = tokio::net::TcpListener::bind(addr)
            .await
            .map_err(|e| format!("cannot bind {addr}: {e}"))?;
        println!("Mock Jellyfin server on http://{addr}");
        println!("  sign in as demo / demo, or kids (no password)");
        println!(
            "  Quick Connect codes approve themselves after {}s",
            lumara_mock::QUICK_CONNECT_DELAY.as_secs()
        );
        if latency > 0 {
            println!("  adding {latency} ms latency to every response");
        }
        axum::serve(listener, app).await.map_err(|e| e.to_string())
    })
}

/// Runs the LAN devlog receiver until Ctrl+C.
pub fn devlog(args: &[String]) -> Result<(), String> {
    let addr = addr(args, 7979)?;
    runtime()?.block_on(async move {
        let listener = tokio::net::TcpListener::bind(addr).await.map_err(|e| format!("cannot bind {addr}: {e}"))?;
        println!("Devlog listening on ws://{addr}/devlog (dev builds only; logs are redacted on the device)");
        axum::serve(listener, lumara_mock::devlog::router()).await.map_err(|e| e.to_string())
    })
}
