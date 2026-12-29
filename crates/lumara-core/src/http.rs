//! # Egress-guarded HTTP
//!
//! Every network request Lumara makes goes through [`GuardedClient`]. It is
//! the code-level enforcement of the privacy promise: **requests may only go
//! to servers the user added** (plus integrations they explicitly turned on).
//! Anything else is refused with [`CoreError::EgressBlocked`] before a single
//! byte leaves the device.
//!
//! It also enforces the transport policy (CLAUDE.md §9):
//! - HTTPS is required for public hosts.
//! - Plain HTTP is allowed only for private/LAN addresses (RFC 1918, loopback,
//!   link-local, `*.local`, `*.lan`, `*.home.arpa`, `localhost`), which is how
//!   most home Jellyfin servers run. The UI warns about it.
//!
//! The actual bytes are moved by a platform [`Transport`] (browser `fetch` on
//! the web, native HTTP elsewhere), supplied by `lumara-platform`. Keeping the
//! transport behind a trait means tests run against an in-process mock server
//! with no network at all.

use std::collections::BTreeSet;
use std::future::Future;
use std::net::IpAddr;
use std::pin::Pin;
use std::rc::Rc;

use url::Url;

use crate::health::Outcome;
use crate::{CoreError, CoreResult};

/// A boxed future that doesn't need to be `Send` (browser futures aren't).
pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + 'a>>;

/// HTTP method.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    /// GET
    Get,
    /// POST
    Post,
    /// DELETE
    Delete,
    /// PUT (Companion plugin lists and reviews)
    Put,
}

/// An outgoing request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpRequest {
    /// Method.
    pub method: Method,
    /// Absolute URL.
    pub url: Url,
    /// Header name/value pairs.
    pub headers: Vec<(String, String)>,
    /// Optional JSON body.
    pub body: Option<String>,
    /// What the answer may arrive without (see [`Trim`]).
    pub trim: &'static [Trim],
}

/// A part of a JSON answer the caller won't read.
///
/// Reading JSON is slow on older TVs, where Lumara runs as translated
/// JavaScript, while the browser's own reader is fast. The web transport uses
/// that to take these parts out first. It's only a hint: other transports
/// ignore it, so callers must cope with the full answer. Never use it for a
/// document that is saved back to the server.
///
/// Paths are field names joined with dots; lists on the way are walked
/// through (`"Items.People.Role"` is the role of everyone in every item).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trim {
    /// Leave this field out.
    Drop(&'static str),
    /// Keep only the first few entries of this list.
    First(&'static str, usize),
}

impl HttpRequest {
    /// A GET request with no headers.
    pub fn get(url: Url) -> Self {
        Self {
            method: Method::Get,
            url,
            headers: Vec::new(),
            body: None,
            trim: &[],
        }
    }

    /// A POST request with a JSON body.
    pub fn post_json(url: Url, body: String) -> Self {
        Self {
            method: Method::Post,
            url,
            headers: vec![("Content-Type".into(), "application/json".into())],
            body: Some(body),
            trim: &[],
        }
    }

    /// Says which parts of the answer won't be read.
    pub fn trimmed(mut self, trim: &'static [Trim]) -> Self {
        self.trim = trim;
        self
    }

    /// Adds a header.
    pub fn header(mut self, name: &str, value: &str) -> Self {
        self.headers.push((name.to_string(), value.to_string()));
        self
    }
}

/// A received response.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpResponse {
    /// Status code.
    pub status: u16,
    /// Body as text (Jellyfin speaks JSON).
    pub body: String,
}

impl HttpResponse {
    /// `true` for 2xx.
    pub fn is_success(&self) -> bool {
        (200..300).contains(&self.status)
    }
}

/// Moves bytes. Implemented per platform in `lumara-platform`, and by an
/// in-process mock in tests.
pub trait Transport {
    /// Sends one request. Network failures (offline, TLS error, DNS) are
    /// reported as [`CoreError::Network`]; HTTP error statuses are *not*
    /// errors here, they come back as a normal [`HttpResponse`].
    fn send(&self, req: HttpRequest) -> BoxFuture<'_, CoreResult<HttpResponse>>;
}

/// The set of origins Lumara may contact.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EgressPolicy {
    /// Allowed origins as `scheme://host:port` (port always explicit).
    origins: BTreeSet<String>,
}

