# Security Policy

Lumara is made and maintained by one independent developer. Thank you for helping keep it and
its users safe.

## Reporting a vulnerability

**Please don't open a public issue for security problems.**

Report privately through GitHub's
**[private vulnerability reporting](https://github.com/gdavidson26/Lumara-WebOS/security/advisories/new)**
(Security tab → "Report a vulnerability"). Only the developer can see the report. Please
include:

- the Lumara version, TV model and webOS version (Settings → About shows all three), and your Jellyfin version;
- steps to reproduce, or a proof of concept;
- the impact you believe it has;
- any fix you'd suggest.

What to expect:

| Step | Target time |
|---|---|
| Acknowledgement | within 72 hours |
| First assessment and severity | within 7 days |
| Fix for critical and high issues | as fast as possible, normally within 30 days |
| Public advisory, with credit if you want it | once a fixed release is out |

Please give a reasonable chance to ship a fix before publishing details. Good-faith research
that follows this policy and avoids privacy violations, data destruction and service
disruption won't be pursued legally.

## Supported versions

Only the **latest release** gets security fixes. The [install guide](INSTALL.md#updating) says
how to update.

## Scope

In scope: Lumara for LG webOS (this repository's code) and the integrity of its release files.

Report problems with the Companion plugin in
[its repository](https://github.com/gdavidson26/Lumara-Companion-Jellyfin/security/advisories/new).
Out of scope (report to that project instead): vulnerabilities in Jellyfin or other third-party
software, problems that need physical access to an unlocked device, and a server's own
misconfiguration.

## Verifying a download

Every release lists a `SHA256SUMS.txt`. Check a file with
`sha256sum -c SHA256SUMS.txt --ignore-missing`, or on Windows PowerShell with
`Get-FileHash .\Lumara-webOS-x.y.z.ipk -Algorithm SHA256` and compare the value.
