//! Pure-Rust `.tar.gz` extractor for Anakot Linux release archives.
//!
//! Avoids pulling external `tar` crates while enforcing strict safety checks:
//! - Validates tar header checksums (unsigned & signed fallback).
//! - Supports POSIX ustar prefixes, GNU `L` long names, and PAX `path=` headers.
//! - Ignores symlinks, hardlinks, and device nodes; rejects path traversal (`..`).
//! - Caps extracted executable size and total archive scan size against gzip bombs.

use crate::types::UpdateError;
use flate2::read::GzDecoder;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::Path;

const TAR_BLOCK_SIZE: usize = 512;
/// Maximum allowed extracted binary size (256 MiB).
const MAX_EXTRACTED_BINARY_BYTES: u64 = 256 * 1024 * 1024;
/// Maximum allowed uncompressed archive stream scan (512 MiB).
const MAX_ARCHIVE_SCAN_BYTES: u64 = 512 * 1024 * 1024;

/// Returns `true` if `asset_name` or download URL indicates a gzipped tar archive.
pub fn is_tar_gz_asset(name_or_url: &str) -> bool {
    let clean = name_or_url.split(['?', '#']).next().unwrap_or(name_or_url);
    let lower = clean.to_ascii_lowercase();
    lower.ends_with(".tar.gz") || lower.ends_with(".tgz")
}

/// Extract the `anakot` (or `anakot-linux-x86_64`) regular file from a `.tar.gz` archive
/// into `out_binary_path`, syncing bytes to disk and returning the extracted size.
pub fn extract_binary_from_tar_gz(
    archive_path: &Path,
    out_binary_path: &Path,
) -> Result<u64, UpdateError> {
    let file = File::open(archive_path)?;
    let mut decoder = GzDecoder::new(file);
    let mut scanned_bytes: u64 = 0;
    let mut pending_long_name: Option<String> = None;
    let mut pending_pax_path: Option<String> = None;

    let mut header = [0u8; TAR_BLOCK_SIZE];
    loop {
        if !read_tar_block(&mut decoder, &mut header)? {
            break;
        }
        scanned_bytes = scanned_bytes.saturating_add(TAR_BLOCK_SIZE as u64);
        if scanned_bytes > MAX_ARCHIVE_SCAN_BYTES {
            return Err(UpdateError::ArchiveError(
                "archive exceeds maximum uncompressed scan limit".to_string(),
            ));
        }

        // Two zero blocks (or single trailing zero block) signal end of archive.
        if header.iter().all(|&b| b == 0) {
            break;
        }

        verify_tar_checksum(&header)?;

        let typeflag = header[156];
        let size = parse_tar_size(&header[124..136])?;
        let padded_size = round_up_tar_block(size)?;

        if scanned_bytes.saturating_add(padded_size) > MAX_ARCHIVE_SCAN_BYTES {
            return Err(UpdateError::ArchiveError(
                "archive entry exceeds maximum uncompressed scan limit".to_string(),
            ));
        }

        // GNU long filename entry (`L`): data payload is the path of the next entry.
        if typeflag == b'L' {
            if size > 64 * 1024 {
                return Err(UpdateError::ArchiveError(
                    "GNU long filename exceeds 64 KiB".to_string(),
                ));
            }
            let mut buf = vec![0u8; size as usize];
            decoder
                .read_exact(&mut buf)
                .map_err(|e| UpdateError::ArchiveError(format!("truncated GNU long name: {e}")))?;
            skip_exact(&mut decoder, padded_size - size)?;
            scanned_bytes = scanned_bytes.saturating_add(padded_size);
            let name = cstr_bytes(&buf);
            pending_long_name = Some(name);
            continue;
        }

        // PAX extended header (`x`): extract optional `path=` override for the next entry.
        if typeflag == b'x' {
            if size > 64 * 1024 {
                skip_exact(&mut decoder, padded_size)?;
                scanned_bytes = scanned_bytes.saturating_add(padded_size);
                continue;
            }
            let mut buf = vec![0u8; size as usize];
            decoder
                .read_exact(&mut buf)
                .map_err(|e| UpdateError::ArchiveError(format!("truncated PAX header: {e}")))?;
            skip_exact(&mut decoder, padded_size - size)?;
            scanned_bytes = scanned_bytes.saturating_add(padded_size);
            if let Some(p) = parse_pax_path(&buf) {
                pending_pax_path = Some(p);
            }
            continue;
        }

        // PAX global header (`g`) or GNU long linkname (`K`): skip safely.
        if typeflag == b'g' || typeflag == b'K' {
            skip_exact(&mut decoder, padded_size)?;
            scanned_bytes = scanned_bytes.saturating_add(padded_size);
            continue;
        }

        let entry_path = if let Some(p) = pending_pax_path.take() {
            pending_long_name = None;
            p
        } else if let Some(p) = pending_long_name.take() {
            p
        } else {
            let name = cstr_bytes(&header[0..100]);
            let prefix = cstr_bytes(&header[345..500]);
            if prefix.is_empty() {
                name
            } else {
                format!("{prefix}/{name}")
            }
        };

        let is_regular_file = typeflag == b'0' || typeflag == 0;
        let matches_binary = is_regular_file && is_safe_target_binary_path(&entry_path)?;

        if matches_binary {
            if size == 0 {
                return Err(UpdateError::ArchiveError(format!(
                    "archive executable `{entry_path}` is empty"
                )));
            }
            if size > MAX_EXTRACTED_BINARY_BYTES {
                return Err(UpdateError::ArchiveError(format!(
                    "archive executable `{entry_path}` exceeds {} MiB limit",
                    MAX_EXTRACTED_BINARY_BYTES / (1024 * 1024)
                )));
            }

            let write_res = (|| -> Result<u64, UpdateError> {
                let mut out = File::create(out_binary_path)?;
                let mut limited = (&mut decoder).take(size);
                let copied = io::copy(&mut limited, &mut out)?;
                if copied != size {
                    return Err(UpdateError::ArchiveError(format!(
                        "truncated executable entry `{entry_path}` (expected {size} bytes, got {copied})"
                    )));
                }
                out.sync_all()?;
                Ok(copied)
            })();

            if let Err(err) = write_res {
                let _ = fs::remove_file(out_binary_path);
                return Err(err);
            }
            return write_res;
        }

        skip_exact(&mut decoder, padded_size)?;
        scanned_bytes = scanned_bytes.saturating_add(padded_size);
    }

    Err(UpdateError::ArchiveError(
        "archive does not contain an `anakot` or `anakot-linux-x86_64` executable".to_string(),
    ))
}