impl EgressPolicy {
    /// An empty policy: nothing may be contacted.
    pub fn new() -> Self {
        Self::default()
    }

    /// Allows requests to `url`'s origin after checking the transport policy.
    pub fn allow(&mut self, url: &Url) -> CoreResult<()> {
        check_transport(url)?;
        self.origins
            .insert(origin_key(url).ok_or(CoreError::InvalidAddress)?);
        Ok(())
    }

    /// Removes an origin (e.g. when a server is removed).
    pub fn revoke(&mut self, url: &Url) {
        if let Some(k) = origin_key(url) {
            self.origins.remove(&k);
        }
    }

    /// Whether a request to `url` is allowed.
    pub fn permits(&self, url: &Url) -> bool {
        origin_key(url).is_some_and(|k| self.origins.contains(&k))
    }
}

/// `scheme://host:port` with the default port filled in.
fn origin_key(url: &Url) -> Option<String> {
    let host = url.host_str()?.to_ascii_lowercase();
    let port = url.port_or_known_default()?;
    Some(format!("{}://{}:{}", url.scheme(), host, port))
}

/// `true` if `host` is on the local network (where plain HTTP is tolerated).
pub fn is_private_host(host: &str) -> bool {
    let h = host
        .trim_start_matches('[')
        .trim_end_matches(']')
        .to_ascii_lowercase();
    if let Ok(ip) = h.parse::<IpAddr>() {
        return match ip {
            IpAddr::V4(v4) => v4.is_private() || v4.is_loopback() || v4.is_link_local(),
            IpAddr::V6(v6) => {
                v6.is_loopback()
                    // fc00::/7 unique-local and fe80::/10 link-local.
                    || (v6.segments()[0] & 0xfe00) == 0xfc00
                    || (v6.segments()[0] & 0xffc0) == 0xfe80
            }
        };
    }
    h == "localhost"
        || h.ends_with(".localhost")
        || h.ends_with(".local")
        || h.ends_with(".lan")
        || h.ends_with(".home.arpa")
        || h.ends_with(".internal")
}

/// HTTPS everywhere, plain HTTP only on the local network.
pub fn check_transport(url: &Url) -> CoreResult<()> {
    match url.scheme() {
        "https" => Ok(()),
        "http" if url.host_str().is_some_and(is_private_host) => Ok(()),
        "http" => Err(CoreError::InsecureTransport),
        _ => Err(CoreError::InvalidAddress),
    }
}

/// Turns what a person typed into a server URL.
///
/// - Adds a scheme when missing: `http://` for LAN addresses (Jellyfin's
///   default port 8096 is plain HTTP), `https://` for everything else.
/// - Drops trailing slashes, query strings and fragments.
/// - Keeps a base path (reverse proxies often serve Jellyfin at `/jellyfin`).
pub fn normalize_server_address(input: &str) -> CoreResult<Url> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err(CoreError::InvalidAddress);
    }
    let with_scheme = if trimmed.contains("://") {
        trimmed.to_string()
    } else {
        let host_part = trimmed.split(['/', ':']).next().unwrap_or_default();
        let scheme = if is_private_host(host_part) {
            "http"
        } else {
            "https"
        };
        format!("{scheme}://{trimmed}")
    };
    let mut url = Url::parse(&with_scheme).map_err(|_| CoreError::InvalidAddress)?;
    if url.host_str().is_none() {
        return Err(CoreError::InvalidAddress);
    }
    url.set_query(None);
    url.set_fragment(None);
    let path = url.path().trim_end_matches('/').to_string();
    url.set_path(&path);
    check_transport(&url)?;
    Ok(url)
}

/// Joins an API path (e.g. `/Items`) onto a server base URL, keeping any base path.
pub fn join_api(base: &Url, path: &str) -> CoreResult<Url> {
    let mut u = base.clone();
    let joined = format!(
        "{}/{}",
        base.path().trim_end_matches('/'),
        path.trim_start_matches('/')
    );
    u.set_path(&joined);
    Ok(u)
}

/// Told the outcome of every request a [`GuardedClient`] sends (see
/// [`crate::health`]). Gets no URL, header or body, only what happened.
pub type Observer = Rc<dyn Fn(Outcome)>;

