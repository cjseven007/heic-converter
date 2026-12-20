// Shared types. Keep these in sync with the Rust structs in src-tauri/src/lib.rs
// (Rust uses #[serde(rename_all = "camelCase")] so field names match).

export type OutputFormat = "jpeg" | "png" | "webp";
export type SizeMode = "quality" | "targetSize" | "maxDimension";
export type MetadataMode = "keepAll" | "keepBasic" | "stripGps" | "stripAll";

export interface Photo {
  /** Absolute path; also used as the id */
  id: string;
  name: string;
  /** Lowercase file extension, e.g. "heic" */
  ext: string;
  sizeBytes: number;
  kind: "image" | "video";
  /** The short video half of an iPhone Live Photo (IMG_1234.MOV next to IMG_1234.HEIC) */
  livePhoto: boolean;
  /** Videos only */
  durationMs?: number;
}

export interface ConvertOptions {
  format: OutputFormat;
  sizeMode: SizeMode;
  /** 1-100, used when sizeMode = "quality" */
  quality: number;
  /** Used when sizeMode = "targetSize" */
  targetSizeKb: number;
  /** Long edge in px, used when sizeMode = "maxDimension" */
  maxDimension: number;
  metadata: MetadataMode;
  /** Convert Display P3 -> sRGB so colours look right on Android */
  toSrgb: boolean;
  /** null = save next to the original */
  outputDir: string | null;
}

export interface ConvertResult {
  photoId: string;
  outputPath?: string;
  outputBytes?: number;
  qualityUsed?: number;
  error?: string;
}

/** Messages streamed from Rust over a Tauri Channel while converting */
export type ConvertEvent =
  | { event: "started"; data: { total: number } }
  | { event: "fileProgress"; data: { photoId: string; fraction: number } }
  | { event: "fileDone"; data: ConvertResult }
  | { event: "finished"; data: { ok: number; failed: number; cancelled: number } };

export const DEFAULT_OPTIONS: ConvertOptions = {
  format: "jpeg",
  sizeMode: "quality",
  quality: 85,
  targetSizeKb: 1024,
  maxDimension: 2048,
  metadata: "stripGps",
  toSrgb: true,
  outputDir: null,
};

export const PRESETS: { id: string; label: string; options: Partial<ConvertOptions> }[] = [
  { id: "whatsapp", label: "WhatsApp-friendly", options: { format: "jpeg", sizeMode: "maxDimension", maxDimension: 1600, quality: 80 } },
  { id: "email", label: "Email (< 500 KB)", options: { format: "jpeg", sizeMode: "targetSize", targetSizeKb: 500 } },
  { id: "max", label: "Max quality", options: { format: "jpeg", sizeMode: "quality", quality: 95, metadata: "keepAll" } },
  { id: "small-webp", label: "Smallest (WebP)", options: { format: "webp", sizeMode: "quality", quality: 75 } },
];

// ---- Scanning ---------------------------------------------------------------

/** Which tab is adding files: "convert" takes HEIC only, "similar" takes any image
 *  the app can decode (HEIC, JPEG, PNG, WebP, GIF, BMP, TIFF). */
export type ScanMode = "convert" | "similar";

export interface SkippedFile {
  path: string;
  name: string;
  /** e.g. "JPG image, not HEIC", "Live Photo video" */
  reason: string;
  sizeBytes: number;
}

export interface ScanResult {
  /** Files the tab can use */
  photos: Photo[];
  /** Everything else that was dropped or found in the folder */
  skipped: SkippedFile[];
}

// ---- Viewer -----------------------------------------------------------------

export interface PhotoInfo {
  width?: number;
  height?: number;
  sizeBytes: number;
  takenAt?: string;
  camera?: string;
  lens?: string;
  focalLength?: string;
  aperture?: string;
  exposure?: string;
  iso?: string;
  latitude?: number;
  longitude?: number;
}

// ---- Burst cleaner ----------------------------------------------------------

export interface SimilarOptions {
  /** Max differing bits (of 64) for two photos to count as the same shot */
  maxDistance: number;
  /** Only compare photos taken this close together; null = ignore time */
  windowSeconds: number | null;
}

export type Strictness = "loose" | "normal" | "strict";

export const STRICTNESS: Record<Strictness, { label: string; maxDistance: number; windowSeconds: number }> = {
  loose: { label: "Loose", maxDistance: 14, windowSeconds: 20 },
  normal: { label: "Normal", maxDistance: 10, windowSeconds: 8 },
  strict: { label: "Strict", maxDistance: 6, windowSeconds: 3 },
};

export interface GroupPhoto {
  id: string;
  /** Relative to the sharpest photo in the group (0..1) */
  sharpness: number;
  takenAtMs?: number;
}

export interface SimilarGroup {
  /** In capture order */
  photos: GroupPhoto[];
  bestId: string;
  spanSeconds: number;
}

export type SimilarEvent =
  | { event: "progress"; data: { done: number; total: number } }
  | { event: "finished"; data: { groups: SimilarGroup[]; failed: number } }
  | { event: "cancelled" };

export interface TrashResult {
  /** Every file moved to the trash, including Live Photo videos */
  trashed: string[];
  failed: { path: string; error: string }[];
  /** Undo works on Windows and Linux; on macOS use Finder's "Put Back" */
  canUndo: boolean;
}

// ---- Video ------------------------------------------------------------------

/** "fast": copy into MP4 (seconds, lossless, keeps HEVC/HDR).
 *  "compatible": re-encode to H.264 (plays on any phone/WhatsApp; slower). */
export type VideoMode = "fast" | "compatible";
export type VideoQuality = "high" | "medium" | "small";

export interface VideoOptions {
  mode: VideoMode;
  quality: VideoQuality;
  /** Short-side limit in Compatible mode (1080 = "1080p"); null = keep */
  maxShortSide: number | null;
}

export const DEFAULT_VIDEO_OPTIONS: VideoOptions = { mode: "fast", quality: "medium", maxShortSide: null };

export interface VideoInfo {
  durationMs: number;
  width: number;
  height: number;
  fps?: number;
  codec: string;
  bitrateKbps?: number;
  hasAudio: boolean;
  /** "HLG", "HDR10", "Dolby Vision" */
  hdr?: string;
  rotation: number;
  created?: string;
  camera?: string;
  latitude?: number;
  longitude?: number;
}

export interface FfmpegStatus {
  available: boolean;
  /** e.g. "libopenh264", "h264_mf", "h264_videotoolbox" */
  h264Encoder?: string;
}
