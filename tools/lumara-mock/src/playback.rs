//! Playback for the mock server: every film plays the same 12-second clip.
//!
//! The server always answers "convert it" with an HLS stream, and offers one
//! PGS subtitle track that's on by default. That makes one press of Play go
//! through everything a packaged TV build used to get wrong: loading hls.js and
//! libpgs, starting their workers, and drawing picture subtitles
//! (`tests/compat/player.mjs`). See `media/make_subtitle.mjs` for the files.
//!
//! Media addresses need the token in `ApiKey`, as on a real server, because
//! media elements can't send headers.

use axum::Json;
use axum::Router;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use serde::Deserialize;
use serde_json::json;

use crate::{MockState, delay, unauthorized};

const CLIP: &[u8] = include_bytes!("../media/clip.mp4");
const SUBTITLE: &[u8] = include_bytes!("../media/subtitle.sup");
/// Size of the clip's initialization part (`ftyp` + `moov`).
const INIT_BYTES: usize = 731;
/// Size and length in seconds of each media segment that follows it.
const SEGMENTS: [(usize, f64); 6] = [
    (2820, 2.0104),
    (3683, 2.0365),
    (3979, 2.0423),
    (3713, 2.0426),
    (3598, 2.0303),
    (3937, 2.01),
];
const TICKS_PER_SECOND: f64 = 10_000_000.0;

/// The playback routes.
pub(crate) fn routes() -> Router<MockState> {
    Router::new()
        .route("/Items/{id}/PlaybackInfo", post(playback_info))
        .route("/Playback/BitrateTest", get(bitrate_test))
        .route("/videos/{id}/master.m3u8", get(master))
        .route("/videos/{id}/main.m3u8", get(playlist))
        .route("/videos/{id}/part/{name}", get(part))
        .route(
            "/Videos/{id}/{source}/Subtitles/{index}/0/Stream.sup",
            get(subtitle),
        )
        .route("/Sessions/Playing", post(report))
        .route("/Sessions/Playing/Progress", post(report))
        .route("/Sessions/Playing/Stopped", post(report))
}

/// The token part of a media address.
#[derive(Deserialize)]
struct Key {
    #[serde(rename = "ApiKey", default)]
    api_key: String,
}

fn media(s: &MockState, key: &Key, kind: &'static str, body: impl IntoResponse) -> Response {
    if !s.knows_token(&key.api_key) {
        return unauthorized();
    }
    ([(header::CONTENT_TYPE, kind)], body).into_response()
}

/// The size asked for, up to the largest Jellyfin sends.
#[derive(serde::Deserialize)]
struct TestSize {
    size: usize,
}

async fn bitrate_test(axum::extract::Query(q): axum::extract::Query<TestSize>) -> Vec<u8> {
    vec![b'x'; q.size.min(100_000_000)]
}

async fn playback_info(
    State(s): State<MockState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    delay(&s).await;
    let Some(token) = s.token_of(&headers) else {
        return unauthorized();
    };
    let seconds: f64 = SEGMENTS.iter().map(|(_, len)| len).sum();
    Json(json!({
        "PlaySessionId": "mock-play",
        "MediaSources": [{
            "Id": id, "Name": "Mock clip", "Container": "mkv", "Bitrate": 40000,
            "RunTimeTicks": (seconds * TICKS_PER_SECOND) as i64,
            "SupportsDirectPlay": false, "SupportsDirectStream": false, "SupportsTranscoding": true,
            "TranscodingUrl": format!("/videos/{id}/master.m3u8?ApiKey={token}&TranscodeReasons=ContainerNotSupported"),
            "DefaultSubtitleStreamIndex": 1,
            "MediaStreams": [
                { "Index": 0, "Type": "Video", "Codec": "vp9", "Width": 160, "Height": 90, "BitDepth": 8,
                  "VideoRangeType": "SDR", "RealFrameRate": 24.0, "IsDefault": true },
                { "Index": 1, "Type": "Subtitle", "Codec": "pgssub", "Language": "eng",
                  "DisplayTitle": "English - PGS", "IsDefault": true, "IsTextSubtitleStream": false,
                  "DeliveryUrl": format!("/Videos/{id}/{id}/Subtitles/1/0/Stream.sup?ApiKey={token}") }
            ]
        }]
    }))
    .into_response()
}

const PLAYLIST_TYPE: &str = "application/vnd.apple.mpegurl";

async fn master(State(s): State<MockState>, Query(key): Query<Key>) -> Response {
    let body = format!(
        "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=40000,RESOLUTION=160x90,CODECS=\"vp09.00.10.08\"\nmain.m3u8?ApiKey={}\n",
        key.api_key
    );
    media(&s, &key, PLAYLIST_TYPE, body)
}

async fn playlist(State(s): State<MockState>, Query(key): Query<Key>) -> Response {
    let token = &key.api_key;
    let mut body = format!(
        "#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-TARGETDURATION:3\n#EXT-X-PLAYLIST-TYPE:VOD\n#EXT-X-MAP:URI=\"part/init.mp4?ApiKey={token}\"\n"
    );
    for (n, (_, seconds)) in SEGMENTS.iter().enumerate() {
        body.push_str(&format!(
            "#EXTINF:{seconds},\npart/{n}.m4s?ApiKey={token}\n"
        ));
    }
    body.push_str("#EXT-X-ENDLIST\n");
    media(&s, &key, PLAYLIST_TYPE, body)
}

/// The bytes of `init.mp4` or `<n>.m4s`.
fn clip_part(name: &str) -> Option<&'static [u8]> {
    if name == "init.mp4" {
        return CLIP.get(..INIT_BYTES);
    }
    let n: usize = name.strip_suffix(".m4s")?.parse().ok()?;
    let (len, _) = SEGMENTS.get(n)?;
    let start = INIT_BYTES + SEGMENTS[..n].iter().map(|(len, _)| len).sum::<usize>();
    CLIP.get(start..start + len)
}

async fn part(
    State(s): State<MockState>,
    Path((_, name)): Path<(String, String)>,
    Query(key): Query<Key>,
) -> Response {
    match clip_part(&name) {
        Some(bytes) => media(&s, &key, "video/mp4", bytes),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn subtitle(State(s): State<MockState>, Query(key): Query<Key>) -> Response {
    media(&s, &key, "application/octet-stream", SUBTITLE)
}

async fn report(State(s): State<MockState>, headers: HeaderMap) -> Response {
    if s.token_of(&headers).is_none() {
        return unauthorized();
    }
    StatusCode::NO_CONTENT.into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The size table must match the file, or the player gets cut-off segments.
    #[test]
    fn the_parts_cover_the_whole_clip() {
        let init = clip_part("init.mp4").unwrap();
        assert_eq!(&init[4..8], b"ftyp");
        let mut total = init.len();
        for n in 0..SEGMENTS.len() {
            let seg = clip_part(&format!("{n}.m4s")).unwrap();
            assert_eq!(&seg[4..8], b"moof", "segment {n}");
            total += seg.len();
        }
        assert_eq!(total, CLIP.len());
        assert!(clip_part("6.m4s").is_none());
        assert!(clip_part("../x").is_none());
    }

    #[test]
    fn the_subtitle_file_is_pgs() {
        assert!(SUBTITLE.starts_with(b"PG"));
    }
}
