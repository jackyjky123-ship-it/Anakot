//! SHA-256 verification and atomic executable replacement with rollback.

use crate::manifest::validate_sha256_hex;
use crate::types::UpdateError;
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static STAGE_SEQ: AtomicU64 = AtomicU64::new(0);

/// Compute the lowercase 64-character hex SHA-256 digest of a file using streaming 64 KiB reads.
pub fn compute_sha256_file(path: &Path) -> Result<String, UpdateError> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex::encode(hasher.finalize()))
}

/// Verify that `path` matches `expected_hex` (64 hex chars, case-insensitive).
/// Returns the computed lowercase digest on success or `UpdateError::ChecksumMismatch` on mismatch.
pub fn verify_sha256_file(path: &Path, expected_hex: &str) -> Result<String, UpdateError> {
    let expected = validate_sha256_hex(expected_hex)?;
    let actual = compute_sha256_file(path)?;
    if actual != expected {
        return Err(UpdateError::ChecksumMismatch { expected, actual });
    }
    Ok(actual)
}

/// Resolve `target_exe` through any symlinks so upfront writability probes,
/// download staging, and atomic replacement all operate on the real binary's directory.
pub fn resolve_executable_target(target_exe: &Path) -> PathBuf {
    match fs::symlink_metadata(target_exe) {
        Ok(meta) if meta.file_type().is_symlink() => {
            fs::canonicalize(target_exe).unwrap_or_else(|_| target_exe.to_path_buf())
        }
        _ => target_exe.to_path_buf(),
    }
}

/// Probe whether the real install directory of `target_exe` (resolving symlinks first)
/// is writable by creating and immediately deleting a tiny temp file.
/// Returns `UpdateError::ReadOnlyInstallDir` with actionable guidance when permission is denied
/// or the filesystem is mounted read-only.
pub fn ensure_install_dir_writable(
    target_exe: &Path,
    fallback_install_dir: Option<&Path>,
) -> Result<PathBuf, UpdateError> {
    let resolved_target = resolve_executable_target(target_exe);
    let target_dir = resolved_target
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."));

    let seq = STAGE_SEQ.fetch_add(1, Ordering::Relaxed);
    let probe = target_dir.join(format!(".anakot.writeprobe.{}.{seq}.tmp", std::process::id()));
    match File::create(&probe) {
        Ok(f) => {
            drop(f);
            let _ = fs::remove_file(&probe);
            Ok(target_dir)
        }
        Err(err) => {
            if is_read_only_or_permission_error(&err) {
                Err(make_read_only_error(&target_dir, fallback_install_dir, &err))
            } else {
                Err(UpdateError::Io(err))
            }
        }
    }
}

