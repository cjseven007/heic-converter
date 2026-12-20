//! Times thumbnail generation: cargo run --release --example thumb -- photo.heic
use heic_converter_lib::imaging::{GRID_SIZE, cache::Cache, preview_jpeg};
use std::time::Instant;
fn main() {
    let path = std::path::PathBuf::from(std::env::args().nth(1).expect("give a HEIC file"));
    let dir = std::env::temp_dir().join("heic-thumb-bench");
    let cache = Cache::new(&dir);
    cache.clear();
    for (label, size) in [
        ("grid, first time", GRID_SIZE),
        ("grid, cached", GRID_SIZE),
        ("viewer 2048", 2048),
        ("full size", 0),
    ] {
        let t = Instant::now();
        let b = preview_jpeg(&path, size, &cache).unwrap();
        println!(
            "{label:<18} {:>5} ms  ({} KB)",
            t.elapsed().as_millis(),
            b.len() / 1024
        );
    }
}
