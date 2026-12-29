//! Lumara Companion plugin endpoints (`/Lumara/...`) for [`JellyfinClient`]:
//! plugin discovery, per-user lists and reviews. Shapes live in
//! `lumara_core::companion`; the plugin source is `plugins/jellyfin/`.
//!
//! Every call carries the user's normal Jellyfin session header. The plugin
//! identifies the user from it, so a client can only ever touch its own lists.

use lumara_core::companion::{CompanionInfo, Ratings, Review, UserList};
use lumara_core::http::{HttpRequest, HttpResponse, Method, Transport};
use lumara_core::{CoreError, CoreResult};

use super::JellyfinClient;

impl<T: Transport> JellyfinClient<T> {
    async fn companion_send(
        &self,
        method: Method,
        path: &str,
        body: Option<String>,
    ) -> CoreResult<HttpResponse> {
        self.companion_send_url(method, self.url(path, &[])?, body)
            .await
    }

    async fn companion_send_url(
        &self,
        method: Method,
        url: url::Url,
        body: Option<String>,
    ) -> CoreResult<HttpResponse> {
        let mut req = match body {
            Some(b) => HttpRequest::post_json(url, b),
            None => HttpRequest::get(url),
        }
        .header("Authorization", &self.auth_header(None));
        req.method = method;
        let resp = self.http.send(req).await?;
        match resp.status {
            200..=299 => Ok(resp),
            s @ (401 | 403) => Err(self.refused(s)),
            // No such route: the plugin isn't installed (or is too old).
            404 => Err(CoreError::NoCompanion),
            s => Err(CoreError::Http { status: s }),
        }
    }

    pub(super) async fn companion_info_impl(&self) -> CoreResult<Option<CompanionInfo>> {
        match self.companion_send(Method::Get, "/Lumara/Info", None).await {
            // A server without the plugin can also answer 200 with its web
            // page for unknown paths behind some proxies; anything that isn't
            // the plugin's JSON counts as "not installed".
            Ok(resp) => Ok(serde_json::from_str(&resp.body).ok()),
            Err(CoreError::NoCompanion) => Ok(None),
            Err(e) => Err(e),
        }
    }

    pub(super) async fn user_list_impl(&self, list: UserList) -> CoreResult<String> {
        let path = format!("/Lumara/UserData/{}", list.path_name());
        Ok(self.companion_send(Method::Get, &path, None).await?.body)
    }

    pub(super) async fn save_user_list_impl(&self, list: UserList, json: String) -> CoreResult<()> {
        let path = format!("/Lumara/UserData/{}", list.path_name());
        self.companion_send(Method::Put, &path, Some(json)).await?;
        Ok(())
    }

    pub(super) async fn reviews_impl(&self, item_id: &str) -> CoreResult<Vec<Review>> {
        let resp = self
            .companion_send(Method::Get, &format!("/Lumara/Reviews/{item_id}"), None)
            .await?;
        serde_json::from_str(&resp.body).map_err(|e| CoreError::Decode(e.to_string()))
    }

    pub(super) async fn save_review_impl(
        &self,
        item_id: &str,
        rating: u8,
        text: &str,
    ) -> CoreResult<Review> {
        let body = serde_json::json!({ "Rating": rating, "Text": text }).to_string();
        let resp = self
            .companion_send(
                Method::Put,
                &format!("/Lumara/Reviews/{item_id}"),
                Some(body),
            )
            .await?;
        serde_json::from_str(&resp.body).map_err(|e| CoreError::Decode(e.to_string()))
    }

    pub(super) async fn ratings_impl(&self, item_id: &str) -> CoreResult<Ratings> {
        let resp = self
            .companion_send(Method::Get, &format!("/Lumara/Ratings/{item_id}"), None)
            .await?;
        serde_json::from_str(&resp.body).map_err(|e| CoreError::Decode(e.to_string()))
    }

    /// A branding image's public address. No token on purpose: the plugin
    /// serves it anonymously (the sign-in screen shows it), and an `<img>`
    /// URL with a token would put the token in places it doesn't belong.
    pub(super) fn branding_image_url_impl(
        &self,
        image: lumara_core::companion::BrandImage,
        version: u32,
    ) -> Option<String> {
        if version == 0 {
            return None;
        }
        let path = format!("/Lumara/Branding/{}", image.path_name());
        let mut u = self.url(&path, &[]).ok()?;
        u.query_pairs_mut().append_pair("v", &version.to_string());
        Some(u.to_string())
    }

    /// `path` is under `/Lumara/` and may carry a query string. The session
    /// goes in the Authorization header; the URL never holds the token.
    pub(super) async fn companion_call_impl(
        &self,
        method: Method,
        path: &str,
        body: Option<String>,
    ) -> CoreResult<String> {
        let url = super::playback::absolute(&self.base, &format!("/Lumara/{path}"), "")?;
        Ok(self.companion_send_url(method, url, body).await?.body)
    }

    /// A plugin image address (`Lumara/Img/...`, signed by the plugin) made
    /// absolute. No token: the plugin serves these anonymously.
    pub(super) fn companion_asset_url_impl(&self, relative: &str) -> Option<String> {
        if !relative.starts_with("Lumara/Img/") {
            return None;
        }
        super::playback::absolute(&self.base, &format!("/{relative}"), "")
            .ok()
            .map(|u| u.to_string())
    }

    pub(super) async fn delete_review_impl(&self, item_id: &str) -> CoreResult<()> {
        self.companion_send(Method::Delete, &format!("/Lumara/Reviews/{item_id}"), None)
            .await?;
        Ok(())
    }
}