/// Atomically replace `target_exe` with `staged_binary`:
/// 1. Resolves symlinks on `target_exe` if present so we replace the real binary cleanly.
/// 2. Stages a sibling `.anakot.update.<pid>.<seq>.tmp` inside `target_dir` (avoiding `EXDEV`).
/// 3. Applies `0o755` permissions on Unix and calls `sync_all()`.
/// 4. Creates a backup at `<target_dir>/.anakot.prev.bak` (via hard-link, or copy fallback).
/// 5. Atomically swaps via `fs::rename(&sibling_tmp, &resolved_target)` (zero window where
///    `target_exe` is absent and safe against `ETXTBSY` on Linux for running binaries).
/// 6. Restores `.anakot.prev.bak` automatically if the swap fails; removes `.bak` on success.
pub fn atomic_install_binary(
    staged_binary: &Path,
    target_exe: &Path,
    fallback_install_dir: Option<&Path>,
) -> Result<PathBuf, UpdateError> {
    let staged_meta = fs::metadata(staged_binary)?;
    if staged_meta.len() == 0 {
        return Err(UpdateError::ArchiveError(
            "refusing to install an empty binary".to_string(),
        ));
    }

    // If `target_exe` is a symlink, replace the symlink target so launchers keep working.
    let resolved_target = resolve_executable_target(target_exe);

    let target_dir = ensure_install_dir_writable(&resolved_target, fallback_install_dir)?;

    let seq = STAGE_SEQ.fetch_add(1, Ordering::Relaxed);
    let sibling_tmp = target_dir.join(format!(".anakot.update.{}.{seq}.tmp", std::process::id()));
    let backup_path = target_dir.join(".anakot.prev.bak");

    // Stage bytes into sibling file on the same filesystem as `resolved_target`.
    let stage_res = (|| -> Result<(), UpdateError> {
        let mut src = File::open(staged_binary)?;
        let mut dst = File::create(&sibling_tmp).map_err(|err| {
            if is_read_only_or_permission_error(&err) {
                make_read_only_error(&target_dir, fallback_install_dir, &err)
            } else {
                UpdateError::Io(err)
            }
        })?;
        io::copy(&mut src, &mut dst)?;
        dst.flush()?;
        set_executable_permissions(&sibling_tmp)?;
        dst.sync_all()?;
        Ok(())
    })();

    if let Err(err) = stage_res {
        let _ = fs::remove_file(&sibling_tmp);
        return Err(err);
    }

    // Create a sibling backup of the existing executable before atomic swap.
    let had_existing = resolved_target.exists();
    if had_existing {
        let _ = fs::remove_file(&backup_path);
        let backup_res = fs::hard_link(&resolved_target, &backup_path)
            .or_else(|_| fs::copy(&resolved_target, &backup_path).map(|_| ()));
        if let Err(err) = backup_res {
            let _ = fs::remove_file(&sibling_tmp);
            return Err(if is_read_only_or_permission_error(&err) {
                make_read_only_error(&target_dir, fallback_install_dir, &err)
            } else {
                UpdateError::Io(err)
            });
        }
    }

    // Atomic POSIX rename over the running executable (never triggers ETXTBSY on Linux).
    if let Err(rename_err) = fs::rename(&sibling_tmp, &resolved_target) {
        let _ = fs::remove_file(&sibling_tmp);
        if had_existing && backup_path.exists() && !resolved_target.exists() {
            let _ = fs::rename(&backup_path, &resolved_target);
        } else {
            let _ = fs::remove_file(&backup_path);
        }
        return Err(if is_read_only_or_permission_error(&rename_err) {
            make_read_only_error(&target_dir, fallback_install_dir, &rename_err)
        } else {
            UpdateError::Io(rename_err)
        });
    }

    // Best-effort directory fsync for crash durability.
    #[cfg(unix)]
    if let Ok(dir_handle) = File::open(&target_dir) {
        let _ = dir_handle.sync_all();
    }

    if had_existing {
        let _ = fs::remove_file(&backup_path);
    }

    Ok(resolved_target)
}

#[cfg(unix)]
fn set_executable_permissions(path: &Path) -> Result<(), UpdateError> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(0o755))?;
    Ok(())
}

#[cfg(not(unix))]
fn set_executable_permissions(_path: &Path) -> Result<(), UpdateError> {
    Ok(())
}

fn is_read_only_or_permission_error(err: &io::Error) -> bool {
    if err.kind() == io::ErrorKind::PermissionDenied {
        return true;
    }
    #[cfg(unix)]
    if matches!(err.raw_os_error(), Some(13 | 30)) {
        // EACCES (13) or EROFS (30)
        return true;
    }
    false
}

