//! Times each step of a conversion: cargo run --release --example profile -- photo.heic
use std::path::Path;
use std::time::Instant;

use heic_converter_lib::imaging::{OutputFormat, color, decode, encode};

fn main() {
    let path = std::env::args().nth(1).expect("give a HEIC file");
    let t = Instant::now();
    let d = decode::decode(Path::new(&path)).unwrap();
    println!(
        "decode            {:>5} ms  ({}x{})",
        t.elapsed().as_millis(),
        d.image.width(),
        d.image.height()
    );

    let mut img = d.image.clone();
    let t = Instant::now();
    color::to_srgb(&mut img, d.icc.as_deref().unwrap()).unwrap();
    println!("P3 -> sRGB        {:>5} ms", t.elapsed().as_millis());

    let meta = encode::Metadata::default();
    for (name, f, q) in [
        ("jpeg q85", OutputFormat::Jpeg, 85),
        ("webp q80", OutputFormat::Webp, 80),
        ("png", OutputFormat::Png, 0),
    ] {
        let t = Instant::now();
        let b = encode::encode(&img, f, q, &meta).unwrap();
        println!(
            "encode {name:<10} {:>5} ms  ({} KB)",
            t.elapsed().as_millis(),
            b.len() / 1024
        );
    }

    for (name, optimize) in [("jpeg-encoder", false), ("jpeg-encoder opt", true)] {
        let t = Instant::now();
        let mut out = Vec::new();
        let mut enc = jpeg_encoder::Encoder::new(&mut out, 85);
        enc.set_optimized_huffman_tables(optimize);
        enc.encode(
            img.as_raw(),
            img.width() as u16,
            img.height() as u16,
            jpeg_encoder::ColorType::Rgb,
        )
        .unwrap();
        println!(
            "encode {name:<16} {:>5} ms  ({} KB)",
            t.elapsed().as_millis(),
            out.len() / 1024
        );
    }

    let t = Instant::now();
    let _ = encode::fit_within(&img, 320);
    println!("resize Lanczos 320 {:>4} ms", t.elapsed().as_millis());
    let t = Instant::now();
    let _ = image::imageops::thumbnail(&img, 320, 427);
    println!("resize thumbnail() {:>4} ms", t.elapsed().as_millis());
}
