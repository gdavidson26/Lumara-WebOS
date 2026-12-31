//! Accounts and the active server connection.
//!
//! - The **account list** (server address, server and user ids, names, device
//!   id) is not secret and lives in key-value storage.
//! - The **server list** (address, id, name) is kept there too, so signing out
//!   doesn't mean typing the address again; "Choose a server" can remove one.
//! - The **access token** for each account lives only in the encrypted vault
//!   (`lumara_platform::vault`), under `token:<server>:<user>`.
//! - On start, the active account's token is read from the vault and the
//!   connection restored. If the vault isn't persistent on this device (plain
//!   http page), the user signs in again each launch; we say so on the sign-in
//!   screen rather than storing the token weakly.

use std::rc::Rc;

use dioxus::prelude::*;
use lumara_core::manage::UserPolicy;
use lumara_core::model::{Library, ServerInfo, Session};
use lumara_core::server::MediaServer;
use lumara_core::{CoreError, CoreResult, Platform};
use lumara_jellyfin::{ClientIdentity, JellyfinClient};
use lumara_platform::net::HttpTransport;
use lumara_platform::storage::default_store;
use lumara_platform::vault::PlainVault;
use lumara_secure::vault::{SecretStore, token_key};
use serde::{Deserialize, Serialize};
use url::Url;

const ACCOUNTS_KEY: &str = "lumara.accounts.v1";
const ACTIVE_KEY: &str = "lumara.active_account.v1";
const SERVERS_KEY: &str = "lumara.servers.v1";
/// Width asked for profile pictures: 7.5rem on a 1080p TV, with some to spare.
const PICTURE_WIDTH: u32 = 240;
/// Servers kept in the "Choose a server" list; the oldest goes first.
const MAX_SERVERS: usize = 12;

/// A saved sign-in (no secrets).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Account {
    /// Server base URL.
    pub server_url: String,
    /// Server id.
    pub server_id: String,
    /// Server display name.
    pub server_name: String,
    /// User id.
    pub user_id: String,
    /// User name.
    pub user_name: String,
    /// Device id the token belongs to.
    pub device_id: String,
}

impl Account {
    /// Stable key for this sign-in ("<server id>:<user id>"), used for per-account device data.
    pub fn key(&self) -> String {
        format!("{}:{}", self.server_id, self.user_id)
    }
}

/// A server this device has connected to before (no secrets). Kept when the
/// last person signs out, so nobody types an address with a remote twice.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedServer {
    /// Server base URL.
    pub url: String,
    /// Server id.
    pub id: String,
    /// Server display name.
    pub name: String,
}

impl SavedServer {
    /// The address as a person would say it: no `http://`, no final slash.
    pub fn short_address(&self) -> &str {
        let s = self.url.trim_end_matches('/');
        s.strip_prefix("https://")
            .or_else(|| s.strip_prefix("http://"))
            .unwrap_or(s)
    }
}

/// The servers to offer: the remembered ones, then any that only a saved
/// account knows about (accounts from before servers were remembered).
fn known_servers(saved: &[SavedServer], accounts: &[Account]) -> Vec<SavedServer> {
    let mut out = saved.to_vec();
    for a in accounts {
        if !out.iter().any(|s| s.id == a.server_id) {
            out.push(SavedServer {
                url: a.server_url.clone(),
                id: a.server_id.clone(),
                name: a.server_name.clone(),
            });
        }
    }
    out
}

/// Adds `server` at the end of the list, replacing an entry with the same id
/// (its address or name may have changed).
fn remember(list: &mut Vec<SavedServer>, server: SavedServer) {
    match list.iter_mut().find(|s| s.id == server.id) {
        Some(old) => *old = server,
        None => list.push(server),
    }
    let extra = list.len().saturating_sub(MAX_SERVERS);
    list.drain(..extra);
}

/// Someone to choose on the "Who's watching?" screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Profile {
    /// User id.
    pub id: String,
    /// User name.
    pub name: String,
    /// Address of the profile picture, if there is one (no token in it).
    pub picture: Option<String>,
    /// Whether the server says this account has a password.
    pub needs_password: bool,
    /// The saved sign-in on this device, which may open without a password.
    pub saved: Option<Account>,
}

