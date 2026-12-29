//! What a TV asks for when it opens Lumara: "show this title" or "play it".
//!
//! TVs can start an app with parameters. On LG they're a small JSON document
//! that comes from outside the app (another app, a home automation system,
//! LG's own launcher), so nothing in it is trusted: only the two fields below
//! are read, and only in the exact shape described here. Everything else is
//! ignored, and a request that doesn't fit simply opens the app as usual.
//!
//! A request never names a server or a person. It opens on the account that's
//! signed in, so it can't reach anything that person couldn't open anyway.

use serde_json::Value;

/// Longest item id accepted. Jellyfin's are 32 characters, Emby's shorter.
const MAX_ID: usize = 64;

/// A title to open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchRequest {
    /// The server's id of the title. Letters, digits and dashes only, so it's
    /// harmless in any address built from it.
    pub item: String,
    /// Start playing (from where the person left off) instead of showing the
    /// title's page.
    pub play: bool,
}

impl LaunchRequest {
    /// Reads `{"itemId": "...", "play": true}`. `play` is optional and must be
    /// a real true/false value.
    pub fn parse(json: &str) -> Option<Self> {
        let doc: Value = serde_json::from_str(json).ok()?;
        let item = doc.get("itemId")?.as_str()?;
        let plain = |c: char| c.is_ascii_alphanumeric() || c == '-';
        if item.is_empty() || item.len() > MAX_ID || !item.chars().all(plain) {
            return None;
        }
        let play = match doc.get("play") {
            None => false,
            Some(v) => v.as_bool()?,
        };
        Some(Self {
            item: item.to_string(),
            play,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "0123456789abcdef0123456789abcdef";

    #[test]
    fn reads_a_title_and_whether_to_play_it() {
        let show = LaunchRequest::parse(&format!(r#"{{"itemId":"{ID}","other":1}}"#));
        assert_eq!(
            show,
            Some(LaunchRequest {
                item: ID.into(),
                play: false
            })
        );
        let play = LaunchRequest::parse(&format!(r#"{{"itemId":"{ID}","play":true}}"#));
        assert!(play.is_some_and(|r| r.play));
    }

    #[test]
    fn anything_else_is_ignored() {
        for bad in [
            "",
            "{}",
            "null",
            "[]",
            "not json",
            r#"{"itemId":""}"#,
            r#"{"itemId":12}"#,
            r#"{"itemId":"../Users"}"#,
            r#"{"itemId":"a?b=c"}"#,
            r#"{"itemId":"a b"}"#,
            r#"{"itemId":"é"}"#,
            r#"{"itemId":"abc","play":"yes"}"#,
        ] {
            assert_eq!(LaunchRequest::parse(bad), None, "{bad}");
        }
        let long = "a".repeat(MAX_ID + 1);
        assert_eq!(
            LaunchRequest::parse(&format!(r#"{{"itemId":"{long}"}}"#)),
            None
        );
    }
}
