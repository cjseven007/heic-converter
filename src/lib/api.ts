// The only file that talks to Rust. Every function has a mock fallback so you can
// build the UI in a normal browser with `npm run dev` (no Rust compile needed).

import { Channel, convertFileSrc, invoke, isTauri } from "@tauri-apps/api/core";
import type {
  ConvertEvent,
  ConvertOptions,
  FfmpegStatus,
  VideoInfo,
  VideoOptions,
  PhotoInfo,
  ScanMode,
  ScanResult,
  SimilarEvent,
  SimilarGroup,
  SimilarOptions,
  TrashResult,
} from "./types";

export const inTauri = () => typeof window !== "undefined" && isTauri();

/** Thumbnail size the grid uses. Must match GRID_SIZE in src-tauri/src/imaging/mod.rs
 *  (that size is cached on disk; other sizes are generated on demand). */
export const GRID_SIZE = 320;
/** Size for the viewer at "fit to window" */
export const VIEWER_SIZE = 2048;

// Linux file dialogs match extensions case-sensitively, and iPhones use ".HEIC"
const withUpper = (exts: string[]) => exts.flatMap((e) => [e, e.toUpperCase()]);
const HEIC_EXTS = withUpper(["heic", "heif", "hif", "mov", "mp4", "m4v"]);
const IMAGE_EXTS = withUpper(["heic", "heif", "hif", "jpg", "jpeg", "png", "webp", "gif", "bmp", "tif", "tiff"]);

/** Open the native file picker. Returns absolute paths. */
export async function pickFiles(mode: ScanMode): Promise<string[]> {
  if (!inTauri()) return mockPaths();
  const { open } = await import("@tauri-apps/plugin-dialog");
  const result = await open({
    multiple: true,
    filters: [
      mode === "convert"
        ? { name: "iPhone photos and videos", extensions: HEIC_EXTS }
        : { name: "Images", extensions: IMAGE_EXTS },
      { name: "All files", extensions: ["*"] },
    ],
  });
  return result ?? [];
}

/** Open the native folder picker. */
export async function pickFolder(): Promise<string | null> {
  if (!inTauri()) return "/mock/folder";
  const { open } = await import("@tauri-apps/plugin-dialog");
  return open({ directory: true, multiple: false });
}

/** Expand files/folders: usable files go in `photos` (convert tab: HEIC only;
 *  similar tab: any supported image), everything else in `skipped`. */
export async function scanPaths(paths: string[], mode: ScanMode): Promise<ScanResult> {
  if (!inTauri()) return mockScan(mode);
  return invoke<ScanResult>("scan_paths", { paths, mode });
}

/**
 * URL for an image of a photo. Rust serves these through a custom "preview" protocol,
 * because the webview can't decode HEIC itself on Windows/Linux.
 * size = longest side in px; 0 = full resolution.
 * convertFileSrc handles the platform differences (preview://... vs http://preview.localhost/...).
 */
export function previewUrl(photoId: string, size = GRID_SIZE): string {
  if (!inTauri()) return mockThumb(photoId);
  return `${convertFileSrc(photoId, "preview")}?size=${size}`;
}

/** Start a conversion job (photos and videos). Progress is streamed through onEvent. */
export async function convertPhotos(
  photoIds: string[],
  options: ConvertOptions,
  videoOptions: VideoOptions,
  onEvent: (e: ConvertEvent) => void
): Promise<void> {
  if (!inTauri()) return mockConvert(photoIds, options, onEvent);
  const channel = new Channel<ConvertEvent>();
  channel.onmessage = onEvent;
  await invoke("convert_photos", { photoIds, options, videoOptions, onEvent: channel });
}

/** URL the <video> element plays from (streams with seeking support). */
export function mediaUrl(path: string): string {
  if (!inTauri()) return MOCK_VIDEO;
  return convertFileSrc(path, "media");
}

/** Is the bundled FFmpeg there, and which H.264 encoder does it have? */
export async function getFfmpegStatus(): Promise<FfmpegStatus> {
  if (!inTauri()) return { available: true, h264Encoder: "libopenh264" };
  return invoke<FfmpegStatus>("ffmpeg_status");
}

/** Duration, resolution, codec, HDR, camera and location of a video. */
export async function getVideoInfo(photoId: string): Promise<VideoInfo> {
  if (!inTauri()) return mockVideoInfo();
  return invoke<VideoInfo>("get_video_info", { photoId });
}

/** Make (or reuse) a playable H.264 copy of a video the webview can't play.
 *  Returns its path; play it with mediaUrl(). */
export async function prepareVideoPreview(photoId: string): Promise<string> {
  if (!inTauri()) {
    await new Promise((r) => setTimeout(r, 800));
    return MOCK_VIDEO;
  }
  return invoke<string>("prepare_video_preview", { photoId });
}

