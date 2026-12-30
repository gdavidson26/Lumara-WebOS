//! Fixture library for the mock server.
//!
//! Movies and the Caminandes shorts are real open films from the Blender
//! Studio (CC BY), so titles, years and runtimes are accurate. Artwork is
//! generated (see `art.rs`), not copied. A "Large library" of numbered test
//! titles exercises long rows and paging.

/// One fixture item.
#[derive(Debug, Clone)]
pub struct Fixture {
    pub id: String,
    pub name: String,
    pub kind: &'static str,
    pub library: &'static str,
    pub year: Option<i32>,
    pub overview: String,
    pub genres: Vec<&'static str>,
    pub runtime_minutes: Option<u32>,
    pub rating: Option<f32>,
    pub official_rating: Option<&'static str>,
    pub series_id: Option<String>,
    pub season_id: Option<String>,
    pub index: Option<u32>,
    pub parent_index: Option<u32>,
    /// Seconds into playback (Continue watching), if any.
    pub resume_seconds: Option<u64>,
    pub played: bool,
    pub favorite: bool,
    /// Days since "added", for Latest.
    pub added_days_ago: u32,
}

/// Library ids.
pub const MOVIES: &str = "lib-movies";
pub const SHOWS: &str = "lib-shows";
pub const LARGE: &str = "lib-large";

/// The libraries: (id, name, collection type).
pub const LIBRARIES: &[(&str, &str, &str)] = &[
    (MOVIES, "Movies", "movies"),
    (SHOWS, "Shows", "tvshows"),
    (LARGE, "Large library", "movies"),
];

// A flat argument list keeps the fixture table below readable as one line per film.
#[allow(clippy::too_many_arguments)]
fn movie(
    id: &str,
    name: &str,
    year: i32,
    minutes: u32,
    genres: Vec<&'static str>,
    overview: &str,
    rating: f32,
    added: u32,
) -> Fixture {
    Fixture {
        id: id.to_string(),
        name: name.to_string(),
        kind: "Movie",
        library: MOVIES,
        year: Some(year),
        overview: overview.to_string(),
        genres,
        runtime_minutes: Some(minutes),
        rating: Some(rating),
        official_rating: Some("PG"),
        series_id: None,
        season_id: None,
        index: None,
        parent_index: None,
        resume_seconds: None,
        played: false,
        favorite: false,
        added_days_ago: added,
    }
}

