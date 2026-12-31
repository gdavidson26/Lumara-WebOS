//! Finding and downloading subtitles through the server's own providers for
//! [`JellyfinClient`]. Checked against Jellyfin 12.4's `SubtitleController`:
//!
//! - `GET /Items/{id}/RemoteSearch/Subtitles/{language}` with a three-letter
//!   language. An empty list also means the server has no provider set up.
//! - `POST /Items/{id}/RemoteSearch/Subtitles/{subtitleId}` answers 204 even
//!   when the download failed (it only writes that to its log), and the new
//!   track shows up after the server has looked at the file again. So the
//!   caller has to watch the title's track list.
//!
//! Both need the account's own "manage subtitles" permission; being an
//! administrator isn't enough.

use lumara_core::http::{Method, Transport};
use lumara_core::subtitles::{RemoteSubtitle, ranked};
use lumara_core::{CoreError, CoreResult};
use serde::Deserialize;

use super::JellyfinClient;
use super::manage::id;

#[derive(Deserialize, Default)]
#[serde(rename_all = "PascalCase", default)]
struct RemoteSubtitleDto {
    id: Option<String>,
    name: Option<String>,
    provider_name: Option<String>,
    download_count: Option<i64>,
    is_hash_match: Option<bool>,
    ai_translated: Option<bool>,
    machine_translated: Option<bool>,
    forced: Option<bool>,
    hearing_impaired: Option<bool>,
}

impl From<RemoteSubtitleDto> for RemoteSubtitle {
    fn from(d: RemoteSubtitleDto) -> Self {
        let yes = |b: Option<bool>| b.unwrap_or(false);
        Self {
            id: d.id.unwrap_or_default(),
            name: d.name.unwrap_or_default(),
            provider: d.provider_name.unwrap_or_default(),
            downloads: d.download_count.and_then(|n| u64::try_from(n).ok()),
            exact: yes(d.is_hash_match),
            forced: yes(d.forced),
            hearing_impaired: yes(d.hearing_impaired),
            machine: yes(d.ai_translated) || yes(d.machine_translated),
            ..Self::default()
        }
    }
}

/// A provider's id as one part of an address. It's text from a third party, so
/// everything but plain letters, digits and `-_.~` is escaped, and a bare dot
/// path ("..") can't come out of it.
fn path_part(raw: &str) -> String {
    let dots = raw.chars().all(|c| c == '.');
    raw.bytes()
        .map(|b| match b {
            b'.' if dots => "%2E".to_string(),
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                char::from(b).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

impl<T: Transport> JellyfinClient<T> {
    pub(super) async fn find_subtitles_impl(
        &self,
        item_id: &str,
        language: &str,
    ) -> CoreResult<Vec<RemoteSubtitle>> {
        let path = format!(
            "/Items/{}/RemoteSearch/Subtitles/{}",
            id(item_id),
            id(language)
        );
        let body = self.send_ok(Method::Get, &path, &[], None).await?;
        let list: Vec<RemoteSubtitleDto> =
            serde_json::from_str(&body).map_err(|e| CoreError::Decode(e.to_string()))?;
        Ok(ranked(list.into_iter().map(Into::into).collect()))
    }

    pub(super) async fn download_subtitle_impl(
        &self,
        item_id: &str,
        subtitle_id: &str,
    ) -> CoreResult<()> {
        let path = format!(
            "/Items/{}/RemoteSearch/Subtitles/{}",
            id(item_id),
            path_part(subtitle_id)
        );
        self.send_ok(Method::Post, &path, &[], None)
            .await
            .map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn provider_ids_stay_one_part_of_the_address() {
        assert_eq!(path_part("a1b2_srt-eng-99"), "a1b2_srt-eng-99");
        assert_eq!(path_part("../x?y=1 z"), "..%2Fx%3Fy%3D1%20z");
        assert_eq!(path_part(".."), "%2E%2E");
    }

    #[test]
    fn reads_what_the_server_sends() {
        let list: Vec<RemoteSubtitleDto> = serde_json::from_str(
            r#"[{"Id":"p_1","Name":"Film.2023.1080p","ProviderName":"Open Subtitles",
                 "Format":"srt","DownloadCount":1200,"IsHashMatch":true,"AiTranslated":null,
                 "HearingImpaired":true,"CommunityRating":7.5},
                {"Id":null,"DownloadCount":-1}]"#,
        )
        .unwrap();
        let list: Vec<RemoteSubtitle> = list.into_iter().map(Into::into).collect();
        assert!(list[0].exact && list[0].hearing_impaired && !list[0].machine);
        assert_eq!(list[0].downloads, Some(1200));
        assert_eq!(list[1].downloads, None);
        assert_eq!(ranked(list).len(), 1, "nothing to ask for without an id");
    }
}
