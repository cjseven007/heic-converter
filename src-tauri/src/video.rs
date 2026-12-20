//! Video support through FFmpeg, bundled with the app as a Tauri "sidecar".
//! Tauri-free, like `imaging`: everything takes the FFmpeg paths as arguments.
//!
//! - `probe`: duration, size, codec, HDR, rotation, camera and location (ffprobe)
//! - `thumbnail_jpeg`: one frame as a JPEG, for the grid
//! - `convert`: MOV -> MP4, either a lossless remux or an H.264 re-encode
//! - `preview_proxy`: a small H.264 copy for playback when the webview can't play HEVC

use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

use serde::{Deserialize, Serialize};

use crate::imaging::{MetadataMode, output};

// ---- Finding FFmpeg ------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct Tools {
    pub ffmpeg: PathBuf,
    pub ffprobe: PathBuf,
}

/// Where FFmpeg is, in order: $HEIC_FFMPEG_DIR, next to the app (where Tauri puts
/// sidecars, also in `tauri dev`), then the system PATH.
pub fn find_tools() -> Option<Tools> {
    let exe = |name: &str| format!("{name}{}", std::env::consts::EXE_SUFFIX);
    let mut dirs: Vec<PathBuf> = Vec::new();
    if let Some(d) = std::env::var_os("HEIC_FFMPEG_DIR") {
        dirs.push(d.into());
    }
    if let Some(d) = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
    {
        dirs.push(d);
    }
    if let Some(path) = std::env::var_os("PATH") {
        dirs.extend(std::env::split_paths(&path));
    }
    dirs.into_iter().find_map(|d| {
        let ffmpeg = d.join(exe("ffmpeg"));
        let ffprobe = d.join(exe("ffprobe"));
        (ffmpeg.is_file() && ffprobe.is_file()).then_some(Tools { ffmpeg, ffprobe })
    })
}

/// A Command that doesn't flash a console window on Windows.
fn command(program: &Path) -> Command {
    #[allow(unused_mut)]
    let mut cmd = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd.stdin(Stdio::null());
    cmd
}

/// The best H.264 encoder this FFmpeg build has. The bundled LGPL builds have
/// OpenH264 (and Media Foundation on Windows); a GPL build would add x264, macOS
/// builds have VideoToolbox.
pub fn h264_encoder(tools: &Tools) -> Option<&'static str> {
    static CHOICE: OnceLock<Option<&'static str>> = OnceLock::new();
    *CHOICE.get_or_init(|| {
        let out = command(&tools.ffmpeg)
            .args(["-hide_banner", "-encoders"])
            .output()
            .ok()?;
        let list = String::from_utf8_lossy(&out.stdout);
        let has = |name: &str| {
            list.lines()
                .any(|l| l.split_whitespace().nth(1) == Some(name))
        };
        ["libx264", "h264_videotoolbox", "libopenh264", "h264_mf"]
            .into_iter()
            .find(|e| has(e))
    })
}

// ---- Probing ---------------------------------------------------------------------

#[derive(Serialize, Debug, Clone, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct VideoInfo {
    pub duration_ms: u64,
    /// As displayed (already swapped for portrait videos)
    pub width: u32,
    pub height: u32,
    pub fps: Option<f64>,
    /// e.g. "hevc", "h264"
    pub codec: String,
    pub bitrate_kbps: Option<u64>,
    pub has_audio: bool,
    /// "HLG", "HDR10" or "Dolby Vision" (iPhones record HLG / Dolby Vision HDR)
    pub hdr: Option<String>,
    /// Display rotation in degrees (iPhones store portrait video as rotated landscape)
    pub rotation: i32,
    pub created: Option<String>,
    pub camera: Option<String>,
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
    /// Raw colour transfer, used to pick the HDR -> SDR conversion
    #[serde(skip)]
    pub color_transfer: Option<String>,
}

