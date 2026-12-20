//! Image conversion core. Nothing in here depends on Tauri, so it can be unit-tested
//! and later moved into its own crate (for a CLI or a mobile app).

pub mod analysis;
pub mod cache;
pub mod color;
pub mod decode;
pub mod encode;
pub mod info;
pub mod metadata;
pub mod options;
pub mod output;
pub mod similar;

use std::path::{Path, PathBuf};

use analysis::Analysis;
use cache::Cache;
pub use options::{ConvertOptions, MetadataMode, OutputFormat, SizeMode};

/// Thumbnail size used by the grid and the burst cleaner. Made (and cached on disk)
/// whenever a photo is decoded for any reason.
pub const GRID_SIZE: u32 = 320;

/// What one successful conversion produced.
#[derive(Debug)]
pub struct Converted {
    pub output_path: PathBuf,
    pub output_bytes: u64,
    /// Quality actually used (None for PNG)
    pub quality: Option<u8>,
    pub width: u32,
    pub height: u32,
}

/// Decode one photo, fix colours and metadata, encode it and save it next to the
/// original (or in `options.output_dir`). The original file is never touched.
pub fn convert_file(input: &Path, options: &ConvertOptions) -> Result<Converted, String> {
    let decoded = decode::decode(input)?;
    let mut image = decoded.image;

    // iPhone photos are Display P3. Convert to sRGB so they don't look dull on
    // Android/Windows. If we convert, the output no longer needs the P3 profile.
    let mut icc_out = decoded.icc;
    if options.to_srgb
        && let Some(icc) = &icc_out
    {
        match color::to_srgb(&mut image, icc) {
            Ok(_) => icc_out = None,
            Err(e) => log::warn!("{}: keeping original colour profile ({e})", input.display()),
        }
    }
    if options.metadata == MetadataMode::StripAll {
        icc_out = None;
    }

    // Pixels are already upright, so the output's EXIF orientation is reset to 1.
    let exif_out = decoded
        .exif
        .as_deref()
        .and_then(|raw| metadata::rewrite_exif(raw, options.metadata));

    let meta = encode::Metadata {
        icc: icc_out.as_deref(),
        exif: exif_out.as_deref(),
    };
    let encoded = encode::encode_with_options(&image, options, &meta)?;

    let out_dir = match &options.output_dir {
        Some(dir) => PathBuf::from(dir),
        None => input.parent().map(Path::to_path_buf).unwrap_or_default(),
    };
    let stem = input
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "image".into());
    let output_path =
        output::write_unique(&out_dir, &stem, options.format.extension(), &encoded.bytes)?;

    Ok(Converted {
        output_path,
        output_bytes: encoded.bytes.len() as u64,
        quality: encoded.quality,
        width: encoded.width,
        height: encoded.height,
    })
}

/// JPEG for the UI: upright, sRGB, fitted into `max_side` (0 = full size).
/// The grid size comes from the disk cache when possible; any decode also fills the
/// cache's grid thumbnail and analysis, so each photo is decoded as few times as possible.
pub fn preview_jpeg(input: &Path, max_side: u32, cache: &Cache) -> Result<Vec<u8>, String> {
    let key = Cache::key(input).ok_or("can't read file")?;
    if max_side == GRID_SIZE
        && let Some(jpeg) = cache.read_thumb(&key, GRID_SIZE)
    {
        return Ok(jpeg);
    }

    let decoded = decode::decode(input)?;
    let (grid_jpeg, _) = fill_cache(input, &key, &decoded, cache)?;
    if max_side == GRID_SIZE {
        return Ok(grid_jpeg);
    }

    let mut image = if max_side == 0 {
        decoded.image
    } else {
        encode::thumbnail(&decoded.image, max_side)
    };
    if let Some(icc) = &decoded.icc {
        let _ = color::to_srgb(&mut image, icc);
    }
    encode::encode(&image, OutputFormat::Jpeg, 88, &encode::Metadata::default())
}

/// Analysis for the burst cleaner, from the cache or by decoding the photo.
pub fn analysis_for(input: &Path, cache: &Cache) -> Result<Analysis, String> {
    let key = Cache::key(input).ok_or("can't read file")?;
    if let Some(a) = cache.read_analysis(&key) {
        return Ok(a);
    }
    let decoded = decode::decode(input)?;
    Ok(fill_cache(input, &key, &decoded, cache)?.1)
}

/// From one decoded photo: write the grid thumbnail and the analysis to the cache.
fn fill_cache(
    input: &Path,
    key: &str,
    decoded: &decode::Decoded,
    cache: &Cache,
) -> Result<(Vec<u8>, Analysis), String> {
    // One fast ~1024 px copy feeds both the analysis and the thumbnail
    let mid = encode::thumbnail(&decoded.image, 1024);
    let mut thumb = encode::thumbnail(&mid, GRID_SIZE);
    if let Some(icc) = &decoded.icc {
        let _ = color::to_srgb(&mut thumb, icc);
    }
    let jpeg = encode::encode(&thumb, OutputFormat::Jpeg, 80, &encode::Metadata::default())?;
    cache.write_thumb(key, GRID_SIZE, &jpeg);

    let taken = decoded
        .exif
        .as_deref()
        .and_then(analysis::exif_taken_at_ms)
        .or_else(|| analysis::file_modified_ms(input));
    let a = analysis::analyze(decoded.image.dimensions(), &mid, taken);
    cache.write_analysis(key, &a);
    Ok((jpeg, a))
}

#[cfg(test)]
mod tests;
