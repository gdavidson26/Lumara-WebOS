# Lumara for LG webOS

Packaged web app for LG smart TVs running **webOS 5.0 or newer** (2020+ models).

- **Runtime:** Lumara's Rust UI, running in the TV's Chromium-based web engine (webOS 5 =
  Chromium 68 through webOS 26 = Chromium 132). It's compiled to WebAssembly and then translated
  to JavaScript, because a 2020 LG needs 18 seconds to compile the WebAssembly at every start.
- **Playback:** the TV's native media pipeline through `<video>` (Starfish).
- **Package:** `.ipk`, built with `ares-package` (`@webos-tools/cli`).
- **Distribution:** Developer Mode and Homebrew Channel (Lumara's own address, then the community's
  list), and the LG Content Store later.

Releases are tagged `webos-v<version>` here and published, with the source they were built from, at
[gdavidson26/Lumara-WebOS](https://github.com/gdavidson26/Lumara-WebOS). [INSTALL.md](INSTALL.md) is
the guide for installing them.

## Building

Needs LG's command-line tool (`npm install -g @webos-tools/cli`) and the TV build tools listed in
[CONTRIBUTING.md](../../CONTRIBUTING.md).

```bash
cargo xtask package webos          # release package, checksums and the Homebrew files, in dist/webos/
cargo xtask package webos --store  # the same app for LG's Content Store: it never looks for updates
cargo xtask package webos --dev    # test build with its own app ID, in dist/webos/
cargo xtask package webos-probe    # test page: what this TV allows and what its remote sends
```

| Path | What it is |
|---|---|
| `appinfo.json` | The app manifest. ID, title and version are filled in when packaging. |
| `INSTALL.md` | The guide people install Lumara with. |
| `icons/` | Launcher icons, made by `crates/lumara-ui/assets/brand/make_brand.py`. |
| `probe/` | The test page. Shows its results on screen, sends nothing, never released. |
| `repo/` | Front page, security policy, checks and Homebrew listing of the public repository (`cargo xtask webos-repo`). |