pub fn probe(tools: &Tools, path: &Path) -> Result<VideoInfo, String> {
    let out = command(&tools.ffprobe)
        .args([
            "-v",
            "error",
            "-print_format",
            "json",
            "-show_format",
            "-show_streams",
        ])
        .arg(path)
        .output()
        .map_err(|e| format!("can't run ffprobe: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "can't read video: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    parse_probe(&String::from_utf8_lossy(&out.stdout))
}

#[derive(Deserialize)]
struct ProbeJson {
    #[serde(default)]
    streams: Vec<ProbeStream>,
    format: Option<ProbeFormat>,
}

#[derive(Deserialize, Default)]
struct ProbeStream {
    codec_type: Option<String>,
    codec_name: Option<String>,
    codec_tag_string: Option<String>,
    width: Option<u32>,
    height: Option<u32>,
    avg_frame_rate: Option<String>,
    r_frame_rate: Option<String>,
    color_transfer: Option<String>,
    #[serde(default)]
    side_data_list: Vec<serde_json::Value>,
    #[serde(default)]
    tags: std::collections::HashMap<String, String>,
    #[serde(default)]
    disposition: std::collections::HashMap<String, i64>,
}

#[derive(Deserialize, Default)]
struct ProbeFormat {
    duration: Option<String>,
    bit_rate: Option<String>,
    #[serde(default)]
    tags: std::collections::HashMap<String, String>,
}

pub fn parse_probe(json: &str) -> Result<VideoInfo, String> {
    let p: ProbeJson =
        serde_json::from_str(json).map_err(|e| format!("bad ffprobe output: {e}"))?;
    let video = p
        .streams
        .iter()
        .find(|s| {
            s.codec_type.as_deref() == Some("video")
                && s.disposition.get("attached_pic").copied().unwrap_or(0) == 0
        })
        .ok_or("no video track")?;
    let format = p.format.unwrap_or_default();

    let rotation = video
        .side_data_list
        .iter()
        .find_map(|d| d.get("rotation").and_then(|r| r.as_f64()))
        .map(|r| r.round() as i32)
        .or_else(|| video.tags.get("rotate").and_then(|r| r.parse().ok()))
        .unwrap_or(0);
    let (w, h) = (video.width.unwrap_or(0), video.height.unwrap_or(0));
    let (width, height) = if rotation.rem_euclid(180) == 90 {
        (h, w)
    } else {
        (w, h)
    };

    let is_dolby = video
        .codec_tag_string
        .as_deref()
        .is_some_and(|t| t.starts_with("dvh"))
        || video.side_data_list.iter().any(|d| {
            d.get("side_data_type")
                .and_then(|t| t.as_str())
                .is_some_and(|t| t.contains("DOVI"))
        });
    let transfer = video.color_transfer.clone();
    let hdr = match transfer.as_deref() {
        _ if is_dolby => Some("Dolby Vision".to_string()),
        Some("arib-std-b67") => Some("HLG".to_string()),
        Some("smpte2084") => Some("HDR10".to_string()),
        _ => None,
    };

    let tag = |k: &str| format.tags.get(k).or_else(|| video.tags.get(k)).cloned();
    let (latitude, longitude) = tag("com.apple.quicktime.location.ISO6709")
        .or_else(|| tag("location"))
        .and_then(|s| parse_iso6709(&s))
        .unzip();
    let camera = match (
        tag("com.apple.quicktime.make"),
        tag("com.apple.quicktime.model"),
    ) {
        (Some(make), Some(model)) if model.starts_with(&make) => Some(model),
        (Some(make), Some(model)) => Some(format!("{make} {model}")),
        (make, model) => make.or(model),
    };

    Ok(VideoInfo {
        duration_ms: format
            .duration
            .and_then(|d| d.parse::<f64>().ok())
            .map_or(0, |d| (d * 1000.0) as u64),
        width,
        height,
        fps: video
            .avg_frame_rate
            .as_deref()
            .and_then(parse_ratio)
            .or_else(|| video.r_frame_rate.as_deref().and_then(parse_ratio)),
        codec: video.codec_name.clone().unwrap_or_default(),
        bitrate_kbps: format
            .bit_rate
            .and_then(|b| b.parse::<u64>().ok())
            .map(|b| b / 1000),
        has_audio: p
            .streams
            .iter()
            .any(|s| s.codec_type.as_deref() == Some("audio")),
        hdr,
        rotation,
        created: tag("com.apple.quicktime.creationdate").or_else(|| tag("creation_time")),
        camera,
        latitude,
        longitude,
        color_transfer: transfer,
    })
}

fn parse_ratio(s: &str) -> Option<f64> {
    let (a, b) = s.split_once('/')?;
    let (a, b) = (a.parse::<f64>().ok()?, b.parse::<f64>().ok()?);
    (a > 0.0 && b > 0.0).then(|| (a / b * 100.0).round() / 100.0)
}

/// "+03.1319+101.6841+012.000/" -> (3.1319, 101.6841)
pub fn parse_iso6709(s: &str) -> Option<(f64, f64)> {
    let starts: Vec<usize> = s
        .char_indices()
        .filter(|(_, c)| *c == '+' || *c == '-')
        .map(|(i, _)| i)
        .collect();
    let end = |i: usize| {
        starts
            .get(i + 1)
            .copied()
            .unwrap_or_else(|| s.find('/').unwrap_or(s.len()))
    };
    let lat = s.get(*starts.first()?..end(0))?.parse().ok()?;
    let lon = s.get(*starts.get(1)?..end(1))?.parse().ok()?;
    Some((lat, lon))
}

// ---- Filters -----------------------------------------------------------------------

/// HDR (HLG / PQ) to normal SDR colours. Without this an iPhone HDR video converted to
/// H.264 looks grey and washed out. Uses zscale (zimg), included in the bundled builds.
fn tonemap_filter(info: &VideoInfo) -> Option<String> {
    let tin = match info.color_transfer.as_deref() {
        Some("arib-std-b67") => "arib-std-b67",
        Some("smpte2084") => "smpte2084",
        _ => return None,
    };
    Some(format!(
        "zscale=tin={tin}:pin=bt2020:min=bt2020nc:t=linear:npl=100,format=gbrpf32le,\
         zscale=p=bt709,tonemap=tonemap=hable:desat=0,zscale=t=bt709:m=bt709:r=tv"
    ))
}

/// Output size so the *short* side is at most `max_short` ("1080p" means 1080 on the
/// short side for both landscape and portrait). Even numbers, as H.264 requires.
pub fn scaled_size(w: u32, h: u32, max_short: Option<u32>) -> (u32, u32) {
    let short = w.min(h).max(1);
    let k = match max_short {
        Some(m) if m < short => m as f64 / short as f64,
        _ => 1.0,
    };
    let even = |v: f64| ((v / 2.0).round() as u32 * 2).max(2);
    (even(w as f64 * k), even(h as f64 * k))
}

// ---- Thumbnails ------------------------------------------------------------------

/// One frame (about 1 s in, or the middle of short clips) as a JPEG.
pub fn thumbnail_jpeg(
    tools: &Tools,
    path: &Path,
    max_side: u32,
    info: &VideoInfo,
) -> Result<Vec<u8>, String> {
    let at = (info.duration_ms as f64 / 2000.0).min(1.0);
    let scale = format!("scale={max_side}:{max_side}:force_original_aspect_ratio=decrease");
    let run = |vf: String| {
        command(&tools.ffmpeg)
            .args([
                "-hide_banner",
                "-loglevel",
                "error",
                "-ss",
                &format!("{at:.3}"),
            ])
            .arg("-i")
            .arg(path)
            .args([
                "-frames:v",
                "1",
                "-vf",
                &vf,
                "-c:v",
                "mjpeg",
                "-q:v",
                "4",
                "-f",
                "image2pipe",
                "pipe:1",
            ])
            .output()
    };
    let with_tonemap = tonemap_filter(info).map(|t| format!("{t},{scale},format=yuvj420p"));
    let plain = format!("{scale},format=yuvj420p");
    for vf in with_tonemap.into_iter().chain([plain]) {
        if let Ok(out) = run(vf)
            && out.status.success()
            && !out.stdout.is_empty()
        {
            return Ok(out.stdout);
        }
    }
    Err("couldn't extract a frame from the video".into())
}

// ---- Converting ----------------------------------------------------------------

#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub enum VideoMode {
    /// Copy the streams into an MP4 (seconds, lossless, keeps HEVC/HDR)
    #[default]
    Fast,
    /// Re-encode to H.264 + AAC (plays everywhere, slower)
    Compatible,
}

#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub enum VideoQuality {
    High,
    #[default]
    Medium,
    Small,
}

