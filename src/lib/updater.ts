// Auto-update from GitHub Releases. The app downloads `latest.json` from the latest
// release (see plugins.updater in src-tauri/tauri.conf.json), compares versions, and
// verifies the download's signature with the public key before installing.

import { inTauri } from "@/lib/api";

export interface AvailableUpdate {
  version: string;
  currentVersion: string;
  /** Release notes (the GitHub release text) */
  notes?: string;
  date?: string;
  /** Download, install and restart. onProgress gets 0..1 (or null if size unknown). */
  install: (onProgress: (fraction: number | null) => void) => Promise<void>;
}

/** The running app's version, e.g. "0.2.0" */
export async function appVersion(): Promise<string> {
  if (!inTauri()) return "0.0.0-dev";
  const { getVersion } = await import("@tauri-apps/api/app");
  return getVersion();
}

/** Ask GitHub whether there's a newer version. Returns null when up to date. */
export async function checkForUpdate(): Promise<AvailableUpdate | null> {
  if (!inTauri()) return null;
  const { check } = await import("@tauri-apps/plugin-updater");
  const update = await check();
  if (!update) return null;
  return {
    version: update.version,
    currentVersion: update.currentVersion,
    notes: update.body ?? undefined,
    date: update.date ?? undefined,
    install: async (onProgress) => {
      let total = 0;
      let downloaded = 0;
      await update.downloadAndInstall((e) => {
        if (e.event === "Started") {
          total = e.data.contentLength ?? 0;
          onProgress(total ? 0 : null);
        } else if (e.event === "Progress") {
          downloaded += e.data.chunkLength;
          onProgress(total ? downloaded / total : null);
        } else if (e.event === "Finished") onProgress(1);
      });
      // On Windows the installer closes the app itself; elsewhere restart into the new version
      const { relaunch } = await import("@tauri-apps/plugin-process");
      await relaunch();
    },
  };
}
