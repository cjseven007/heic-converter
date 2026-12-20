pub mod imaging;
pub mod video;

use std::{
    collections::{HashSet, VecDeque},
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
};

use rayon::prelude::*;
use serde::Serialize;
use tauri::{
    Manager, State,
    http::{Response, StatusCode, header},
    ipc::Channel,
};
use video::{VideoInfo, VideoOptions};

use crate::imaging::{
    ConvertOptions, GRID_SIZE,
    cache::Cache,
    info::PhotoInfo,
    similar::{SimilarGroup, SimilarOptions},
};

const HEIF_EXTS: &[&str] = &["heic", "heif", "hif"];
/// Formats the app can decode (used by "Find similar")
const DECODABLE_EXTS: &[&str] = &[
    "heic", "heif", "hif", "jpg", "jpeg", "png", "webp", "gif", "bmp", "tif", "tiff",
];
/// Image formats we recognise but can't decode yet
const UNSUPPORTED_IMAGE_EXTS: &[&str] = &[
    "avif", "dng", "cr2", "cr3", "nef", "arw", "raf", "orf", "rw2", "svg", "psd",
];
const VIDEO_EXTS: &[&str] = &["mov", "mp4", "m4v"];
/// Large viewer images kept in memory, so flipping back and forth is instant
const VIEWER_CACHE_MAX: usize = 12;

type ViewerCache = VecDeque<((PathBuf, u32), Arc<Vec<u8>>)>;

struct AppState {
    /// Files the user has added. Commands and the preview protocol only touch these,
    /// so the webview can't be used to read arbitrary files from disk.
    allowed: Mutex<HashSet<PathBuf>>,
    /// Grid thumbnails + burst-cleaner analysis, on disk
    cache: Arc<Cache>,
    viewer_cache: Mutex<ViewerCache>,
    /// Grid thumbnails and analysis (one per core). Separate from the viewer pool so
    /// opening a photo never waits behind dozens of thumbnails.
    grid_pool: Arc<rayon::ThreadPool>,
    viewer_pool: rayon::ThreadPool,
    /// Set by the Cancel buttons; checked before each photo is started
    cancel_convert: Arc<AtomicBool>,
    cancel_similar: Arc<AtomicBool>,
    /// Bundled FFmpeg (None if it couldn't be found: video features show an error)
    ffmpeg: Option<video::Tools>,
    /// ffprobe results, so each video is probed once
    video_info: Mutex<std::collections::HashMap<PathBuf, VideoInfo>>,
}

impl AppState {
    fn new(cache_dir: PathBuf) -> Self {
        let pool = |threads: usize, name: &'static str| {
            rayon::ThreadPoolBuilder::new()
                .num_threads(threads)
                .thread_name(move |i| format!("{name}-{i}"))
                .build()
                .expect("thread pool")
        };
        let cores = std::thread::available_parallelism().map_or(2, |n| n.get());
        Self {
            allowed: Default::default(),
            cache: Arc::new(Cache::new(cache_dir)),
            viewer_cache: Default::default(),
            grid_pool: Arc::new(pool(cores, "thumbs")),
            viewer_pool: pool(2, "viewer"),
            cancel_convert: Default::default(),
            cancel_similar: Default::default(),
            ffmpeg: video::find_tools(),
            video_info: Default::default(),
        }
    }

    fn tools(&self) -> Result<&video::Tools, String> {
        self.ffmpeg
            .as_ref()
            .ok_or_else(|| "FFmpeg wasn't found, so videos can't be processed. See README: run `npm run fetch-ffmpeg`.".into())
    }

    /// Probe a video once and remember the result.
    fn video_info(&self, path: &Path) -> Result<VideoInfo, String> {
        if let Some(i) = self
            .video_info
            .lock()
            .ok()
            .and_then(|m| m.get(path).cloned())
        {
            return Ok(i);
        }
        let info = video::probe(self.tools()?, path)?;
        if let Ok(mut m) = self.video_info.lock() {
            m.insert(path.to_path_buf(), info.clone());
        }
        Ok(info)
    }

    fn is_allowed(&self, path: &Path) -> bool {
        self.allowed
            .lock()
            .map(|a| a.contains(path))
            .unwrap_or(false)
    }
}

