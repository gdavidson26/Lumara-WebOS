//! User, device and API key management for [`JellyfinClient`] (the
//! [`AccountAdmin`] trait, see `lumara_core::admin::accounts`).
//!
//! Routes and fields checked against Jellyfin 12.2 (its OpenAPI document at
//! `/api-docs/openapi.json` and live calls on the local test server); the same
//! routes exist on 10.11. Every call needs an admin session.
//!
//! - Policies are read from `/Users/{id}` and saved whole with
//!   `POST /Users/{id}/Policy`; `AccountPolicy` carries unknown fields along.
//! - Renaming posts the whole user (`POST /Users?userId=`), read fresh first,
//!   so nothing else in it changes.
//! - An admin can set someone's password without their current one
//!   (`POST /Users/Password?userId=` with `NewPw`); `ResetPassword` removes it.
//! - `POST /Auth/Keys?app=` answers 204 without the key, so the new key is
//!   found by listing again and taking the one that wasn't there before.
//! - `/Devices` items have no access token on 12.2, and this file never reads
//!   one if a server sends it.

use lumara_core::admin::accounts::{
    AccountAdmin, AccountPolicy, ApiKey, Device, LibraryRef, RatingLevel, UserSummary,
    rating_levels,
};
use lumara_core::http::{BoxFuture, Method, Transport};
use lumara_core::{CoreError, CoreResult};
use serde::Deserialize;
use serde_json::Value;

use super::JellyfinClient;
use super::manage::id;

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct UserDto {
    #[serde(default)]
    id: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    has_password: bool,
    #[serde(default)]
    primary_image_tag: Option<String>,
    #[serde(default)]
    last_activity_date: Option<String>,
    #[serde(default)]
    policy: Option<PolicyFlags>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "PascalCase")]
