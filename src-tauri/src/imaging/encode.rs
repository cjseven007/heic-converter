use std::borrow::Cow;

use image::codecs::png::{CompressionType, FilterType as PngFilter, PngEncoder};
use image::imageops::{self, FilterType};
use image::{ExtendedColorType, ImageEncoder, RgbImage};

use super::options::{ConvertOptions, OutputFormat, SizeMode};

/// Lowest quality the "under a file size" search will go before shrinking the image.
const MIN_QUALITY: u8 = 40;
const MAX_QUALITY: u8 = 95;

#[derive(Default)]
pub struct Metadata<'a> {
    pub icc: Option<&'a [u8]>,
    /// Raw TIFF-format EXIF
    pub exif: Option<&'a [u8]>,
}

pub struct Encoded {
    pub bytes: Vec<u8>,
    pub quality: Option<u8>,
    pub width: u32,
    pub height: u32,
}

/// Apply the size mode from the options and encode.
pub fn encode_with_options(
    img: &RgbImage,
    o: &ConvertOptions,
    meta: &Metadata,
) -> Result<Encoded, String> {
    let quality = o.quality.clamp(1, 100);
    match o.size_mode {
        SizeMode::Quality => finish(img, o.format, quality, meta),
        SizeMode::MaxDimension => finish(
            &fit_within(img, o.max_dimension.max(16)),
            o.format,
            quality,
            meta,
        ),
        SizeMode::TargetSize => {
            encode_to_target(img, o.format, o.target_size_kb as usize * 1024, meta)
        }
    }
}

fn finish(
    img: &RgbImage,
    format: OutputFormat,
    quality: u8,
    meta: &Metadata,
) -> Result<Encoded, String> {
    Ok(Encoded {
        bytes: encode(img, format, quality, meta)?,
        quality: (format != OutputFormat::Png).then_some(quality),
        width: img.width(),
        height: img.height(),
    })
}

/// Find the best-looking output that fits in `target` bytes.
///
/// JPEG/WebP: if it fits at MIN_QUALITY, binary-search the highest quality that fits.
/// If not, shrink the image so it fits at around PREFERRED_QUALITY (a slightly smaller
/// photo at good quality looks better than a full-size blocky one) and try again.
/// PNG has no quality setting, so it can only shrink.
/// If nothing fits, returns the smallest attempt.
fn encode_to_target(
    img: &RgbImage,
    format: OutputFormat,
    target: usize,
    meta: &Metadata,
) -> Result<Encoded, String> {
    const PREFERRED_QUALITY: u8 = 75;
    let lossy = format != OutputFormat::Png;
    let mut current: Cow<RgbImage> = Cow::Borrowed(img);
    let mut smallest: Option<Encoded> = None;

    // Big photo and a small target? Estimate from a half-size test encode (4× faster)
    // and jump straight to roughly the right size instead of encoding full-size first.
    let (w, h) = img.dimensions();
    if w as u64 * h as u64 > 4_000_000 {
        let half = imageops::thumbnail(img, w / 2, h / 2);
        let q = if lossy { PREFERRED_QUALITY } else { 0 };
        let estimated_full = encode(&half, format, q, meta)?.len() * 4;
        if estimated_full > target * 3 / 2 {
            let scale = ((target as f64 / estimated_full as f64).sqrt() * 0.95).clamp(0.2, 0.9);
            let (nw, nh) = ((w as f64 * scale) as u32, (h as f64 * scale) as u32);
            current = Cow::Owned(resize(img, nw, nh));
        }
    }

    for _round in 0..12 {
        let floor = finish(&current, format, MIN_QUALITY, meta)?;
        if floor.bytes.len() <= target {
            return if lossy {
                highest_quality_under(&current, format, target, meta, floor)
            } else {
                Ok(floor)
            };
        }

        // Too big even at the lowest quality: shrink. File size grows roughly with pixel count.
        let reference_len = if lossy {
            finish(&current, format, PREFERRED_QUALITY, meta)?
                .bytes
                .len()
        } else {
            floor.bytes.len()
        };
        let scale = ((target as f64 / reference_len as f64).sqrt() * 0.95).clamp(0.2, 0.9);
        if smallest
            .as_ref()
            .is_none_or(|s| floor.bytes.len() < s.bytes.len())
        {
            smallest = Some(floor);
        }

        let (w, h) = current.dimensions();
        let (nw, nh) = ((w as f64 * scale) as u32, (h as f64 * scale) as u32);
        if nw < 32 || nh < 32 {
            break;
        }
        // Always resize from the original so quality doesn't degrade over rounds
        current = Cow::Owned(resize(img, nw, nh));
    }
    smallest.ok_or_else(|| "couldn't encode image".into())
}

