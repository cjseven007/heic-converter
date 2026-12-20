use std::io::Cursor;

use exif::experimental::Writer;
use exif::{Context, Field, In, Reader, Tag, Value};

use super::options::MetadataMode;

/// Build the EXIF block for the output file from the original's EXIF (raw TIFF).
///
/// - Orientation is always set to 1, because the pixels were already rotated upright.
///   (Leaving the iPhone's value would make some viewers rotate the photo twice.)
/// - Pixel dimensions and the embedded thumbnail are dropped (they'd be wrong after resizing).
/// - `StripGps` removes location; `KeepBasic` keeps only dates and camera model.
pub fn rewrite_exif(raw: &[u8], mode: MetadataMode) -> Option<Vec<u8>> {
    if mode == MetadataMode::StripAll {
        return None;
    }
    let exif = Reader::new().read_raw(raw.to_vec()).ok()?;
    let little_endian = exif.little_endian();

    let fields: Vec<&Field> = exif
        .fields()
        .filter(|f| f.ifd_num == In::PRIMARY)
        .filter(|f| keep_field(f.tag, mode))
        .collect();

    // Some phones write fields the writer can't re-encode; fall back to the basics.
    write(&fields, little_endian).or_else(|| {
        let basic: Vec<&Field> = fields
            .iter()
            .copied()
            .filter(|f| keep_field(f.tag, MetadataMode::KeepBasic))
            .collect();
        write(&basic, little_endian)
    })
}

fn keep_field(tag: Tag, mode: MetadataMode) -> bool {
    // Always rebuilt or no longer accurate after conversion
    if matches!(
        tag,
        Tag::Orientation
            | Tag::PixelXDimension
            | Tag::PixelYDimension
            | Tag::ImageWidth
            | Tag::ImageLength
            | Tag::XResolution
            | Tag::YResolution
            | Tag::ResolutionUnit
    ) {
        return false;
    }
    match mode {
        MetadataMode::KeepAll => true,
        MetadataMode::StripGps => tag.context() != Context::Gps,
        MetadataMode::KeepBasic => matches!(
            tag,
            Tag::DateTime
                | Tag::DateTimeOriginal
                | Tag::DateTimeDigitized
                | Tag::OffsetTime
                | Tag::OffsetTimeOriginal
                | Tag::OffsetTimeDigitized
                | Tag::SubSecTimeOriginal
                | Tag::Make
                | Tag::Model
        ),
        MetadataMode::StripAll => false,
    }
}

fn write(fields: &[&Field], little_endian: bool) -> Option<Vec<u8>> {
    let orientation = Field {
        tag: Tag::Orientation,
        ifd_num: In::PRIMARY,
        value: Value::Short(vec![1]),
    };
    let mut writer = Writer::new();
    writer.push_field(&orientation);
    for f in fields {
        writer.push_field(f);
    }
    let mut buf = Cursor::new(Vec::new());
    writer.write(&mut buf, little_endian).ok()?;
    Some(buf.into_inner())
}
