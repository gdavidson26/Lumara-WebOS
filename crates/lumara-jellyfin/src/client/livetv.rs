//! Live TV on Jellyfin: channels with what's on now, the guide for a time
//! window, recordings, and scheduling or cancelling recordings
//! (`/LiveTv/Channels`, `/LiveTv/Programs`, `/LiveTv/Recordings`,
//! `/LiveTv/Timers`, `/LiveTv/SeriesTimers`). Shapes verified against the
//! local 12.2 test server with an M3U tuner and an XMLTV guide.

use std::collections::BTreeMap;

use lumara_core::http::{Method, Transport};
use lumara_core::livetv::{Channel, Program, ProgramKind, Timer, format_iso_utc, parse_iso_utc};
use lumara_core::model::{ImageKind, ImageRef, MediaItem};
use lumara_core::{CoreError, CoreResult};
use serde::Deserialize;
use serde_json::Value;

use super::JellyfinClient;
use super::manage::id;
use crate::dto::{ItemsResult, UserItemDataDto};
use crate::map;

/// Channels per guide request (the channel ids go in the query string).
const GUIDE_CHANNELS_PER_REQUEST: usize = 40;

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct ChannelDto {
    id: String,
    name: String,
    number: Option<String>,
    image_tags: BTreeMap<String, String>,
    image_blur_hashes: BTreeMap<String, BTreeMap<String, String>>,
    user_data: Option<UserItemDataDto>,
    current_program: Option<ProgramDto>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct ProgramDto {
    id: String,
    channel_id: Option<String>,
    name: String,
    episode_title: Option<String>,
    overview: Option<String>,
    start_date: Option<String>,
    end_date: Option<String>,
    image_tags: BTreeMap<String, String>,
    image_blur_hashes: BTreeMap<String, BTreeMap<String, String>>,
    is_movie: Option<bool>,
    is_series: Option<bool>,
    is_news: Option<bool>,
    is_kids: Option<bool>,
    is_sports: Option<bool>,
    parent_index_number: Option<u32>,
    index_number: Option<u32>,
    timer_id: Option<String>,
    series_timer_id: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct TimerDto {
    id: String,
    program_id: Option<String>,
    name: Option<String>,
    channel_name: Option<String>,
    start_date: Option<String>,
    end_date: Option<String>,
    status: Option<String>,
    series_timer_id: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct ListDto<T> {
    items: Vec<T>,
}

fn primary(
    item_id: &str,
    tags: &BTreeMap<String, String>,
    hashes: &BTreeMap<String, BTreeMap<String, String>>,
) -> Option<ImageRef> {
    let tag = tags.get("Primary")?;
    Some(ImageRef {
        item_id: item_id.to_string(),
        kind: ImageKind::Primary,
        tag: tag.clone(),
        blurhash: hashes.get("Primary").and_then(|h| h.get(tag)).cloned(),
    })
}

fn program(d: &ProgramDto, channel_fallback: &str) -> Option<Program> {
    let start = d.start_date.as_deref().and_then(parse_iso_utc)?;
    let end = d.end_date.as_deref().and_then(parse_iso_utc)?;
    let flag = |b: Option<bool>| b.unwrap_or(false);
    // Order matters: a children's film is shown as a film, a news series as
    // news.
    let kind = if flag(d.is_movie) {
        ProgramKind::Movie
    } else if flag(d.is_sports) {
        ProgramKind::Sports
    } else if flag(d.is_kids) {
        ProgramKind::Kids
    } else if flag(d.is_news) {
        ProgramKind::News
    } else if flag(d.is_series) {
        ProgramKind::Series
    } else {
        ProgramKind::Other
    };
    Some(Program {
        id: d.id.clone(),
        channel_id: d
            .channel_id
            .clone()
            .unwrap_or_else(|| channel_fallback.to_string()),
        title: d.name.clone(),
        episode_title: d.episode_title.clone().filter(|t| !t.trim().is_empty()),
        overview: d.overview.clone().filter(|t| !t.trim().is_empty()),
        start,
        end,
        image: primary(&d.id, &d.image_tags, &d.image_blur_hashes),
        kind,
        season_episode: d.parent_index_number.zip(d.index_number),
        is_series: flag(d.is_series),
        timer_id: d.timer_id.clone().filter(|t| !t.is_empty()),
        series_timer_id: d.series_timer_id.clone().filter(|t| !t.is_empty()),
    })
}

fn timer(d: &TimerDto) -> Option<Timer> {
    Some(Timer {
        id: d.id.clone(),
        program_id: d.program_id.clone(),
        title: d.name.clone().unwrap_or_default(),
        channel_name: d.channel_name.clone(),
        start: d.start_date.as_deref().and_then(parse_iso_utc)?,
        end: d.end_date.as_deref().and_then(parse_iso_utc)?,
        in_progress: d.status.as_deref() == Some("InProgress"),
        series_timer_id: d.series_timer_id.clone().filter(|t| !t.is_empty()),
    })
}

impl<T: Transport> JellyfinClient<T> {
    pub(super) async fn live_channels_impl(&self) -> CoreResult<Vec<Channel>> {
        let q = [
            ("userId", self.user_id()?),
            ("addCurrentProgram", "true".to_string()),
            ("enableImages", "true".to_string()),
            ("enableUserData", "true".to_string()),
        ];
        let r: ListDto<ChannelDto> = self.get("/LiveTv/Channels", &q).await?;
        Ok(r.items
            .iter()
            .map(|c| Channel {
                id: c.id.clone(),
                name: c.name.clone(),
                number: c.number.clone().filter(|n| !n.is_empty()),
                logo: primary(&c.id, &c.image_tags, &c.image_blur_hashes),
                now: c.current_program.as_ref().and_then(|p| program(p, &c.id)),
                favorite: c.user_data.as_ref().is_some_and(|u| u.is_favorite),
            })
            .collect())
    }

    pub(super) async fn guide_impl(
        &self,
        channel_ids: &[String],
        from: i64,
        to: i64,
    ) -> CoreResult<Vec<Program>> {
        let mut out = Vec::new();
        for chunk in channel_ids.chunks(GUIDE_CHANNELS_PER_REQUEST) {
            let ids = chunk.iter().map(|c| id(c)).collect::<Vec<_>>().join(",");
            let q = [
                ("userId", self.user_id()?),
                ("channelIds", ids),
                // Anything still on at `from`, up to anything starting by `to`.
                ("minEndDate", format_iso_utc(from)),
                ("maxStartDate", format_iso_utc(to)),
                ("sortBy", "StartDate".to_string()),
                ("fields", "Overview".to_string()),
                ("enableImages", "true".to_string()),
                ("enableUserData", "false".to_string()),
            ];
            let r: ListDto<ProgramDto> = self.get("/LiveTv/Programs", &q).await?;
            out.extend(r.items.iter().filter_map(|p| program(p, "")));
        }
        Ok(out)
    }

    pub(super) async fn program_impl(&self, program_id: &str) -> CoreResult<Program> {
        let d: ProgramDto = self
            .get(
                &format!("/LiveTv/Programs/{}", id(program_id)),
                &[("userId", self.user_id()?)],
            )
            .await?;
        program(&d, "").ok_or_else(|| CoreError::Decode("programme without times".into()))
    }

    pub(super) async fn recordings_impl(&self) -> CoreResult<Vec<MediaItem>> {
        let mut q = self.common_list_query(self.user_id()?);
        q.push(("isInProgress", "false".to_string()));
        let r: ItemsResult = self.get("/LiveTv/Recordings", &q).await?;
        Ok(r.items.iter().map(map::media_item).collect())
    }

    pub(super) async fn timers_impl(&self) -> CoreResult<Vec<Timer>> {
        let r: ListDto<TimerDto> = self.get("/LiveTv/Timers", &[]).await?;
        let mut list: Vec<Timer> = r.items.iter().filter_map(timer).collect();
        list.sort_by_key(|t| t.start);
        Ok(list)
    }

    /// Schedules a recording of one airing, or of the whole series, using
    /// the server's default padding and options for that programme.
    pub(super) async fn record_impl(&self, program_id: &str, series: bool) -> CoreResult<()> {
        let defaults: Value = self
            .get("/LiveTv/Timers/Defaults", &[("programId", id(program_id))])
            .await?;
        let path = if series {
            "/LiveTv/SeriesTimers"
        } else {
            "/LiveTv/Timers"
        };
        self.send_ok(Method::Post, path, &[], Some(defaults.to_string()))
            .await
            .map(|_| ())
    }

    pub(super) async fn cancel_timer_impl(&self, timer_id: &str, series: bool) -> CoreResult<()> {
        let path = if series {
            format!("/LiveTv/SeriesTimers/{}", id(timer_id))
        } else {
            format!("/LiveTv/Timers/{}", id(timer_id))
        };
        self.send_ok(Method::Delete, &path, &[], None)
            .await
            .map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn programme_kind_and_times() {
        let d: ProgramDto = serde_json::from_value(serde_json::json!({
            "Id": "p1", "ChannelId": "c1", "Name": "Market Watch", "EpisodeTitle": "Part 3",
            "StartDate": "2026-10-18T19:00:00.0000000Z", "EndDate": "2026-10-18T19:30:00.0000000Z",
            "IsSeries": true, "IsNews": true, "ParentIndexNumber": 1, "IndexNumber": 3,
            "TimerId": "", "ImageTags": {}
        }))
        .unwrap_or_default();
        let p = program(&d, "").unwrap_or_else(|| panic!("should parse"));
        assert_eq!(p.kind, ProgramKind::News);
        assert_eq!(p.end - p.start, 1800);
        assert_eq!(p.season_episode, Some((1, 3)));
        assert!(p.is_series);
        assert_eq!(p.timer_id, None, "empty ids mean no timer");
    }

    #[test]
    fn programme_without_times_is_dropped() {
        let d = ProgramDto {
            id: "x".into(),
            ..Default::default()
        };
        assert!(program(&d, "c").is_none());
    }
}
