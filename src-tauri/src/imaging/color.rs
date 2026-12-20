use image::RgbImage;
use qcms::{DataType, Intent, Profile, Transform};
use rayon::prelude::*;

/// Convert pixels from their embedded ICC profile (e.g. Display P3) to sRGB in place.
/// Returns Ok(false) if the profile already is sRGB and nothing changed.
pub fn to_srgb(image: &mut RgbImage, icc: &[u8]) -> Result<bool, String> {
    let src = Profile::new_from_slice(icc, false).ok_or("unreadable colour profile")?;
    if src.is_sRGB() {
        return Ok(false);
    }
    let mut dst = Profile::new_sRGB();
    dst.precache_output_transform();
    let transform = Transform::new(&src, &dst, DataType::RGB8, Intent::Perceptual)
        .ok_or("can't convert this colour profile to sRGB")?;

    // Split into row bands so all CPU cores help; 24 MP takes well under a second.
    let row = image.width() as usize * 3;
    image
        .as_mut()
        .par_chunks_mut(row * 64)
        .for_each(|band| transform.apply(band));
    Ok(true)
}
