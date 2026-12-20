//! Run with `cargo test` inside src-tauri.
//! HEIC tests use real photos from src-tauri/tests/fixtures/ and are skipped if missing:
//!   iphone.heic  - any photo straight from an iPhone (has Display P3 + EXIF)
//!   rotated.heic - optional: a HEIC whose EXIF orientation isn't 1

use std::path::{Path, PathBuf};

use exif::{In, Reader, Tag};
use image::{ImageReader, Rgb, RgbImage};

use super::*;

fn fixture(name: &str) -> Option<PathBuf> {
    let p = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name);
    if p.exists() {
        Some(p)
    } else {
        eprintln!("skipping: put a sample at {}", p.display());
        None
    }
}

/// Photo-like test image: gradients plus noise (noise makes it hard to compress,
/// like a real photo).
fn noisy_image(w: u32, h: u32) -> RgbImage {
    let mut seed = 12345u32;
    RgbImage::from_fn(w, h, |x, y| {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        let n = (seed % 40) as u8;
        Rgb([
            ((x * 255 / w) as u8).saturating_add(n),
            ((y * 255 / h) as u8).saturating_add(n),
            128u8.saturating_add(n),
        ])
    })
}

fn read_exif(path: &Path) -> Option<exif::Exif> {
    let file = std::fs::File::open(path).ok()?;
    Reader::new()
        .read_from_container(&mut std::io::BufReader::new(file))
        .ok()
}

fn orientation(exif: &exif::Exif) -> Option<u32> {
    exif.get_field(Tag::Orientation, In::PRIMARY)?
        .value
        .get_uint(0)
}

fn has_gps(exif: &exif::Exif) -> bool {
    exif.fields().any(|f| f.tag.context() == exif::Context::Gps)
}

fn opts(dir: &Path) -> ConvertOptions {
    ConvertOptions {
        output_dir: Some(dir.to_string_lossy().into_owned()),
        ..ConvertOptions::default()
    }
}

// ---------------------------------------------------------------------------

#[test]
fn iphone_heic_to_jpeg() {
    let Some(input) = fixture("iphone.heic") else {
        return;
    };
    let out = tempfile::tempdir().unwrap();
    let decoded = decode::decode(&input).unwrap();

    let res = convert_file(&input, &opts(out.path())).unwrap();
    assert_eq!(res.output_path.extension().unwrap(), "jpg");
    assert_eq!((res.width, res.height), decoded.image.dimensions());

    let img = ImageReader::open(&res.output_path)
        .unwrap()
        .decode()
        .unwrap();
    assert_eq!((img.width(), img.height()), decoded.image.dimensions());

    let exif = read_exif(&res.output_path).expect("EXIF kept");
    assert_eq!(orientation(&exif), Some(1));
    assert!(!has_gps(&exif), "GPS should be stripped by default");
    assert!(
        exif.get_field(Tag::Make, In::PRIMARY).is_some(),
        "camera make kept"
    );
}

#[test]
fn iphone_heic_p3_is_converted_to_srgb() {
    let Some(input) = fixture("iphone.heic") else {
        return;
    };
    let decoded = decode::decode(&input).unwrap();
    let Some(icc) = &decoded.icc else { return };
    let mut converted = decoded.image.clone();
    assert!(
        color::to_srgb(&mut converted, icc).unwrap(),
        "P3 is not sRGB"
    );
    assert_ne!(
        converted.as_raw(),
        decoded.image.as_raw(),
        "pixels should change"
    );
}

#[test]
fn rotated_heic_gets_orientation_1_and_upright_pixels() {
    let Some(input) = fixture("rotated.heic") else {
        return;
    };
    let out = tempfile::tempdir().unwrap();
    let decoded = decode::decode(&input).unwrap();
    let res = convert_file(&input, &opts(out.path())).unwrap();
    // The decoder already rotated the pixels, so the size must match and EXIF must say "upright".
    assert_eq!((res.width, res.height), decoded.image.dimensions());
    assert_eq!(orientation(&read_exif(&res.output_path).unwrap()), Some(1));
}