/// A transport wrapped in the egress policy. All adapters use this.
pub struct GuardedClient<T: Transport> {
    transport: T,
    policy: EgressPolicy,
    observer: Option<Observer>,
}

impl<T: Transport> GuardedClient<T> {
    /// Wraps a transport with a policy.
    pub fn new(transport: T, policy: EgressPolicy) -> Self {
        Self {
            transport,
            policy,
            observer: None,
        }
    }

    /// Reports each request's outcome to `observer` (the active server's
    /// connection health). Requests refused by the policy aren't reported:
    /// they never reached the network.
    pub fn set_observer(&mut self, observer: Observer) {
        self.observer = Some(observer);
    }

    /// The current policy (e.g. to add a server).
    pub fn policy_mut(&mut self) -> &mut EgressPolicy {
        &mut self.policy
    }

    /// Sends `req` if its origin is allowed; refuses otherwise.
    pub async fn send(&self, req: HttpRequest) -> CoreResult<HttpResponse> {
        if !self.policy.permits(&req.url) {
            return Err(CoreError::EgressBlocked);
        }
        let result = self.transport.send(req).await;
        if let Some(observe) = &self.observer {
            observe(match &result {
                Ok(resp) => Outcome::Answered(resp.status),
                Err(_) => Outcome::NoAnswer,
            });
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(s: &str) -> Url {
        Url::parse(s).unwrap()
    }

    #[test]
    fn private_hosts() {
        for h in [
            "192.168.1.20",
            "10.0.0.5",
            "172.16.3.4",
            "127.0.0.1",
            "localhost",
            "nas.local",
            "media.lan",
            "[fd00::1]",
            "[fe80::1]",
            "jf.home.arpa",
        ] {
            assert!(is_private_host(h), "{h}");
        }
        for h in [
            "8.8.8.8",
            "jellyfin.example.com",
            "172.32.0.1",
            "[2001:db8::1]",
        ] {
            assert!(!is_private_host(h), "{h}");
        }
    }

    #[test]
    fn transport_policy() {
        assert!(check_transport(&url("https://jf.example.com")).is_ok());
        assert!(check_transport(&url("http://192.168.1.2:8096")).is_ok());
        assert!(matches!(
            check_transport(&url("http://jf.example.com")),
            Err(CoreError::InsecureTransport)
        ));
        assert!(check_transport(&url("ftp://192.168.1.2")).is_err());
    }

    #[test]
    fn normalizes_typed_addresses() {
        let n = |s: &str| normalize_server_address(s).map(|u| u.to_string());
        assert_eq!(
            n("192.168.1.20:8096").ok().as_deref(),
            Some("http://192.168.1.20:8096/")
        );
        assert_eq!(
            n("jellyfin.example.com").ok().as_deref(),
            Some("https://jellyfin.example.com/")
        );
        assert_eq!(
            n("https://example.com/jellyfin/?x=1#y").ok().as_deref(),
            Some("https://example.com/jellyfin")
        );
        assert!(matches!(
            n("http://example.com"),
            Err(CoreError::InsecureTransport)
        ));
        assert!(n("").is_err());
    }

    #[test]
    fn joins_keep_base_path() {
        let base = url("https://example.com/jellyfin");
        assert_eq!(
            join_api(&base, "/Items")
                .map(|u| u.to_string())
                .ok()
                .as_deref(),
            Some("https://example.com/jellyfin/Items")
        );
        let root = url("http://192.168.1.2:8096/");
        assert_eq!(
            join_api(&root, "System/Info/Public")
                .map(|u| u.to_string())
                .ok()
                .as_deref(),
            Some("http://192.168.1.2:8096/System/Info/Public")
        );
    }

    #[test]
    fn policy_only_permits_added_origins() {
        let mut p = EgressPolicy::new();
        assert!(p.allow(&url("http://192.168.1.2:8096")).is_ok());
        assert!(p.permits(&url("http://192.168.1.2:8096/Items?x=1")));
        assert!(!p.permits(&url("http://192.168.1.2:8097/Items")));
        assert!(!p.permits(&url("https://tracker.example.com/")));
        // Default ports are normalised.
        assert!(p.allow(&url("https://jf.example.com")).is_ok());
        assert!(p.permits(&url("https://jf.example.com:443/x")));
        p.revoke(&url("https://jf.example.com"));
        assert!(!p.permits(&url("https://jf.example.com/x")));
    }
}