/// Find the highest quality whose output fits, given that `floor` (encoded at
/// MIN_QUALITY) already fits. File size grows smoothly (roughly exponentially) with
/// quality, so we interpolate between the sizes we've measured instead of bisecting.
/// That usually lands within 10% of the target in a few encodes.
fn highest_quality_under(
    img: &RgbImage,
    format: OutputFormat,
    target: usize,
    meta: &Metadata,
    floor: Encoded,
) -> Result<Encoded, String> {
    let good_enough = target * 90 / 100;
    if floor.bytes.len() >= good_enough {
        return Ok(floor);
    }
    let ln = |n: usize| (n as f64).ln();
    let mut best = floor; // highest quality that fits so far
    let mut best_q = MIN_QUALITY;
    let mut too_big: Option<(u8, usize)> = None; // lowest quality that didn't fit

    for _ in 0..8 {
        // Aim a little under the target so we don't overshoot
        let aim = ln(target) - 0.03;
        let guess = match too_big {
            // Between a fitting and a non-fitting point: interpolate log(size)
            Some((q_hi, size_hi)) => {
                let t = (aim - ln(best.bytes.len())) / (ln(size_hi) - ln(best.bytes.len()));
                best_q as f64 + t * (q_hi - best_q) as f64
            }
            // No upper point yet: step cautiously (photos grow ~3.5% per quality step)
            None => best_q as f64 + (aim - ln(best.bytes.len())) / 0.035,
        };
        let upper = too_big.map_or(MAX_QUALITY, |(q, _)| q - 1);
        if best_q + 1 > upper {
            break;
        }
        let q = (guess.round() as u8).clamp(best_q + 1, upper);

        let e = finish(img, format, q, meta)?;
        let len = e.bytes.len();
        if len <= target {
            best = e;
            best_q = q;
            if len >= good_enough {
                break;
            }
        } else {
            too_big = Some((q, len));
        }
    }
    Ok(best)
}

/// Shrink (never enlarge) so the longest side is at most `max_side`.
pub fn fit_within(img: &RgbImage, max_side: u32) -> Cow<'_, RgbImage> {
    let (w, h) = img.dimensions();
    let long = w.max(h);
    if long <= max_side {
        return Cow::Borrowed(img);
    }
    let scale = max_side as f64 / long as f64;
    let (nw, nh) = (
        ((w as f64 * scale).round() as u32).max(1),
        ((h as f64 * scale).round() as u32).max(1),
    );
    Cow::Owned(resize(img, nw, nh))
}

/// High-quality downscale for converted files (Lanczos3, ~0.6 s for 24 MP -> 3 MP).
/// When shrinking 4x or more, first box-filter to twice the target size: much faster
/// and looks the same.
pub fn resize(img: &RgbImage, nw: u32, nh: u32) -> RgbImage {
    let (w, h) = img.dimensions();
    if w >= nw * 4 && h >= nh * 4 {
        let intermediate = imageops::thumbnail(img, nw * 2, nh * 2);
        imageops::resize(&intermediate, nw, nh, FilterType::Lanczos3)
    } else {
        imageops::resize(img, nw, nh, FilterType::Lanczos3)
    }
}

/// Fast downscale for on-screen previews (box filter: ~15 ms to 320 px, ~150 ms to
/// 2048 px from 24 MP). Slightly softer than Lanczos, which doesn't matter on screen.
pub fn thumbnail(img: &RgbImage, max_side: u32) -> RgbImage {
    let (w, h) = img.dimensions();
    let scale = (max_side as f64 / w.max(h) as f64).min(1.0);
    let (nw, nh) = (
        ((w as f64 * scale).round() as u32).max(1),
        ((h as f64 * scale).round() as u32).max(1),
    );
    imageops::thumbnail(img, nw, nh)
}

