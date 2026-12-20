<p align="center">
  <img src="app-icon.svg" width="112" alt="HEIC Converter logo" />
</p>

<h1 align="center">HEIC Converter</h1>

<p align="center">
  Convert iPhone photos and videos so they open anywhere, and clean up burst shots fast.<br />
  Free, open source, and it never uploads your photos anywhere.
</p>

<p align="center">
  <a href="https://github.com/cjseven007/heic-converter/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/cjseven007/heic-converter" /></a>
  <a href="https://github.com/cjseven007/heic-converter/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/cjseven007/heic-converter/actions/workflows/ci.yml/badge.svg" /></a>
  <a href="LICENSE"><img alt="MIT license" src="https://img.shields.io/badge/license-MIT-blue" /></a>
</p>

---

## Why

iPhones save photos as **HEIC** and videos as **HEVC MOV**. Many Android phones, Windows
PCs and websites can't open them, or show them with dull colours. And if you take ten
shots to get one good one, deleting the other nine is tedious.

## Features

**Convert**

- HEIC → **JPEG, PNG or WebP**, with presets (WhatsApp, email, max quality, smallest)
- **"Under a file size"** (e.g. under 500 KB), quality slider, or maximum dimensions
- iPhone colours converted from Display P3 to sRGB so they don't look washed out on other screens
- Rotation handled correctly; GPS location removed by default (or keep all / basic / no metadata)
- MOV → **MP4**: _Fast_ (seconds, no quality loss) or _Compatible_ (H.264 for any phone or WhatsApp; HDR turned into normal colours)
- Never overwrites anything: originals are untouched, outputs get `(1)`, `(2)`… if a name is taken
- Progress per file, and **Cancel** at any time

**View**

- Fast thumbnails (cached on disk), full-screen viewer, zoom to 100%, photo and video info (camera, lens, exposure, location)
- Plays iPhone videos, even where Windows can't play HEVC (a small preview copy is made once)

**Find similar**

- Groups bursts and near-duplicates (any image type: HEIC, JPEG, PNG, WebP, GIF, BMP, TIFF)
- Picks the **sharpest** shot in each group; you check and decide
- Moves the rest to the Recycle Bin / Trash, optionally with their Live Photo videos, with **Undo**

**Stays up to date**: checks GitHub for new versions and offers to install them.

## Download

