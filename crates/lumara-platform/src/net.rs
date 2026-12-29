//! The real HTTP [`Transport`] for each platform.
//!
//! - **Web / TVs (WASM):** reqwest compiles to the browser's `fetch`, so TLS,
//!   certificates and proxies are handled by the browser or TV itself.
//! - **Native (Android shell, desktop dev):** reqwest over rustls with the
//!   `ring` crypto provider and the OS certificate store
//!   (`rustls-platform-verifier`), so a home server signed by a private CA the
//!   user installed is trusted the same way the rest of the system trusts it.
//!
//! This type is never used directly by screens: adapters wrap it in
//! `lumara_core::http::GuardedClient`, which enforces the egress allowlist.

#[cfg(any(target_arch = "wasm32", test))]
use lumara_core::http::Trim;
use lumara_core::http::{BoxFuture, HttpRequest, HttpResponse, Method, Transport};
use lumara_core::{CoreError, CoreResult};

/// reqwest-backed transport.
#[derive(Debug, Clone)]
pub struct HttpTransport {
    client: reqwest::Client,
}

impl HttpTransport {
    /// Creates the transport for the current platform.
    pub fn new() -> CoreResult<Self> {
        #[cfg(not(target_arch = "wasm32"))]
        {
            // rustls needs one crypto provider installed per process; a second
            // install attempt just returns Err, which is fine to ignore.
            let _ = rustls::crypto::ring::default_provider().install_default();
            let client = reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(20))
                .connect_timeout(std::time::Duration::from_secs(8))
                .build()
                .map_err(|e| CoreError::Network(e.to_string()))?;
            Ok(Self { client })
        }
        #[cfg(target_arch = "wasm32")]
        {
            Ok(Self {
                client: reqwest::Client::new(),
            })
        }
    }
}

impl Transport for HttpTransport {
    fn send(&self, req: HttpRequest) -> BoxFuture<'_, CoreResult<HttpResponse>> {
        Box::pin(async move {
            let method = match req.method {
                Method::Get => reqwest::Method::GET,
                Method::Post => reqwest::Method::POST,
                Method::Delete => reqwest::Method::DELETE,
                Method::Put => reqwest::Method::PUT,
            };
            let mut builder = self.client.request(method, req.url.as_str());
            for (k, v) in &req.headers {
                builder = builder.header(k.as_str(), v.as_str());
            }
            if let Some(body) = req.body {
                builder = builder.body(body);
            }
            // Error text can contain the URL; callers only show the generic
            // CoreError message and log this through the redactor.
            let resp = builder
                .send()
                .await
                .map_err(|e| CoreError::Network(e.to_string()))?;
            let status = resp.status().as_u16();
            let body = resp
                .text()
                .await
                .map_err(|e| CoreError::Network(e.to_string()))?;
            #[cfg(target_arch = "wasm32")]
            let body = if req.trim.is_empty() || !(200..300).contains(&status) {
                body
            } else {
                web::lm_trim_json(&body, &trim_rules(req.trim))
            };
            Ok(HttpResponse { status, body })
        })
    }
}

/// The [`Trim`] list as text for the page's script: `path` to drop a field,
/// `path#n` to keep a list's first `n` entries, separated by spaces.
#[cfg(any(target_arch = "wasm32", test))]
fn trim_rules(trim: &[Trim]) -> String {
    trim.iter()
        .map(|t| match t {
            Trim::Drop(path) => (*path).to_string(),
            Trim::First(path, n) => format!("{path}#{n}"),
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(target_arch = "wasm32")]
mod web {
    use wasm_bindgen::prelude::*;

    #[wasm_bindgen(inline_js = r#"
// Takes out the parts of a JSON answer nobody will read. Gives the text back as
// it was if it isn't JSON, so the caller reports that error.
export function lm_trim_json(text, rules) {
  try {
    const data = JSON.parse(text);
    for (const rule of rules.split(' ')) {
      const parts = rule.split('#');
      const path = parts[0].split('.');
      const last = path.pop();
      let at = [data];
      for (const name of path) {
        const next = [];
        for (const o of at) {
          const v = o[name];
          for (const x of Array.isArray(v) ? v : [v]) if (x && typeof x === 'object') next.push(x);
        }
        at = next;
      }
      for (const o of at) {
        if (parts.length < 2) o[last] = undefined;
        else if (Array.isArray(o[last]) && o[last].length > +parts[1]) o[last].length = +parts[1];
      }
    }
    return JSON.stringify(data);
  } catch (e) {
    return text;
  }
}
"#)]
    extern "C" {
        pub fn lm_trim_json(text: &str, rules: &str) -> String;
    }
}

/// Whether the browser thinks it has a network connection. Always `true`
/// off the web. Only "offline" can be trusted: "online" means there's a
/// network, not that the server is on it.
pub fn is_online() -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        web_sys::window().is_none_or(|w| w.navigator().on_line())
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        true
    }
}

/// The browser's "online" and "offline" events, as a stream of the new
/// state. They arrive in browser callbacks, outside the UI's runtime, so they
/// go through a channel the app reads in its own task (like the socket).
/// Set up once for the whole app: it takes over `window.ononline/onoffline`,
/// and the callbacks live as long as the page.
pub struct OnlineEvents {
    rx: futures_channel::mpsc::UnboundedReceiver<bool>,
}

impl OnlineEvents {
    /// Starts listening. Off the web the stream never yields.
    pub fn listen() -> Self {
        let (tx, rx) = futures_channel::mpsc::unbounded::<bool>();
        #[cfg(target_arch = "wasm32")]
        {
            use wasm_bindgen::JsCast;
            use wasm_bindgen::closure::Closure;
            if let Some(window) = web_sys::window() {
                for online in [true, false] {
                    let tx = tx.clone();
                    let cb = Closure::<dyn Fn()>::new(move || {
                        let _ = tx.unbounded_send(online);
                    });
                    let f = Some(cb.as_ref().unchecked_ref());
                    if online {
                        window.set_ononline(f);
                    } else {
                        window.set_onoffline(f);
                    }
                    cb.forget();
                }
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            // Keep the sender alive so the stream stays open (never yields).
            std::mem::forget(tx);
        }
        Self { rx }
    }

    /// The next change: `true` when the network came back.
    pub async fn next(&mut self) -> Option<bool> {
        use futures_core::Stream;
        std::future::poll_fn(|cx| std::pin::Pin::new(&mut self.rx).poll_next(cx)).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trims_are_written_as_rules() {
        let rules = trim_rules(&[
            Trim::First("Items.People", 16),
            Trim::Drop("Items.People.Role"),
        ]);
        assert_eq!(rules, "Items.People#16 Items.People.Role");
    }
}
