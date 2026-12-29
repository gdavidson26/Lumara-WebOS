# Legal documents

Lumara is a free, open-source project made and maintained by one independent developer. There's
no company behind it, nothing to buy, and the only way to contact the project is through GitHub.

| Document | Purpose |
|---|---|
| [Privacy Policy](PRIVACY_POLICY.md) | Lumara collects no data. What stays on your device, what goes to your own server, and how on-device recommendations work. |
| [End User License Agreement](EULA.md) | Terms for official builds of the apps, including Lumara Web: disclaimers, limitation of liability, lawful use. It isn't the code license: the MPL governs the source and the GPL governs the Jellyfin Companion plugin, and the EULA limits neither. |
| [Terms of Use](TERMS_OF_USE.md) | Terms for Lumara's GitHub repositories, downloads and community channels, including contributions (MPL or GPL, with a DCO sign-off). Shares its disclaimer and liability wording with the EULA. |
| [Disclaimer](DISCLAIMER.md) | Lumara provides no content; people are responsible for lawful use of their own media. |
| [Trademark notice](TRADEMARKS.md) | Lumara isn't affiliated with Jellyfin, Emby, LG, Samsung, Google, Amazon or Apple, and how the Lumara name may be used, including by forks. |
| [Copyright policy](COPYRIGHT_POLICY.md) | How copyright concerns are handled: an issue, or GitHub's DMCA process for formal notices. |
| [Accessibility statement](ACCESSIBILITY.md) | Lumara's accessibility commitments and known limitations. |
| Third-party notices | Licenses of all bundled open-source components (generated for each release). |

## Licenses

- **The Lumara apps** (Lumara Web, the TV apps, the Android apps) and the **Emby Companion
  plugin** are free software under the Mozilla Public License 2.0 ([LICENSE](../LICENSE),
  [NOTICE](../NOTICE)). The [EULA](EULA.md) comes with official builds and covers warranty and
  liability; it doesn't limit the MPL.
- **The Jellyfin Companion plugin** is free software under the GNU GPL v3 only
  ([plugins/jellyfin/LICENSE](../plugins/jellyfin/LICENSE)), because it links Jellyfin's
  GPL-3.0-only libraries. None of these documents restricts it. It hosts Lumara Web, which
  ships as separate files under the MPL and is never compiled into the plugin.
- **The Lumara name and logo** aren't covered by either license; the
  [trademark policy](TRADEMARKS.md) says how they may be used.

## How the documents fit together

- The **EULA** is what app stores show for official builds.
- The **Terms of Use** cover the public channels and borrow the EULA's disclaimer, liability,
  indemnity, consumer rights, dispute and general sections by reference, so that wording
  exists in one place only.
- The **Disclaimer** forms part of both the EULA and the Terms of Use.
- The **Privacy Policy**, **Trademark notice**, **Copyright policy** and **Accessibility
  statement** stand on their own.

## Where they're published

- The **source repository** ([gdavidson26/Lumara](https://github.com/gdavidson26/Lumara)) holds
  all the code. It's private until the developer makes it public.
- Each app gets its own public **release repository** on GitHub when its first release is
  ready. [gdavidson26/Lumara-Web](https://github.com/gdavidson26/Lumara-Web) holds Lumara
  Web's source and releases. The Jellyfin Companion plugin, which carries Lumara Web, has
  [gdavidson26/Lumara-Companion-Jellyfin](https://github.com/gdavidson26/Lumara-Companion-Jellyfin),
  with the plugin's GPL source and its plugin manifest.
- Relative links in these documents (such as `../LICENSE`) point into the source repository
  and must be rewritten when the documents are copied into a release repository.

## Before each release

1. Set `{{EFFECTIVE_DATE}}` (the only placeholder) to the release date in every document that
   changed.
2. Check every technical claim against the build being released, in particular:
   - the app contacts no hosts other than the user's servers and, only when the person asks,
     GitHub's releases API in builds installed from GitHub;
   - Lumara Web loads nothing from any origin other than the user's server;
   - no analytics, crash reporting or other third-party SDKs in any build;
   - the exact data sent to the server (including the random device ID);
   - TMDB, MDBList and OMDb are contacted only by the plugin on the user's server;
   - *Settings → Privacy* offers view, pause and erase for recommendations;
   - Android cloud backup is disabled and the manifest permissions match the Privacy Policy;
   - log redaction covers tokens, API keys, passwords, server addresses and user names;
   - accessibility features listed as available actually ship on each platform.
3. If a feature sends information somewhere new (for example Trakt, Simkl or AniList sync, or
   a paid tier), update the Privacy Policy and EULA before that release.
4. Make sure the root README's License, Privacy and Legal sections still match these
   documents.
5. Make sure GitHub's private vulnerability reporting is turned on for the release repository,
   since the documents point security reports there.
6. Generate the third-party notices (`cargo xtask notices`; the release packages include them
   automatically).