#[derive(Deserialize, Debug, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct VideoOptions {
    pub mode: VideoMode,
    pub quality: VideoQuality,
    /// Short side limit for Compatible mode (e.g. 1080, 720); None = keep
    pub max_short_side: Option<u32>,
}

/// Everything after `ffmpeg -i <input>` except the output path.
pub fn convert_args(
    info: &VideoInfo,
    o: &VideoOptions,
    metadata: MetadataMode,
    encoder: Option<&str>,
) -> Result<Vec<String>, String> {
    let mut a: Vec<String> = ["-map", "0:v:0", "-map", "0:a:0?"]
        .map(String::from)
        .to_vec();

    match o.mode {
        VideoMode::Fast => {
            a.extend(["-c", "copy"].map(String::from));
            if info.codec == "hevc" {
                // The tag Apple and Android players expect for HEVC in MP4
                a.extend(["-tag:v", "hvc1"].map(String::from));
            }
        }
        VideoMode::Compatible => {
            let encoder = encoder.ok_or("this FFmpeg build has no H.264 encoder")?;
            let (w, h) = scaled_size(info.width, info.height, o.max_short_side);
            let mut filters: Vec<String> = tonemap_filter(info).into_iter().collect();
            filters.push(format!("scale={w}:{h}"));
            filters.push(
                if encoder == "h264_mf" {
                    "format=nv12"
                } else {
                    "format=yuv420p"
                }
                .into(),
            );
            a.extend(["-vf".into(), filters.join(",")]);

            // Hardware/OS encoders use a bitrate: bits per pixel per frame by quality
            let bpp = match o.quality {
                VideoQuality::High => 0.12,
                VideoQuality::Medium => 0.08,
                VideoQuality::Small => 0.05,
            };
            let fps = info.fps.unwrap_or(30.0).clamp(1.0, 120.0);
            let kbps = ((w as f64 * h as f64 * fps * bpp) / 1000.0)
                .round()
                .max(300.0) as u64;
            a.extend(["-c:v".into(), encoder.into()]);
            match encoder {
                "libx264" => {
                    let crf = match o.quality {
                        VideoQuality::High => "20",
                        VideoQuality::Medium => "23",
                        VideoQuality::Small => "27",
                    };
                    a.extend(
                        ["-preset", "medium", "-crf", crf, "-profile:v", "high"].map(String::from),
                    );
                }
                _ => {
                    a.extend([
                        "-b:v".into(),
                        format!("{kbps}k"),
                        "-maxrate".into(),
                        format!("{}k", kbps * 3 / 2),
                    ]);
                    a.extend(["-bufsize".into(), format!("{}k", kbps * 2)]);
                }
            }
            a.extend(["-c:a", "aac", "-b:a", "160k"].map(String::from));
        }
    }

    // Metadata. QuickTime keys (camera, location) need use_metadata_tags to survive.
    let location_keys = [
        "location",
        "location-eng",
        "com.apple.quicktime.location.ISO6709",
    ];
    match metadata {
        MetadataMode::KeepAll => a.extend(
            [
                "-map_metadata",
                "0",
                "-movflags",
                "+faststart+use_metadata_tags",
            ]
            .map(String::from),
        ),
        MetadataMode::StripGps => {
            a.extend(
                [
                    "-map_metadata",
                    "0",
                    "-movflags",
                    "+faststart+use_metadata_tags",
                ]
                .map(String::from),
            );
            for k in location_keys {
                a.extend(["-metadata".into(), format!("{k}=")]); // empty value removes the key
            }
        }
        MetadataMode::KeepBasic | MetadataMode::StripAll => {
            a.extend(["-map_metadata", "-1", "-movflags", "+faststart"].map(String::from));
            if metadata == MetadataMode::KeepBasic
                && let Some(created) = &info.created
            {
                a.extend(["-metadata".into(), format!("creation_time={created}")]);
            }
        }
    }
    Ok(a)
}

