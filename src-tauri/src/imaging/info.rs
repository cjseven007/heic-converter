//! Details for the viewer's info panel. Reads only headers and EXIF (no pixel decoding).

use std::path::Path;

use exif::{Exif, In, Reader, Tag};
use serde::Serialize;

use super::decode;

#[derive(Serialize, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct PhotoInfo {
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub size_bytes: u64,
    pub taken_at: Option<String>,
    pub camera: Option<String>,
    pub lens: Option<String>,
    pub focal_length: Option<String>,
    pub aperture: Option<String>,
    pub exposure: Option<String>,
    pub iso: Option<String>,
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
}

pub fn photo_info(path: &Path) -> Result<PhotoInfo, String> {
    let size_bytes = std::fs::metadata(path).map_err(|e| e.to_string())?.len();
    let (width, height) = decode::dimensions(path).unzip();
    let mut info = PhotoInfo {
        width,
        height,
        size_bytes,
        ..Default::default()
    };

    // kamadak-exif reads EXIF straight out of HEIF, JPEG, PNG and WebP containers
    let Ok(file) = std::fs::File::open(path) else {
        return Ok(info);
    };
    let Ok(exif) = Reader::new().read_from_container(&mut std::io::BufReader::new(file)) else {
        return Ok(info);
    };

    let text = |tag: Tag| {
        exif.get_field(tag, In::PRIMARY)
            .map(|f| {
                f.display_value()
                    .with_unit(&exif)
                    .to_string()
                    .trim_matches('"')
                    .to_string()
            })
            .filter(|s| !s.is_empty())
    };
    info.taken_at = text(Tag::DateTimeOriginal).or_else(|| text(Tag::DateTime));
    info.camera = match (text(Tag::Make), text(Tag::Model)) {
        // Avoid "Apple Apple iPhone"-style duplicates
        (Some(make), Some(model)) if model.starts_with(&make) => Some(model),
        (Some(make), Some(model)) => Some(format!("{make} {model}")),
        (make, model) => make.or(model),
    };
    info.lens = text(Tag::LensModel);
    info.focal_length = text(Tag::FocalLength);
    info.aperture = text(Tag::FNumber);
    info.exposure = text(Tag::ExposureTime);
    info.iso = text(Tag::PhotographicSensitivity);
    info.latitude = gps_degrees(&exif, Tag::GPSLatitude, Tag::GPSLatitudeRef, b'S');
    info.longitude = gps_degrees(&exif, Tag::GPSLongitude, Tag::GPSLongitudeRef, b'W');
    Ok(info)
}

/// Degrees/minutes/seconds rationals + N/S/E/W -> signed decimal degrees.
fn gps_degrees(exif: &Exif, value: Tag, reference: Tag, negative: u8) -> Option<f64> {
    let field = exif.get_field(value, In::PRIMARY)?;
    let exif::Value::Rational(dms) = &field.value else {
        return None;
    };
    let parts: Vec<f64> = dms.iter().map(|r| r.to_f64()).collect();
    let deg = parts.first()?
        + parts.get(1).unwrap_or(&0.0) / 60.0
        + parts.get(2).unwrap_or(&0.0) / 3600.0;
    let is_negative = matches!(
        exif.get_field(reference, In::PRIMARY).map(|f| &f.value),
        Some(exif::Value::Ascii(v)) if v.first().and_then(|s| s.first()) == Some(&negative)
    );
    Some(if is_negative { -deg } else { deg })
}
