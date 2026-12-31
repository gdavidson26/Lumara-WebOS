//! Other plugins' settings for [`JellyfinClient`] (the
//! [`PluginSettingsAdmin`] trait, see `lumara_core::admin::plugin_settings`).
//!
//! Checked against Jellyfin 12.4 and 10.11.11:
//!
//! - `GET /web/ConfigurationPage?name=` answers with the page, script or style
//!   a plugin registered under that name (any case). It's anonymous, so no
//!   token goes with it.
//! - `GET|POST /Plugins/{id}/Configuration` reads and replaces the whole
//!   configuration (204). A plugin without one answers 404, reported as
//!   `Unsupported`.

use lumara_core::admin::plugin_settings::{PageSession, PluginConfig, PluginSettingsAdmin};
use lumara_core::http::{BoxFuture, HttpRequest, Method, Transport};
use lumara_core::{CoreError, CoreResult};

use super::JellyfinClient;

/// Longest page or script read: the biggest ones seen are around 200 KB.
const MAX_PAGE: usize = 2 * 1024 * 1024;

/// A plugin id with nothing in it that could change the address.
fn config_path(plugin_id: &str) -> CoreResult<String> {
    let id: String = plugin_id
        .chars()
        .filter(|c| c.is_ascii_hexdigit())
        .collect();
    if id.len() == 32 {
        Ok(format!("/Plugins/{id}/Configuration"))
    } else {
        Err(CoreError::Decode("plugin id".into()))
    }
}

/// A 404 from a plugin without a configuration means "nothing to set".
fn no_config(e: CoreError) -> CoreError {
    match e {
        CoreError::Http { status: 404 } => CoreError::Unsupported { platform: "server" },
        other => other,
    }
}

impl<T: Transport> JellyfinClient<T> {
    async fn page_text_impl(&self, name: &str) -> CoreResult<String> {
        let url = self.url("/web/ConfigurationPage", &[("name", name.to_string())])?;
        let resp = self.http.send(HttpRequest::get(url)).await?;
        match resp.status {
            200..=299 if resp.body.len() <= MAX_PAGE => Ok(resp.body),
            200..=299 => Err(CoreError::Decode("plugin page too long".into())),
            s => Err(CoreError::Http { status: s }),
        }
    }
}

impl<T: Transport> PluginSettingsAdmin for JellyfinClient<T> {
    fn page_text<'a>(&'a self, name: &'a str) -> BoxFuture<'a, CoreResult<String>> {
        Box::pin(self.page_text_impl(name))
    }

    fn plugin_config<'a>(&'a self, plugin_id: &'a str) -> BoxFuture<'a, CoreResult<PluginConfig>> {
        Box::pin(async move {
            let text = self
                .send_ok(Method::Get, &config_path(plugin_id)?, &[], None)
                .await
                .map_err(no_config)?;
            PluginConfig::parse(&text)
        })
    }

    fn save_plugin_config<'a>(
        &'a self,
        plugin_id: &'a str,
        config: &'a PluginConfig,
    ) -> BoxFuture<'a, CoreResult<()>> {
        Box::pin(async move {
            let path = config_path(plugin_id)?;
            self.send_ok(Method::Post, &path, &[], Some(config.to_json()))
                .await
                .map(|_| ())
                .map_err(no_config)
        })
    }

    fn page_session(&self) -> Option<PageSession> {
        let s = self.session()?;
        Some(PageSession {
            token: s.token,
            user_id: s.user_id,
            server_id: s.server_id,
            client: self.identity.client.clone(),
            device: self.identity.device_name.clone(),
            device_id: s.device_id,
            version: self.identity.version.clone(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_plugin_id_reaches_the_address() {
        let want = "/Plugins/f71150e9169e45da87d068dee97fd2e3/Configuration";
        assert_eq!(
            config_path("f71150e9-169e-45da-87d0-68dee97fd2e3").unwrap(),
            want
        );
        assert_eq!(
            config_path("f71150e9169e45da87d068dee97fd2e3").unwrap(),
            want
        );
        assert!(config_path("../../Users").is_err());
        assert!(config_path("").is_err());
    }
}