Get the latest version from **[Releases](https://github.com/cjseven007/heic-converter/releases/latest)**:

| System        | File                                                                |
| ------------- | ------------------------------------------------------------------- |
| Windows 10/11 | `HEIC.Converter_x.y.z_x64-setup.exe`                                |
| Linux         | `.AppImage` (any distro), `.deb` (Ubuntu/Debian) or `.rpm` (Fedora) |

**First launch on Windows:** the installer isn't code-signed yet, so Windows SmartScreen
may say "Windows protected your PC". Click **More info → Run anyway**.
**Linux AppImage:** make it executable first: `chmod +x HEIC*.AppImage`.

<!-- Screenshots: add images to docs/ and link them here, e.g.
![Converting photos](docs/convert.png)
![Finding similar photos](docs/find-similar.png)
-->

## Privacy

Everything happens on your computer. The app's only network request is the update
check, which downloads a small file (`latest.json`) from this repository's GitHub releases.

---

## Development

### Prerequisites

- [Node.js](https://nodejs.org/) 20+
- [Rust](https://rustup.rs/) (latest stable)
- Windows: [Microsoft C++ Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/) ("Desktop development with C++")
- Linux: `sudo apt install libwebkit2gtk-4.1-dev libappindicator3-dev librsvg2-dev patchelf`

### Run it

```bash
npm install
npm run fetch-ffmpeg   # downloads FFmpeg into src-tauri/binaries (once, ~60 MB)
npm run tauri dev      # the desktop app
npm run dev            # just the UI in a browser, with fake photos (no Rust build)
```

### Test

```bash
cd src-tauri
cargo test --release   # 30+ tests: conversion, colour, EXIF, target size, grouping, video args…
cargo run --release --example convert -- photo.heic --max-kb 500 --out ./out   # CLI converter
```

Put real iPhone photos at `src-tauri/tests/fixtures/iphone.heic` (and optionally
`rotated.heic`, `tenbit.heic`) to run the HEIC tests; they're skipped otherwise. Don't
commit personal photos.

### Project layout

```
src/                      React UI (Vite + Tailwind + shadcn/ui)
  App.tsx                 sidebar + the two tools
  components/             grid, viewer, video player, convert panel, burst cleaner…
  lib/api.ts              the only file that talks to Rust (plus browser mocks)
  lib/updater.ts          update checks
src-tauri/
  src/lib.rs              Tauri commands, preview:// and media:// protocols
  src/imaging/            photo decoding, colour, EXIF, encoding, similarity, cache (no Tauri)
  src/video.rs            FFmpeg: probe, thumbnails, convert, playback copies
  binaries/               bundled FFmpeg (downloaded, not committed)
scripts/
  fetch-ffmpeg.mjs        downloads FFmpeg for your platform
  release.mjs             version bump + tag (see Releasing)
.github/workflows/        ci.yml (checks), release.yml (builds + publishes releases)
```

## Changing the app icon

1. Edit `app-icon.svg` (or make a new 1024×1024 PNG with transparent corners; keep
   important parts away from the edges).
2. Export it as `app-icon.png` at 1024×1024 (or use any SVG tool).
3. Generate every size Windows, macOS and Linux need:
   ```bash
   npm run tauri icon app-icon.png
   ```
   This replaces the files in `src-tauri/icons/` (you can delete the `android` and `ios`
   folders it creates).
4. Copy the SVG to `public/logo.svg` for the in-app logo, then restart `npm run tauri dev`.
   On Windows, the old icon can stick around in Explorer's cache until you reinstall.

## Releasing

Releases are fully automated: you push a version tag, GitHub Actions builds the
installers, publishes a release with notes, and installed apps offer the update.

### One-time setup

1. **Push the project to GitHub**, then replace `YOUR_GITHUB_USERNAME` in this README
   and in `src-tauri/tauri.conf.json` (`plugins.updater.endpoints`).
2. **Create an update signing key.** Updates are signed so the app only installs files
   you published:
   ```bash
   npm run tauri signer generate -- -w ~/.tauri/heic-converter.key
   ```
   Choose a password. This creates `heic-converter.key` (private, **never commit it, and
   back it up**: if it's lost, existing installs can't receive updates) and
   `heic-converter.key.pub`.
3. **Put the public key in the app:** paste the contents of `heic-converter.key.pub` into
   `plugins.updater.pubkey` in `src-tauri/tauri.conf.json`.
4. **Give GitHub the private key:** repository → _Settings → Secrets and variables →
   Actions → New repository secret_:
   - `TAURI_SIGNING_PRIVATE_KEY`: the contents of `heic-converter.key`
   - `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`: its password

### Each release

1. Write what changed under `## [Unreleased]` in [`CHANGELOG.md`](CHANGELOG.md) and commit.
2. Run one of:
   ```bash
   npm run release -- patch    # 0.1.0 -> 0.1.1  (bug fixes)
   npm run release -- minor    # 0.1.0 -> 0.2.0  (new features)
   npm run release -- major    # 0.1.0 -> 1.0.0
   npm run release -- 1.0.0-beta.1   # pre-release: published, but not offered as an update
   ```
   Add `--dry-run` to preview. The script updates the version in `package.json`,
   `tauri.conf.json` and `Cargo.toml`, moves the changelog notes under the new version,
   commits, creates an annotated tag (`v0.2.0`) containing the notes, and pushes it.
3. Watch the **Actions** tab. The _Release_ workflow creates a draft release, builds
   Windows and Linux, uploads the installers plus `latest.json`, then publishes the release.
   Release notes = your changelog notes + GitHub's automatic list of changes.
4. Within a few seconds of starting, installed apps see the new version, show the notes,
   and install it when the user clicks **Install and restart**.

If a build fails, the release stays a draft (users never see it). Fix the problem, delete
the draft release and the tag (`git push --delete origin v0.2.0 && git tag -d v0.2.0`),
and release again.

### macOS builds

Not in the release workflow yet: the bundled FFmpeg must be a self-contained (static)
macOS build, and [BtbN's builds](https://github.com/BtbN/FFmpeg-Builds) only cover Windows
and Linux. For local Mac development, `npm run fetch-ffmpeg` copies Homebrew's ffmpeg
(`brew install ffmpeg`). Distributing on macOS also needs Apple code signing and
notarization ($99/year developer account).

## Contributing

Issues and pull requests are welcome. Please run `npm run build` and
`cd src-tauri && cargo fmt && cargo clippy --all-targets && cargo test --release` before
opening a pull request (CI runs the same checks).

## License

HEIC Converter is released under the [MIT License](LICENSE).

It bundles **FFmpeg** (LGPL-2.1-or-later, unmodified, run as a separate program) and is
built with many open-source libraries. See [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)
for their licenses and a note on HEVC/H.264 patents. The license files are also installed
with the app, in its `licenses` folder.
