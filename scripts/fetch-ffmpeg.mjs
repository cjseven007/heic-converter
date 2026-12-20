#!/usr/bin/env node
// Downloads FFmpeg + ffprobe for this computer into src-tauri/binaries/, named the way
// Tauri's "externalBin" (sidecar) feature expects: ffmpeg-<rust target triple>[.exe].
//
//   npm run fetch-ffmpeg            # download if missing
//   npm run fetch-ffmpeg -- --force # re-download
//
// Windows/Linux: LGPL static builds from https://github.com/BtbN/FFmpeg-Builds
// (no GPL-only parts, so your app's own licence is unaffected; H.264 via OpenH264 /
// Media Foundation). macOS: BtbN has no Mac builds, so the script copies the ffmpeg
// on your PATH (e.g. from `brew install ffmpeg`) - fine for development; for a release,
// use a static macOS build instead.

import { execFileSync } from "node:child_process";
import { chmodSync, copyFileSync, existsSync, mkdirSync, mkdtempSync, readdirSync, rmSync, statSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const outDir = join(root, "src-tauri", "binaries");
const force = process.argv.includes("--force");

function hostTriple() {
  try {
    return execFileSync("rustc", ["--print", "host-tuple"], { encoding: "utf8" }).trim();
  } catch {
    // Older Rust
    const info = execFileSync("rustc", ["-vV"], { encoding: "utf8" });
    return info.match(/^host: (.+)$/m)[1].trim();
  }
}

const BUILDS = {
  "x86_64-pc-windows-msvc": "ffmpeg-master-latest-win64-lgpl.zip",
  "aarch64-pc-windows-msvc": "ffmpeg-master-latest-winarm64-lgpl.zip",
  "x86_64-unknown-linux-gnu": "ffmpeg-master-latest-linux64-lgpl.tar.xz",
  "aarch64-unknown-linux-gnu": "ffmpeg-master-latest-linuxarm64-lgpl.tar.xz",
};

const triple = hostTriple();
const exe = triple.includes("windows") ? ".exe" : "";
const targets = ["ffmpeg", "ffprobe"].map((name) => ({ name, dest: join(outDir, `${name}-${triple}${exe}`) }));
mkdirSync(outDir, { recursive: true });

if (!force && targets.every((t) => existsSync(t.dest))) {
  console.log(`FFmpeg is already in ${outDir} (use --force to re-download).`);
  process.exit(0);
}

/** Recursively find a file by name */
function find(dir, name) {
  for (const entry of readdirSync(dir)) {
    const p = join(dir, entry);
    if (statSync(p).isDirectory()) {
      const hit = find(p, name);
      if (hit) return hit;
    } else if (entry === name) return p;
  }
  return null;
}

function install(sourceDir) {
  for (const t of targets) {
    const src = find(sourceDir, `${t.name}${exe}`);
    if (!src) throw new Error(`${t.name}${exe} not found in the download`);
    copyFileSync(src, t.dest);
    if (!exe) chmodSync(t.dest, 0o755);
    console.log(`  ${t.dest}`);
  }
  const license = find(sourceDir, "LICENSE.txt");
  if (license) copyFileSync(license, join(outDir, "FFMPEG-LICENSE.txt"));
}

if (triple.includes("apple-darwin")) {
  // Copy the ffmpeg on PATH (Homebrew etc.)
  const which = (name) => {
    try {
      return execFileSync("which", [name], { encoding: "utf8" }).trim();
    } catch {
      return null;
    }
  };
  const ffmpeg = which("ffmpeg");
  const ffprobe = which("ffprobe");
  if (!ffmpeg || !ffprobe) {
    console.error("No FFmpeg found. On macOS run `brew install ffmpeg` first, then run this again.");
    process.exit(1);
  }
  const tmp = mkdtempSync(join(tmpdir(), "ffmpeg-"));
  copyFileSync(ffmpeg, join(tmp, "ffmpeg"));
  copyFileSync(ffprobe, join(tmp, "ffprobe"));
  install(tmp);
  console.log("Note: Homebrew's ffmpeg depends on other Homebrew libraries. Fine for development;\nfor a release build, use a static macOS ffmpeg build instead.");
  process.exit(0);
}

const asset = BUILDS[triple];
if (!asset) {
  console.error(`No prebuilt FFmpeg for ${triple}. Put ffmpeg/ffprobe in ${outDir} named like ${targets[0].dest}.`);
  process.exit(1);
}

const url = `https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/${asset}`;
console.log(`Downloading ${url} …`);
const res = await fetch(url);
if (!res.ok) {
  console.error(`Download failed: HTTP ${res.status}`);
  process.exit(1);
}
const tmp = mkdtempSync(join(tmpdir(), "ffmpeg-"));
const archive = join(tmp, asset);
writeFileSync(archive, Buffer.from(await res.arrayBuffer()));
console.log(`Downloaded ${(statSync(archive).size / 1048576).toFixed(0)} MB, extracting…`);

// `tar` can extract both .zip and .tar.xz (it ships with Windows 10+, macOS and Linux)
execFileSync("tar", ["-xf", archive, "-C", tmp], { stdio: "inherit" });
install(tmp);
rmSync(tmp, { recursive: true, force: true });
console.log("Done. FFmpeg will be bundled with the app.");