#[test]
fn metadata_modes() {
    let Some(input) = fixture("rotated.heic").or_else(|| fixture("iphone.heic")) else {
        return;
    };
    let out = tempfile::tempdir().unwrap();
    let run = |metadata| {
        let o = ConvertOptions {
            metadata,
            ..opts(out.path())
        };
        convert_file(&input, &o).unwrap().output_path
    };
    let all = read_exif(&run(MetadataMode::KeepAll)).unwrap();
    let basic = read_exif(&run(MetadataMode::KeepBasic)).unwrap();
    assert!(basic.fields().count() < all.fields().count());
    assert!(read_exif(&run(MetadataMode::StripAll)).is_none());
}

#[test]
fn ten_bit_heic_gives_a_clear_error() {
    let Some(input) = fixture("tenbit.heic") else {
        return;
    };
    let err = decode::decode(&input).err().unwrap();
    assert!(err.contains("10-bit"), "{err}");
}

#[test]
fn target_size_is_respected_for_jpeg_and_webp() {
    let img = noisy_image(2400, 1800);
    for format in [OutputFormat::Jpeg, OutputFormat::Webp] {
        let o = ConvertOptions {
            format,
            size_mode: SizeMode::TargetSize,
            target_size_kb: 200,
            ..ConvertOptions::default()
        };
        let e = encode::encode_with_options(&img, &o, &encode::Metadata::default()).unwrap();
        assert!(
            e.bytes.len() <= 200 * 1024,
            "{format:?}: {} bytes",
            e.bytes.len()
        );
        assert!(
            e.bytes.len() > 120 * 1024,
            "{format:?}: wasted quality ({} bytes)",
            e.bytes.len()
        );
    }
}

#[test]
fn png_target_size_shrinks_the_image() {
    let img = noisy_image(1200, 900);
    let o = ConvertOptions {
        format: OutputFormat::Png,
        size_mode: SizeMode::TargetSize,
        target_size_kb: 300,
        ..ConvertOptions::default()
    };
    let e = encode::encode_with_options(&img, &o, &encode::Metadata::default()).unwrap();
    assert!(e.bytes.len() <= 300 * 1024);
    assert!(e.width < 1200);
    assert_eq!(e.quality, None);
}

#[test]
fn max_dimension_never_upscales() {
    let img = noisy_image(800, 600);
    let o = ConvertOptions {
        size_mode: SizeMode::MaxDimension,
        max_dimension: 2048,
        ..ConvertOptions::default()
    };
    let e = encode::encode_with_options(&img, &o, &encode::Metadata::default()).unwrap();
    assert_eq!((e.width, e.height), (800, 600));

    let o = ConvertOptions {
        max_dimension: 400,
        ..o
    };
    let e = encode::encode_with_options(&img, &o, &encode::Metadata::default()).unwrap();
    assert_eq!((e.width, e.height), (400, 300));
}

/// Make a JPEG whose EXIF says "rotate 90° clockwise" (orientation 6), like a phone photo.
fn rotated_jpeg(dir: &Path) -> PathBuf {
    let fields = [
        exif::Field {
            tag: Tag::Orientation,
            ifd_num: In::PRIMARY,
            value: exif::Value::Short(vec![6]),
        },
        exif::Field {
            tag: Tag::Make,
            ifd_num: In::PRIMARY,
            value: exif::Value::Ascii(vec![b"TestCam".to_vec()]),
        },
        exif::Field {
            tag: Tag::GPSLatitudeRef,
            ifd_num: In::PRIMARY,
            value: exif::Value::Ascii(vec![b"N".to_vec()]),
        },
    ];
    let mut w = exif::experimental::Writer::new();
    fields.iter().for_each(|f| w.push_field(f));
    let mut tiff = std::io::Cursor::new(Vec::new());
    w.write(&mut tiff, false).unwrap();

    let meta = encode::Metadata {
        icc: None,
        exif: Some(tiff.get_ref()),
    };
    let bytes = encode::encode(&noisy_image(400, 300), OutputFormat::Jpeg, 90, &meta).unwrap();
    let path = dir.join("rotated.jpg");
    std::fs::write(&path, bytes).unwrap();
    path
}