fn read_tar_block<R: Read>(reader: &mut R, buf: &mut [u8; TAR_BLOCK_SIZE]) -> Result<bool, UpdateError> {
    let mut filled = 0usize;
    while filled < TAR_BLOCK_SIZE {
        let n = reader
            .read(&mut buf[filled..])
            .map_err(|e| UpdateError::ArchiveError(format!("gzip/tar read error: {e}")))?;
        if n == 0 {
            if filled == 0 {
                return Ok(false);
            }
            return Err(UpdateError::ArchiveError(
                "unexpected EOF inside tar header block".to_string(),
            ));
        }
        filled += n;
    }
    Ok(true)
}

fn skip_exact<R: Read>(reader: &mut R, mut remaining: u64) -> Result<(), UpdateError> {
    let mut scratch = [0u8; 8192];
    while remaining > 0 {
        let to_read = remaining.min(scratch.len() as u64) as usize;
        let n = reader
            .read(&mut scratch[..to_read])
            .map_err(|e| UpdateError::ArchiveError(format!("truncated tar entry data: {e}")))?;
        if n == 0 {
            return Err(UpdateError::ArchiveError(
                "unexpected EOF while skipping tar entry".to_string(),
            ));
        }
        remaining -= n as u64;
    }
    Ok(())
}

