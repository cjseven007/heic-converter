use std::fs::{File, OpenOptions};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

/// Create a new empty file `dir/stem.ext`, or `dir/stem (1).ext`, `(2)`… if taken.
/// Uses create_new, so two conversions running in parallel can never pick the same
/// name or overwrite an existing file (including the original).
fn create_unique(dir: &Path, stem: &str, ext: &str) -> Result<(PathBuf, File), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("can't create output folder: {e}"))?;
    for n in 0..10_000 {
        let name = if n == 0 {
            format!("{stem}.{ext}")
        } else {
            format!("{stem} ({n}).{ext}")
        };
        let path = dir.join(name);
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(file) => return Ok((path, file)),
            Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("can't write output: {e}")),
        }
    }
    Err("too many files with the same name".into())
}

/// Write `bytes` to a new, uniquely named file (see `create_unique`).
pub fn write_unique(dir: &Path, stem: &str, ext: &str, bytes: &[u8]) -> Result<PathBuf, String> {
    let (path, mut file) = create_unique(dir, stem, ext)?;
    if let Err(e) = file.write_all(bytes) {
        let _ = std::fs::remove_file(&path);
        return Err(format!("can't write output: {e}"));
    }
    Ok(path)
}

/// Reserve a unique name for another program (FFmpeg) to write to. The empty file
/// holds the name until it is overwritten; delete it if the job fails.
pub fn reserve_unique(dir: &Path, stem: &str, ext: &str) -> Result<PathBuf, String> {
    Ok(create_unique(dir, stem, ext)?.0)
}