pub fn encode(
    img: &RgbImage,
    format: OutputFormat,
    quality: u8,
    meta: &Metadata,
) -> Result<Vec<u8>, String> {
    let (w, h) = img.dimensions();
    let mut out = Vec::new();
    match format {
        OutputFormat::Jpeg => {
            // jpeg-encoder: ~2.7x faster than the `image` crate's encoder and ~10% smaller files
            let (w16, h16) = (
                u16::try_from(w).map_err(|_| "image too wide for JPEG")?,
                u16::try_from(h).map_err(|_| "image too tall for JPEG")?,
            );
            let mut enc = jpeg_encoder::Encoder::new(&mut out, quality);
            enc.set_chroma_subsampling_method(jpeg_encoder::ChromaSubsamplingMethod::Average);
            if let Some(icc) = meta.icc {
                let _ = enc.add_icc_profile(icc);
            }
            if let Some(exif) = meta.exif {
                let _ = enc.add_exif_metadata(exif); // ignored if > 64 KB
            }
            enc.encode(img.as_raw(), w16, h16, jpeg_encoder::ColorType::Rgb)
                .map_err(|e| format!("JPEG encoding failed: {e}"))?;
        }
        OutputFormat::Png => {
            let mut enc = PngEncoder::new_with_quality(
                &mut out,
                CompressionType::Fast, // Default/Best take ~6 s on a 24 MP photo
                PngFilter::Adaptive,
            );
            attach(&mut enc, meta);
            enc.write_image(img.as_raw(), w, h, ExtendedColorType::Rgb8)
                .map_err(|e| format!("PNG encoding failed: {e}"))?;
        }
        OutputFormat::Webp => {
            let mut config = webp::WebPConfig::new().map_err(|_| "WebP encoder failed to start")?;
            config.quality = quality as f32;
            config.method = 3; // speed/size trade-off: 0 fastest … 6 smallest (default 4)
            config.thread_level = 1; // let libwebp use more than one core
            let webp = webp::Encoder::from_rgb(img.as_raw(), w, h)
                .encode_advanced(&config)
                .map_err(|e| format!("WebP encoding failed: {e:?}"))?;
            out = add_webp_metadata(&webp, w, h, meta);
        }
    }
    Ok(out)
}

fn attach<E: ImageEncoder>(enc: &mut E, meta: &Metadata) {
    if let Some(icc) = meta.icc {
        let _ = enc.set_icc_profile(icc.to_vec());
    }
    if let Some(exif) = meta.exif {
        let _ = enc.set_exif_metadata(exif.to_vec());
    }
}

/// libwebp outputs a "simple" WebP (just a VP8 chunk). To carry EXIF/ICC it has to be
/// rewritten as an "extended" WebP: VP8X header, ICCP, VP8, EXIF.
/// Spec: https://developers.google.com/speed/webp/docs/riff_container
fn add_webp_metadata(simple: &[u8], width: u32, height: u32, meta: &Metadata) -> Vec<u8> {
    if meta.icc.is_none() && meta.exif.is_none() {
        return simple.to_vec();
    }
    // Everything after the 12-byte "RIFF<size>WEBP" header is the image chunk(s)
    let image_chunks = &simple[12..];

    let mut flags = 0u8;
    if meta.icc.is_some() {
        flags |= 0x20;
    }
    if meta.exif.is_some() {
        flags |= 0x08;
    }
    let mut vp8x = vec![flags, 0, 0, 0];
    vp8x.extend_from_slice(&(width - 1).to_le_bytes()[..3]);
    vp8x.extend_from_slice(&(height - 1).to_le_bytes()[..3]);

    let mut body = b"WEBP".to_vec();
    push_chunk(&mut body, b"VP8X", &vp8x);
    if let Some(icc) = meta.icc {
        push_chunk(&mut body, b"ICCP", icc);
    }
    body.extend_from_slice(image_chunks);
    if let Some(exif) = meta.exif {
        push_chunk(&mut body, b"EXIF", exif);
    }

    let mut out = b"RIFF".to_vec();
    out.extend_from_slice(&(body.len() as u32).to_le_bytes());
    out.extend_from_slice(&body);
    out
}

fn push_chunk(out: &mut Vec<u8>, fourcc: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(fourcc);
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(data);
    if data.len() % 2 == 1 {
        out.push(0); // chunks are padded to an even size
    }
}