/// Whether two user ids are the same: Jellyfin writes them with and without
/// dashes depending on the endpoint.
pub(crate) fn same_id(a: &str, b: &str) -> bool {
    let plain = |s: &str| s.replace('-', "").to_ascii_lowercase();
    plain(a) == plain(b)
}

/// The people to offer on one server: those saved on this device first, then
/// everyone else the server lists, in its order.
///
/// A saved sign-in only counts at the address it was made with. Any server can
/// claim another one's id, and choosing the person would hand it their token.
fn profiles(
    accounts: &[Account],
    server_id: &str,
    address: &str,
    listed: Vec<Profile>,
) -> Vec<Profile> {
    let mut out: Vec<Profile> = accounts
        .iter()
        .filter(|a| a.server_id == server_id && a.server_url == address)
        .map(|a| {
            let known = listed.iter().find(|p| same_id(&p.id, &a.user_id));
            Profile {
                id: a.user_id.clone(),
                name: a.user_name.clone(),
                picture: known.and_then(|p| p.picture.clone()),
                needs_password: known.is_none_or(|p| p.needs_password),
                saved: Some(a.clone()),
            }
        })
        .collect();
    for p in listed {
        if !out.iter().any(|o| same_id(&o.id, &p.id)) {
            out.push(p);
        }
    }
    out
}

/// A server the user is in the middle of connecting to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingServer {
    /// Normalised address.
    pub url: Url,
    /// What the server told us about itself.
    pub info: ServerInfo,
    /// The people to choose from; empty when the server keeps its list private
    /// and nobody is saved on this device.
    pub profiles: Vec<Profile>,
    /// How the admin wants the sign-in screens to look.
    pub look: SignInLook,
}

/// The admin's branding and any maintenance notice, from the Companion plugin
/// (public, readable before signing in). Without the plugin only `name` is set.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SignInLook {
    /// The admin's name for the server, else the server's own.
    pub name: String,
    /// A short message.
    pub message: Option<String>,
    /// Address of the server's logo.
    pub logo: Option<String>,
    /// Address of the picture behind the screens.
    pub banner: Option<String>,
    /// Planned or running maintenance, as a sentence.
    pub notice: Option<String>,
}

/// Asks the Companion plugin for the look of the sign-in screens.
async fn sign_in_look(client: &JellyfinClient<HttpTransport>, server_name: &str) -> SignInLook {
    use lumara_core::companion::BrandImage;
    let mut look = SignInLook {
        name: server_name.to_string(),
        ..Default::default()
    };
    let Some(info) = client.companion_info().await.ok().flatten() else {
        return look;
    };
    let brand = info.branding;
    look.logo = client.branding_image_url(BrandImage::Logo, brand.logo_version);
    look.banner = client.branding_image_url(BrandImage::Banner, brand.banner_version);
    let minutes = info
        .maintenance
        .starts_utc
        .as_deref()
        .and_then(crate::time::minutes_until);
    look.notice = crate::notice::banner_text(&info.maintenance, minutes);
    if !brand.name.is_empty() {
        look.name = brand.name;
    }
    look.message = Some(brand.message).filter(|m| !m.is_empty());
    look
}

/// Connection status.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    /// Reading the saved session at start-up.
    Restoring,
    /// No active session.
    SignedOut,
    /// Signed in and ready.
    Ready,
}

/// Shared server handle.
pub type Server = Rc<dyn MediaServer>;