pub struct ConvertedVideo {
    pub output_path: PathBuf,
    pub output_bytes: u64,
    pub width: u32,
    pub height: u32,
}

/// Run FFmpeg, reporting progress (0..1). Stops and deletes the partial file if
/// `cancel` is set.
#[allow(clippy::too_many_arguments)]
pub fn convert(
    tools: &Tools,
    input: &Path,
    info: &VideoInfo,
    o: &VideoOptions,
    metadata: MetadataMode,
    output_dir: Option<&Path>,
    cancel: &AtomicBool,
    on_progress: &mut dyn FnMut(f32),
) -> Result<ConvertedVideo, String> {
    let args = convert_args(info, o, metadata, h264_encoder(tools))?;
    let dir = output_dir
        .map(Path::to_path_buf)
        .unwrap_or_else(|| input.parent().map(Path::to_path_buf).unwrap_or_default());
    let stem = input
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "video".into());
    // Reserve the name first so parallel jobs never pick the same file
    let output = output::reserve_unique(&dir, &stem, "mp4")?;

    let result = run_ffmpeg(
        tools,
        input,
        &args,
        &output,
        info.duration_ms,
        cancel,
        on_progress,
    );
    if let Err(e) = result {
        let _ = std::fs::remove_file(&output);
        return Err(e);
    }
    let (width, height) = match o.mode {
        VideoMode::Fast => (info.width, info.height),
        VideoMode::Compatible => scaled_size(info.width, info.height, o.max_short_side),
    };
    Ok(ConvertedVideo {
        output_bytes: std::fs::metadata(&output).map(|m| m.len()).unwrap_or(0),
        output_path: output,
        width,
        height,
    })
}