// ---- Types shared with src/lib/types.ts -----------------------------------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Photo {
    id: String,
    name: String,
    ext: String,
    size_bytes: u64,
    /// "image" or "video"
    kind: &'static str,
    /// The short video half of an iPhone Live Photo (IMG_1234.MOV next to IMG_1234.HEIC)
    live_photo: bool,
    /// Videos only (when FFmpeg is available)
    #[serde(skip_serializing_if = "Option::is_none")]
    duration_ms: Option<u64>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SkippedFile {
    path: String,
    name: String,
    reason: String,
    size_bytes: u64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ScanResult {
    photos: Vec<Photo>,
    skipped: Vec<SkippedFile>,
}

#[derive(Serialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
struct ConvertResult {
    photo_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    output_path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    output_bytes: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    quality_used: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
}

#[derive(Serialize, Clone)]
#[serde(tag = "event", content = "data", rename_all = "camelCase")]
enum ConvertEvent {
    Started {
        total: usize,
    },
    /// Progress of a long job (videos), 0..1.
    /// rename_all on the enum only renames variant names, not fields: needed here so
    /// the frontend gets `photoId`, not `photo_id`.
    #[serde(rename_all = "camelCase")]
    FileProgress {
        photo_id: String,
        fraction: f32,
    },
    FileDone(ConvertResult),
    Finished {
        ok: usize,
        failed: usize,
        /// Photos never started because the user pressed Cancel
        cancelled: usize,
    },
}

#[derive(Serialize, Clone)]
#[serde(tag = "event", content = "data", rename_all = "camelCase")]
enum SimilarEvent {
    Progress {
        done: usize,
        total: usize,
    },
    Finished {
        groups: Vec<SimilarGroup>,
        failed: usize,
    },
    Cancelled,
}

/// Which tab is adding files: the converter only takes HEIC, "Find similar" takes
/// any image the app can decode.
#[derive(serde::Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
enum ScanMode {
    Convert,
    Similar,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct TrashFailure {
    path: String,
    error: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct TrashResult {
    /// Every file moved to the trash (photos and their Live Photo videos)
    trashed: Vec<String>,
    failed: Vec<TrashFailure>,
    /// Restoring from the app works on Windows and Linux (macOS: Finder → Put Back)
    can_undo: bool,
}

// ---- Scanning -----------------------------------------------------------------

fn ext_of(path: &Path) -> String {
    path.extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default()
}

fn is_video(path: &Path) -> bool {
    VIDEO_EXTS.contains(&ext_of(path).as_str())
}

fn accepts(mode: ScanMode, path: &Path) -> bool {
    let ext = ext_of(path);
    match mode {
        ScanMode::Convert => {
            HEIF_EXTS.contains(&ext.as_str()) || VIDEO_EXTS.contains(&ext.as_str())
        }
        ScanMode::Similar => DECODABLE_EXTS.contains(&ext.as_str()),
    }
}

fn collect(path: &Path, out: &mut Vec<PathBuf>) {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy())
        .unwrap_or_default();
    // Hidden files and OS clutter (.DS_Store, Thumbs.db, desktop.ini) aren't worth listing
    if name.starts_with('.')
        || name.eq_ignore_ascii_case("thumbs.db")
        || name.eq_ignore_ascii_case("desktop.ini")
    {
        return;
    }
    if path.is_dir() {
        if let Ok(entries) = fs::read_dir(path) {
            let mut entries: Vec<_> = entries.flatten().map(|e| e.path()).collect();
            entries.sort();
            for p in entries {
                collect(&p, out);
            }
        }
    } else if path.is_file() {
        out.push(path.to_path_buf());
    }
}

/// Why a file was left out, in words for the UI.
fn skip_reason(path: &Path, image_stems: &HashSet<PathBuf>, mode: ScanMode) -> String {
    let ext = ext_of(path);
    if VIDEO_EXTS.contains(&ext.as_str()) && image_stems.contains(&path.with_extension("")) {
        "Live Photo video".into()
    } else if mode == ScanMode::Convert && DECODABLE_EXTS.contains(&ext.as_str()) {
        format!("{} image, not HEIC", ext.to_uppercase())
    } else if UNSUPPORTED_IMAGE_EXTS.contains(&ext.as_str()) {
        format!("{} isn't supported yet", ext.to_uppercase())
    } else if VIDEO_EXTS.contains(&ext.as_str()) {
        "Video (use the Convert tab)".into()
    } else if ext.is_empty() {
        "Not an image".into()
    } else {
        format!("Not an image (.{ext})")
    }
}

/// Expand dropped/picked files and folders. Files the tab can use are returned in
/// `photos` (Convert: HEIC photos and MOV/MP4 videos; Similar: any decodable image);
/// every other file is returned in `skipped` with a reason.
#[tauri::command]
async fn scan_paths(
    paths: Vec<String>,
    mode: ScanMode,
    state: State<'_, AppState>,
) -> Result<ScanResult, String> {
    let mut files = Vec::new();
    for p in &paths {
        collect(Path::new(p), &mut files);
    }
    let image_stems: HashSet<PathBuf> = files
        .iter()
        .filter(|p| DECODABLE_EXTS.contains(&ext_of(p).as_str()))
        .map(|p| p.with_extension(""))
        .collect();

    let mut allowed = state.allowed.lock().map_err(|e| e.to_string())?;
    let mut photos = Vec::new();
    let mut skipped = Vec::new();
    for path in files {
        let size_bytes = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        if accepts(mode, &path) {
            allowed.insert(path.clone());
            let video = is_video(&path);
            photos.push(Photo {
                id: path.to_string_lossy().into_owned(),
                name,
                ext: ext_of(&path),
                size_bytes,
                kind: if video { "video" } else { "image" },
                live_photo: video && image_stems.contains(&path.with_extension("")),
                duration_ms: None,
            });
        } else {
            skipped.push(SkippedFile {
                reason: skip_reason(&path, &image_stems, mode),
                path: path.to_string_lossy().into_owned(),
                name,
                size_bytes,
            });
        }
    }
    drop(allowed);

    // Durations for the grid's badges (ffprobe, in parallel; cached for later)
    if state.ffmpeg.is_some() {
        let st = &*state;
        let durations: Vec<Option<u64>> = state.grid_pool.install(|| {
            photos
                .par_iter()
                .map(|p| {
                    (p.kind == "video")
                        .then(|| st.video_info(Path::new(&p.id)).ok().map(|i| i.duration_ms))
                        .flatten()
                })
                .collect()
        });
        for (p, d) in photos.iter_mut().zip(durations) {
            p.duration_ms = d;
        }
    }
    Ok(ScanResult { photos, skipped })
}

// ---- Converting -------------------------------------------------------------

/// Convert photos in parallel (one per CPU core), streaming a result per file.
#[tauri::command]
async fn convert_photos(
    photo_ids: Vec<String>,
    options: ConvertOptions,
    video_options: VideoOptions,
    on_event: Channel<ConvertEvent>,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let allowed = state.allowed.lock().map_err(|e| e.to_string())?.clone();
    // Photos run in parallel; videos run one at a time afterwards (FFmpeg already
    // uses every core for one video).
    let (video_ids, photo_ids): (Vec<String>, Vec<String>) = photo_ids
        .into_iter()
        .partition(|id| is_video(Path::new(id)));
    let tools = state.ffmpeg.clone();
    let infos: Vec<Result<VideoInfo, String>> = video_ids
        .iter()
        .map(|id| state.video_info(Path::new(id)))
        .collect();
    let total = photo_ids.len() + video_ids.len();
    let cancel = state.cancel_convert.clone();
    cancel.store(false, Ordering::Relaxed);
    on_event
        .send(ConvertEvent::Started { total })
        .map_err(|e| e.to_string())?;

    // Image work is CPU-heavy: run it off the async runtime so the app stays responsive.
    let (failed, cancelled) = tauri::async_runtime::spawn_blocking(move || {
        let failed = AtomicUsize::new(0);
        let cancelled = AtomicUsize::new(0);
        photo_ids.par_iter().for_each(|id| {
            // Photos already being converted finish (a few seconds at most);
            // the rest are skipped.
            if cancel.load(Ordering::Relaxed) {
                cancelled.fetch_add(1, Ordering::Relaxed);
                return;
            }
            let path = PathBuf::from(id);
            let result = if allowed.contains(&path) {
                imaging::convert_file(&path, &options)
            } else {
                Err("file wasn't added to the app".into())
            };
            let event = match result {
                Ok(c) => {
                    log::info!(
                        "{id} -> {} ({}x{})",
                        c.output_path.display(),
                        c.width,
                        c.height
                    );
                    ConvertResult {
                        photo_id: id.clone(),
                        output_path: Some(c.output_path.to_string_lossy().into_owned()),
                        output_bytes: Some(c.output_bytes),
                        quality_used: c.quality,
                        error: None,
                    }
                }
                Err(e) => {
                    log::warn!("{id}: {e}");
                    failed.fetch_add(1, Ordering::Relaxed);
                    ConvertResult {
                        photo_id: id.clone(),
                        error: Some(e),
                        ..Default::default()
                    }
                }
            };
            let _ = on_event.send(ConvertEvent::FileDone(event));
        });

        for (id, info) in video_ids.iter().zip(infos) {
            if cancel.load(Ordering::Relaxed) {
                cancelled.fetch_add(1, Ordering::Relaxed);
                continue;
            }
            let path = PathBuf::from(id);
            let mut last_sent = -1.0f32;
            let mut progress = |f: f32| {
                // Don't flood the UI: send every 1%
                if f - last_sent >= 0.01 || f >= 1.0 {
                    last_sent = f;
                    let _ = on_event.send(ConvertEvent::FileProgress {
                        photo_id: id.clone(),
                        fraction: f,
                    });
                }
            };
            let result = match (&tools, info) {
                _ if !allowed.contains(&path) => Err("file wasn't added to the app".to_string()),
                (None, _) => Err("FFmpeg wasn't found, so videos can't be converted".to_string()),
                (_, Err(e)) => Err(e),
                (Some(tools), Ok(info)) => video::convert(
                    tools,
                    &path,
                    &info,
                    &video_options,
                    options.metadata,
                    options.output_dir.as_deref().map(Path::new),
                    &cancel,
                    &mut progress,
                ),
            };
            let event = match result {
                Ok(v) => ConvertResult {
                    photo_id: id.clone(),
                    output_path: Some(v.output_path.to_string_lossy().into_owned()),
                    output_bytes: Some(v.output_bytes),
                    quality_used: None,
                    error: None,
                },
                Err(e) if e == "cancelled" => {
                    cancelled.fetch_add(1, Ordering::Relaxed);
                    continue;
                }
                Err(e) => {
                    log::warn!("{id}: {e}");
                    failed.fetch_add(1, Ordering::Relaxed);
                    ConvertResult {
                        photo_id: id.clone(),
                        error: Some(e),
                        ..Default::default()
                    }
                }
            };
            let _ = on_event.send(ConvertEvent::FileDone(event));
        }

        let (failed, cancelled) = (failed.into_inner(), cancelled.into_inner());
        let _ = on_event.send(ConvertEvent::Finished {
            ok: total - failed - cancelled,
            failed,
            cancelled,
        });
        (failed, cancelled)
    })
    .await
    .map_err(|e| e.to_string())?;

    log::info!(
        "converted {} of {total} ({cancelled} cancelled)",
        total - failed - cancelled
    );
    Ok(())
}

/// Stop the running conversion: photos in progress finish, a video in progress is
/// stopped (its partial file deleted), and the rest are skipped.
#[tauri::command]
fn cancel_conversion(state: State<'_, AppState>) {
    state.cancel_convert.store(true, Ordering::Relaxed);
}

/// Stop analysing photos for "Find similar".
#[tauri::command]
fn cancel_similar(state: State<'_, AppState>) {
    state.cancel_similar.store(true, Ordering::Relaxed);
}

// ---- Viewer -------------------------------------------------------------------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct FfmpegStatus {
    available: bool,
    /// H.264 encoder used by "Compatible" mode, e.g. "libopenh264"
    h264_encoder: Option<String>,
}

#[tauri::command]
async fn ffmpeg_status(state: State<'_, AppState>) -> Result<FfmpegStatus, String> {
    let tools = state.ffmpeg.clone();
    let encoder =
        tauri::async_runtime::spawn_blocking(move || tools.as_ref().and_then(video::h264_encoder))
            .await
            .map_err(|e| e.to_string())?;
    Ok(FfmpegStatus {
        available: state.ffmpeg.is_some(),
        h264_encoder: encoder.map(String::from),
    })
}

#[tauri::command]
async fn get_video_info(photo_id: String, state: State<'_, AppState>) -> Result<VideoInfo, String> {
    let path = PathBuf::from(&photo_id);
    if !state.is_allowed(&path) {
        return Err("file wasn't added to the app".into());
    }
    state.video_info(&path)
}

/// For videos the webview can't play (usually HEVC on Windows/Linux): make (or reuse)
/// a small H.264 copy in the cache and return its path, to play through media://.
#[tauri::command]
async fn prepare_video_preview(
    photo_id: String,
    state: State<'_, AppState>,
) -> Result<String, String> {
    let path = PathBuf::from(&photo_id);
    if !state.is_allowed(&path) {
        return Err("file wasn't added to the app".into());
    }
    let tools = state.tools()?.clone();
    let info = state.video_info(&path)?;
    let key = Cache::key(&path).ok_or("can't read file")?;
    let proxy = state.cache.proxy_path(&key);
    let proxy2 = proxy.clone();
    tauri::async_runtime::spawn_blocking(move || {
        video::preview_proxy(&tools, &path, &info, &proxy2)
    })
    .await
    .map_err(|e| e.to_string())??;
    if let Ok(mut allowed) = state.allowed.lock() {
        allowed.insert(proxy.clone());
    }
    Ok(proxy.to_string_lossy().into_owned())
}

#[tauri::command]
async fn get_photo_info(photo_id: String, state: State<'_, AppState>) -> Result<PhotoInfo, String> {
    let path = PathBuf::from(&photo_id);
    if !state.is_allowed(&path) {
        return Err("file wasn't added to the app".into());
    }
    tauri::async_runtime::spawn_blocking(move || imaging::info::photo_info(&path))
        .await
        .map_err(|e| e.to_string())?
}

// ---- Burst cleaner ------------------------------------------------------------

/// Analyse photos (cached ones are instant) and group near-duplicates.
#[tauri::command]
async fn find_similar(
    photo_ids: Vec<String>,
    options: SimilarOptions,
    on_event: Channel<SimilarEvent>,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let allowed = state.allowed.lock().map_err(|e| e.to_string())?.clone();
    let cache = state.cache.clone();
    let pool = state.grid_pool.clone();
    let total = photo_ids.len();
    let cancel = state.cancel_similar.clone();
    cancel.store(false, Ordering::Relaxed);

    tauri::async_runtime::spawn_blocking(move || {
        let done = AtomicUsize::new(0);
        let analysed: Vec<Option<(String, imaging::analysis::Analysis)>> = pool.install(|| {
            photo_ids
                .par_iter()
                .map(|id| {
                    if cancel.load(Ordering::Relaxed) {
                        return None;
                    }
                    let path = PathBuf::from(id);
                    let result = allowed
                        .contains(&path)
                        .then(|| imaging::analysis_for(&path, &cache))
                        .and_then(|r| r.map_err(|e| log::warn!("analyse {id}: {e}")).ok());
                    let n = done.fetch_add(1, Ordering::Relaxed) + 1;
                    let _ = on_event.send(SimilarEvent::Progress { done: n, total });
                    result.map(|a| (id.clone(), a))
                })
                .collect()
        });
        if cancel.load(Ordering::Relaxed) {
            let _ = on_event.send(SimilarEvent::Cancelled);
            return;
        }
        let failed = analysed.iter().filter(|a| a.is_none()).count();
        let items: Vec<_> = analysed.into_iter().flatten().collect();
        let groups = imaging::similar::group_similar(&items, options);
        let _ = on_event.send(SimilarEvent::Finished { groups, failed });
    })
    .await
    .map_err(|e| e.to_string())
}

/// The Live Photo video next to a photo (IMG_1234.HEIC -> IMG_1234.MOV), if any.
fn live_photo_video(photo: &Path) -> Option<PathBuf> {
    ["MOV", "mov", "Mov", "MP4", "mp4"]
        .iter()
        .map(|ext| photo.with_extension(ext))
        .find(|p| p.is_file())
}

/// Move photos (and optionally their Live Photo videos) to the OS trash / recycle bin.
#[tauri::command]
async fn trash_photos(
    photo_ids: Vec<String>,
    include_live_videos: bool,
    state: State<'_, AppState>,
) -> Result<TrashResult, String> {
    let mut targets = Vec::new();
    {
        let allowed = state.allowed.lock().map_err(|e| e.to_string())?;
        for id in &photo_ids {
            let path = PathBuf::from(id);
            if !allowed.contains(&path) {
                continue;
            }
            if include_live_videos && let Some(video) = live_photo_video(&path) {
                targets.push(video);
            }
            targets.push(path);
        }
    }

    let (trashed, failed) = tauri::async_runtime::spawn_blocking(move || {
        let mut trashed = Vec::new();
        let mut failed = Vec::new();
        for path in targets {
            match trash::delete(&path) {
                Ok(()) => trashed.push(path),
                Err(e) => failed.push(TrashFailure {
                    path: path.to_string_lossy().into_owned(),
                    error: e.to_string(),
                }),
            }
        }
        (trashed, failed)
    })
    .await
    .map_err(|e| e.to_string())?;

    if let Ok(mut allowed) = state.allowed.lock() {
        for p in &trashed {
            allowed.remove(p);
        }
    }
    log::info!(
        "moved {} files to the trash ({} failed)",
        trashed.len(),
        failed.len()
    );
    Ok(TrashResult {
        trashed: trashed
            .iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect(),
        failed,
        can_undo: cfg!(any(windows, all(unix, not(target_os = "macos")))),
    })
}

/// Undo: put trashed files back where they were.
#[tauri::command]
async fn restore_photos(paths: Vec<String>, state: State<'_, AppState>) -> Result<usize, String> {
    let wanted: HashSet<PathBuf> = paths.iter().map(PathBuf::from).collect();
    let restored = tauri::async_runtime::spawn_blocking(move || restore_from_trash(&wanted))
        .await
        .map_err(|e| e.to_string())??;
    if let Ok(mut allowed) = state.allowed.lock() {
        allowed.extend(restored.iter().cloned());
    }
    Ok(restored.len())
}

#[cfg(any(windows, all(unix, not(target_os = "macos"))))]
fn restore_from_trash(wanted: &HashSet<PathBuf>) -> Result<Vec<PathBuf>, String> {
    let mut items = trash::os_limited::list().map_err(|e| e.to_string())?;
    // If the same path was trashed more than once, restore the most recent copy
    items.sort_by_key(|i| std::cmp::Reverse(i.time_deleted));
    let mut seen = HashSet::new();
    let items: Vec<_> = items
        .into_iter()
        .filter(|i| wanted.contains(&i.original_path()) && seen.insert(i.original_path()))
        .collect();
    let restored: Vec<PathBuf> = items.iter().map(|i| i.original_path()).collect();
    trash::os_limited::restore_all(items).map_err(|e| e.to_string())?;
    Ok(restored)
}

#[cfg(not(any(windows, all(unix, not(target_os = "macos")))))]
fn restore_from_trash(_wanted: &HashSet<PathBuf>) -> Result<Vec<PathBuf>, String> {
    Err("Undo isn't available on macOS. Open the Trash in Finder and use Put Back.".into())
}

// ---- preview:// protocol ----------------------------------------------------
// The webview can't display HEIC on Windows/Linux, so every image is decoded in Rust
// and served as an sRGB JPEG. Grid thumbnails are cached on disk; large viewer
// images are kept in memory for the last few photos.

/// `?size=N` (longest side in px); `size=0` = full resolution
fn parse_size(uri: &tauri::http::Uri) -> u32 {
    match uri
        .query()
        .and_then(|q| q.split('&').find_map(|kv| kv.strip_prefix("size=")))
    {
        Some("0") => 0,
        Some(s) => s.parse::<u32>().map_or(GRID_SIZE, |n| n.clamp(64, 4096)),
        None => GRID_SIZE,
    }
}

fn preview_path(uri: &tauri::http::Uri) -> PathBuf {
    let raw = uri.path().trim_start_matches('/');
    PathBuf::from(
        percent_encoding::percent_decode_str(raw)
            .decode_utf8_lossy()
            .as_ref(),
    )
}

/// A frame of a video as a JPEG; the grid size is cached on disk like photos.
fn video_thumbnail(state: &AppState, path: &Path, size: u32) -> Result<Vec<u8>, String> {
    let key = Cache::key(path).ok_or("can't read file")?;
    if size == GRID_SIZE
        && let Some(jpeg) = state.cache.read_thumb(&key, GRID_SIZE)
    {
        return Ok(jpeg);
    }
    let info = state.video_info(path)?;
    let jpeg = video::thumbnail_jpeg(
        state.tools()?,
        path,
        if size == 0 { 4096 } else { size },
        &info,
    )?;
    if size == GRID_SIZE {
        state.cache.write_thumb(&key, GRID_SIZE, &jpeg);
    }
    Ok(jpeg)
}

// ---- media:// protocol ------------------------------------------------------
// Streams videos to the <video> player with HTTP Range support (needed for seeking).
// Like preview://, it only serves files the user added (and their preview copies).

const MEDIA_CHUNK: u64 = 4 * 1024 * 1024;

/// "bytes=100-" / "bytes=100-199" -> (start, end inclusive), clamped to the file
fn parse_range(header: &str, len: u64) -> Option<(u64, u64)> {
    let spec = header
        .trim()
        .strip_prefix("bytes=")?
        .split(',')
        .next()?
        .trim();
    let (a, b) = spec.split_once('-')?;
    let (start, end) = match (a.trim(), b.trim()) {
        ("", suffix) => {
            let n: u64 = suffix.parse().ok()?;
            (len.saturating_sub(n), len.checked_sub(1)?)
        }
        (s, "") => (s.parse().ok()?, len.checked_sub(1)?),
        (s, e) => (
            s.parse().ok()?,
            e.parse::<u64>().ok()?.min(len.checked_sub(1)?),
        ),
    };
    (start <= end && start < len).then_some((start, end))
}

fn media_response(
    app: &tauri::AppHandle,
    request: &tauri::http::Request<Vec<u8>>,
) -> Response<Vec<u8>> {
    use std::io::{Read, Seek, SeekFrom};
    let status = |s: StatusCode| Response::builder().status(s).body(Vec::new()).unwrap();
    let path = preview_path(request.uri());
    let state = app.state::<AppState>();
    if !state.is_allowed(&path) {
        return status(StatusCode::FORBIDDEN);
    }
    let Ok(mut file) = fs::File::open(&path) else {
        return status(StatusCode::NOT_FOUND);
    };
    let len = file.metadata().map(|m| m.len()).unwrap_or(0);
    let mime = match ext_of(&path).as_str() {
        "mov" => "video/quicktime",
        "m4v" => "video/x-m4v",
        _ => "video/mp4",
    };

    let range = request
        .headers()
        .get(header::RANGE)
        .and_then(|v| v.to_str().ok());
    let (start, end, partial) = match range {
        Some(r) => match parse_range(r, len) {
            Some((s, e)) => (s, e.min(s + MEDIA_CHUNK - 1), true),
            None => {
                return Response::builder()
                    .status(StatusCode::RANGE_NOT_SATISFIABLE)
                    .header(header::CONTENT_RANGE, format!("bytes */{len}"))
                    .body(Vec::new())
                    .unwrap();
            }
        },
        // No Range header: send the start and tell the player it can ask for ranges
        None => (
            0,
            len.saturating_sub(1).min(MEDIA_CHUNK - 1),
            len > MEDIA_CHUNK,
        ),
    };

    let mut buf = vec![0u8; (end + 1 - start) as usize];
    if len > 0 && (file.seek(SeekFrom::Start(start)).is_err() || file.read_exact(&mut buf).is_err())
    {
        return status(StatusCode::INTERNAL_SERVER_ERROR);
    }
    let mut res = Response::builder()
        .header(header::CONTENT_TYPE, mime)
        .header(header::ACCEPT_RANGES, "bytes")
        .header(header::CONTENT_LENGTH, buf.len());
    if partial {
        res = res
            .status(StatusCode::PARTIAL_CONTENT)
            .header(header::CONTENT_RANGE, format!("bytes {start}-{end}/{len}"));
    }
    res.body(buf).unwrap()
}

fn preview_response(app: &tauri::AppHandle, path: PathBuf, size: u32) -> Response<Vec<u8>> {
    let status = |s: StatusCode| Response::builder().status(s).body(Vec::new()).unwrap();
    let state = app.state::<AppState>();

    let key = (path.clone(), size);
    let in_memory = (size != GRID_SIZE)
        .then(|| {
            state
                .viewer_cache
                .lock()
                .ok()?
                .iter()
                .find(|(k, _)| *k == key)
                .map(|(_, v)| v.clone())
        })
        .flatten();

    let jpeg = match in_memory {
        Some(bytes) => bytes,
        None => match if is_video(&path) {
            video_thumbnail(&state, &path, size)
        } else {
            imaging::preview_jpeg(&path, size, &state.cache)
        } {
            Ok(bytes) => {
                let bytes = Arc::new(bytes);
                if size != GRID_SIZE
                    && let Ok(mut c) = state.viewer_cache.lock()
                {
                    c.push_back((key, bytes.clone()));
                    while c.len() > VIEWER_CACHE_MAX {
                        c.pop_front();
                    }
                }
                bytes
            }
            Err(e) => {
                log::warn!("preview {}: {e}", path.display());
                return status(StatusCode::UNSUPPORTED_MEDIA_TYPE);
            }
        },
    };

    Response::builder()
        .header(header::CONTENT_TYPE, "image/jpeg")
        .header(header::CACHE_CONTROL, "max-age=86400")
        .body(jpeg.as_ref().clone())
        .unwrap()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .register_asynchronous_uri_scheme_protocol("preview", |ctx, request, responder| {
            let app = ctx.app_handle().clone();
            let path = preview_path(request.uri());
            let size = parse_size(request.uri());
            let Some(state) = app.try_state::<AppState>() else {
                return responder
                    .respond(Response::builder().status(503).body(Vec::new()).unwrap());
            };
            if !state.is_allowed(&path) {
                return responder
                    .respond(Response::builder().status(403).body(Vec::new()).unwrap());
            }
            let job_app = app.clone();
            let job = move || responder.respond(preview_response(&job_app, path, size));
            if size == GRID_SIZE {
                state.grid_pool.spawn(job);
            } else {
                state.viewer_pool.spawn(job);
            }
        })
        .register_asynchronous_uri_scheme_protocol("media", |ctx, request, responder| {
            let app = ctx.app_handle().clone();
            // Reading a few MB from disk: off the main thread, but not in the image pools
            std::thread::spawn(move || responder.respond(media_response(&app, &request)));
        })
        .setup(|app| {
            // Auto-update from GitHub Releases (see README "Releasing") + restart afterwards
            #[cfg(desktop)]
            {
                // Never let a misconfigured updater (e.g. placeholder public key) stop the app
                if let Err(e) = app
                    .handle()
                    .plugin(tauri_plugin_updater::Builder::new().build())
                {
                    log::warn!("updater disabled: {e}");
                }
                app.handle().plugin(tauri_plugin_process::init())?;
            }
            let cache_dir = app.path().app_cache_dir()?.join("previews");
            app.manage(AppState::new(cache_dir));
            if cfg!(debug_assertions) {
                app.handle().plugin(
                    tauri_plugin_log::Builder::default()
                        .level(log::LevelFilter::Info)
                        .build(),
                )?;
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            scan_paths,
            convert_photos,
            get_photo_info,
            find_similar,
            trash_photos,
            restore_photos,
            cancel_conversion,
            cancel_similar,
            ffmpeg_status,
            get_video_info,
            prepare_video_preview
        ])
        .run(tauri::generate_context!())
        .expect("error while building tauri application");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn convert_tab_takes_only_heic_and_similar_tab_takes_images() {
        for name in ["a.HEIC", "b.heif"] {
            assert!(accepts(ScanMode::Convert, Path::new(name)));
            assert!(accepts(ScanMode::Similar, Path::new(name)));
        }
        for name in ["v.MOV", "w.mp4"] {
            assert!(accepts(ScanMode::Convert, Path::new(name)), "{name}");
            assert!(!accepts(ScanMode::Similar, Path::new(name)), "{name}");
        }
        for name in ["c.JPG", "d.png", "e.webp", "f.tiff"] {
            assert!(!accepts(ScanMode::Convert, Path::new(name)), "{name}");
            assert!(accepts(ScanMode::Similar, Path::new(name)), "{name}");
        }
        for name in ["g.MOV", "h.txt", "i.dng", "noext"] {
            assert!(!accepts(ScanMode::Similar, Path::new(name)), "{name}");
        }
    }

    #[test]
    fn skip_reasons_are_readable() {
        let stems: HashSet<PathBuf> = [PathBuf::from("/p/IMG_1")].into();
        let r = |name: &str, mode| skip_reason(Path::new(name), &stems, mode);
        assert_eq!(r("/p/IMG_1.MOV", ScanMode::Similar), "Live Photo video");
        assert_eq!(
            r("/p/IMG_2.MOV", ScanMode::Similar),
            "Video (use the Convert tab)"
        );
        assert_eq!(r("/p/x.jpg", ScanMode::Convert), "JPG image, not HEIC");
        assert_eq!(r("/p/x.dng", ScanMode::Similar), "DNG isn't supported yet");
        assert_eq!(r("/p/notes.txt", ScanMode::Convert), "Not an image (.txt)");
    }

    fn json<T: Serialize>(v: &T) -> String {
        serde_json::to_string(v).unwrap()
    }

    #[test]
    fn events_use_the_field_names_the_frontend_expects() {
        let progress = json(&ConvertEvent::FileProgress {
            photo_id: "a".into(),
            fraction: 0.5,
        });
        assert_eq!(
            progress,
            r#"{"event":"fileProgress","data":{"photoId":"a","fraction":0.5}}"#
        );
        let done = json(&ConvertEvent::FileDone(ConvertResult {
            photo_id: "a".into(),
            ..Default::default()
        }));
        assert_eq!(done, r#"{"event":"fileDone","data":{"photoId":"a"}}"#);
        let finished = json(&ConvertEvent::Finished {
            ok: 1,
            failed: 0,
            cancelled: 2,
        });
        assert_eq!(
            finished,
            r#"{"event":"finished","data":{"ok":1,"failed":0,"cancelled":2}}"#
        );
        let similar = json(&SimilarEvent::Progress { done: 1, total: 2 });
        assert_eq!(
            similar,
            r#"{"event":"progress","data":{"done":1,"total":2}}"#
        );
    }

    #[test]
    fn parses_http_ranges() {
        assert_eq!(parse_range("bytes=0-", 1000), Some((0, 999)));
        assert_eq!(parse_range("bytes=100-199", 1000), Some((100, 199)));
        assert_eq!(parse_range("bytes=900-5000", 1000), Some((900, 999)));
        assert_eq!(parse_range("bytes=-100", 1000), Some((900, 999)));
        assert_eq!(parse_range("bytes=1000-", 1000), None);
        assert_eq!(parse_range("bytes=5-2", 1000), None);
        assert_eq!(parse_range("items=0-1", 1000), None);
    }
}
