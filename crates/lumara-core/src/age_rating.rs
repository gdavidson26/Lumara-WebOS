//! Age ratings as people know them: "PG-13", "TV-MA", "15", "FSK 12".
//!
//! Servers store them as text from many sources: TMDB's come with the country
//! in front outside the US ("GB-15"), NFO files write "US:Rated PG-13", and the
//! same film can be "NR" or "Not Rated". Every rating passes; only the wrapping
//! goes.

/// An age rating to show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AgeRating {
    /// As it's printed on the box.
    Rated(String),
    /// Known not to have one, which is different from the server not knowing.
    Unrated,
}

/// Ratings that start like a country code and a dash, but aren't one: US TV and
/// film ratings, Japan's PG-12, Singapore's NC-16.
const NOT_A_COUNTRY: [&str; 4] = ["TV", "PG", "NC", "MA"];

/// Reads a server's rating. `None` when there's nothing to show.
pub fn read(raw: &str) -> Option<AgeRating> {
    // "US:PG-13 / GB:12A": the first is the server's preferred one.
    let first = raw.split(" / ").next().unwrap_or_default();
    // "US:PG-13", "Germany:12".
    let text = first.rsplit(':').next().unwrap_or_default().trim();
    // The prefix is ASCII, so the byte position is a character's too.
    let text = match text.get(..6) {
        Some(word) if word.eq_ignore_ascii_case("rated ") => text[6..].trim(),
        _ => text,
    };
    let text = match text.split_once('-') {
        Some((country, rest))
            if country.len() == 2
                && country.bytes().all(|b| b.is_ascii_alphabetic())
                && !rest.is_empty()
                && !NOT_A_COUNTRY
                    .iter()
                    .any(|n| n.eq_ignore_ascii_case(country)) =>
        {
            rest
        }
        _ => text,
    };
    match text.to_ascii_lowercase().as_str() {
        "" | "n/a" | "none" | "unknown" => None,
        "nr" | "ur" | "unrated" | "not rated" | "notrated" | "no rating" => {
            Some(AgeRating::Unrated)
        }
        // Germany's, which Jellyfin stores with a dash.
        fsk if fsk.starts_with("fsk-") => Some(AgeRating::Rated(format!("FSK {}", &text[4..]))),
        _ => Some(AgeRating::Rated(text.to_string())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ratings_from_anywhere_read_as_printed() {
        // US films and TV, as they are.
        for r in [
            "G", "PG", "PG-13", "R", "NC-17", "X", "GP", "Approved", "Passed", "TV-Y", "TV-Y7",
            "TV-Y7-FV", "TV-G", "TV-PG", "TV-14", "TV-MA",
            // Elsewhere, without a country.
            "U", "12A", "15", "18", "MA15+", "MA 15+", "R18+", "PG-12", "R-18", "NC-16", "14A",
            "18+", "M/12",
        ] {
            assert_eq!(read(r), Some(AgeRating::Rated(r.into())), "{r}");
        }
        for (raw, shown) in [
            ("GB-12A", "12A"),
            ("gb-15", "15"),
            ("AU-MA15+", "MA15+"),
            ("AU-PG", "PG"),
            ("BR-L", "L"),
            ("NL-6", "6"),
            ("KR-ALL", "ALL"),
            ("FSK-16", "FSK 16"),
            ("DE-16", "16"),
            ("US:PG-13", "PG-13"),
            ("US:Rated R", "R"),
            ("US:PG-13 / US:Rated PG-13", "PG-13"),
            ("Rated PG-13", "PG-13"),
            (" TV-14 ", "TV-14"),
            ("12세이상관람가", "12세이상관람가"),
        ] {
            assert_eq!(read(raw), Some(AgeRating::Rated(shown.into())), "{raw}");
        }
    }

    #[test]
    fn unrated_and_unknown_differ() {
        for r in ["NR", "Not Rated", "UR", "Unrated", "US:NR", "US-NR"] {
            assert_eq!(read(r), Some(AgeRating::Unrated), "{r}");
        }
        for r in ["", "  ", "N/A", "US:", "Unknown"] {
            assert_eq!(read(r), None, "{r:?}");
        }
    }
}
