//! Log redaction.
//!
//! Anything that might end up in a log line, the dev panel, the LAN devlog or
//! an exported debug report goes through [`redact`] first. It masks:
//!
//! - `Token="..."` values in Jellyfin `Authorization` headers,
//! - `ApiKey=` / `api_key=` / `X-Emby-Token=` style query parameters,
//! - `"AccessToken":"..."`, `"Pw":"..."`, `"Password":"..."` and `"Secret":"..."` JSON fields,
//! - long hex runs (32+ chars), which is what Jellyfin tokens and API keys look like,
//! - the host part of `http://` / `https://` / `ws://` URLs (server addresses
//!   reveal where someone lives on the internet).
//!
//! [`redact_log`] adds what server log files need on top: the names of the
//! server's user accounts and the account name inside home-folder paths
//! (`C:\Users\sam\...`, `/home/sam/...`).
//!
//! It is deliberately simple string scanning (no regex dependency, so it stays
//! small on WASM). It errs on the side of hiding too much.

const MASK: &str = "[redacted]";

/// Returns `text` with secrets and server addresses masked.
pub fn redact(text: &str) -> String {
    let mut out = text.to_string();
    for key in ["Token=\"", "token=\""] {
        out = mask_after(&out, key, |c| c == '"');
    }
    for key in [
        "ApiKey=",
        "api_key=",
        "apikey=",
        "X-Emby-Token=",
        "access_token=",
    ] {
        out = mask_after(&out, key, |c| c == '&' || c == ' ' || c == '"' || c == '\'');
    }
    for key in [
        "\"AccessToken\":\"",
        "\"Pw\":\"",
        "\"Password\":\"",
        "\"Secret\":\"",
        "\"token\":\"",
    ] {
        out = mask_after(&out, key, |c| c == '"');
    }
    out = mask_hosts(&out);
    mask_hex_runs(&out)
}

/// What [`redact_log`] puts in place of a user name.
const USER_MASK: &str = "[user]";

/// Shortest user name [`redact_log`] masks: one- and two-letter names would
/// blank out ordinary words in every line.
const MIN_NAME: usize = 3;

/// Redacts a server log file for display: everything [`redact`] masks, plus
/// each of `user_names` (case-insensitive, whole words only) and the account
/// folder in home paths.
pub fn redact_log(text: &str, user_names: &[String]) -> String {
    let mut out = mask_home_folders(&redact(text));
    // Longest first, so "sam-kids" is masked whole before "sam".
    let mut names: Vec<&str> = user_names
        .iter()
        .map(|n| n.trim())
        .filter(|n| n.chars().count() >= MIN_NAME)
        .collect();
    names.sort_by_key(|n| std::cmp::Reverse(n.len()));
    for name in names {
        out = mask_word(&out, name);
    }
    out
}

/// Masks whole-word, case-insensitive occurrences of `word`. A "word"
/// boundary is anything that isn't a letter, digit, `-`, `_` or `.` next to
/// it, so "sam" in "Samsung" or "sam.jones" is left alone (a trailing full
/// stop that ends a sentence still counts as a boundary).
fn mask_word(text: &str, word: &str) -> String {
    let is_word = |c: char| c.is_alphanumeric() || c == '-' || c == '_' || c == '.';
    let lower_text = text.to_lowercase();
    let lower_word = word.to_lowercase();
    // Lowercasing can change byte lengths in some scripts; search the exact
    // case then, so byte offsets always line up with `text`.
    let (hay, needle) = if lower_text.len() == text.len() && lower_word.len() == word.len() {
        (lower_text.as_str(), lower_word.as_str())
    } else {
        (text, word)
    };
    let mut out = String::with_capacity(text.len());
    let mut last = 0;
    let mut from = 0;
    while let Some(rel) = hay[from..].find(needle) {
        let start = from + rel;
        let end = start + needle.len();
        let before = text[..start].chars().next_back();
        let after_ok = match text[end..].chars().next() {
            Some('.') => !text[end + 1..].starts_with(|c: char| c.is_alphanumeric()),
            Some(c) => !is_word(c),
            None => true,
        };
        if !before.is_some_and(is_word) && after_ok {
            out.push_str(&text[last..start]);
            out.push_str(USER_MASK);
            last = end;
        }
        from = end;
    }
    out.push_str(&text[last..]);
    out
}

