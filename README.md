<p align="center"><img src="assets/thumb.png" alt="Lumara for LG webOS" width="640"></p>

# Lumara for LG webOS

Lumara is an app for your Jellyfin library on LG TVs: films, shows, music and live TV, made for a
remote. It plays your files as they are whenever the TV can, in 4K and HDR, and only asks your server
to convert what the TV really can't play.

It runs on LG TVs with **webOS 5.0 or newer** (2020 and later models). This repository holds its
releases and source code.

[Install](INSTALL.md) · [Building from source](#building-from-source) · [Privacy](#privacy) ·
[Security](SECURITY.md) · [License](#license) · [Changelog](CHANGELOG.md)

## Install

Lumara isn't in the LG Content Store yet. There are two ways to install it, and the
**[install guide](INSTALL.md)** takes you through both:

- **From a computer**, with LG's Developer Mode. This works on any supported TV. LG's developer
  sessions run out after about six weeks unless you renew them.
- **From Homebrew Channel**, if your TV has it. Add this repository's address there:
  `https://raw.githubusercontent.com/gdavidson26/Lumara-WebOS/main/apps.json`

The TV doesn't have to be rooted. You need a Jellyfin server, version 10.11 or 12.

Some features, such as Seerr requests, the calendar and settings that follow you between devices, need
the free [Lumara Companion](https://github.com/gdavidson26/Lumara-Companion-Jellyfin) plugin on your
server. Everything else works without it.

## Privacy

Lumara only talks to your Jellyfin server. It has no analytics, no telemetry and no crash reporting,
and it uses none of the TV's system services. Its recommendations come from a taste profile kept on
the TV, which you can look at, pause or erase in Settings → Privacy. Checking for updates is off until
you turn it on; it asks GitHub for this repository's newest version and nothing else. The full text is
in [legal/PRIVACY_POLICY.md](legal/PRIVACY_POLICY.md).

## Building from source

Lumara is written in Rust with [Dioxus](https://dioxuslabs.com), compiled to WebAssembly and then
translated to JavaScript, because a 2020 LG needs 18 seconds to compile the WebAssembly at every start.

You need:

- Rust through [rustup](https://rustup.rs), plus the nightly the TV build uses:
  `rustup toolchain install nightly-2026-10-10 --profile minimal --component rust-src --target wasm32-unknown-unknown`,
- `wasm-bindgen-cli` in the version `Cargo.lock` names, and `wasm-tools`,
- [Binaryen](https://github.com/WebAssembly/binaryen/releases) 129 (`wasm-opt`, `wasm2js`) on your `PATH`,
- Node.js with `npm install -g esbuild@0.27.3 @webos-tools/cli`.

Then:

```bash
cargo test --workspace             # unit tests
cargo xtask package webos          # dist/webos/Lumara-webOS-<version>.ipk
cargo xtask package webos --dev    # a test build that installs next to the real one
```

`cargo xtask mock-server` starts a small stand-in Jellyfin server with a sample library (user `demo`,
password `demo`). `tests/compat` runs the finished app in the browser versions LG TVs use.

How the code is laid out:

| Folder | What's in it |
|---|---|
| `crates/lumara-core` | Server-neutral types, settings, the network guard that only lets requests reach your server |
| `crates/lumara-jellyfin` | The Jellyfin client |
| `crates/lumara-playback` | What each TV can play, the direct-play decision and the subtitle renderer |
| `crates/lumara-taste` | The on-device taste profile |
| `crates/lumara-secure` | Token encryption and log redaction |
| `crates/lumara-platform` | Glue to the TV: video, storage, remote, app lifecycle |
| `crates/lumara-ui` | Every screen and the component library |
| `crates/lumara-app` | The app's entry point and its page on the TV |
| `platforms/webos` | LG's app manifest, icons and the install guide |
| `xtask` | Build and packaging commands |

## Contributing

This repository is a published copy of the source each release is built from, so pull requests can't
be merged here directly. Bug reports and ideas are welcome as
[issues](https://github.com/gdavidson26/Lumara-WebOS/issues). Please report security problems
privately (see [SECURITY.md](SECURITY.md)).

Lumara is developed with the help of an AI coding agent. The developer decides what it does, reviews
it and tests it on real LG TVs.

## License

Lumara is under the **[Mozilla Public License 2.0](LICENSE)** (see also [NOTICE](NOTICE)). The Lumara
name and logo aren't covered by that license: see [legal/TRADEMARKS.md](legal/TRADEMARKS.md).

Lumara isn't affiliated with Jellyfin or LG.