/// Connection state shared through context.
#[derive(Clone, Copy)]
pub struct Connection {
    /// Saved accounts.
    pub accounts: Signal<Vec<Account>>,
    /// The active account.
    pub active: Signal<Option<Account>>,
    /// The active server client.
    pub server: Signal<Option<Server>>,
    /// The active user's libraries, loaded once per session and shared by
    /// every screen (Home used to ask the server for them once per row).
    pub libraries: Signal<Option<Vec<Library>>>,
    /// The signed-in user is a server administrator (shows the Server screen).
    pub admin: Signal<bool>,
    /// What the account may manage (collections, deleting...), for the
    /// item actions menu. The server checks again on every call.
    pub policy: Signal<UserPolicy>,
    /// Status.
    pub status: Signal<Status>,
    /// Servers this device knows (see [`Self::known_servers`]).
    saved_servers: Signal<Vec<SavedServer>>,
    /// Server being added (between "connect" and "sign in").
    pub pending: Signal<Option<PendingServer>>,
    /// Who was chosen on the "Who's watching?" screen; `None` for "Someone
    /// else", where the name is typed.
    pub chosen: Signal<Option<Profile>>,
    /// Who used this device last, while it asks who's watching at start-up.
    pub last: Signal<Option<Account>>,
    /// The active server's connection health (fed by every request).
    health: crate::fault::Health,
    vault: Signal<Rc<dyn SecretStore>>,
    /// Opt-in unencrypted token store, present only on plain-http pages where
    /// `vault` is memory-only (see `lumara_platform::vault`). Written only
    /// when the person ticks "Keep me signed in on this device".
    plain: Signal<Option<Rc<PlainVault>>>,
}

impl Connection {
    /// Loads saved accounts and starts restoring the active session. With
    /// `ask`, nobody is signed in until they're chosen on the profile screen;
    /// the last person's sign-in stays saved.
    pub fn init(health: crate::fault::Health, ask: bool) -> Self {
        let store = default_store();
        let accounts: Vec<Account> = store
            .get(ACCOUNTS_KEY)
            .and_then(|j| serde_json::from_str(&j).ok())
            .unwrap_or_default();
        let servers: Vec<SavedServer> = store
            .get(SERVERS_KEY)
            .and_then(|j| serde_json::from_str(&j).ok())
            .unwrap_or_default();
        let active_key = store.get(ACTIVE_KEY);
        let last = active_key.and_then(|k| accounts.iter().find(|a| a.key() == k).cloned());
        let active = last.clone().filter(|_| !ask);
        let vault: Rc<dyn SecretStore> = Rc::from(lumara_platform::vault::default_vault());
        let mut conn = Self {
            accounts: Signal::new(accounts),
            active: Signal::new(active.clone()),
            server: Signal::new(None),
            libraries: Signal::new(None),
            admin: Signal::new(false),
            policy: Signal::new(UserPolicy::default()),
            status: Signal::new(if active.is_some() {
                Status::Restoring
            } else {
                Status::SignedOut
            }),
            saved_servers: Signal::new(servers),
            pending: Signal::new(None),
            chosen: Signal::new(None),
            last: Signal::new(last.filter(|_| ask)),
            health,
            vault: Signal::new(vault),
            plain: Signal::new(lumara_platform::vault::plain_vault().map(Rc::new)),
        };
        if let Some(account) = active {
            spawn(async move {
                if conn.activate(&account).await.is_err() {
                    conn.status.set(Status::SignedOut);
                }
            });
        }
        conn
    }

    /// Switches the active server client and forgets anything cached for the
    /// previous one.
    fn set_server(&mut self, server: Option<(Server, u64)>) {
        self.libraries.set(None);
        self.admin.set(false);
        self.policy.set(UserPolicy::default());
        let (server, ticket) = match server {
            Some((s, ticket)) => (Some(s), ticket),
            None => (None, 0),
        };
        self.health.attach(server.clone(), ticket);
        self.server.set(server);
    }

    /// A client for the account being made active, reporting to the
    /// connection health.
    fn active_client(&self, url: Url, session: Session) -> CoreResult<(Server, u64)> {
        let (observer, ticket) = self.health.observer();
        let client = make_client(url, Some(session))?.with_observer(observer);
        Ok((Rc::new(client), ticket))
    }

    /// Loads the library list if it isn't cached yet. Screens read
    /// [`Connection::libraries`] and re-render when it arrives.
    pub async fn ensure_libraries(&mut self) {
        if self.libraries.peek().is_some() {
            return;
        }
        let Some(server) = self.server() else { return };
        if let Ok(libs) = server.libraries().await {
            self.libraries.set(Some(libs));
        }
    }

