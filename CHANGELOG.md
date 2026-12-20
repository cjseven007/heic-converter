# Changelog

All notable changes to this project are written here. Add new entries under
**Unreleased**; `npm run release` moves them under the new version number and uses
them as the GitHub release notes and the in-app update notes.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions
follow [Semantic Versioning](https://semver.org/).

## [Unreleased]

## [0.3.0] - 2026-12-20

Fixed decode.rs issue

## [0.2.0] - 2026-12-20

### Added

- Convert iPhone HEIC photos to JPEG, PNG or WebP, with quality, "under a file size" and
  maximum dimension options, Display P3 to sRGB colour, and GPS/metadata removal.
- Convert MOV videos to MP4: "Fast" (lossless) or "Compatible" (H.264, HDR to SDR).
- View photos and videos, with zoom up to 100% and an info panel.
- Find similar: groups burst shots and near-duplicates of any image type, picks the
  sharpest, and moves the rest to the Trash with undo.
- Automatic update checks.
