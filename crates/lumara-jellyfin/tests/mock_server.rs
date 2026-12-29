//! End-to-end tests of the Jellyfin adapter against the in-process mock server.

// Test helpers may unwrap: a panic is a clear test failure.
#![allow(clippy::unwrap_used)]

use lumara_core::CoreError;
use lumara_core::model::{ItemKind, ItemQuery, LibraryKind, SortOrder};
use lumara_core::server::{ImageSize, MediaServer};
use lumara_jellyfin::{ClientIdentity, JellyfinClient};
use lumara_mock::{InProcessTransport, MockOptions, router};
use url::Url;

fn client() -> JellyfinClient<InProcessTransport> {
    let identity = ClientIdentity {
        client: "Lumara".into(),
        version: "0.0.0".into(),
        device_name: "Test runner".into(),
        device_id: "0123456789abcdef0123456789abcdef".into(),
    };
    let base = Url::parse("http://127.0.0.1:8096").unwrap();
    JellyfinClient::new(
        base,
        InProcessTransport::new(router(MockOptions::default())),
        identity,
    )
    .unwrap()
}

#[tokio::test]
async fn server_info_and_password_sign_in() {
    let c = client();
    let info = c.server_info().await.unwrap();
    assert_eq!(info.version, "12.2.0");

    assert_eq!(
        c.sign_in("demo", "wrong").await.unwrap_err(),
        CoreError::Unauthorized
    );
    let s = c.sign_in("demo", "demo").await.unwrap();
    assert_eq!(s.user_name, "demo");
    assert!(
        s.device_id.starts_with("0123456789abcdef0123456789abcdef-"),
        "per-user device id"
    );
    assert!(
        !format!("{s:?}").contains(&s.token),
        "token must not appear in Debug output"
    );
}

#[tokio::test]
async fn socket_address_is_the_same_server_over_ws() {
    let c = client();
    assert_eq!(c.socket_url(), None, "no socket before signing in");
    let s = c.sign_in("demo", "demo").await.unwrap();
    let u = Url::parse(&c.socket_url().unwrap()).unwrap();
    assert_eq!(u.scheme(), "ws");
    assert_eq!(u.host_str(), Some("127.0.0.1"));
    assert_eq!(u.port(), Some(8096));
    assert_eq!(u.path(), "/socket");
    let q: Vec<(String, String)> = u.query_pairs().into_owned().collect();
    assert!(q.contains(&("ApiKey".into(), s.token.clone())));
    assert!(q.iter().any(|(k, v)| k == "deviceId" && *v == s.device_id));
}

#[tokio::test]
async fn requests_need_a_session() {
    let c = client();
    assert_eq!(c.libraries().await.unwrap_err(), CoreError::Unauthorized);
}

#[tokio::test]
async fn home_rows_and_details() {
    let c = client();
    c.sign_in("demo", "demo").await.unwrap();

    let libs = c.libraries().await.unwrap();
    assert!(libs.iter().any(|l| l.kind == LibraryKind::Movies));
    assert!(libs.iter().any(|l| l.kind == LibraryKind::Shows));

    let resume = c.continue_watching(10).await.unwrap();
    assert!(
        resume
            .iter()
            .any(|i| i.title == "Sintel" && i.user.resume_seconds == Some(380))
    );

    let next = c.next_up(10).await.unwrap();
    assert_eq!(next.first().map(|i| i.title.as_str()), Some("Gran Dillama"));
    let ep = &next[0];
    assert_eq!(
        ep.logo.as_ref().map(|l| l.item_id.as_str()),
        Some("s-cam"),
        "episode borrows series logo"
    );
    assert!(
        ep.series_primary
            .as_ref()
            .and_then(|i| i.blurhash.as_ref())
            .is_some()
    );

    // The same show asked about by itself, with its season to open.
    let on = c.next_in_show("s-cam").await.unwrap().unwrap();
    assert_eq!(on.title, "Gran Dillama");
    assert_eq!(
        on.episode.and_then(|e| e.season_id).as_deref(),
        Some("se-cam-1")
    );
    assert!(c.next_in_show("nothing").await.unwrap().is_none());

    let movies = libs.iter().find(|l| l.kind == LibraryKind::Movies).unwrap();
    let latest = c.latest(&movies.id, 5).await.unwrap();
    assert_eq!(latest.first().map(|i| i.title.as_str()), Some("Charge"));
    // Across every film library: the same newest film, and only films.
    let all = c.latest_of_kind(LibraryKind::Movies, 5).await.unwrap();
    assert_eq!(all.first().map(|i| i.title.as_str()), Some("Charge"));
    assert!(
        all.iter()
            .all(|i| i.kind == lumara_core::model::ItemKind::Movie)
    );
    let shows = c.latest_of_kind(LibraryKind::Shows, 5).await.unwrap();
    assert!(
        !shows.is_empty()
            && shows
                .iter()
                .all(|i| i.kind == lumara_core::model::ItemKind::Series)
    );
    assert!(matches!(
        c.latest_of_kind(LibraryKind::Other, 5).await,
        Err(lumara_core::CoreError::Unsupported { .. })
    ));
    assert!(latest.iter().all(|i| {
        i.primary
            .as_ref()
            .and_then(|p| p.blurhash.as_ref())
            .is_some()
    }));

    let detail = c.item("m-sintel").await.unwrap();
    assert_eq!(detail.runtime_minutes, Some(15));
    assert!(!detail.people.is_empty());
    assert!(detail.logo.is_some() && detail.backdrop.is_some());

    let seasons = c.seasons("s-cam").await.unwrap();
    assert_eq!(seasons.len(), 1);
    let eps = c.episodes("s-cam", &seasons[0].id).await.unwrap();
    assert_eq!(
        eps.iter().map(|e| e.title.as_str()).collect::<Vec<_>>(),
        ["Llama Drama", "Gran Dillama", "Llamigos"]
    );
}

