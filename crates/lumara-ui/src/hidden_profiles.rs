//! Profiles left out of "Who's watching?" on this device.
//!
//! A server lists everyone on it, and a living-room TV may only need three of
//! them. Kept on the device: the same person may well want to be on the list
//! somewhere else, and hiding says nothing about their account. It isn't a
//! lock either. Someone hidden can still sign in through "Someone else".

use serde::{Deserialize, Serialize};

/// Where the list lives in the device's key-value store.
const KEY: &str = "lumara.hidden_profiles.v1";

/// Who isn't shown, as [`entry`] writes them.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HiddenProfiles {
    #[serde(default)]
    hidden: Vec<String>,
}

/// One person on one server. Jellyfin writes user ids with and without dashes
/// depending on where they come from.
fn entry(server_id: &str, user_id: &str) -> String {
    format!(
        "{server_id}:{}",
        user_id.replace('-', "").to_ascii_lowercase()
    )
}

impl HiddenProfiles {
    /// What this device remembers.
    pub fn load() -> Self {
        lumara_platform::storage::default_store()
            .get(KEY)
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    /// Saves the list. Returns whether the device kept it.
    pub fn save(&self) -> bool {
        serde_json::to_string(self)
            .is_ok_and(|json| lumara_platform::storage::default_store().set(KEY, &json))
    }

    /// Whether this person is left out.
    pub fn is_hidden(&self, server_id: &str, user_id: &str) -> bool {
        self.hidden.contains(&entry(server_id, user_id))
    }

    /// Hides a person, or shows them again.
    pub fn toggle(&mut self, server_id: &str, user_id: &str) {
        let who = entry(server_id, user_id);
        match self.hidden.iter().position(|h| *h == who) {
            Some(at) => {
                self.hidden.remove(at);
            }
            None => self.hidden.push(who),
        }
    }

    /// Drops everyone of a server that was removed from this device.
    pub fn forget_server(&mut self, server_id: &str) {
        let of_server = format!("{server_id}:");
        self.hidden.retain(|h| !h.starts_with(&of_server));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hides_one_person_on_one_server() {
        let mut h = HiddenProfiles::default();
        h.toggle("s1", "AB-12");
        assert!(h.is_hidden("s1", "ab12"), "the same id written another way");
        assert!(!h.is_hidden("s2", "ab12"));
        h.toggle("s1", "ab12");
        assert_eq!(h, HiddenProfiles::default());
    }

    #[test]
    fn a_removed_server_takes_its_people_along() {
        let mut h = HiddenProfiles::default();
        h.toggle("s1", "a");
        h.toggle("s12", "a");
        h.forget_server("s1");
        assert!(!h.is_hidden("s1", "a"));
        assert!(h.is_hidden("s12", "a"));
    }

    #[test]
    fn survives_being_saved() {
        let mut h = HiddenProfiles::default();
        h.toggle("s1", "a");
        let json = serde_json::to_string(&h).unwrap();
        assert_eq!(serde_json::from_str::<HiddenProfiles>(&json).unwrap(), h);
        assert_eq!(
            serde_json::from_str::<HiddenProfiles>("{}").unwrap(),
            HiddenProfiles::default()
        );
    }
}