    /// Announces this app to the server (so it's listed as a session) and
    /// asks whether the signed-in user is an administrator. Called by the
    /// app whenever the active server changes; a failure just leaves the
    /// Server screen hidden (the server checks again on every admin call).
    pub fn refresh_session_info(mut self, server: Option<Server>) {
        let Some(server) = server else { return };
        spawn(async move {
            let _ = server.report_capabilities().await;
            let policy = server.user_policy().await.unwrap_or_default();
            let admin = policy.is_admin;
            // Still the same server? (An account switch may have happened.)
            let same = self
                .server
                .peek()
                .as_ref()
                .is_some_and(|s| Rc::ptr_eq(s, &server));
            if same {
                self.admin.set(admin);
                self.policy.set(policy);
            }
        });
    }

    /// Whether tokens survive a restart on this device.
    pub fn vault_is_persistent(&self) -> bool {
        self.vault.read().is_persistent()
    }

    /// Whether the sign-in screen may offer "Keep me signed in on this
    /// device" (plain-http pages only; https always remembers, encrypted).
    pub fn can_remember_unencrypted(&self) -> bool {
        self.plain.read().is_some()
    }

    /// How many sign-ins are saved unencrypted on this device.
    pub fn unencrypted_sign_ins(&self) -> usize {
        self.plain.read().as_ref().map_or(0, |p| p.len())
    }

    /// Deletes every unencrypted saved sign-in on this device. The accounts
    /// stay listed; they'll ask for a sign-in next time.
    pub fn forget_unencrypted_sign_ins(&self) -> usize {
        self.plain.read().as_ref().map_or(0, |p| p.clear())
    }

    /// The active server, if signed in.
    pub fn server(&self) -> Option<Server> {
        self.server.read().clone()
    }

    /// The servers to offer on the "Choose a server" screen.
    pub fn known_servers(&self) -> Vec<SavedServer> {
        known_servers(&self.saved_servers.read(), &self.accounts.read())
    }

    /// The server to open without asking which: the one used last, or the
    /// only one this device knows.
    pub fn usual_server(&self) -> Option<SavedServer> {
        let mut servers = self.known_servers();
        let last = self.last.peek().as_ref().map(|a| a.server_id.clone());
        match servers.iter().position(|s| Some(&s.id) == last.as_ref()) {
            Some(i) => Some(servers.swap_remove(i)),
            None if servers.len() == 1 => servers.pop(),
            None => None,
        }
    }

    /// Checks an address, asks who uses that server, and makes it the pending
    /// server. `save` keeps it in the "Choose a server" list (not for the
    /// server that hosts Lumara Web: that one is always the answer).
    pub async fn check_server(&mut self, address: &str, save: bool) -> CoreResult<()> {
        let url = lumara_core::http::normalize_server_address(address)?;
        let client = make_client(url.clone(), None)?;
        let info = client.server_info().await?;
        // Asked together, so the next screen arrives complete. A server that
        // won't say who uses it still lets people sign in by name.
        let (listed, look) =
            futures_util::future::join(client.public_users(), sign_in_look(&client, &info.name))
                .await;
        let listed = listed.unwrap_or_default();
        let listed = listed
            .into_iter()
            .map(|u| Profile {
                picture: client.user_image_url(&u, PICTURE_WIDTH),
                id: u.id,
                name: u.name,
                needs_password: u.has_password,
                saved: None,
            })
            .collect();
        let profiles = profiles(&self.accounts.peek(), &info.id, url.as_str(), listed);
        if save {
            let server = SavedServer {
                url: url.to_string(),
                id: info.id.clone(),
                name: info.name.clone(),
            };
            self.saved_servers
                .with_mut(|list| remember(list, server.clone()));
            self.persist_servers();
        }
        self.chosen.set(None);
        self.pending.set(Some(PendingServer {
            url,
            info,
            profiles,
            look,
        }));
        Ok(())
    }

    /// [`Self::check_server`] for a server this device already uses. The one
    /// that hosts Lumara Web isn't listed: it's always the answer there.
    pub async fn check_known_server(&mut self, address: &str) -> CoreResult<()> {
        let hosted = lumara_platform::hosted::hosted_server().is_some();
        self.check_server(address, !hosted).await
    }

