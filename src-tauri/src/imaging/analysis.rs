//! Per-photo measurements used by the burst cleaner: a perceptual hash (are two photos
//! the same shot?), sharpness and clipping (which one is best?) and capture time.

use image::{GrayImage, RgbImage, imageops};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Analysis {
    pub width: u32,
    pub height: u32,
    /// Capture time from EXIF (milliseconds, local camera time), or file modified time
    pub taken_at_ms: Option<i64>,
    /// 64-bit difference hash; similar photos have a small Hamming distance
    pub dhash: u64,
    /// Variance of the Laplacian on a 1024 px greyscale copy, half whole frame and half
    /// the centre (where the subject usually is); higher = sharper
    pub sharpness: f32,
    /// Fraction of pixels that are pure black or blown-out white
    pub clipped: f32,
}

/// `mid` is a ~1024 px copy of the photo (made once and shared with the thumbnail).
pub fn analyze(full_size: (u32, u32), mid: &RgbImage, taken_at_ms: Option<i64>) -> Analysis {
    let small = imageops::grayscale(mid);
    Analysis {
        width: full_size.0,
        height: full_size.1,
        taken_at_ms,
        dhash: dhash(mid),
        sharpness: sharpness(&small),
        clipped: clipped_fraction(&small),
    }
}

/// Difference hash: shrink to 9×8 greyscale and record whether each pixel is
/// brighter than its right-hand neighbour. Robust to small shifts, exposure and
/// compression changes; different scenes differ in ~half of the 64 bits.
pub fn dhash(img: &RgbImage) -> u64 {
    let tiny = imageops::grayscale(&imageops::thumbnail(img, 9, 8));
    let mut hash = 0u64;
    for y in 0..8 {
        for x in 0..8 {
            let left = tiny.get_pixel(x, y)[0];
            let right = tiny.get_pixel(x + 1, y)[0];
            hash = (hash << 1) | u64::from(left > right);
        }
    }
    hash
}

pub fn hamming(a: u64, b: u64) -> u32 {
    (a ^ b).count_ones()
}

/// Average of whole-frame and centre sharpness. The centre counts double because in a
/// burst the background rarely changes; what changes is whether the subject (usually
/// near the middle) is blurred by motion or missed focus.
fn sharpness(gray: &GrayImage) -> f32 {
    let (w, h) = gray.dimensions();
    let centre = imageops::crop_imm(gray, w / 4, h / 4, w / 2, h / 2).to_image();
    0.5 * laplacian_variance(gray) + 0.5 * laplacian_variance(&centre)
}

/// Blurry photos have weak edges, so the Laplacian (edge filter) varies little.
fn laplacian_variance(gray: &GrayImage) -> f32 {
    let (w, h) = gray.dimensions();
    if w < 3 || h < 3 {
        return 0.0;
    }
    let px = |x: u32, y: u32| gray.get_pixel(x, y)[0] as f64;
    let (mut sum, mut sum_sq, mut n) = (0.0, 0.0, 0.0);
    for y in 1..h - 1 {
        for x in 1..w - 1 {
            let l = 4.0 * px(x, y) - px(x - 1, y) - px(x + 1, y) - px(x, y - 1) - px(x, y + 1);
            sum += l;
            sum_sq += l * l;
            n += 1.0;
        }
    }
    let mean = sum / n;
    (sum_sq / n - mean * mean) as f32
}

fn clipped_fraction(gray: &GrayImage) -> f32 {
    let total = gray.as_raw().len().max(1);
    let clipped = gray
        .as_raw()
        .iter()
        .filter(|&&v| v <= 3 || v >= 252)
        .count();
    clipped as f32 / total as f32
}

/// Capture time from EXIF DateTimeOriginal (+ sub-seconds, which matter for bursts).
pub fn exif_taken_at_ms(exif_tiff: &[u8]) -> Option<i64> {
    use exif::{In, Reader, Tag};
    let exif = Reader::new().read_raw(exif_tiff.to_vec()).ok()?;
    let text = |tag| {
        exif.get_field(tag, In::PRIMARY)
            .map(|f| f.display_value().to_string().trim_matches('"').to_string())
    };
    let base = parse_exif_datetime(&text(Tag::DateTimeOriginal).or_else(|| text(Tag::DateTime))?)?;
    let subsec_ms = text(Tag::SubSecTimeOriginal)
        .and_then(|s| {
            let digits: String = s.chars().filter(char::is_ascii_digit).take(3).collect();
            format!("{digits:0<3}").parse::<i64>().ok()
        })
        .unwrap_or(0);
    Some(base + subsec_ms)
}

/// "2026:04:06 20:32:51" (or "2026-04-06 20:32:51") -> milliseconds since 1970,
/// treating the camera's local time as if it were UTC (only differences matter).
pub fn parse_exif_datetime(s: &str) -> Option<i64> {
    let digits: Vec<i64> = s
        .split(|c: char| !c.is_ascii_digit())
        .filter(|p| !p.is_empty())
        .map(|p| p.parse().ok())
        .collect::<Option<_>>()?;
    let [y, mo, d, h, mi, sec] = digits.get(..6)?.try_into().ok()?;
    if !(1..=12).contains(&mo) || !(1..=31).contains(&d) {
        return None;
    }
    // Days from civil date (Howard Hinnant's algorithm)
    let y2 = if mo <= 2 { y - 1 } else { y };
    let era = y2.div_euclid(400);
    let yoe = y2 - era * 400;
    let doy = (153 * (mo + if mo > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(((days * 24 + h) * 60 + mi) * 60_000 + sec * 1000)
}

/// Fallback when there's no EXIF date (screenshots, edited files).
pub fn file_modified_ms(path: &std::path::Path) -> Option<i64> {
    let modified = std::fs::metadata(path).ok()?.modified().ok()?;
    let d = modified.duration_since(std::time::UNIX_EPOCH).ok()?;
    Some(d.as_millis() as i64)
}