fn run_ffmpeg(
    tools: &Tools,
    input: &Path,
    args: &[String],
    output: &Path,
    duration_ms: u64,
    cancel: &AtomicBool,
    on_progress: &mut dyn FnMut(f32),
) -> Result<(), String> {
    let mut child = command(&tools.ffmpeg)
        .args([
            "-hide_banner",
            "-nostdin",
            "-y",
            "-loglevel",
            "error",
            "-progress",
            "pipe:1",
            "-nostats",
        ])
        .arg("-i")
        .arg(input)
        .args(args)
        .arg(output)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("can't start FFmpeg: {e}"))?;

    // Collect errors on another thread so a full stderr pipe can't block FFmpeg
    let mut stderr = child.stderr.take().expect("piped");
    let errors = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = stderr.read_to_string(&mut s);
        s
    });

    let stdout = child.stdout.take().expect("piped");
    for line in BufReader::new(stdout).lines().map_while(Result::ok) {
        if cancel.load(Ordering::Relaxed) {
            let _ = child.kill();
            let _ = child.wait();
            return Err("cancelled".into());
        }
        if let Some(f) = progress_fraction(&line, duration_ms) {
            on_progress(f);
        }
    }
    let status = child.wait().map_err(|e| e.to_string())?;
    if cancel.load(Ordering::Relaxed) {
        return Err("cancelled".into());
    }
    if !status.success() {
        let log = errors.join().unwrap_or_default();
        let last = log
            .lines()
            .rev()
            .find(|l| !l.trim().is_empty())
            .unwrap_or("unknown error");
        return Err(format!("FFmpeg failed: {last}"));
    }
    on_progress(1.0);
    Ok(())
}