#[tokio::test]
async fn search_and_paging() {
    let c = client();
    c.sign_in("demo", "demo").await.unwrap();
    let found = c
        .items(&ItemQuery {
            search: Some("llama".into()),
            kinds: vec![ItemKind::Episode],
            limit: 20,
            ..Default::default()
        })
        .await
        .unwrap();
    // "Llama Drama" and "Gran Dillama" both contain "llama".
    let mut titles: Vec<&str> = found.items.iter().map(|i| i.title.as_str()).collect();
    titles.sort_unstable();
    assert_eq!(titles, ["Gran Dillama", "Llama Drama"]);

    let q = ItemQuery {
        parent_id: Some("lib-large".into()),
        sort: SortOrder::Title,
        start: 0,
        limit: 50,
        ..Default::default()
    };
    let first = c.items(&q).await.unwrap();
    assert_eq!(first.total, Some(240));
    assert_eq!(first.items.len(), 50);
    let second = c.items(&ItemQuery { start: 50, ..q }).await.unwrap();
    assert_ne!(first.items[0].id, second.items[0].id);
}

#[tokio::test]
async fn quick_connect_flow() {
    let c = client();
    let code = c.quick_connect_start().await.unwrap();
    assert_eq!(code.code.len(), 6);
    // Not approved yet.
    assert!(c.quick_connect_poll(&code).await.unwrap().is_none());
    // The mock approves codes by itself after a short delay.
    tokio::time::sleep(lumara_mock::QUICK_CONNECT_DELAY + std::time::Duration::from_millis(200))
        .await;
    let session = c.quick_connect_poll(&code).await.unwrap();
    assert_eq!(session.map(|s| s.user_name), Some("demo".to_string()));
}

#[tokio::test]
async fn image_urls_carry_size_tag_and_blur() {
    let c = client();
    c.sign_in("demo", "demo").await.unwrap();
    let item = c.item("m-spring").await.unwrap();
    let primary = item.primary.unwrap();
    let url = c.image_url(
        &primary,
        ImageSize {
            width: 360,
            quality: 90,
        },
    );
    assert!(url.starts_with("http://127.0.0.1:8096/Items/m-spring/Images/Primary?"));
    assert!(url.contains("maxWidth=360") && url.contains("quality=90") && url.contains("tag="));
    assert!(
        c.blurred_image_url(
            &primary,
            ImageSize {
                width: 64,
                quality: 50
            },
            20
        )
        .contains("blur=20")
    );
}

#[tokio::test]
async fn egress_guard_blocks_other_hosts() {
    use lumara_core::http::{EgressPolicy, GuardedClient, HttpRequest};
    let guarded = GuardedClient::new(
        InProcessTransport::new(router(MockOptions::default())),
        EgressPolicy::new(),
    );
    let err = guarded
        .send(HttpRequest::get(
            Url::parse("https://tracker.example.com/x").unwrap(),
        ))
        .await
        .unwrap_err();
    assert_eq!(err, CoreError::EgressBlocked);
}

/// Jellyfin 12.4 answers `/Items/Filters` with empty lists when no library is
/// named, so Search and the genre pages have to get theirs elsewhere.
#[tokio::test]
async fn genres_and_years_with_and_without_a_library() {
    let c = client();
    c.sign_in("demo", "demo").await.unwrap();
    let kinds = [ItemKind::Movie, ItemKind::Series];
    let everywhere = c.filter_options(None, &kinds).await.unwrap();
    assert!(
        everywhere.genres.contains(&"Animation".to_string()),
        "{:?}",
        everywhere.genres
    );
    assert!(!everywhere.years.is_empty());
    let mut sorted = everywhere.genres.clone();
    sorted.sort_by_key(|g| g.to_lowercase());
    assert_eq!(everywhere.genres, sorted, "genres are in order");

    let library = c.libraries().await.unwrap().remove(0);
    let one = c.filter_options(Some(&library.id), &kinds).await.unwrap();
    assert!(!one.genres.is_empty());
}
