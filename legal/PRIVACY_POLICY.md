# Lumara Privacy Policy

**Effective date:** December 29, 2026

Lumara is a free, open-source project made and maintained by one independent developer (the
"Lumara project", "we"). There's no company behind it, no Lumara account and no Lumara server.

---

## The short version

- Lumara doesn't collect your data. The app contains no analytics, telemetry, advertising or
  crash reporting, and it never contacts us. We don't run a server for it to contact.
- The app talks to the Jellyfin or Emby servers you add. What those servers do with your
  information is up to whoever runs them.
- "Recommended for you" rows are worked out on your device from what you watch. That data
  never leaves the device, and you can view, pause or erase it in *Settings → Privacy*.
- Sign-in tokens are stored encrypted on your device. Your password is never saved.
- Keys for Seerr, the *arr tools, TMDB, MDBList, OMDb and the rest are kept only in the Lumara
  Companion plugin on your own server, never on your phone, TV or browser.
- Lumara is free. There's nothing to buy, so there are no payment details or order records.
- The only time we ever see anything about you is when you choose to contact us on GitHub.

---

## 1. What this policy covers

This policy covers the official builds of:

- the **Lumara apps**: Lumara Web (served by your Jellyfin server and running in your
  browser), and, as they're released, the apps for LG webOS, Samsung Tizen, Android (phones,
  tablets, Android TV, Google TV and Fire TV) and Fire TV Vega OS;
- the **Lumara Companion plugins** for Jellyfin and Emby;
- Lumara's **GitHub repositories**, their issues and discussions.

Lumara is open source: the apps are under the Mozilla Public License 2.0 and the Jellyfin
Companion plugin is under the GNU GPL v3. If someone publishes a modified version, its privacy
practices are their responsibility, not ours.

It doesn't cover your media server, Seerr, the *arr tools, TMDB, MDBList, OMDb, app stores,
your browser or your device's operating system. Each of those has its own operator and its own
policy.

## 2. What Lumara doesn't do

The app does **not**:

