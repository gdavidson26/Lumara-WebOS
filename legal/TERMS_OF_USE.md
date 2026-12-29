# Lumara Terms of Use

**Effective date:** December 25, 2026

Lumara is a free, open-source project made and maintained by one independent developer (the
"Lumara project", "we"). There's no company behind it.

---

## The short version

- These terms cover Lumara's **public channels**: its GitHub repositories, release downloads,
  package feeds, issues, discussions and documentation. Official builds of the apps are covered by the
  [End User License Agreement](EULA.md).
- Lumara is **open source**: the apps under the Mozilla Public License 2.0, the **Jellyfin
  Companion plugin** under the GPL-3.0. Nothing here limits what those licenses allow you to
  do with the code.
- Be decent, don't post anything you don't have the right to share, and don't ask for or
  share help with pirated content.
- Code, translations and documentation are welcome, under the license of the files you change
  (MPL-2.0, or GPL-3.0-only for the plugin), signed off under the Developer Certificate of
  Origin.

---

## Contents

1. [What these terms cover](#1-what-these-terms-cover)
2. [Licenses](#2-licenses)
3. [Using the public channels](#3-using-the-public-channels)
4. [What you post](#4-what-you-post)
5. [Contributions](#5-contributions)
6. [Downloads](#6-downloads)
7. [Moderation](#7-moderation)
8. [Links and third-party sites](#8-links-and-third-party-sites)
9. [Disclaimers, liability and disputes](#9-disclaimers-liability-and-disputes)
10. [Changes to these terms](#10-changes-to-these-terms)
11. [Contact](#11-contact)

---

## 1. What these terms cover

These Terms of Use ("terms") are between you and the Lumara project. They apply when you use
Lumara's public channels:

- the **source repository** ([gdavidson26/Lumara](https://github.com/gdavidson26/Lumara), once
  it's public), including its issues, pull requests, discussions and security advisories;
- each app's **release repository** on GitHub, with its release downloads. For Lumara Web that's
  [gdavidson26/Lumara-Web](https://github.com/gdavidson26/Lumara-Web), which also holds its source. For
  the Jellyfin Companion plugin that's [gdavidson26/Lumara-Companion-Jellyfin](https://github.com/gdavidson26/Lumara-Companion-Jellyfin), which also holds the plugin's source and
  the plugin manifest Jellyfin servers install from;
- the package feeds we publish for installers such as the LG Homebrew Channel;
- any documentation or community space we run for Lumara that links to these terms.

Other documents cover the rest:

| Topic | Document |
|---|---|
| Using official builds of the apps, including Lumara Web | [End User License Agreement](EULA.md) |
| Your rights to use, copy, change and share Lumara's source code | Mozilla Public License 2.0, in the source repository's LICENSE file |
| Your rights to use, copy, change and share the Jellyfin Companion plugin | GNU GPL v3, in the plugin's LICENSE file |
| What happens to your information | [Privacy Policy](PRIVACY_POLICY.md) |
| What Lumara does and doesn't provide | [Disclaimer](DISCLAIMER.md) |
| The Lumara name and other trademarks | [Trademark notice](TRADEMARKS.md) |
| Reporting copyright concerns | [Copyright policy](COPYRIGHT_POLICY.md) |
| Expected behaviour in the community | The Code of Conduct in each repository |
| Reporting security problems | The security policy (SECURITY.md) in each repository |

The repositories are hosted on GitHub, so GitHub's
[Terms of Service](https://docs.github.com/en/site-policy/github-terms/github-terms-of-service)
and [Acceptable Use Policies](https://docs.github.com/en/site-policy/acceptable-use-policies/github-acceptable-use-policies)
also apply when you use them there.

## 2. Licenses

- **The Lumara apps** (Lumara Web, the TV apps, the Android apps and the Emby Companion
  plugin) are licensed under the Mozilla Public License 2.0. You can copy, fork, change and
  redistribute them under the MPL whether or not you accept these terms. Official builds also
  come with the [End User License Agreement](EULA.md), which covers warranty and liability and
  doesn't limit the MPL.
- **The Jellyfin Companion plugin** is licensed under the GNU General Public License,
  version 3 only. Nothing in these terms restricts any right the GPL gives you, and you can
  copy, fork, change and redistribute the plugin under the GPL whether or not you accept
  these terms.
- **Lumara Web inside the plugin.** Official plugin releases include the Lumara Web files as a
  separate program under the MPL, not part of the plugin's GPL code. See
  [section 4 of the EULA](EULA.md#4-the-companion-plugins-and-lumara-web).
- **Names and logos.** Neither license covers the Lumara name and logo. See the
  [trademark policy](TRADEMARKS.md).

These terms are about how we run our public channels, not about what the MPL or the GPL lets
you do with the code.

## 3. Using the public channels

When you use the public channels, please:

- follow the repository's Code of Conduct;
- keep discussions on topic and search for an existing issue before opening a new one;
- report security problems privately, as described in the repository's security policy,
  never in a public issue.

Please don't:

- harass, threaten or abuse anyone, or post hateful or sexually explicit material;
- post spam, advertising or affiliate links;
- post malware, or links to it, or anything designed to harm people's devices or servers;
- post someone else's personal information without their permission;
- post copyrighted material you don't have the right to share, including movies, shows,
  music, artwork or code;
- ask for, offer or link to pirated content, sources of pirated content, or help bypassing
  copy protection. Lumara is for media you have the right to use, and we close such
  requests;
- post or link to builds that pretend to be official, or that hide changes to Lumara's code;
- impersonate us or the project, or present a modified build as official;
- try to break into, overload or interfere with the project's infrastructure, or with
  anyone's server.

## 4. What you post

You keep ownership of what you post in issues, discussions and comments. By posting it in a
public channel, you let us and other users display, quote, copy and discuss it within the
project, and keep it as part of the project record. You're responsible for what you post.

**Public by default.** Issues, discussions, pull requests and comments are public and may be
copied or indexed by others. Before you post a log, screenshot or configuration file, remove
server addresses, tokens, API keys, license keys, user names and anything else private.
Lumara's own logs mask the most sensitive values, but please check anyway.

**Ideas and suggestions.** If you suggest an idea or report a bug, we may use it freely, in
the apps or anywhere else, without paying you or crediting you, unless we agree otherwise.
We're grateful for it all the same.

## 5. Contributions

Contributions (code, artwork, documentation, translations and anything else submitted for
inclusion in Lumara or the Companion plugins) work like this:

- **License.** You license your contribution under the license of the files it changes: the
  Mozilla Public License 2.0 for the apps and the Emby Companion plugin, or the GPL, version 3
  only, for the Jellyfin Companion plugin. We don't ask you to assign your copyright, and you
  keep it.
- **Developer Certificate of Origin.** You sign off each commit (`git commit --signoff`), which
  certifies that you have the right to submit it under that license, as set out in the
  [Developer Certificate of Origin 1.1](https://developercertificate.org/) and the
  repository's contributing guide.
- **Third-party material.** If your contribution includes anything you didn't write,
  identify it and its license in the pull request. For the apps it must be under a permissive
  license or the MPL; GPL, LGPL and AGPL code can't go into the apps. For the Jellyfin
  Companion plugin it must be compatible with GPL-3.0-only. Don't submit material you don't
  have the right to share.
- **Lumara Web stays separate.** Plugin contributions must not compile Lumara Web into the
  plugin; it ships as separate files.
- **Media in the repository.** Screenshots, test files and sample media must be your own
  work or under a license that allows their use (for example, freely licensed open movies).
  Never commit commercial movies, shows or music, even short clips.
- **No secrets.** Never include passwords, API keys, tokens, certificates or private server
  addresses. Automated checks look for them, but you're responsible for not submitting them.
- **Public record.** Your name and email address in the commit and sign-off become part of
  the plugin's public history and can't practically be removed later.
- **No obligation.** We may accept, change or decline any contribution. Contributing doesn't
  create any employment, partnership or payment relationship.

## 6. Downloads

- Official builds are published only on Lumara's GitHub release repositories and the app store
  listings we control. For the Jellyfin Companion plugin and the Lumara Web files that come
  with it, that's [gdavidson26/Lumara-Companion-Jellyfin](https://github.com/gdavidson26/Lumara-Companion-Jellyfin) and its plugin manifest;
  Lumara Web on its own is at [gdavidson26/Lumara-Web](https://github.com/gdavidson26/Lumara-Web). Release files come with SHA-256
  checksums. Please check them, especially if you got a file from somewhere else.
- You may share release files under the MPL (or, for the Jellyfin Companion plugin, the GPL),
  including the source they're built from. Please point people to the official release page
  where you can, so they get checked files and security updates.
- We're not responsible for builds, mirrors, forks or packages published by anyone else. A
  changed version must use its own name and icon (see the [trademark policy](TRADEMARKS.md)).
- Installing Lumara on a TV may involve its developer mode, the LG Homebrew Channel,
  Apps2Samsung or similar tools. Those tools are made by others; follow their instructions
  and your device maker's terms, and use them at your own risk.

## 7. Moderation

We may edit, hide, label, close, lock or delete content, and may block accounts from the
public channels, when it breaks these terms, the Code of Conduct, GitHub's policies or the
law, or when it is needed to protect someone's privacy or safety. We try to explain our
decisions, but we don't have to. If you think we got something wrong, say so in a GitHub
issue.

## 8. Links and third-party sites

The public channels link to other sites, such as Jellyfin, Emby, app stores, device makers
and integration services. We don't control those sites and aren't
responsible for their content, availability or privacy practices. A link isn't an
endorsement.

## 9. Disclaimers, liability and disputes

The following sections of the [End User License Agreement](EULA.md) also apply to these
terms, with "Lumara" read as including the public channels and anything you obtain through
them:

- [section 12](EULA.md#12-no-warranty) (no warranty);
- [section 13](EULA.md#13-limitation-of-liability) (limitation of liability);
- [section 14](EULA.md#14-consumer-rights) (consumer rights);
- [section 15](EULA.md#15-indemnity) (indemnity);
- [section 17](EULA.md#17-disputes) (disputes);
- [section 18](EULA.md#18-general) (general terms, including export and severability).

For the Jellyfin Companion plugin, the GPL's own disclaimer of warranty and limitation of
liability (sections 15 and 16 of the GPL) also apply.

In short: the public channels and everything in them are provided as is, liability is
limited as far as the law allows, and your rights as a consumer aren't affected.

## 10. Changes to these terms

We may update these terms. The current version is published with each release, with its
effective date, and significant changes are mentioned in the release notes. If you keep using the
public channels after a change takes effect, the new terms apply to that use. Changes can
never reduce your rights under the GPL to the Jellyfin Companion plugin.

## 11. Contact

Open an issue in the relevant Lumara repository on GitHub. For Lumara Web and the Jellyfin
plugin that's [gdavidson26/Lumara-Companion-Jellyfin](https://github.com/gdavidson26/Lumara-Companion-Jellyfin). Report security problems privately with GitHub's "Report a
vulnerability" button on the repository's Security tab, never in a public issue.
