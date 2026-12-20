//! Command-line converter: test the conversion code on real photos without the UI.
//!
//!   cargo run --release --example convert -- photo1.heic folder/*.heic --format jpeg --max-kb 500
//!
//! Options: --format jpeg|png|webp  --quality N  --max-kb N  --max-px N
//!          --metadata keepAll|keepBasic|stripGps|stripAll  --no-srgb  --out DIR

use std::path::PathBuf;
use std::time::Instant;

use heic_converter_lib::imaging::{
    ConvertOptions, MetadataMode, OutputFormat, SizeMode, convert_file,
};

fn main() {
    let mut opts = ConvertOptions::default();
    let mut files = Vec::new();
    let mut args = std::env::args().skip(1);

    while let Some(arg) = args.next() {
        let mut value = || {
            args.next()
                .unwrap_or_else(|| fail(&format!("{arg} needs a value")))
        };
        match arg.as_str() {
            "--format" => {
                opts.format = match value().as_str() {
                    "jpeg" | "jpg" => OutputFormat::Jpeg,
                    "png" => OutputFormat::Png,
                    "webp" => OutputFormat::Webp,
                    other => fail(&format!("unknown format {other}")),
                }
            }
            "--quality" => opts.quality = value().parse().unwrap_or_else(|_| fail("bad --quality")),
            "--max-kb" => {
                opts.size_mode = SizeMode::TargetSize;
                opts.target_size_kb = value().parse().unwrap_or_else(|_| fail("bad --max-kb"));
            }
            "--max-px" => {
                opts.size_mode = SizeMode::MaxDimension;
                opts.max_dimension = value().parse().unwrap_or_else(|_| fail("bad --max-px"));
            }
            "--metadata" => {
                opts.metadata = match value().as_str() {
                    "keepAll" => MetadataMode::KeepAll,
                    "keepBasic" => MetadataMode::KeepBasic,
                    "stripGps" => MetadataMode::StripGps,
                    "stripAll" => MetadataMode::StripAll,
                    other => fail(&format!("unknown metadata mode {other}")),
                }
            }
            "--no-srgb" => opts.to_srgb = false,
            "--out" => opts.output_dir = Some(value()),
            _ if arg.starts_with("--") => fail(&format!("unknown option {arg}")),
            _ => files.push(PathBuf::from(arg)),
        }
    }
    if files.is_empty() {
        fail("give at least one image file");
    }

    for file in files {
        let start = Instant::now();
        match convert_file(&file, &opts) {
            Ok(c) => println!(
                "{} -> {} ({}x{}, {} KB{}) in {} ms",
                file.display(),
                c.output_path.display(),
                c.width,
                c.height,
                c.output_bytes / 1024,
                c.quality
                    .map(|q| format!(", quality {q}"))
                    .unwrap_or_default(),
                start.elapsed().as_millis()
            ),
            Err(e) => eprintln!("{}: {e}", file.display()),
        }
    }
}

fn fail(msg: &str) -> ! {
    eprintln!("error: {msg}");
    std::process::exit(2)
}