    /// Gets the sign-in screen ready for a saved person whose sign-in this
    /// device no longer has.
    pub async fn ask_for(&mut self, account: &Account) -> CoreResult<()> {
        self.check_known_server(&account.server_url).await?;
        let who = self.pending.peek().as_ref().and_then(|p| {
            let same = |w: &&Profile| w.saved.as_ref().is_some_and(|a| a.key() == account.key());
            p.profiles.iter().find(same).cloned()
        });
        self.chosen.set(who);
        Ok(())
    }

    /// Stops the music before someone else takes over: it plays with the
    /// sign-in of whoever started it, and the server should hear that it ended
    /// from them.
    fn stop_music(&self, next: Option<&Account>) {
        let leaving = self.active.peek().as_ref().map(Account::key);
        if leaving.is_some()
            && leaving != next.map(Account::key)
            && let Some(music) = try_consume_context::<crate::music::MusicPlayer>()
        {
            music.stop();
        }
    }

    /// Removes a server from this device, with every sign-in saved for it and
    /// what Lumara kept here for those people. Nothing changes on the server.
    pub async fn forget_server(&mut self, server_id: &str) {
        let accounts = self.accounts.peek().clone();
        for a in accounts.iter().filter(|a| a.server_id == server_id) {
            self.forget_account(a).await;
        }
        self.saved_servers
            .with_mut(|list| list.retain(|s| s.id != server_id));
        self.persist();
        self.persist_servers();
        let mut hidden = crate::hidden_profiles::HiddenProfiles::load();
        hidden.forget_server(server_id);
        hidden.save();
    }

    /// Deletes one saved sign-in and the data kept on this device for it.
    async fn forget_account(&mut self, a: &Account) {
        let vault = self.vault.peek().clone();
        let key = token_key(&a.server_id, &a.user_id);
        let _ = vault.delete(&key).await;
        let plain = self.plain.peek().clone();
        if let Some(plain) = plain {
            let _ = plain.delete(&key).await;
        }
        // Forgetting the account forgets what it watched here, too.
        crate::taste::forget_account(a).await;
        crate::settings_sync::forget(a);
        self.accounts
            .with_mut(|list| list.retain(|x| x.key() != a.key()));
    }

    /// A client for the pending server, for the sign-in screen.
    pub fn pending_client(&self) -> CoreResult<JellyfinClient<HttpTransport>> {
        let p = self
            .pending
            .read()
            .clone()
            .ok_or(CoreError::InvalidAddress)?;
        make_client(p.url, None)
    }

    /// Saves a new session (token into the vault) and makes it active.
    ///
    /// `remember_unencrypted` is the sign-in screen's opt-in checkbox on
    /// plain-http pages; it's ignored where [`Self::can_remember_unencrypted`]
    /// is false.
    pub async fn complete_sign_in(
        &mut self,
        session: Session,
        remember_unencrypted: bool,
    ) -> CoreResult<()> {
        let p = self
            .pending
            .read()
            .clone()
            .ok_or(CoreError::InvalidAddress)?;
        let account = Account {
            server_url: p.url.to_string(),
            server_id: if session.server_id.is_empty() {
                p.info.id.clone()
            } else {
                session.server_id.clone()
            },
            server_name: p.info.name.clone(),
            user_id: session.user_id.clone(),
            user_name: session.user_name.clone(),
            device_id: session.device_id.clone(),
        };
        let vault = self.vault.read().clone();
        let key = token_key(&account.server_id, &account.user_id);
        // A non-persistent vault still keeps it for this session.
        let _ = vault.put(&key, &session.token).await;
        let plain = self.plain.read().clone();
        if let Some(plain) = plain {
            if remember_unencrypted {
                let _ = plain.put(&key, &session.token).await;
            } else {
                // Signing in again without the box ticked drops an older copy.
                let _ = plain.delete(&key).await;
            }
        }
        let mut list = self.accounts.read().clone();
        list.retain(|a| a.key() != account.key());
        list.push(account.clone());
        self.accounts.set(list);
        self.pending.set(None);
        let client = self.active_client(p.url, session)?;
        self.stop_music(Some(&account));
        self.set_server(Some(client));
        self.active.set(Some(account));
        self.status.set(Status::Ready);
        self.persist();
        Ok(())
    }