/// Builds every fixture.
pub fn all() -> Vec<Fixture> {
    let mut v = vec![
        movie(
            "m-bbb",
            "Big Buck Bunny",
            2008,
            10,
            vec!["Animation", "Comedy"],
            "A gentle giant rabbit decides he has had enough of three bullying rodents.",
            6.4,
            40,
        ),
        movie(
            "m-sintel",
            "Sintel",
            2010,
            15,
            vec!["Animation", "Fantasy"],
            "A young woman searches far and wide for the baby dragon she once rescued.",
            7.4,
            30,
        ),
        movie(
            "m-tos",
            "Tears of Steel",
            2012,
            12,
            vec!["Science Fiction"],
            "A group of scientists in Amsterdam try to rescue the world from destructive robots.",
            6.2,
            20,
        ),
        movie(
            "m-ed",
            "Elephants Dream",
            2006,
            11,
            vec!["Animation", "Science Fiction"],
            "Two men explore a strange, ever-changing machine world.",
            6.0,
            60,
        ),
        movie(
            "m-cosmos",
            "Cosmos Laundromat",
            2015,
            12,
            vec!["Animation", "Comedy"],
            "A suicidal sheep meets a salesman who offers him a lifetime of second chances.",
            7.0,
            10,
        ),
        movie(
            "m-spring",
            "Spring",
            2019,
            8,
            vec!["Animation", "Fantasy"],
            "A shepherd girl and her dog face ancient spirits to keep the cycle of life going.",
            7.6,
            5,
        ),
        movie(
            "m-agent",
            "Agent 327: Operation Barbershop",
            2017,
            4,
            vec!["Animation", "Action"],
            "A secret agent goes undercover in a barbershop that hides more than haircuts.",
            7.3,
            3,
        ),
        movie(
            "m-sprite",
            "Sprite Fright",
            2021,
            10,
            vec!["Animation", "Horror", "Comedy"],
            "Teenagers on a forest trip run into some very territorial woodland sprites.",
            7.1,
            2,
        ),
        movie(
            "m-charge",
            "Charge",
            2022,
            4,
            vec!["Animation", "Action"],
            "In a dystopian future, an old man breaks into a battery factory.",
            6.8,
            1,
        ),
        movie(
            "m-coffee",
            "Coffee Run",
            2020,
            3,
            vec!["Animation"],
            "A woman races through her morning on a stream of coffee.",
            6.5,
            15,
        ),
    ];
    // Continue watching and favorites, so those rows have content.
    if let Some(m) = v.iter_mut().find(|m| m.id == "m-sintel") {
        m.resume_seconds = Some(380);
    }
    if let Some(m) = v.iter_mut().find(|m| m.id == "m-tos") {
        m.resume_seconds = Some(150);
        m.favorite = true;
    }
    if let Some(m) = v.iter_mut().find(|m| m.id == "m-bbb") {
        m.played = true;
    }

    // Caminandes: one series, one season, three episodes.
    v.push(Fixture {
        id: "s-cam".into(),
        name: "Caminandes".into(),
        kind: "Series",
        library: SHOWS,
        year: Some(2013),
        overview: "Koro the llama keeps finding new ways to get to the other side of the fence."
            .into(),
        genres: vec!["Animation", "Comedy"],
        runtime_minutes: None,
        rating: Some(7.2),
        official_rating: Some("G"),
        series_id: None,
        season_id: None,
        index: None,
        parent_index: None,
        resume_seconds: None,
        played: false,
        favorite: true,
        added_days_ago: 8,
    });
    v.push(Fixture {
        id: "se-cam-1".into(),
        name: "Season 1".into(),
        kind: "Season",
        library: SHOWS,
        year: Some(2013),
        overview: String::new(),
        genres: vec![],
        runtime_minutes: None,
        rating: None,
        official_rating: None,
        series_id: Some("s-cam".into()),
        season_id: None,
        index: Some(1),
        parent_index: None,
        resume_seconds: None,
        played: false,
        favorite: false,
        added_days_ago: 8,
    });
    for (i, (id, name, year, minutes, overview)) in [
        (
            "e-cam-1",
            "Llama Drama",
            2013,
            2,
            "Koro wants the grass on the far side of a busy road.",
        ),
        (
            "e-cam-2",
            "Gran Dillama",
            2013,
            3,
            "Koro meets an armadillo while trying to get past an electric fence.",
        ),
        (
            "e-cam-3",
            "Llamigos",
            2016,
            3,
            "Koro and a penguin compete over the last berries of winter.",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        v.push(Fixture {
            id: id.into(),
            name: name.into(),
            kind: "Episode",
            library: SHOWS,
            year: Some(year),
            overview: overview.into(),
            genres: vec!["Animation"],
            runtime_minutes: Some(minutes),
            rating: None,
            // Real servers often know the rating of the show only.
            official_rating: (i != 1).then_some("G"),
            series_id: Some("s-cam".into()),
            season_id: Some("se-cam-1".into()),
            index: Some(i as u32 + 1),
            parent_index: Some(1),
            resume_seconds: None,
            // Episode 1 watched, so Next up points at episode 2.
            played: i == 0,
            favorite: false,
            added_days_ago: 8,
        });
    }

    // Large library for long rows and paging.
    for n in 1..=240u32 {
        v.push(Fixture {
            id: format!("l-{n:04}"),
            name: format!("Test Title {n:03}"),
            kind: "Movie",
            library: LARGE,
            year: Some(1990 + (n % 35) as i32),
            overview: "Generated test item for long rows and paging.".into(),
            genres: vec![["Drama", "Comedy", "Thriller", "Documentary"][(n % 4) as usize]],
            runtime_minutes: Some(80 + n % 60),
            rating: Some(5.0 + (n % 50) as f32 / 10.0),
            official_rating: Some("PG-13"),
            series_id: None,
            season_id: None,
            index: None,
            parent_index: None,
            resume_seconds: None,
            played: false,
            favorite: false,
            added_days_ago: 100 + n,
        });
    }
    v
}