fn verify_tar_checksum(header: &[u8; TAR_BLOCK_SIZE]) -> Result<(), UpdateError> {
    let expected = parse_octal(&header[148..156])
        .ok_or_else(|| UpdateError::ArchiveError("invalid tar header checksum field".to_string()))?;

    let mut unsigned_sum: u64 = 0;
    let mut signed_sum: i64 = 0;
    for (idx, &byte) in header.iter().enumerate() {
        let b = if (148..156).contains(&idx) { b' ' } else { byte };
        unsigned_sum += b as u64;
        signed_sum += (b as i8) as i64;
    }

    if unsigned_sum == expected || (signed_sum >= 0 && signed_sum as u64 == expected) {
        Ok(())
    } else {
        Err(UpdateError::ArchiveError(format!(
            "corrupt tar header checksum (expected {expected}, computed {unsigned_sum})"
        )))
    }
}

fn parse_tar_size(field: &[u8]) -> Result<u64, UpdateError> {
    // GNU base-256 positive integer encoding when high bit is set.
    if !field.is_empty() && (field[0] & 0x80) != 0 {
        let mut value: u64 = (field[0] & 0x7f) as u64;
        for &b in &field[1..] {
            value = value
                .checked_shl(8)
                .ok_or_else(|| UpdateError::ArchiveError("tar entry size overflow".to_string()))?
                | (b as u64);
        }
        return Ok(value);
    }
    parse_octal(field)
        .ok_or_else(|| UpdateError::ArchiveError("invalid octal size in tar header".to_string()))
}

fn parse_octal(field: &[u8]) -> Option<u64> {
    let trimmed: Vec<u8> = field
        .iter()
        .copied()
        .skip_while(|&b| b == b' ' || b == 0)
        .take_while(|&b| b != 0 && b != b' ')
        .collect();
    if trimmed.is_empty() {
        return Some(0);
    }
    let mut value: u64 = 0;
    for b in trimmed {
        if !(b'0'..=b'7').contains(&b) {
            return None;
        }
        value = value.checked_mul(8)?.checked_add((b - b'0') as u64)?;
    }
    Some(value)
}

fn round_up_tar_block(size: u64) -> Result<u64, UpdateError> {
    let rem = size % (TAR_BLOCK_SIZE as u64);
    if rem == 0 {
        Ok(size)
    } else {
        size.checked_add((TAR_BLOCK_SIZE as u64) - rem)
            .ok_or_else(|| UpdateError::ArchiveError("tar block padding overflow".to_string()))
    }
}

fn cstr_bytes(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..end]).to_string()
}

fn parse_pax_path(data: &[u8]) -> Option<String> {
    let text = std::str::from_utf8(data).ok()?;
    for line in text.lines() {
        if let Some((_, rest)) = line.split_once(' ') {
            if let Some(path) = rest.strip_prefix("path=") {
                return Some(path.to_string());
            }
        }
    }
    None
}

fn is_safe_target_binary_path(raw: &str) -> Result<bool, UpdateError> {
    let normalized = raw.replace('\\', "/");
    if normalized.starts_with('/') {
        return Err(UpdateError::ArchiveError(format!(
            "refusing archive entry with absolute path `{raw}`"
        )));
    }
    let mut parts = Vec::new();
    for segment in normalized.split('/') {
        if segment.is_empty() || segment == "." {
            continue;
        }
        if segment == ".." {
            return Err(UpdateError::ArchiveError(format!(
                "refusing archive entry with path traversal `{raw}`"
            )));
        }
        parts.push(segment);
    }
    // Only match top-level `anakot` or `<package-dir>/anakot` (depth 1 or 2).
    if parts.is_empty() || parts.len() > 2 {
        return Ok(false);
    }
    let basename = parts[parts.len() - 1];
    Ok(basename == "anakot" || basename == "anakot-linux-x86_64")
}