    /// Gives back a sign-in the server just made that isn't wanted: someone
    /// other than the person who was chosen approved the Quick Connect code.
    ///
    /// Signing the same person in again on the same device ends their earlier
    /// sign-in there (Jellyfin's rule), so if they're saved here the new token
    /// takes the old one's place. Otherwise the server forgets it.
    pub async fn decline_sign_in(mut self, session: Session) {
        let same = |a: &Account| {
            a.server_id == session.server_id
                && a.user_id == session.user_id
                && a.device_id == session.device_id
        };
        let url = self.pending.peek().as_ref().map(|p| p.url.clone());
        if self.accounts.peek().iter().any(same) {
            let key = token_key(&session.server_id, &session.user_id);
            let vault = self.vault.peek().clone();
            let _ = vault.put(&key, &session.token).await;
            let plain = self.plain.peek().clone();
            if let Some(plain) = plain
                && matches!(plain.get(&key).await, Ok(Some(_)))
            {
                let _ = plain.put(&key, &session.token).await;
            }
            // They may still be the one signed in behind this screen.
            if self.active.peek().as_ref().is_some_and(same)
                && let Some(url) = url
                && let Ok(client) = self.active_client(url, session)
            {
                self.set_server(Some(client));
            }
            return;
        }
        if let Some(url) = url
            && let Ok(client) = make_client(url, Some(session))
        {
            let _ = client.sign_out().await;
        }
    }

    /// Switches to a saved account.
    pub async fn activate(&mut self, account: &Account) -> CoreResult<()> {
        let vault = self.vault.read().clone();
        let key = token_key(&account.server_id, &account.user_id);
        let mut token = vault.get(&key).await.ok().flatten();
        if token.is_none() {
            // Plain-http page and the person chose to stay signed in.
            let plain = self.plain.read().clone();
            if let Some(plain) = plain {
                token = plain.get(&key).await.ok().flatten();
                if let Some(t) = &token {
                    // Keep it in the session vault too, like a fresh sign-in.
                    let _ = vault.put(&key, t).await;
                }
            }
        }
        let token = token.ok_or(CoreError::Unauthorized)?;
        let url = Url::parse(&account.server_url).map_err(|_| CoreError::InvalidAddress)?;
        let session = Session {
            server_id: account.server_id.clone(),
            user_id: account.user_id.clone(),
            user_name: account.user_name.clone(),
            device_id: account.device_id.clone(),
            token,
        };
        let client = self.active_client(url, session)?;
        self.stop_music(Some(account));
        self.set_server(Some(client));
        self.active.set(Some(account.clone()));
        self.status.set(Status::Ready);
        self.persist();
        Ok(())
    }

    /// Signs out of the active account and forgets it on this device.
    pub async fn sign_out(&mut self) {
        self.stop_music(None);
        let server = self.server();
        if let Some(s) = server {
            let _ = s.sign_out().await;
        }
        let active = self.active.peek().clone();
        if let Some(a) = active {
            self.forget_account(&a).await;
        }
        self.set_server(None);
        self.active.set(None);
        self.status.set(Status::SignedOut);
        self.persist();
    }

    fn persist_servers(&self) {
        if let Ok(json) = serde_json::to_string(&*self.saved_servers.peek()) {
            let _ = default_store().set(SERVERS_KEY, &json);
        }
    }

    fn persist(&self) {
        let store = default_store();
        if let Ok(json) = serde_json::to_string(&*self.accounts.read()) {
            let _ = store.set(ACCOUNTS_KEY, &json);
        }
        match self.active.read().as_ref() {
            Some(a) => {
                let _ = store.set(ACTIVE_KEY, &a.key());
            }
            None => store.remove(ACTIVE_KEY),
        }
    }
}