#[test]
fn jpeg_exif_orientation_is_applied_once() {
    let dir = tempfile::tempdir().unwrap();
    let input = rotated_jpeg(dir.path());
    let out = dir.path().join("out");

    for format in [OutputFormat::Jpeg, OutputFormat::Png, OutputFormat::Webp] {
        let o = ConvertOptions {
            format,
            ..opts(&out)
        };
        let res = convert_file(&input, &o).unwrap();
        assert_eq!(
            (res.width, res.height),
            (300, 400),
            "{format:?} should be rotated upright"
        );

        let exif =
            read_exif(&res.output_path).unwrap_or_else(|| panic!("{format:?} lost its EXIF"));
        assert_eq!(orientation(&exif), Some(1), "{format:?}");
        assert!(!has_gps(&exif), "{format:?} kept GPS");
        assert!(
            exif.get_field(Tag::Make, In::PRIMARY).is_some(),
            "{format:?} lost Make"
        );

        // And the file is a valid image
        let img = ImageReader::open(&res.output_path)
            .unwrap()
            .decode()
            .unwrap();
        assert_eq!((img.width(), img.height()), (300, 400));
    }
}

#[test]
fn never_overwrites_existing_files() {
    let dir = tempfile::tempdir().unwrap();
    let a = output::write_unique(dir.path(), "IMG_1", "jpg", b"a").unwrap();
    let b = output::write_unique(dir.path(), "IMG_1", "jpg", b"b").unwrap();
    assert_eq!(a.file_name().unwrap(), "IMG_1.jpg");
    assert_eq!(b.file_name().unwrap(), "IMG_1 (1).jpg");
    assert_eq!(std::fs::read(&a).unwrap(), b"a");
}

#[test]
fn converting_jpeg_to_jpeg_in_place_keeps_the_original() {
    let dir = tempfile::tempdir().unwrap();
    let input = rotated_jpeg(dir.path());
    let before = std::fs::read(&input).unwrap();
    let o = ConvertOptions {
        output_dir: None,
        ..ConvertOptions::default()
    };
    let res = convert_file(&input, &o).unwrap();
    assert_ne!(res.output_path, input);
    assert_eq!(std::fs::read(&input).unwrap(), before);
}

// ---- M4 / M5 ------------------------------------------------------------------

use super::analysis::{self, hamming};
use super::similar::{SimilarOptions, group_similar};

fn shifted(img: &RgbImage, dx: u32, dy: u32) -> RgbImage {
    image::imageops::crop_imm(img, dx, dy, img.width() - dx, img.height() - dy).to_image()
}

#[test]
fn dhash_matches_the_same_shot_and_separates_different_ones() {
    let Some(input) = fixture("iphone.heic") else {
        return;
    };
    let photo = encode::thumbnail(&decode::decode(&input).unwrap().image, 1024);
    let h = analysis::dhash(&photo);

    // A "second shot of the burst": camera moved 2%, a bit brighter, recompressed
    let mut moved = shifted(&photo, photo.width() / 50, photo.height() / 50);
    moved
        .pixels_mut()
        .for_each(|p| p.0 = p.0.map(|v| v.saturating_add(12)));
    let jpeg =
        encode::encode(&moved, OutputFormat::Jpeg, 70, &encode::Metadata::default()).unwrap();
    let moved = image::load_from_memory(&jpeg).unwrap().to_rgb8();
    let near = hamming(h, analysis::dhash(&moved));
    assert!(near <= 8, "same shot should be close, got {near}");

    let different = hamming(h, analysis::dhash(&noisy_image(1024, 768)));
    assert!(
        different >= 20,
        "different photos should be far apart, got {different}"
    );
    let rotated = hamming(h, analysis::dhash(&image::imageops::rotate90(&photo)));
    assert!(
        rotated >= 16,
        "rotated framing should not match, got {rotated}"
    );
}