fn make_read_only_error(
    target_dir: &Path,
    fallback_install_dir: Option<&Path>,
    err: &io::Error,
) -> UpdateError {
    let suggested_path = fallback_install_dir
        .map(|dir| dir.join("anakot"))
        .unwrap_or_else(|| PathBuf::from("~/.local/bin/anakot"));
    UpdateError::ReadOnlyInstallDir {
        target_dir: target_dir.to_path_buf(),
        suggested_path,
        detail: err.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verify_sha256_accepts_match_and_rejects_mismatch() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("bin");
        fs::write(&file, b"hello anakot").unwrap();

        let digest = compute_sha256_file(&file).unwrap();
        assert_eq!(verify_sha256_file(&file, &digest).unwrap(), digest);

        let wrong = "0".repeat(64);
        assert!(matches!(
            verify_sha256_file(&file, &wrong),
            Err(UpdateError::ChecksumMismatch { .. })
        ));
    }

    #[test]
    fn atomic_install_swaps_binary_and_preserves_0755() {
        let tmp = tempfile::tempdir().unwrap();
        let target = tmp.path().join("anakot");
        let staged = tmp.path().join("staged_download");

        fs::write(&target, b"#!/bin/sh\necho old\n").unwrap();
        fs::write(&staged, b"#!/bin/sh\necho new\n").unwrap();

        let installed = atomic_install_binary(&staged, &target, None).unwrap();
        assert_eq!(installed, target);
        assert_eq!(fs::read(&target).unwrap(), b"#!/bin/sh\necho new\n");
        assert!(!tmp.path().join(".anakot.prev.bak").exists());

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&target).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o755);
        }
    }

    #[cfg(unix)]
    #[test]
    fn atomic_install_reports_read_only_dir_cleanly() {
        use std::os::unix::fs::PermissionsExt;

        // Running tests as root bypasses POSIX directory mode bits; skip only if euid == 0.
        if std::fs::read_to_string("/proc/self/status")
            .ok()
            .and_then(|s| {
                s.lines()
                    .find(|l| l.starts_with("Uid:"))
                    .and_then(|l| l.split_whitespace().nth(2))
                    .map(|euid| euid == "0")
            })
            .unwrap_or(false)
        {
            return;
        }

        let tmp = tempfile::tempdir().unwrap();
        let ro_dir = tmp.path().join("readonly_bin");
        fs::create_dir_all(&ro_dir).unwrap();
        let target = ro_dir.join("anakot");
        fs::write(&target, b"old-binary").unwrap();
        fs::set_permissions(&ro_dir, fs::Permissions::from_mode(0o555)).unwrap();

        let staged = tmp.path().join("staged");
        fs::write(&staged, b"new-binary").unwrap();

        let fallback = tmp.path().join("local_bin");
        let res = atomic_install_binary(&staged, &target, Some(&fallback));

        // Restore write permissions before assertions so tempdir cleanup always succeeds.
        fs::set_permissions(&ro_dir, fs::Permissions::from_mode(0o755)).unwrap();

        match res {
            Err(UpdateError::ReadOnlyInstallDir {
                target_dir,
                suggested_path,
                ..
            }) => {
                assert_eq!(target_dir, ro_dir);
                assert_eq!(suggested_path, fallback.join("anakot"));
            }
            other => panic!("expected ReadOnlyInstallDir, got {other:?}"),
        }
        assert_eq!(fs::read(&target).unwrap(), b"old-binary");
    }

    #[cfg(unix)]
    #[test]
    fn ensure_install_dir_writable_resolves_symlink_to_readonly_real_target() {
        use std::os::unix::fs::{symlink, PermissionsExt};

        if std::fs::read_to_string("/proc/self/status")
            .ok()
            .and_then(|s| {
                s.lines()
                    .find(|l| l.starts_with("Uid:"))
                    .and_then(|l| l.split_whitespace().nth(2))
                    .map(|euid| euid == "0")
            })
            .unwrap_or(false)
        {
            return;
        }

        let tmp = tempfile::tempdir().unwrap();
        let rw_link_dir = tmp.path().join("rw_links");
        let ro_real_dir = tmp.path().join("ro_real");
        fs::create_dir_all(&rw_link_dir).unwrap();
        fs::create_dir_all(&ro_real_dir).unwrap();

        let real_target = ro_real_dir.join("anakot");
        let link_path = rw_link_dir.join("anakot");
        fs::write(&real_target, b"real-old").unwrap();
        symlink(&real_target, &link_path).unwrap();
        fs::set_permissions(&ro_real_dir, fs::Permissions::from_mode(0o555)).unwrap();

        let res = ensure_install_dir_writable(&link_path, None);

        fs::set_permissions(&ro_real_dir, fs::Permissions::from_mode(0o755)).unwrap();

        let canonical_ro_dir = fs::canonicalize(&ro_real_dir).unwrap();
        match res {
            Err(UpdateError::ReadOnlyInstallDir { target_dir, .. }) => {
                assert_eq!(target_dir, canonical_ro_dir);
            }
            other => panic!("expected ReadOnlyInstallDir on real target dir, got {other:?}"),
        }
    }
}