- require or offer a Lumara account;
- contact any server run by us (there isn't one);
- include analytics, telemetry, usage statistics or "anonymous" metrics;
- include crash reporting or automatic error uploads;
- include advertising, ad identifiers, tracking or third-party code that collects data;
- fetch remote configuration, feature flags or experiments;
- fingerprint your device, read your contacts, track your location, or look at other apps;
- sell, rent, share or trade personal information.

**Update checks.** Lumara Web is updated through your server's plugin catalogue. When you
press *Check for updates* in *Settings → About*, the app asks your own server, and your
server checks its plugin catalogue. Apps installed from a GitHub release page (not from a
store) can check that page for a newer version, but only when you press *Check for updates*
or turn on *Check automatically*, which is off by default. That one request goes to GitHub's
public releases API and carries no information about you beyond what any web request does
(such as your IP address). Store apps never check; the store updates them.

If a future version ever needs to contact a service that isn't listed here, that feature
will be off by default, will say what it sends before you turn it on, and will be added to
this policy first.

## 3. Your media servers

Lumara is a client. To show your libraries and play your media it talks to the Jellyfin or
Emby servers you add. Those servers are run by you or by someone you trust (the **server
operator**). We have no access to them.

When you use Lumara with a server, the app sends it what it needs to work:

- **Sign-in details.** Your user name and password when you sign in (or a Quick Connect
  code). The password is sent once to get an access token and isn't stored.
- **Device and app details.** A device name, a random device ID that Lumara creates when it's
  installed, the app name and version. Jellyfin and Emby use these to list signed-in devices.
  The ID isn't your device's serial number, advertising ID or hardware ID.
- **Playback information.** What you play, when you start, pause and stop, how far you get,
  which audio and subtitle tracks you choose, and what your device can play.
- **What you browse and search for.**
- **Your IP address**, as with any network connection.

What the server operator does with this is up to them and to Jellyfin or Emby. Both keep
activity logs, playback history and device lists the operator can see. If you use someone
else's server, ask its operator.

**Lumara Web** loads everything (code, fonts, icons, images) from your own Jellyfin server,
through the Companion plugin. It loads nothing from us or any other website.

**Finding servers.** On Android, Lumara can look for Jellyfin servers on your home network
with a discovery message that never leaves that network. TVs and browsers can't do this, so
there you type the address or scan a code.

**Encrypted connections.** Lumara requires HTTPS for servers on the internet. Plain HTTP is
allowed only for addresses on your local network, with a warning.

## 4. Seerr and the Companion plugin

**Seerr.** If your server operator runs Seerr, you browse and make requests with your own
Seerr account. Seerr is run by your server operator, not by us.

**The Companion plugin** is an optional add-on your server operator can install. On Jellyfin
it also serves Lumara Web. It connects the tools and services the operator chooses (such as
Seerr, Radarr, Sonarr, Lidarr, Bazarr, Prowlarr, Shoko, Jellystat, TMDB, MDBList and OMDb).
Their keys and passwords:

- are entered by the server operator in the Jellyfin or Emby dashboard;
- are stored only on that server, encrypted;
- are never sent to any Lumara app and never returned by the plugin;
- are never written to logs.

The plugin contacts only the services the operator set up. It never contacts us.

**TMDB, MDBList and OMDb.** Extra ratings, awards, lists and where-to-watch information are
fetched **by your server**, using keys the operator entered. Your devices never contact these
services. They see your server's IP address and which titles it looks up.

**Watching now.** If the server operator turns this on, other people with an account on the
server can see your name and what you're playing while you play it. Your device, app and IP
address are never shown, and nobody sees a title their own account can't access. You can
turn it off for yourself in *Settings → Privacy*.

**Settings sync.** If you use it, your Lumara settings are stored with your account on your
server so your other devices can use them. Recommendation data and sign-in tokens are never
included.

**Notifications** come from your own server while Lumara is open, and are kept only on your
device. There are no push notifications through us or anyone else.

## 5. Other services

Lumara doesn't connect to any outside service of its own. Syncing with services such as
Trakt, Simkl or AniList is planned but not built. If it's added, it will be off by default,
show exactly what it sends before you turn it on, keep a log on your device of everything
sent, and this policy will be updated before that version is released.

## 6. What's stored on your device

| What | Why | How it's protected |
|---|---|---|
| Server addresses and your device name | To reconnect; an address stays after you sign out, until you remove the server | App-private storage |
| Sign-in tokens | To keep you signed in without your password | Encrypted (see below) |
| Settings and profiles, including the kid-profile PIN | To remember your choices | App-private storage; the PIN only as a salted hash, never sent anywhere |
| Notifications and the last state of your requests | To show only what changed | App-private storage, per account, kept two weeks |
| Recommendation data | "Recommended for you" rows ([section 7](#7-on-device-recommendations)) | App-private storage, never sent anywhere |
| Cached artwork and library details | Speed | App-private storage, cleared automatically |
| Downloads (phones and tablets) | Watching offline | Where you choose; removed when you delete them |
| App logs | Troubleshooting | Sensitive values masked; never sent anywhere |

"App-private storage" means storage only Lumara can read: the app's own storage on Android,
webOS, Tizen and Vega, and your browser's storage for your server's address in Lumara Web.

**Tokens** are protected by the Android Keystore on Android. On TVs and in Lumara Web they're
encrypted with AES-GCM using a key the browser creates as non-extractable, so not even
Lumara's own code can read the key out. The one exception: on a plain-HTTP page (where the
browser offers no encryption), you can tick "Keep me signed in on this device", and only then
is the token kept unencrypted in the browser. You can sign a device out from your server's
dashboard at any time.

**Logs** are written only on your device. Before anything is written, tokens, keys,
passwords, server addresses and user names are masked. If you paste a log into a GitHub
issue, check it first: issues are public.

**Backups.** Lumara opts out of Android's cloud backup.

**Removing it all.** Uninstalling Lumara, or clearing your browser's site data for your
server in Lumara Web, removes everything above (except downloads you saved elsewhere).

## 7. On-device recommendations

Lumara can suggest what to watch based on what you've watched. It happens entirely on your
device.

**What it records**, per profile: which films and shows you play and how much of each, which
you mark as favorites or rate, which you spend a while looking at, the time of day, and the
genres, people, studios and tags your server reports for them. Music, live TV and home videos
aren't recorded.

**How it's used**: only to order the "Recommended for you" rows and similar suggestions. To
find titles to suggest, Lumara asks your server for a plain list of unwatched films and shows;
that request is the same whatever your tastes.

**Where it lives**: on the device only. It isn't sent to us, your server or anyone else, and
isn't part of settings sync.

**Your controls**, in *Settings → Privacy*: see what's recorded, turn it off, pause it,
choose how long it's remembered, forget a title, or erase it for one profile or the whole
device. Signing a profile out also erases its data on that device.

Your server keeps its own record of what you've watched (resume points and "watched" marks).
Erasing Lumara's recommendation data doesn't change that.

## 8. Device permissions

Depending on the platform, Lumara asks only for: network access; local network access
(Android, to find servers); running in the background during playback (Android, so music keeps
playing); notifications (Android, for playback controls and downloads); and storage (phones
and tablets, only if you save downloads outside the app). Lumara Web asks your browser for no
special permissions.

Lumara never asks for your location, contacts, camera, microphone or accounts. Voice search
built into your TV or phone is handled by that platform, not by Lumara.

## 9. App stores and your device

Your TV or phone maker, its operating system, your browser and the store you install from may
collect information on their own, such as how often apps are opened or crash reports, under
their own terms. Lumara can't turn that off.

Stores show app publishers some statistics, such as install counts by country and device
model, public ratings and reviews, and (on Google Play) crash reports from people who allowed
their device to share them with developers. We use these only to find and fix problems and
never try to identify anyone. GitHub shows how many times each release file was downloaded,
but not by whom.

## 10. When you contact us

The only way to contact the project is through GitHub:

- **Issues and discussions** in Lumara's public repositories. These are **public**. Don't post
  server addresses, tokens, unchecked logs or anything else you wouldn't want public.
- **Private security reports** through GitHub's "Report a vulnerability" button on a
  repository's Security tab. Only the developer can see them.
- **Contributions.** If you contribute code, your name and email address are recorded in the
  public git history with your sign-off. That's how open-source projects record who wrote
  what, and it can't practically be removed later.

GitHub handles your account details under the
[GitHub Privacy Statement](https://docs.github.com/en/site-policy/privacy-policies/github-general-privacy-statement).
We use what you send only to reply and fix the problem, and never for anything else.

## 11. Who is responsible for your data

- **In the app, nobody at Lumara.** The app sends us nothing, so we can't see, change or
  delete your data. You control it directly through the app's settings.
- **Your server operator** is responsible for what your server, Seerr and the Companion plugin
  store, and for the lookups the plugin makes. If you run a server just for your household,
  privacy laws often don't apply to that personal use.
- **Stores and platform makers** are responsible for what they collect.
- **We** are responsible only for what you send us on GitHub ([section 10](#10-when-you-contact-us))
  and the store statistics in [section 9](#9-app-stores-and-your-device).

## 12. Children

Lumara is a general-audience app and isn't directed at children. It collects no personal
information from anyone, including children.

Kid profiles, PINs and rating limits help parents choose what a child can see. They depend on
the age ratings and library access set on your media server, which may be missing or wrong,
so they can't guarantee nothing unsuitable appears. Use them together with your server's
parental controls.

## 13. Security

- No Lumara server or account, so there's no central store of user data to attack.
- Tokens encrypted on the device; passwords never stored.
- HTTPS required for servers on the internet.
- Integration keys kept only on your own server, encrypted, never sent to devices.
- Sensitive values masked in logs.
- The app contacts only the servers you set up (and GitHub's releases API, if you turn on
  update checks in a GitHub build).
- Automated checks on every change for leaked secrets and vulnerable dependencies.
- Release files published with checksums, so you can check a download is genuine.

No software is perfectly secure. Keep your device and server up to date, use a strong
password, and only expose your server to the internet if you know how to protect it.

To report a security problem, use GitHub's private "Report a vulnerability" button on the
repository (see the security policy there). If a problem puts data on users' devices or
servers at risk, we'll publish an advisory and a fix as quickly as we can.

## 14. How long information is kept

- **On your device:** until you erase it in *Settings*, clear your browser's site data, or
  uninstall the app.
- **On your server:** as the server operator decides.
- **On GitHub:** public issues, discussions and the git history stay as part of the project
  record. You can edit or delete your own comments on GitHub.

## 15. Your rights

Depending on where you live (for example under the GDPR, the UK GDPR, California's CCPA, or
Brazil's and Canada's privacy laws), you may have rights to access, correct, delete or get a
copy of personal information about you, and to complain to a regulator.

- **Data in the app:** use these rights yourself, any time, in *Settings → Privacy*, or by
  uninstalling. We can't do it for you because we don't have the data.
- **Your server or a store:** ask the server operator or that company.
- **Anything you sent us on GitHub:** edit or delete it yourself, or ask in an issue.

We don't sell or share personal information, don't use it for advertising, and don't make
automated decisions about anyone.

## 16. Changes to this policy

When this policy changes, the effective date above changes and the new version is published
with the release, where the history shows exactly what changed. A change that sends
information somewhere new will always be opt-in and announced in the release notes first.

## 17. Contact

Open an issue in the Lumara repository you got the app from on GitHub, or, for security
problems, use GitHub's private "Report a vulnerability" button there. For Lumara Web and the
Jellyfin plugin that's
[gdavidson26/Lumara-Companion-Jellyfin](https://github.com/gdavidson26/Lumara-Companion-Jellyfin).