struct PolicyFlags {
    #[serde(default)]
    is_administrator: bool,
    #[serde(default)]
    is_disabled: bool,
    #[serde(default)]
    is_hidden: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct ItemsOf<T> {
    #[serde(default = "Vec::new")]
    items: Vec<T>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct DeviceDto {
    #[serde(default)]
    id: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    custom_name: Option<String>,
    #[serde(default)]
    app_name: String,
    #[serde(default)]
    app_version: String,
    #[serde(default)]
    last_user_name: String,
    #[serde(default)]
    last_user_id: String,
    #[serde(default)]
    date_last_activity: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct KeyDto {
    #[serde(default)]
    access_token: String,
    #[serde(default)]
    app_name: String,
    #[serde(default)]
    date_created: Option<String>,
    #[serde(default)]
    date_last_activity: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct FolderDto {
    #[serde(default)]
    id: String,
    #[serde(default)]
    name: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct RatingDto {
    #[serde(default)]
    name: String,
    /// Older field; 12.2 still fills it.
    #[serde(default)]
    value: Option<i32>,
    #[serde(default)]
    rating_score: Option<ScoreDto>,
}

/// 12.2 writes this one in camelCase, unlike the rest of the response.
#[derive(Deserialize)]
struct ScoreDto {
    #[serde(default)]
    score: Option<i32>,
}

/// Jellyfin writes "never" as the year 1 (`0001-01-01T00:00:00`), which would
/// show as 31 Dec or 1 Jan of year 1. Anything before 2000 is treated as never.
fn real_date(d: Option<String>) -> Option<String> {
    d.filter(|s| {
        s.get(..4)
            .and_then(|y| y.parse::<u32>().ok())
            .is_some_and(|y| y >= 2000)
    })
}

fn summary(d: UserDto) -> UserSummary {
    let p = d.policy.unwrap_or_default();
    UserSummary {
        id: d.id,
        name: d.name,
        is_admin: p.is_administrator,
        is_disabled: p.is_disabled,
        is_hidden: p.is_hidden,
        has_password: d.has_password,
        last_active: real_date(d.last_activity_date),
        image_tag: d.primary_image_tag,
    }
}

fn device(d: DeviceDto) -> Device {
    let name = d
        .custom_name
        .filter(|n| !n.trim().is_empty())
        .unwrap_or(d.name);
    Device {
        id: d.id,
        name,
        app: d.app_name,
        app_version: d.app_version,
        last_user: d.last_user_name,
        last_user_id: d.last_user_id,
        last_active: real_date(d.date_last_activity),
    }
}

fn key(d: KeyDto) -> ApiKey {
    ApiKey::new(
        d.app_name,
        real_date(d.date_created),
        real_date(d.date_last_activity),
        d.access_token,
    )
}

pub(super) fn encode(v: &impl serde::Serialize) -> CoreResult<String> {
    serde_json::to_string(v).map_err(|e| CoreError::Decode(e.to_string()))
}

impl<T: Transport> JellyfinClient<T> {
    async fn users_impl(&self) -> CoreResult<Vec<UserSummary>> {
        let list: Vec<UserDto> = self.get("/Users", &[]).await?;
        let mut out: Vec<UserSummary> = list.into_iter().map(summary).collect();
        out.sort_by_key(|u| u.name.to_lowercase());
        Ok(out)
    }

    async fn account_policy_impl(&self, user_id: &str) -> CoreResult<AccountPolicy> {
        let user: Value = self.get(&format!("/Users/{}", id(user_id)), &[]).await?;
        let policy = user
            .get("Policy")
            .cloned()
            .ok_or_else(|| CoreError::Decode("user without a policy".into()))?;
        serde_json::from_value(policy).map_err(|e| CoreError::Decode(e.to_string()))
    }

    async fn save_account_policy_impl(&self, user_id: &str, p: &AccountPolicy) -> CoreResult<()> {
        let body = encode(p)?;
        self.send_ok(
            Method::Post,
            &format!("/Users/{}/Policy", id(user_id)),
            &[],
            Some(body),
        )
        .await
        .map(|_| ())
    }

    async fn create_user_impl(&self, name: &str, password: &str) -> CoreResult<UserSummary> {
        let body = encode(&serde_json::json!({ "Name": name, "Password": password }))?;
        let text = self
            .send_ok(Method::Post, "/Users/New", &[], Some(body))
            .await?;
        serde_json::from_str::<UserDto>(&text)
            .map(summary)
            .map_err(|e| CoreError::Decode(e.to_string()))
    }

    async fn delete_user_impl(&self, user_id: &str) -> CoreResult<()> {
        self.send_ok(
            Method::Delete,
            &format!("/Users/{}", id(user_id)),
            &[],
            None,
        )
        .await
        .map(|_| ())
    }

    async fn rename_user_impl(&self, user_id: &str, name: &str) -> CoreResult<()> {
        let mut user: Value = self.get(&format!("/Users/{}", id(user_id)), &[]).await?;
        let obj = user
            .as_object_mut()
            .ok_or_else(|| CoreError::Decode("user isn't an object".into()))?;
        obj.insert("Name".into(), Value::String(name.to_string()));
        self.send_ok(
            Method::Post,
            "/Users",
            &[("userId", id(user_id))],
            Some(user.to_string()),
        )
        .await
        .map(|_| ())
    }

    async fn set_user_password_impl(&self, user_id: &str, pw: Option<&str>) -> CoreResult<()> {
        let body = match pw {
            Some(p) => serde_json::json!({ "NewPw": p, "ResetPassword": false }),
            None => serde_json::json!({ "ResetPassword": true }),
        };
        self.send_ok(
            Method::Post,
            "/Users/Password",
            &[("userId", id(user_id))],
            Some(body.to_string()),
        )
        .await
        .map(|_| ())
    }

    async fn libraries_impl(&self) -> CoreResult<Vec<LibraryRef>> {
        let list: ItemsOf<FolderDto> = self
            .get("/Library/MediaFolders", &[("isHidden", "false".into())])
            .await?;
        Ok(list
            .items
            .into_iter()
            .filter(|f| !f.id.is_empty())
            .map(|f| LibraryRef {
                id: f.id,
                name: f.name,
            })
            .collect())
    }

    async fn rating_levels_impl(&self) -> CoreResult<Vec<RatingLevel>> {
        let list: Vec<RatingDto> = self.get("/Localization/ParentalRatings", &[]).await?;
        // "Unrated" has no score; it's handled by "Block unrated items".
        let named: Vec<(String, i32)> = list
            .into_iter()
            .filter_map(|r| {
                let score = r.rating_score.and_then(|s| s.score).or(r.value)?;
                Some((r.name, score))
            })
            .collect();
        Ok(rating_levels(&named))
    }

    async fn devices_impl(&self) -> CoreResult<Vec<Device>> {
        let list: ItemsOf<DeviceDto> = self.get("/Devices", &[]).await?;
        let mut out: Vec<Device> = list.items.into_iter().map(device).collect();
        // ISO dates sort as text; most recent first, never-used last.
        out.sort_by(|a, b| b.last_active.cmp(&a.last_active));
        Ok(out)
    }

    async fn rename_device_impl(&self, device_id: &str, name: &str) -> CoreResult<()> {
        let body = encode(&serde_json::json!({ "DeviceId": device_id, "CustomName": name }))?;
        // The id goes in the query and is encoded by `url`; device ids can
        // contain characters `id()` would drop.
        self.send_ok(
            Method::Post,
            "/Devices/Options",
            &[("id", device_id.to_string())],
            Some(body),
        )
        .await
        .map(|_| ())
    }

    async fn delete_device_impl(&self, device_id: &str) -> CoreResult<()> {
        self.send_ok(
            Method::Delete,
            "/Devices",
            &[("id", device_id.to_string())],
            None,
        )
        .await
        .map(|_| ())
    }

    async fn api_keys_impl(&self) -> CoreResult<Vec<ApiKey>> {
        let list: ItemsOf<KeyDto> = self.get("/Auth/Keys", &[]).await?;
        let mut out: Vec<ApiKey> = list
            .items
            .into_iter()
            .filter(|k| !k.access_token.is_empty())
            .map(key)
            .collect();
        out.sort_by(|a, b| b.created.cmp(&a.created));
        Ok(out)
    }

    async fn create_api_key_impl(&self, app: &str) -> CoreResult<ApiKey> {
        let before = self.api_keys_impl().await?;
        self.send_ok(
            Method::Post,
            "/Auth/Keys",
            &[("app", app.to_string())],
            Some(String::new()),
        )
        .await?;
        self.api_keys_impl()
            .await?
            .into_iter()
            .find(|k| k.app == app && !before.iter().any(|b| b.secret() == k.secret()))
            .ok_or_else(|| CoreError::Decode("the new key wasn't listed".into()))
    }

    async fn revoke_api_key_impl(&self, k: &ApiKey) -> CoreResult<()> {
        // Keys are hex; `id()` keeps the path to exactly that.
        self.send_ok(
            Method::Delete,
            &format!("/Auth/Keys/{}", id(k.secret())),
            &[],
            None,
        )
        .await
        .map(|_| ())
    }
}

impl<T: Transport> AccountAdmin for JellyfinClient<T> {
    fn users(&self) -> BoxFuture<'_, CoreResult<Vec<UserSummary>>> {
        Box::pin(self.users_impl())
    }
    fn user_policy(&self, user_id: &str) -> BoxFuture<'_, CoreResult<AccountPolicy>> {
        let user_id = user_id.to_string();
        Box::pin(async move { self.account_policy_impl(&user_id).await })
    }
    fn save_user_policy<'a>(
        &'a self,
        user_id: &'a str,
        policy: &'a AccountPolicy,
    ) -> BoxFuture<'a, CoreResult<()>> {
        Box::pin(self.save_account_policy_impl(user_id, policy))
    }
    fn create_user<'a>(
        &'a self,
        name: &'a str,
        password: &'a str,
    ) -> BoxFuture<'a, CoreResult<UserSummary>> {
        Box::pin(self.create_user_impl(name, password))
    }
    fn delete_user<'a>(&'a self, user_id: &'a str) -> BoxFuture<'a, CoreResult<()>> {
        Box::pin(self.delete_user_impl(user_id))
    }
    fn rename_user<'a>(&'a self, user_id: &'a str, name: &'a str) -> BoxFuture<'a, CoreResult<()>> {
        Box::pin(self.rename_user_impl(user_id, name))
    }
    fn set_user_password<'a>(
        &'a self,
        user_id: &'a str,
        password: Option<&'a str>,
    ) -> BoxFuture<'a, CoreResult<()>> {
        Box::pin(self.set_user_password_impl(user_id, password))
    }
    fn libraries(&self) -> BoxFuture<'_, CoreResult<Vec<LibraryRef>>> {
        Box::pin(self.libraries_impl())
    }
    fn rating_levels(&self) -> BoxFuture<'_, CoreResult<Vec<RatingLevel>>> {
        Box::pin(self.rating_levels_impl())
    }
    fn devices(&self) -> BoxFuture<'_, CoreResult<Vec<Device>>> {
        Box::pin(self.devices_impl())
    }
    fn rename_device<'a>(&'a self, id: &'a str, name: &'a str) -> BoxFuture<'a, CoreResult<()>> {
        Box::pin(self.rename_device_impl(id, name))
    }
    fn delete_device<'a>(&'a self, id: &'a str) -> BoxFuture<'a, CoreResult<()>> {
        Box::pin(self.delete_device_impl(id))
    }
    fn api_keys(&self) -> BoxFuture<'_, CoreResult<Vec<ApiKey>>> {
        Box::pin(self.api_keys_impl())
    }
    fn create_api_key<'a>(&'a self, app: &'a str) -> BoxFuture<'a, CoreResult<ApiKey>> {
        Box::pin(self.create_api_key_impl(app))
    }
    fn revoke_api_key<'a>(&'a self, key: &'a ApiKey) -> BoxFuture<'a, CoreResult<()>> {
        Box::pin(self.revoke_api_key_impl(key))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_users_devices_and_ratings() {
        let u: UserDto = serde_json::from_str(
            r#"{"Id":"u1","Name":"Sam","HasPassword":true,"LastActivityDate":"2026-11-12T10:00:00Z",
                "Policy":{"IsAdministrator":true,"IsDisabled":false,"IsHidden":true}}"#,
        )
        .unwrap();
        let s = summary(u);
        assert!(s.is_admin && s.is_hidden && !s.is_disabled);

        // A token in a device row (older servers) is never read.
        let d: DeviceDto = serde_json::from_str(
            r#"{"Id":"d1","Name":"Chrome","CustomName":" ","AppName":"Lumara","AccessToken":"secret"}"#,
        )
        .unwrap();
        let d = device(d);
        assert_eq!(d.name, "Chrome");
        assert!(!format!("{d:?}").contains("secret"));

        let r: Vec<RatingDto> = serde_json::from_str(
            r#"[{"Name":"Unrated"},{"Name":"PG-13","Value":13,"RatingScore":{"score":13,"subScore":0}},{"Name":"Old","Value":7}]"#,
        )
        .unwrap();
        let named: Vec<(String, i32)> = r
            .into_iter()
            .filter_map(|r| Some((r.name, r.rating_score.and_then(|s| s.score).or(r.value)?)))
            .collect();
        assert_eq!(named, vec![("PG-13".into(), 13), ("Old".into(), 7)]);

        assert_eq!(real_date(Some("0001-01-01T00:00:00.0000000Z".into())), None);
        assert_eq!(
            real_date(Some("2026-11-17T20:52:00Z".into())).as_deref(),
            Some("2026-11-17T20:52:00Z")
        );
        assert_eq!(real_date(None), None);
    }
}