/// How Lumara appears in the server's dashboard ("Devices" and "Activity").
fn identity() -> ClientIdentity {
    let device = lumara_platform::detect();
    let device_name = match device.platform {
        Platform::WebOs => "LG TV",
        Platform::Tizen => "Samsung TV",
        Platform::AndroidTv => "Android TV",
        Platform::AndroidMobile => "Android",
        Platform::FireTvAndroid | Platform::FireTvVega => "Fire TV",
        Platform::Desktop => "Web browser",
    };
    ClientIdentity {
        client: "Lumara".into(),
        // The released Lumara Web version (the crate version is always 0.0.0).
        version: crate::screens::about::app_version().into(),
        device_name: device_name.into(),
        device_id: lumara_platform::device::device_id(default_store().as_ref()),
    }
}

fn make_client(url: Url, session: Option<Session>) -> CoreResult<JellyfinClient<HttpTransport>> {
    let client = JellyfinClient::new(url, HttpTransport::new()?, identity())?;
    Ok(match session {
        Some(s) => client.with_session(s),
        None => client,
    })
}

/// Returns the connection from context.
pub fn use_connection() -> Connection {
    use_context::<Connection>()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The address `account("nas", ..)` signed in at.
    const NAS: &str = "http://nas:8096/";

    fn account(server: &str, user: &str) -> Account {
        Account {
            server_url: format!("http://{server}:8096/"),
            server_id: server.into(),
            server_name: format!("{server} name"),
            user_id: user.into(),
            user_name: format!("{user} name"),
            device_id: "d".into(),
        }
    }

    fn server(id: &str) -> SavedServer {
        SavedServer {
            url: format!("http://{id}:8096/"),
            id: id.into(),
            name: id.into(),
        }
    }

    fn listed(id: &str, needs_password: bool) -> Profile {
        Profile {
            id: id.into(),
            name: id.into(),
            picture: Some(format!("{id}.jpg")),
            needs_password,
            saved: None,
        }
    }

    #[test]
    fn servers_come_from_the_list_and_from_older_accounts() {
        let known = known_servers(
            &[server("nas")],
            &[
                account("nas", "a"),
                account("cabin", "b"),
                account("cabin", "c"),
            ],
        );
        let ids: Vec<_> = known.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, ["nas", "cabin"]);
    }

    #[test]
    fn remembering_updates_in_place_and_stays_bounded() {
        let mut list = vec![server("a"), server("b")];
        let mut moved = server("a");
        moved.url = "https://a.example.com/".into();
        remember(&mut list, moved.clone());
        assert_eq!(list, [moved, server("b")]);
        for i in 0..20 {
            remember(&mut list, server(&format!("s{i}")));
        }
        assert_eq!(list.len(), MAX_SERVERS);
        assert_eq!(list.last(), Some(&server("s19")));
    }

    #[test]
    fn short_addresses() {
        assert_eq!(server("nas").short_address(), "nas:8096");
        let mut s = server("x");
        s.url = "https://media.example.com/jellyfin".into();
        assert_eq!(s.short_address(), "media.example.com/jellyfin");
    }

    #[test]
    fn saved_people_come_first_and_only_once() {
        let accounts = [account("nas", "AB-12"), account("cabin", "z")];
        let people = profiles(
            &accounts,
            "nas",
            NAS,
            vec![listed("kid", false), listed("ab12", true)],
        );
        assert_eq!(people.len(), 2);
        assert_eq!(people[0].saved.as_ref(), Some(&accounts[0]));
        assert_eq!(people[0].picture.as_deref(), Some("ab12.jpg"));
        assert_eq!(people[1].id, "kid");
        assert!(!people[1].needs_password && people[1].saved.is_none());
    }

    #[test]
    fn a_saved_person_the_server_hides_still_shows() {
        let people = profiles(&[account("nas", "me")], "nas", NAS, Vec::new());
        assert_eq!(people.len(), 1);
        assert!(people[0].needs_password && people[0].picture.is_none());
        assert!(profiles(&[], "nas", NAS, Vec::new()).is_empty());
    }

    #[test]
    fn another_address_with_the_same_id_gets_no_saved_sign_in() {
        let accounts = [account("nas", "me")];
        let elsewhere = "http://10.0.0.66:8096/";
        assert!(profiles(&accounts, "nas", elsewhere, Vec::new()).is_empty());
        let people = profiles(&accounts, "nas", elsewhere, vec![listed("me", true)]);
        assert!(people[0].saved.is_none() && people[0].needs_password);
    }
}