#[test]
fn blurry_photo_scores_lower_sharpness() {
    let sharp = noisy_image(800, 600);
    let blurry = image::imageops::blur(&sharp, 2.0);
    let a = analysis::analyze((800, 600), &sharp, None);
    let b = analysis::analyze((800, 600), &blurry, None);
    assert!(
        a.sharpness > b.sharpness * 2.0,
        "{} vs {}",
        a.sharpness,
        b.sharpness
    );
}

fn item(id: &str, t_ms: Option<i64>, dhash: u64, sharpness: f32) -> (String, analysis::Analysis) {
    let a = analysis::Analysis {
        width: 1,
        height: 1,
        taken_at_ms: t_ms,
        dhash,
        sharpness,
        clipped: 0.0,
    };
    (id.to_string(), a)
}

#[test]
fn grouping_uses_time_window_chains_and_picks_sharpest() {
    let burst = 0x0F0F_0F0F_0F0F_0F0F_u64;
    let other = !burst;
    let items = vec![
        // A burst of 3, each ~1 s apart, slightly different hashes (chain)
        item("b1", Some(10_000), burst, 50.0),
        item("b2", Some(11_000), burst ^ 0b111, 90.0),
        item("b3", Some(12_500), burst ^ 0b1111_1100, 70.0),
        // Same scene but 10 minutes later: separate moment, not grouped by default
        item("later", Some(610_000), burst, 60.0),
        // Different scene in the middle of the burst
        item("x", Some(11_500), other, 99.0),
        // No date
        item("nodate", None, burst, 10.0),
    ];
    let normal = SimilarOptions {
        max_distance: 10,
        window_seconds: Some(8.0),
    };
    let groups = group_similar(&items, normal);
    assert_eq!(groups.len(), 1);
    let ids: Vec<&str> = groups[0].photos.iter().map(|p| p.id.as_str()).collect();
    assert_eq!(ids, ["b1", "b2", "b3"]);
    assert_eq!(groups[0].best_id, "b2");
    assert!((groups[0].span_seconds - 2.5).abs() < 1e-9);
    assert_eq!(groups[0].photos[1].sharpness, 1.0);

    // Ignoring time groups everything with a matching hash, including undated photos
    let any_time = SimilarOptions {
        window_seconds: None,
        ..normal
    };
    let groups = group_similar(&items, any_time);
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].photos.len(), 5);
}

#[test]
fn exif_dates_parse_with_subseconds() {
    assert_eq!(
        analysis::parse_exif_datetime("1970:01:01 00:00:01"),
        Some(1000)
    );
    assert_eq!(
        analysis::parse_exif_datetime("2000-03-01 00:00:00"),
        Some(951_868_800_000)
    );
    assert_eq!(analysis::parse_exif_datetime("garbage"), None);
    let Some(input) = fixture("iphone.heic") else {
        return;
    };
    let exif = decode::decode(&input).unwrap().exif.unwrap();
    // 2026:04:06 20:32:51 + subsec 484
    let expected = analysis::parse_exif_datetime("2026:04:06 20:32:51").unwrap() + 484;
    assert_eq!(analysis::exif_taken_at_ms(&exif), Some(expected));
}