/** Stop a running conversion. Photos already in progress finish; the rest are skipped. */
export async function cancelConversion(): Promise<void> {
  if (!inTauri()) {
    mockCancel.convert = true;
    return;
  }
  await invoke("cancel_conversion");
}

/** Stop the "Find similar" analysis. */
export async function cancelSimilar(): Promise<void> {
  if (!inTauri()) {
    mockCancel.similar = true;
    return;
  }
  await invoke("cancel_similar");
}

/** Camera details for the viewer's info panel (reads headers only; fast). */
export async function getPhotoInfo(photoId: string): Promise<PhotoInfo> {
  if (!inTauri()) return mockInfo();
  return invoke<PhotoInfo>("get_photo_info", { photoId });
}

/** Analyse photos (cached ones are instant) and group near-duplicate shots. */
export async function findSimilar(
  photoIds: string[],
  options: SimilarOptions,
  onEvent: (e: SimilarEvent) => void
): Promise<void> {
  if (!inTauri()) return mockFindSimilar(photoIds, onEvent);
  const channel = new Channel<SimilarEvent>();
  channel.onmessage = onEvent;
  await invoke("find_similar", { photoIds, options, onEvent: channel });
}

/** Move photos (and their Live Photo videos) to the OS trash / recycle bin. */
export async function trashPhotos(photoIds: string[], includeLiveVideos: boolean): Promise<TrashResult> {
  if (!inTauri()) return { trashed: photoIds, failed: [], canUndo: true };
  return invoke<TrashResult>("trash_photos", { photoIds, includeLiveVideos });
}

/** Undo a trash: put the files back. Returns how many were restored. */
export async function restorePhotos(paths: string[]): Promise<number> {
  if (!inTauri()) return paths.length;
  return invoke<number>("restore_photos", { paths });
}

/** Open the file manager with this file selected. */
export async function revealInFolder(path: string): Promise<void> {
  if (!inTauri()) return;
  const { revealItemInDir } = await import("@tauri-apps/plugin-opener");
  await revealItemInDir(path);
}

/** Open a web link in the default browser. */
export async function openExternal(url: string): Promise<void> {
  if (!inTauri()) {
    window.open(url, "_blank");
    return;
  }
  const { openUrl } = await import("@tauri-apps/plugin-opener");
  await openUrl(url);
}

/** Subscribe to files dragged onto the window. Returns an unsubscribe function. */
export async function onFileDrop(handlers: {
  onHover: (hovering: boolean) => void;
  onDrop: (paths: string[]) => void;
}): Promise<() => void> {
  if (!inTauri()) return () => {};
  const { getCurrentWebview } = await import("@tauri-apps/api/webview");
  return getCurrentWebview().onDragDropEvent((e) => {
    const p = e.payload;
    if (p.type === "enter" || p.type === "over") handlers.onHover(true);
    else if (p.type === "leave") handlers.onHover(false);
    else if (p.type === "drop") {
      handlers.onHover(false);
      handlers.onDrop(p.paths);
    }
  });
}

// ---------------------------------------------------------------------------
// Browser mocks (only used when not running inside Tauri)
// ---------------------------------------------------------------------------

function mockPaths() {
  return ["/mock/folder"];
}

const mockCancel = { convert: false, similar: false };

function mockScan(mode: ScanMode): ScanResult {
  const image = { kind: "image" as const, livePhoto: false };
  const heic = Array.from({ length: 30 }, (_, i) => ({
    ...image,
    id: `/mock/IMG_${1000 + i}.HEIC`,
    name: `IMG_${1000 + i}.HEIC`,
    ext: "heic",
    sizeBytes: 1_500_000 + ((i * 377_000) % 2_500_000),
  }));
  const others = [
    { ...image, id: "/mock/Screenshot_2001.PNG", name: "Screenshot_2001.PNG", ext: "png", sizeBytes: 900_000 },
    { ...image, id: "/mock/edited_2002.JPG", name: "edited_2002.JPG", ext: "jpg", sizeBytes: 1_100_000 },
  ];
  const videos = [
    { id: "/mock/IMG_1003.MOV", name: "IMG_1003.MOV", ext: "mov", sizeBytes: 3_200_000, kind: "video" as const, livePhoto: true, durationMs: 2_800 },
    { id: "/mock/IMG_3001.MOV", name: "IMG_3001.MOV", ext: "mov", sizeBytes: 48_000_000, kind: "video" as const, livePhoto: false, durationMs: 37_400 },
    { id: "/mock/IMG_3002.MOV", name: "IMG_3002.MOV", ext: "mov", sizeBytes: 130_000_000, kind: "video" as const, livePhoto: false, durationMs: 125_000 },
  ];
  const skipped = [
    ...(mode === "similar"
      ? videos.map((v) => ({ name: v.name, reason: v.livePhoto ? "Live Photo video" : "Video (use the Convert tab)", sizeBytes: v.sizeBytes }))
      : []),
    { name: "notes.txt", reason: "Not an image (.txt)", sizeBytes: 1_200 },
    ...(mode === "convert"
      ? others.map((o) => ({ name: o.name, reason: `${o.ext.toUpperCase()} image, not HEIC`, sizeBytes: o.sizeBytes }))
      : []),
  ].map((s) => ({ ...s, path: `/mock/${s.name}` }));
  return { photos: mode === "convert" ? [...heic, ...videos] : [...heic, ...others], skipped };
}

