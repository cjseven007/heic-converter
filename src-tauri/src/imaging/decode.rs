use std::path::Path;

use image::{DynamicImage, ImageDecoder, ImageReader, RgbImage};
use zune_heic::HeifDecoder;
use zune_heic::zune_core::bytestream::ZCursor;
use zune_heic::zune_core::colorspace::ColorSpace;

/// A decoded photo: upright 8-bit RGB pixels plus the metadata we may carry over.
pub struct Decoded {
    pub image: RgbImage,
    /// Embedded ICC colour profile (iPhone: "Display P3")
    pub icc: Option<Vec<u8>>,
    /// EXIF as a raw TIFF block (starts with "II*\0" or "MM\0*")
    pub exif: Option<Vec<u8>>,
}

pub fn is_heif(path: &Path) -> bool {
    matches!(
        path.extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase())
            .as_deref(),
        Some("heic" | "heif" | "hif")
    )
}

/// True if the file's content is an ISO-BMFF image (HEIC/HEIF/AVIF), whatever its
/// name says. Some apps export JPEGs named `.HEIC`, and renamed files happen.
pub fn looks_like_heif(path: &Path) -> bool {
    use std::io::Read;
    let mut head = [0u8; 12];
    std::fs::File::open(path)
        .and_then(|mut f| f.read_exact(&mut head))
        .is_ok()
        && &head[4..8] == b"ftyp"
}

pub fn decode(path: &Path) -> Result<Decoded, String> {
    if looks_like_heif(path) {
        decode_heif(path)
    } else {
        decode_with_image_crate(path)
    }
}

/// Width and height without decoding pixels (fast: only reads the headers).
pub fn dimensions(path: &Path) -> Option<(u32, u32)> {
    if looks_like_heif(path) {
        let data = std::fs::read(path).ok()?;
        let mut decoder = HeifDecoder::new(ZCursor::new(&data));
        decoder.decode_headers().ok()?;
        Some((decoder.width()? as u32, decoder.height()? as u32))
    } else {
        // Reads headers only. Swap width/height for EXIF orientations that rotate
        // 90°, so the size matches the upright image the user sees.
        let mut decoder = ImageReader::open(path)
            .ok()?
            .with_guessed_format()
            .ok()?
            .into_decoder()
            .ok()?;
        let (w, h) = decoder.dimensions();
        let rotated = decoder.orientation().is_ok_and(|o| {
            use image::metadata::Orientation::*;
            matches!(o, Rotate90 | Rotate270 | Rotate90FlipH | Rotate270FlipH)
        });
        Some(if rotated { (h, w) } else { (w, h) })
    }
}

/// HEIC/HEIF via zune-heic (pure Rust). It applies the HEIF rotation, mirroring and
/// cropping itself, so the returned pixels are already upright.
fn decode_heif(path: &Path) -> Result<Decoded, String> {
    let data = std::fs::read(path).map_err(|e| format!("can't read file: {e}"))?;
    let mut decoder = HeifDecoder::new(ZCursor::new(&data));
    let pixels = decoder.decode().map_err(|e| {
        let msg = format!("{e:?}");
        if msg.contains("bit_depth") {
            "10-bit HEIC isn't supported yet".to_string()
        } else {
            format!("can't decode HEIC: {msg}")
        }
    })?;

    let (w, h) = (
        decoder.width().unwrap_or(0) as u32,
        decoder.height().unwrap_or(0) as u32,
    );
    let colorspace = decoder.colorspace().unwrap_or(ColorSpace::RGB);
    let rgb = to_rgb8(pixels, colorspace)?;
    let image = RgbImage::from_raw(w, h, rgb).ok_or("decoded image has the wrong size")?;

    Ok(Decoded {
        image,
        icc: decoder.icc_data().cloned(),
        exif: decoder.exif_data().and_then(|e| tiff_block(e)),
    })
}

fn to_rgb8(pixels: Vec<u8>, colorspace: ColorSpace) -> Result<Vec<u8>, String> {
    Ok(match colorspace {
        ColorSpace::RGB => pixels,
        // Photos don't have transparency; drop alpha if present
        ColorSpace::RGBA => pixels
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|&[r, g, b, _]| [r, g, b])
            .collect(),
        ColorSpace::Luma => pixels.iter().flat_map(|&l| [l, l, l]).collect(),
        ColorSpace::LumaA => pixels
            .as_chunks::<2>()
            .0
            .iter()
            .flat_map(|&[l, _]| [l, l, l])
            .collect(),
        other => return Err(format!("unsupported colour space {other:?}")),
    })
}

/// JPEG / PNG / WebP via the `image` crate, applying the EXIF orientation.
fn decode_with_image_crate(path: &Path) -> Result<Decoded, String> {
    let mut decoder = ImageReader::open(path)
        .and_then(|r| r.with_guessed_format())
        .map_err(|e| format!("can't read file: {e}"))?
        .into_decoder()
        .map_err(|e| format!("can't decode image: {e}"))?;

    let icc = decoder.icc_profile().ok().flatten();
    let exif = decoder.exif_metadata().ok().flatten();
    let orientation = decoder.orientation().ok();

    let mut image =
        DynamicImage::from_decoder(decoder).map_err(|e| format!("can't decode image: {e}"))?;
    if let Some(o) = orientation {
        image.apply_orientation(o);
    }

    Ok(Decoded {
        image: image.to_rgb8(),
        icc,
        exif: exif.as_deref().and_then(tiff_block),
    })
}

/// EXIF can arrive with a prefix ("Exif\0\0", or HEIF's 4-byte offset).
/// Return just the TIFF block that EXIF readers and writers expect.
pub fn tiff_block(data: &[u8]) -> Option<Vec<u8>> {
    let search = &data[..data.len().min(64)];
    let start = search
        .windows(4)
        .position(|w| w == b"II*\0" || w == b"MM\0*")?;
    Some(data[start..].to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_every_colour_space_to_rgb() {
        let rgba = vec![1, 2, 3, 255, 4, 5, 6, 0];
        assert_eq!(to_rgb8(rgba, ColorSpace::RGBA).unwrap(), [1, 2, 3, 4, 5, 6]);
        assert_eq!(
            to_rgb8(vec![7, 200, 8, 100], ColorSpace::LumaA).unwrap(),
            [7, 7, 7, 8, 8, 8]
        );
        assert_eq!(to_rgb8(vec![9], ColorSpace::Luma).unwrap(), [9, 9, 9]);
        assert_eq!(to_rgb8(vec![1, 2, 3], ColorSpace::RGB).unwrap(), [1, 2, 3]);
    }
}