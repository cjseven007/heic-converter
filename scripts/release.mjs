#!/usr/bin/env node
// Make a release: bump the version everywhere, move the "Unreleased" changelog notes
// under the new version, commit, create an annotated git tag with those notes, and push.
// Pushing the tag starts .github/workflows/release.yml, which builds the installers and
// publishes the GitHub release; installed apps then offer the update.
//
//   npm run release -- patch          # 0.1.0 -> 0.1.1
//   npm run release -- minor          # 0.1.0 -> 0.2.0
//   npm run release -- major          # 0.1.0 -> 1.0.0
//   npm run release -- 1.2.3          # exact version
//   npm run release -- minor --dry-run   # show what would happen, change nothing
//   npm run release -- minor --no-push   # commit + tag locally only

import { execFileSync } from "node:child_process";
import { readFileSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const args = process.argv.slice(2);
const dryRun = args.includes("--dry-run");
const push = !args.includes("--no-push");
const bump = args.find((a) => !a.startsWith("--"));

const git = (...a) => execFileSync("git", a, { cwd: root, encoding: "utf8" }).trim();
const fail = (msg) => {
  console.error(`\n✖ ${msg}`);
  process.exit(1);
};
const file = (p) => join(root, p);

if (!bump) fail("Say which version: patch, minor, major or e.g. 1.2.3");

// ---- Safety checks
if (!dryRun && git("status", "--porcelain")) fail("Commit or stash your changes first (git status isn't clean).");
const branch = git("rev-parse", "--abbrev-ref", "HEAD");
if (branch !== "main" && !dryRun) fail(`Releases are made from "main" (you're on "${branch}").`);

// ---- Work out the new version
const pkg = JSON.parse(readFileSync(file("package.json"), "utf8"));
const current = pkg.version;
const m = current.match(/^(\d+)\.(\d+)\.(\d+)$/);
if (!m) fail(`Can't read current version "${current}" in package.json`);
const [maj, min, pat] = m.slice(1).map(Number);
const next =
  bump === "major" ? `${maj + 1}.0.0` : bump === "minor" ? `${maj}.${min + 1}.0` : bump === "patch" ? `${maj}.${min}.${pat + 1}` : bump;
if (!/^\d+\.\d+\.\d+(-[0-9A-Za-z.-]+)?$/.test(next)) fail(`"${next}" isn't a version like 1.2.3`);
const tag = `v${next}`;
if (git("tag", "--list", tag)) fail(`Tag ${tag} already exists.`);

// ---- Release notes from CHANGELOG.md "## [Unreleased]"
const changelogPath = file("CHANGELOG.md");
const lines = readFileSync(changelogPath, "utf8").split(/\r?\n/);
const start = lines.findIndex((l) => /^## \[Unreleased\]/i.test(l));
if (start < 0) fail('CHANGELOG.md needs a "## [Unreleased]" heading.');
let end = lines.findIndex((l, i) => i > start && /^## \[/.test(l));
if (end < 0) end = lines.length;
const notes = lines.slice(start + 1, end).join("\n").trim();
if (!notes) fail('CHANGELOG.md has nothing under "## [Unreleased]". Write what changed first.');
const today = new Date().toISOString().slice(0, 10);
const newChangelog = [
  ...lines.slice(0, start + 1),
  "",
  `## [${next}] - ${today}`,
  "",
  notes,
  "",
  ...lines.slice(end),
].join("\n");

console.log(`Release ${current} → ${next} (${tag})\n\nNotes:\n${notes}\n`);
if (dryRun) {
  console.log("Dry run: nothing changed.");
  process.exit(0);
}

// ---- Bump versions: package.json, tauri.conf.json, Cargo.toml, Cargo.lock
pkg.version = next;
writeFileSync(file("package.json"), JSON.stringify(pkg, null, 2) + "\n");

const confPath = file("src-tauri/tauri.conf.json");
const conf = JSON.parse(readFileSync(confPath, "utf8"));
conf.version = next;
writeFileSync(confPath, JSON.stringify(conf, null, 2) + "\n");

const cargoPath = file("src-tauri/Cargo.toml");
const cargo = readFileSync(cargoPath, "utf8");
const crateName = cargo.match(/^\[package\][\s\S]*?^name\s*=\s*"([^"]+)"/m)?.[1];
writeFileSync(cargoPath, cargo.replace(/^(\[package\][\s\S]*?^version\s*=\s*")[^"]+(")/m, `$1${next}$2`));

const lockPath = file("src-tauri/Cargo.lock");
try {
  const lock = readFileSync(lockPath, "utf8");
  writeFileSync(
    lockPath,
    lock.replace(new RegExp(`(name = "${crateName}"\\nversion = ")[^"]+(")`), `$1${next}$2`)
  );
} catch {
  /* no lockfile yet */
}

writeFileSync(changelogPath, newChangelog);

// ---- Commit, tag (the tag message = release notes), push
const changed = ["package.json", "src-tauri/tauri.conf.json", "src-tauri/Cargo.toml", "src-tauri/Cargo.lock", "CHANGELOG.md"];
git("add", ...changed);
git("commit", "-m", `Release ${tag}`);
git("tag", "-a", tag, "-m", `${tag}\n\n${notes}`);
console.log(`✔ Committed and tagged ${tag}`);

if (push) {
  try {
    git("push", "origin", "HEAD");
    git("push", "origin", tag);
    console.log(`✔ Pushed. GitHub Actions is now building ${tag}: see the Actions tab.`);
  } catch {
    fail(`Committed and tagged locally, but pushing failed (see above).\nFix it, then run: git push origin HEAD && git push origin ${tag}`);
  }
} else {
  console.log(`Not pushed. When ready: git push origin HEAD && git push origin ${tag}`);
}