// Browser mock: an empty video, so the player shows its "can't play" state
const MOCK_VIDEO = "data:video/mp4;base64,";

function mockVideoInfo(): VideoInfo {
  return {
    durationMs: 37_400,
    width: 1080,
    height: 1920,
    fps: 30,
    codec: "hevc",
    bitrateKbps: 9_800,
    hasAudio: true,
    hdr: "HLG",
    rotation: -90,
    created: "2026-04-06T20:32:51+0800",
    camera: "Apple iPhone 15",
    latitude: 3.1319,
    longitude: 101.6841,
  };
}

/** Photos in the same "burst" get similar colours in the mock thumbnails */
function mockThumb(id: string) {
  const n = Number(id.match(/(\d+)\.\w+$/)?.[1] ?? 0);
  const burst = Math.floor(n / 4);
  const h = (burst * 47) % 360;
  const blur = n % 4 === 1 ? 0 : 2 + (n % 4);
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="300" height="400">
    <defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1">
      <stop offset="0" stop-color="hsl(${h},70%,75%)"/><stop offset="1" stop-color="hsl(${(h + 60) % 360},70%,50%)"/>
    </linearGradient><filter id="b"><feGaussianBlur stdDeviation="${blur}"/></filter></defs>
    <rect width="300" height="400" fill="url(#g)"/>
    <circle cx="${140 + (n % 4) * 6}" cy="200" r="70" fill="white" fill-opacity="0.8" filter="url(#b)"/></svg>`;
  return `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;
}

function mockInfo(): PhotoInfo {
  return {
    width: 4284,
    height: 5712,
    sizeBytes: 2_884_116,
    takenAt: "2026-04-06 20:32:51",
    camera: "Apple iPhone 15",
    lens: "iPhone 15 back dual wide camera 5.96mm f/1.6",
    focalLength: "5.96 mm",
    aperture: "f/1.6",
    exposure: "1/50 s",
    iso: "125",
    latitude: 3.1319,
    longitude: 101.6841,
  };
}

async function mockFindSimilar(ids: string[], onEvent: (e: SimilarEvent) => void) {
  mockCancel.similar = false;
  for (let i = 1; i <= ids.length; i++) {
    if (i % 5 === 0) await new Promise((r) => setTimeout(r, 40));
    if (mockCancel.similar) return onEvent({ event: "cancelled" });
    onEvent({ event: "progress", data: { done: i, total: ids.length } });
  }
  const groups: SimilarGroup[] = [];
  for (let start = 0; start + 2 < ids.length; start += 4) {
    const members = ids.slice(start, start + 3 + ((start / 4) % 2));
    groups.push({
      photos: members.map((id, j) => ({ id, sharpness: j === 1 ? 1 : 0.4 + j * 0.1, takenAtMs: j * 700 })),
      bestId: members[1],
      spanSeconds: (members.length - 1) * 0.7,
    });
  }
  onEvent({ event: "finished", data: { groups, failed: 0 } });
}

async function mockConvert(ids: string[], options: ConvertOptions, onEvent: (e: ConvertEvent) => void) {
  onEvent({ event: "started", data: { total: ids.length } });
  mockCancel.convert = false;
  const ext = options.format === "jpeg" ? "jpg" : options.format;
  let done = 0;
  for (const id of ids) {
    if (/\.mov$/i.test(id)) {
      for (let f = 0.1; f < 1; f += 0.1) {
        await new Promise((r) => setTimeout(r, 120));
        if (mockCancel.convert) break;
        onEvent({ event: "fileProgress", data: { photoId: id, fraction: f } });
      }
    } else await new Promise((r) => setTimeout(r, 120));
    if (mockCancel.convert) {
      return onEvent({ event: "finished", data: { ok: done, failed: 0, cancelled: ids.length - done } });
    }
    done++;
    onEvent({
      event: "fileDone",
      data: {
        photoId: id,
        outputPath: id.replace(/\.\w+$/, /\.mov$/i.test(id) ? ".mp4" : `.${ext}`),
        outputBytes: options.sizeMode === "targetSize" ? options.targetSizeKb * 1024 * 0.97 : 600_000,
        qualityUsed: options.quality,
      },
    });
  }
  onEvent({ event: "finished", data: { ok: ids.length, failed: 0, cancelled: 0 } });
}