#[test]
fn preview_fills_disk_cache_once() {
    let Some(input) = fixture("iphone.heic") else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let c = cache::Cache::new(dir.path());
    let key = cache::Cache::key(&input).unwrap();
    assert!(c.read_thumb(&key, GRID_SIZE).is_none());

    let first = preview_jpeg(&input, GRID_SIZE, &c).unwrap();
    let thumb = image::load_from_memory(&first).unwrap();
    assert_eq!(thumb.width().max(thumb.height()), GRID_SIZE);
    assert!(
        c.read_analysis(&key).is_some(),
        "analysis cached as a side effect"
    );

    let start = std::time::Instant::now();
    let second = preview_jpeg(&input, GRID_SIZE, &c).unwrap();
    assert_eq!(first, second);
    assert!(
        start.elapsed().as_millis() < 50,
        "second load should come from disk"
    );

    // A bigger size decodes again but doesn't break the cache
    let big = image::load_from_memory(&preview_jpeg(&input, 2048, &c).unwrap()).unwrap();
    assert_eq!(big.width().max(big.height()), 2048);
    assert_eq!(
        analysis_for(&input, &c).unwrap(),
        c.read_analysis(&key).unwrap()
    );
}

#[test]
fn info_reads_heic_headers_and_exif() {
    let Some(input) = fixture("iphone.heic") else {
        return;
    };
    let i = info::photo_info(&input).unwrap();
    let decoded = decode::decode(&input).unwrap();
    assert_eq!(
        (i.width.unwrap(), i.height.unwrap()),
        decoded.image.dimensions()
    );
    assert!(
        i.camera.as_deref().unwrap_or("").contains("iPhone"),
        "{:?}",
        i.camera
    );
    assert!(
        i.taken_at.is_some() && i.aperture.is_some() && i.iso.is_some(),
        "{i:?}"
    );
    eprintln!("{i:?}");
}

#[test]
fn info_reads_gps_from_rotated_fixture() {
    let Some(input) = fixture("rotated.heic") else {
        return;
    };
    let i = info::photo_info(&input).unwrap();
    assert!((i.latitude.unwrap() - 3.1333).abs() < 0.01, "{i:?}");
    assert!((i.longitude.unwrap() - 101.0).abs() < 0.01, "{i:?}");
}

#[test]
fn jpeg_named_heic_still_decodes() {
    let dir = tempfile::tempdir().unwrap();
    let jpeg = encode::encode(
        &noisy_image(64, 48),
        OutputFormat::Jpeg,
        90,
        &encode::Metadata::default(),
    )
    .unwrap();
    let fake = dir.path().join("IMG_0001.HEIC");
    std::fs::write(&fake, jpeg).unwrap();
    assert_eq!(decode::decode(&fake).unwrap().image.dimensions(), (64, 48));
}

#[test]
fn sharp_subject_beats_blurry_subject_with_same_background() {
    // Same detailed background; only the centre (the "subject") differs
    let background = noisy_image(1024, 768);
    let subject_blurred = {
        let mut img = background.clone();
        let centre = image::imageops::crop_imm(&background, 256, 192, 512, 384).to_image();
        image::imageops::replace(&mut img, &image::imageops::blur(&centre, 3.0), 256, 192);
        img
    };
    let sharp = analysis::analyze((1024, 768), &background, None);
    let blurry = analysis::analyze((1024, 768), &subject_blurred, None);
    assert!(
        sharp.sharpness > blurry.sharpness * 1.5,
        "{} vs {}",
        sharp.sharpness,
        blurry.sharpness
    );
}

#[test]
fn decodes_common_image_formats_for_find_similar() {
    let dir = tempfile::tempdir().unwrap();
    let img = image::DynamicImage::ImageRgb8(noisy_image(120, 80));
    for ext in ["jpg", "png", "webp", "gif", "bmp", "tiff"] {
        let path = dir.path().join(format!("x.{ext}"));
        img.save(&path).unwrap();
        let d = decode::decode(&path).unwrap_or_else(|e| panic!("{ext}: {e}"));
        assert_eq!(d.image.dimensions(), (120, 80), "{ext}");
    }
}

#[test]
fn dimensions_follow_exif_rotation() {
    let dir = tempfile::tempdir().unwrap();
    let input = rotated_jpeg(dir.path()); // stored 400x300, EXIF says rotate 90°
    assert_eq!(decode::dimensions(&input), Some((300, 400)));
}
