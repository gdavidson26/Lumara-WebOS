//! Asks GitHub for the newest release of an app that no store and no server
//! keeps up to date (the LG app from Homebrew Channel).
//!
//! Only when the person asks or has turned automatic checks on (CLAUDE.md
//! §10a). One request to that app's own public repository, through a client
//! that can reach no other host, without anything about the person, the TV or
//! the server. Nothing is downloaded or installed: Lumara says what's new and
//! where to get it.

use lumara_core::http::{EgressPolicy, GuardedClient, HttpRequest};
use lumara_core::updates::{Release, latest_release_url, parse_release};
use lumara_core::{CoreError, CoreResult};
use lumara_platform::net::HttpTransport;

/// The newest release in `repo` ("owner/name").
pub async fn newest(repo: &str) -> CoreResult<Release> {
    let url: url::Url = latest_release_url(repo)
        .parse()
        .map_err(|_| CoreError::InvalidAddress)?;
    let mut policy = EgressPolicy::new();
    policy.allow(&url)?;
    let client = GuardedClient::new(HttpTransport::new()?, policy);
    let answer = client
        .send(HttpRequest::get(url).header("Accept", "application/vnd.github+json"))
        .await?;
    if !answer.is_success() {
        return Err(CoreError::Network(format!("GitHub: {}", answer.status)));
    }
    parse_release(&answer.body, repo)
}
