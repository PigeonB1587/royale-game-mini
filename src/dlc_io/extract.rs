//! Stream ZIP entries into the private staging directory, never into a live install.
use super::{MAX_BYTES, MAX_FILES, invalid};
use std::{
    fs::{self, File},
    io::{self, BufReader, Read, Result},
    path::Path,
};
use zip::{CompressionMethod, ZipArchive};

fn valid_name(name: &str) -> bool {
    let component = |s: &str| {
        (1..=96).contains(&s.len())
            && s.bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
    };
    let mut parts = name.split('/');
    let file = parts.next_back().unwrap_or_default();
    // At most a wrapper directory, a package subdirectory and one nested level.
    if parts
        .enumerate()
        .any(|(i, part)| i >= 3 || !component(part))
    {
        return false;
    }
    if file.is_empty() {
        return !name.is_empty();
    }
    matches!(file.rsplit_once('.'), Some((stem, "png" | "json" | "atlas")) if component(stem))
}

pub(super) fn unpack(source: &Path, root: &Path) -> Result<()> {
    let file = File::open(source)?;
    let metadata = file.metadata()?;
    if !metadata.is_file() || metadata.len() > 128 << 20 {
        return Err(invalid("Expected a ZIP file up to 128 MiB"));
    }
    let mut archive = ZipArchive::new(BufReader::new(file))?;
    if archive.len() > MAX_FILES {
        return Err(invalid("Too many DLC archive entries"));
    }
    let mut remaining = MAX_BYTES;
    for i in 0..archive.len() {
        let entry = archive.by_index(i)?;
        let path = entry
            .enclosed_name()
            .ok_or_else(|| invalid("Invalid DLC path"))?;
        // Some ZIP writers store permissions without a Unix file type.
        let kind = entry.unix_mode().unwrap_or_default() & 0o170000;
        let expected = if entry.is_dir() { 0o040000 } else { 0o100000 };
        if !valid_name(entry.name())
            || (kind != 0 && kind != expected)
            || !matches!(
                entry.compression(),
                CompressionMethod::Stored | CompressionMethod::Deflated
            )
        {
            return Err(invalid("Unsupported DLC archive entry"));
        }
        let size = entry.size();
        remaining = remaining
            .checked_sub(size)
            .ok_or_else(|| invalid("Oversized DLC"))?;
        if entry.is_dir() {
            continue;
        }
        let destination = root.join(path);
        if let Some(parent) = destination.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut output = File::create_new(destination)?;
        // Bound actual output too. Reading through EOF triggers the ZIP CRC check.
        if io::copy(&mut entry.take(size + 1), &mut output)? != size {
            return Err(invalid("DLC entry size mismatch"));
        }
    }
    Ok(())
}
