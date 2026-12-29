//! The users a server lists on its sign-in screen (`GET /Users/Public`), and
//! their profile pictures. Both are public in Jellyfin: the stock sign-in page
//! shows the same tiles before anyone signs in. Users the admin chose to hide
//! from the login screen are never in this list.

use lumara_core::CoreResult;
use lumara_core::http::Transport;
use lumara_core::model::PublicUser;
use serde::Deserialize;

use super::JellyfinClient;

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct PublicUserDto {
    id: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    has_password: bool,
    #[serde(default)]
    primary_image_tag: Option<String>,
}

impl<T: Transport> JellyfinClient<T> {
    pub(super) async fn public_users_impl(&self) -> CoreResult<Vec<PublicUser>> {
        let list: Vec<PublicUserDto> = self.get("/Users/Public", &[]).await?;
        Ok(list
            .into_iter()
            .filter(|u| !u.name.is_empty())
            .map(|u| PublicUser {
                id: u.id,
                name: u.name,
                has_password: u.has_password,
                image_tag: u.primary_image_tag,
            })
            .collect())
    }

    /// `/Users/{id}/Images/Primary?tag=&maxWidth=`: anonymous in Jellyfin, so
    /// no token goes into the `<img>` address.
    pub(super) fn user_image_url_impl(&self, user: &PublicUser, width: u32) -> Option<String> {
        let tag = user.image_tag.as_deref()?;
        let id: String = user
            .id
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
            .collect();
        self.url(
            &format!("/Users/{id}/Images/Primary"),
            &[("tag", tag.to_string()), ("maxWidth", width.to_string())],
        )
        .ok()
        .map(|u| u.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dto_maps() {
        let d: Vec<PublicUserDto> = serde_json::from_str(
            r#"[{"Id":"u1","Name":"Sam","HasPassword":true,"PrimaryImageTag":"abc"},{"Id":"u2","Name":"Kids"}]"#,
        )
        .unwrap();
        assert!(d[0].has_password && d[0].primary_image_tag.as_deref() == Some("abc"));
        assert!(!d[1].has_password && d[1].primary_image_tag.is_none());
    }
}