/// Build a tiny valid ustar `.tar.gz` archive in memory (helper used by tests).
#[cfg(test)]
pub(crate) fn build_test_tar_gz(entries: &[(&str, &[u8])]) -> Vec<u8> {
    use flate2::write::GzEncoder;
    use flate2::Compression;
    use std::io::Write;

    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    for (path, data) in entries {
        let mut header = [0u8; TAR_BLOCK_SIZE];
        let name_bytes = path.as_bytes();
        assert!(name_bytes.len() <= 100);
        header[..name_bytes.len()].copy_from_slice(name_bytes);
        header[100..108].copy_from_slice(b"0000755\0");
        header[108..116].copy_from_slice(b"0000000\0");
        header[116..124].copy_from_slice(b"0000000\0");
        let size_oct = format!("{:011o}\0", data.len());
        header[124..136].copy_from_slice(size_oct.as_bytes());
        header[136..148].copy_from_slice(b"00000000000\0");
        header[148..156].copy_from_slice(b"        ");
        header[156] = b'0';
        header[257..263].copy_from_slice(b"ustar\0");
        header[263..265].copy_from_slice(b"00");

        let sum: u64 = header.iter().map(|&b| b as u64).sum();
        let chk = format!("{sum:06o}\0 ");
        header[148..156].copy_from_slice(chk.as_bytes());

        encoder.write_all(&header).unwrap();
        encoder.write_all(data).unwrap();
        let pad = (TAR_BLOCK_SIZE - (data.len() % TAR_BLOCK_SIZE)) % TAR_BLOCK_SIZE;
        if pad > 0 {
            encoder.write_all(&vec![0u8; pad]).unwrap();
        }
    }
    // Two zero trailer blocks.
    encoder.write_all(&[0u8; TAR_BLOCK_SIZE * 2]).unwrap();
    encoder.finish().unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_anakot_binary_from_nested_tar_gz() {
        let tmp = tempfile::tempdir().unwrap();
        let archive_path = tmp.path().join("anakot-v0.2.0-linux-x86_64.tar.gz");
        let out_path = tmp.path().join("anakot.extracted");

        let payload = b"#!/bin/sh\necho anakot-0.2.0\n";
        let bytes = build_test_tar_gz(&[
            ("anakot-v0.2.0-linux-x86_64/README-LINUX.txt", b"hello"),
            ("anakot-v0.2.0-linux-x86_64/anakot", payload),
        ]);
        fs::write(&archive_path, bytes).unwrap();

        let extracted_len = extract_binary_from_tar_gz(&archive_path, &out_path).unwrap();
        assert_eq!(extracted_len, payload.len() as u64);
        assert_eq!(fs::read(&out_path).unwrap(), payload);
    }

    #[test]
    fn rejects_path_traversal_in_tar_gz() {
        let tmp = tempfile::tempdir().unwrap();
        let archive_path = tmp.path().join("evil.tar.gz");
        let out_path = tmp.path().join("out");

        let bytes = build_test_tar_gz(&[("../anakot", b"bad")]);
        fs::write(&archive_path, bytes).unwrap();

        assert!(matches!(
            extract_binary_from_tar_gz(&archive_path, &out_path),
            Err(UpdateError::ArchiveError(_))
        ));
        assert!(!out_path.exists());
    }

    #[cfg(unix)]
    #[test]
    fn extracts_binary_from_real_system_tar_gz() {
        let tmp = tempfile::tempdir().unwrap();
        let pkg_dir = tmp.path().join("anakot-v0.4.0-linux-x86_64");
        fs::create_dir_all(&pkg_dir).unwrap();
        let payload = b"#!/bin/sh\necho real-tar-v0.4.0\n";
        fs::write(pkg_dir.join("README-LINUX.txt"), b"notes").unwrap();
        fs::write(pkg_dir.join("install-linux.sh"), b"#!/bin/sh\n").unwrap();
        fs::write(pkg_dir.join("anakot"), payload).unwrap();

        let archive_path = tmp.path().join("anakot-v0.4.0-linux-x86_64.tar.gz");
        let status = std::process::Command::new("tar")
            .arg("-C")
            .arg(tmp.path())
            .arg("-czf")
            .arg(&archive_path)
            .arg("anakot-v0.4.0-linux-x86_64")
            .status();
        let Ok(status) = status else {
            return;
        };
        assert!(status.success(), "system tar -czf failed");

        let out_path = tmp.path().join("extracted_anakot");
        let len = extract_binary_from_tar_gz(&archive_path, &out_path).unwrap();
        assert_eq!(len, payload.len() as u64);
        assert_eq!(fs::read(&out_path).unwrap(), payload);
    }
}