/// Masks the account folder after `\Users\`, `/Users/` and `/home/`
/// (`C:\Users\sam\AppData` -> `C:\Users\[user]\AppData`).
fn mask_home_folders(text: &str) -> String {
    let mut out = text.to_string();
    for key in ["\\Users\\", "/Users/", "/home/"] {
        out = mask_after(&out, key, |c| {
            c == '\\' || c == '/' || c == '"' || c == '\'' || c.is_whitespace()
        });
        out = out.replace(&format!("{key}{MASK}"), &format!("{key}{USER_MASK}"));
    }
    out
}

/// Replaces whatever follows each occurrence of `key` up to `end` with the mask.
fn mask_after(text: &str, key: &str, end: impl Fn(char) -> bool) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(pos) = rest.find(key) {
        let (before, after) = rest.split_at(pos + key.len());
        out.push_str(before);
        let stop = after.find(&end).unwrap_or(after.len());
        if stop > 0 {
            out.push_str(MASK);
        }
        rest = &after[stop..];
    }
    out.push_str(rest);
    out
}

/// Masks the host (and port) of every URL, keeping scheme and path so logs
/// stay useful: `https://jf.example.com:8920/Items` → `https://[server]/Items`.
fn mask_hosts(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    loop {
        let next = ["https://", "http://", "wss://", "ws://"]
            .iter()
            .filter_map(|s| rest.find(s).map(|p| (p, s.len())))
            .min_by_key(|(p, _)| *p);
        let Some((pos, len)) = next else { break };
        let (before, after) = rest.split_at(pos + len);
        out.push_str(before);
        let host_end = after
            .find(|c: char| {
                c == '/' || c == '?' || c == '#' || c.is_whitespace() || c == '"' || c == '\''
            })
            .unwrap_or(after.len());
        out.push_str("[server]");
        rest = &after[host_end..];
    }
    out.push_str(rest);
    out
}

/// Masks runs of 32 or more hex digits.
fn mask_hex_runs(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut run = String::new();
    let flush = |run: &mut String, out: &mut String| {
        if run.len() >= 32 {
            out.push_str(MASK);
        } else {
            out.push_str(run);
        }
        run.clear();
    };
    for c in text.chars() {
        if c.is_ascii_hexdigit() {
            run.push(c);
        } else {
            flush(&mut run, &mut out);
            out.push(c);
        }
    }
    flush(&mut run, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn masks_authorization_header_token() {
        let h = r#"MediaBrowser Client="Lumara", Token="abc123", DeviceId="dev""#;
        let r = redact(h);
        assert!(!r.contains("abc123"));
        assert!(r.contains("Client=\"Lumara\""));
    }

    #[test]
    fn masks_query_keys_and_json_secrets() {
        let r = redact(
            r#"GET /Videos/1/stream?static=true&ApiKey=deadbeef body {"Username":"bob","Pw":"hunter2","AccessToken":"t0k"}"#,
        );
        for secret in ["deadbeef", "hunter2", "t0k"] {
            assert!(!r.contains(secret), "{secret} leaked: {r}");
        }
        assert!(r.contains("static=true"));
    }

    #[test]
    fn masks_hosts_but_keeps_paths() {
        let r = redact("request to https://jf.example.com:8920/Items?userId=1 failed");
        assert_eq!(r, "request to https://[server]/Items?userId=1 failed");
        assert_eq!(redact("http://192.168.1.20:8096"), "http://[server]");
    }

    #[test]
    fn log_redaction_masks_user_names_and_home_folders() {
        let names = vec!["sam".to_string(), "Sam-Kids".to_string(), "al".to_string()];
        let r = redact_log(
            "Authentication request for \"sam\" has succeeded.\n\
             Sessions for user \"sam-kids\": 1\n\
             Samsung TV for sam.\n\
             path C:\\Users\\robin\\AppData and /home/pi/media, al stays",
            &names,
        );
        assert!(r.contains("for \"[user]\" has"), "{r}");
        assert!(r.contains("user \"[user]\": 1"), "{r}");
        assert!(r.contains("Samsung TV for [user]."), "{r}");
        assert!(r.contains("C:\\Users\\[user]\\AppData"), "{r}");
        assert!(r.contains("/home/[user]/media"), "{r}");
        assert!(r.contains("al stays"), "short names are kept: {r}");
        assert!(!r.contains("robin"));
    }

    #[test]
    fn masks_long_hex_tokens() {
        // Built at runtime so the source never contains a key-shaped literal
        // (the secret scanner rightly flags those).
        let hex_run = "0123456789abcdef".repeat(2);
        assert_eq!(
            redact(&format!("token {hex_run} end")),
            "token [redacted] end"
        );
        // Short hex (ids in errors, colours) is left alone.
        assert_eq!(redact("#F2B66D"), "#F2B66D");
    }
}