/// FFmpeg's `-progress` output has lines like `out_time_us=1234567`.
pub fn progress_fraction(line: &str, duration_ms: u64) -> Option<f32> {
    let us: i64 = line
        .strip_prefix("out_time_us=")
        .or_else(|| line.strip_prefix("out_time_ms="))? // despite the name, also microseconds
        .trim()
        .parse()
        .ok()?;
    (duration_ms > 0 && us >= 0)
        .then(|| (us as f64 / 1000.0 / duration_ms as f64).clamp(0.0, 1.0) as f32)
}

// ---- Playback ------------------------------------------------------------------------

/// A small H.264 copy (720p) for the in-app player, for videos the webview can't play
/// (HEVC on most Windows and Linux setups). Cached; returns the existing file if present.
pub fn preview_proxy(
    tools: &Tools,
    input: &Path,
    info: &VideoInfo,
    proxy: &Path,
) -> Result<(), String> {
    if proxy.is_file() {
        return Ok(());
    }
    let o = VideoOptions {
        mode: VideoMode::Compatible,
        quality: VideoQuality::Small,
        max_short_side: Some(720),
    };
    let mut args = convert_args(info, &o, MetadataMode::StripAll, h264_encoder(tools))?;
    if let Some(i) = args.iter().position(|a| a == "medium") {
        args[i] = "veryfast".into(); // x264 preset: speed matters more for previews
    }
    let tmp = proxy.with_extension("partial.mp4");
    let never = AtomicBool::new(false);
    run_ffmpeg(
        tools,
        input,
        &args,
        &tmp,
        info.duration_ms,
        &never,
        &mut |_| {},
    )?;
    std::fs::rename(&tmp, proxy).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Trimmed ffprobe output for an iPhone portrait HDR video
    const IPHONE: &str = r#"{
      "streams": [
        {"index":0,"codec_name":"hevc","codec_type":"video","codec_tag_string":"hvc1","width":1920,"height":1080,
         "r_frame_rate":"30/1","avg_frame_rate":"30/1","color_transfer":"arib-std-b67",
         "side_data_list":[{"side_data_type":"Display Matrix","displaymatrix":"...","rotation":-90}],
         "disposition":{"default":1,"attached_pic":0}},
        {"index":1,"codec_name":"aac","codec_type":"audio"},
        {"index":2,"codec_type":"data","codec_tag_string":"mebx"}
      ],
      "format": {"duration":"12.345000","bit_rate":"9800123",
        "tags":{"com.apple.quicktime.make":"Apple","com.apple.quicktime.model":"iPhone 15",
                "com.apple.quicktime.location.ISO6709":"+03.1319+101.6841+012.000/",
                "com.apple.quicktime.creationdate":"2026-04-06T20:32:51+0800",
                "creation_time":"2026-04-06T12:32:51.000000Z"}}
    }"#;

    #[test]
    fn parses_iphone_probe() {
        let i = parse_probe(IPHONE).unwrap();
        assert_eq!(i.duration_ms, 12_345);
        assert_eq!((i.width, i.height), (1080, 1920), "portrait after rotation");
        assert_eq!(i.rotation, -90);
        assert_eq!(i.codec, "hevc");
        assert_eq!(i.fps, Some(30.0));
        assert_eq!(i.hdr.as_deref(), Some("HLG"));
        assert!(i.has_audio);
        assert_eq!(i.camera.as_deref(), Some("Apple iPhone 15"));
        assert_eq!(i.bitrate_kbps, Some(9800));
        assert!(
            (i.latitude.unwrap() - 3.1319).abs() < 1e-9
                && (i.longitude.unwrap() - 101.6841).abs() < 1e-9
        );
        assert_eq!(i.created.as_deref(), Some("2026-04-06T20:32:51+0800"));
    }

    #[test]
    fn iso6709_handles_signs() {
        assert_eq!(
            parse_iso6709("-33.8688+151.2093/"),
            Some((-33.8688, 151.2093))
        );
        assert_eq!(
            parse_iso6709("+40.7128-074.0060+010.000/"),
            Some((40.7128, -74.006))
        );
        assert_eq!(parse_iso6709("nonsense"), None);
    }

    #[test]
    fn scales_by_short_side_with_even_numbers() {
        assert_eq!(scaled_size(1920, 1080, Some(720)), (1280, 720));
        assert_eq!(scaled_size(1080, 1920, Some(720)), (720, 1280), "portrait");
        assert_eq!(
            scaled_size(1280, 720, Some(1080)),
            (1280, 720),
            "never upscales"
        );
        assert_eq!(scaled_size(3840, 2160, None), (3840, 2160));
        let (w, h) = scaled_size(1918, 1078, Some(480));
        assert!(w % 2 == 0 && h % 2 == 0);
    }

    #[test]
    fn fast_mode_copies_and_tags_hevc() {
        let i = parse_probe(IPHONE).unwrap();
        let a = convert_args(&i, &VideoOptions::default(), MetadataMode::StripGps, None)
            .unwrap()
            .join(" ");
        assert!(a.contains("-c copy") && a.contains("-tag:v hvc1"), "{a}");
        assert!(
            a.contains("-metadata com.apple.quicktime.location.ISO6709="),
            "GPS removed: {a}"
        );
        assert!(!a.contains("-vf"), "no filters when copying: {a}");
    }

    #[test]
    fn compatible_mode_tonemaps_hdr_and_scales() {
        let i = parse_probe(IPHONE).unwrap();
        let o = VideoOptions {
            mode: VideoMode::Compatible,
            quality: VideoQuality::Medium,
            max_short_side: Some(720),
        };
        let x264 = convert_args(&i, &o, MetadataMode::StripAll, Some("libx264"))
            .unwrap()
            .join(" ");
        assert!(
            x264.contains("tin=arib-std-b67") && x264.contains("tonemap=hable"),
            "{x264}"
        );
        assert!(
            x264.contains("scale=720:1280") && x264.contains("-crf 23"),
            "{x264}"
        );
        assert!(x264.contains("-map_metadata -1"), "{x264}");
        let mf = convert_args(&i, &o, MetadataMode::KeepAll, Some("h264_mf"))
            .unwrap()
            .join(" ");
        assert!(mf.contains("format=nv12") && mf.contains("-b:v "), "{mf}");
        assert!(mf.contains("use_metadata_tags"), "{mf}");
        assert!(
            convert_args(&i, &o, MetadataMode::KeepAll, None).is_err(),
            "needs an encoder"
        );
    }

    #[test]
    fn sdr_video_is_not_tonemapped() {
        let sdr = IPHONE.replace("arib-std-b67", "bt709");
        let i = parse_probe(&sdr).unwrap();
        assert_eq!(i.hdr, None);
        let o = VideoOptions {
            mode: VideoMode::Compatible,
            ..Default::default()
        };
        let a = convert_args(&i, &o, MetadataMode::KeepAll, Some("libopenh264"))
            .unwrap()
            .join(" ");
        assert!(!a.contains("tonemap"), "{a}");
    }

    #[test]
    fn reads_progress_lines() {
        assert_eq!(progress_fraction("out_time_us=6172500", 12_345), Some(0.5));
        assert_eq!(
            progress_fraction("out_time_ms=99999999999", 12_345),
            Some(1.0)
        );
        assert_eq!(progress_fraction("frame=12", 12_345), None);
        assert_eq!(progress_fraction("out_time_us=N/A", 12_345), None);
    }
}
