//! Safe symlink installer for placing the `anakot` CLI on the user's `PATH`.
//!
//! Only symlinks owned by this installer are created, updated, or removed; a
//! regular executable installed by a package manager or copied manually is
//! never overwritten or deleted.

use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CliInstallStatus {
    Installed {
        link_path: PathBuf,
        target_exe: PathBuf,
        on_path: bool,
        is_symlink: bool,
    },
    Outdated {
        link_path: PathBuf,
        points_to: PathBuf,
        current_exe: PathBuf,
        is_symlink: bool,
    },
    NotInstalled {
        target_link: PathBuf,
    },
    Unavailable(String),
}

pub fn default_cli_bin_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        dirs::data_local_dir().map(|d| d.join("anakot").join("bin"))
    }
    #[cfg(not(windows))]
    {
        dirs::home_dir().map(|h| h.join(".local").join("bin"))
    }
}

pub fn cli_binary_name() -> &'static str {
    if cfg!(windows) {
        "anakot.exe"
    } else {
        "anakot"
    }
}

pub fn is_dir_on_path(dir: &Path, path_env: Option<&OsStr>) -> bool {
    let Some(path_env) = path_env else {
        return false;
    };
    let target_norm = fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
    std::env::split_paths(path_env).any(|entry| {
        if entry == dir {
            return true;
        }
        fs::canonicalize(&entry).unwrap_or(entry) == target_norm
    })
}

pub fn inspect_cli_install_at(
    bin_dir: &Path,
    current_exe: &Path,
    path_env: Option<&OsStr>,
) -> CliInstallStatus {
    let link_path = bin_dir.join(cli_binary_name());
    let meta = match fs::symlink_metadata(&link_path) {
        Ok(m) => m,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            return CliInstallStatus::NotInstalled {
                target_link: link_path,
            };
        }
        Err(err) => {
            return CliInstallStatus::Unavailable(format!(
                "Unable to inspect {}: {err}",
                link_path.display()
            ));
        }
    };

    let is_symlink = meta.file_type().is_symlink();
    let current_norm = fs::canonicalize(current_exe).unwrap_or_else(|_| current_exe.to_path_buf());
    let resolved_target = fs::canonicalize(&link_path)
        .or_else(|_| fs::read_link(&link_path))
        .unwrap_or_else(|_| link_path.clone());

    if resolved_target == current_norm {
        CliInstallStatus::Installed {
            link_path,
            target_exe: current_norm,
            on_path: is_dir_on_path(bin_dir, path_env),
            is_symlink,
        }
    } else {
        CliInstallStatus::Outdated {
            link_path,
            points_to: resolved_target,
            current_exe: current_norm,
            is_symlink,
        }
    }
}

pub fn install_cli_symlink_at(bin_dir: &Path, current_exe: &Path) -> Result<PathBuf, String> {
    if !current_exe.is_file() {
        return Err(format!(
            "Current executable not found: {}",
            current_exe.display()
        ));
    }
    let canonical_exe = fs::canonicalize(current_exe).unwrap_or_else(|_| current_exe.to_path_buf());
    fs::create_dir_all(bin_dir)
        .map_err(|err| format!("Failed to create {}: {err}", bin_dir.display()))?;
    let link_path = bin_dir.join(cli_binary_name());

    match fs::symlink_metadata(&link_path) {
        Ok(meta) if !meta.file_type().is_symlink() => {
            let existing_norm =
                fs::canonicalize(&link_path).unwrap_or_else(|_| link_path.clone());
            if existing_norm == canonical_exe {
                return Ok(link_path);
            }
            return Err(format!(
                "Refusing to overwrite existing non-symlink file at {}",
                link_path.display()
            ));
        }
        Ok(_) => {}
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
        Err(err) => {
            return Err(format!(
                "Failed to inspect {}: {err}",
                link_path.display()
            ));
        }
    }

    #[cfg(unix)]
    {
        let tmp_link = bin_dir.join(format!(".{}.tmp.{}", cli_binary_name(), std::process::id()));
        let _ = fs::remove_file(&tmp_link);
        std::os::unix::fs::symlink(&canonical_exe, &tmp_link).map_err(|err| {
            format!("Failed to create symlink {}: {err}", tmp_link.display())
        })?;
        if let Err(err) = fs::rename(&tmp_link, &link_path) {
            let _ = fs::remove_file(&tmp_link);
            return Err(format!(
                "Failed to install symlink at {}: {err}",
                link_path.display()
            ));
        }
        Ok(link_path)
    }

    #[cfg(not(unix))]
    {
        Err("Automatic PATH symlink installation is supported on Unix systems".to_string())
    }
}

pub fn uninstall_cli_symlink_at(bin_dir: &Path) -> Result<bool, String> {
    let link_path = bin_dir.join(cli_binary_name());
    let meta = match fs::symlink_metadata(&link_path) {
        Ok(m) => m,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(err) => {
            return Err(format!(
                "Failed to inspect {}: {err}",
                link_path.display()
            ));
        }
    };
    if !meta.file_type().is_symlink() {
        return Err(format!(
            "Refusing to remove non-symlink binary at {}",
            link_path.display()
        ));
    }
    fs::remove_file(&link_path)
        .map_err(|err| format!("Failed to remove symlink {}: {err}", link_path.display()))?;
    Ok(true)
}

pub fn inspect_cli_install() -> CliInstallStatus {
    let Some(bin_dir) = default_cli_bin_dir() else {
        return CliInstallStatus::Unavailable("Could not determine user bin directory".to_string());
    };
    let current_exe = anakot_mcp::clients::current_anakot_executable();
    let path_env = std::env::var_os("PATH");
    inspect_cli_install_at(&bin_dir, &current_exe, path_env.as_deref())
}

pub fn install_cli_symlink() -> Result<PathBuf, String> {
    let bin_dir = default_cli_bin_dir()
        .ok_or_else(|| "Could not determine user bin directory".to_string())?;
    let current_exe = anakot_mcp::clients::current_anakot_executable();
    install_cli_symlink_at(&bin_dir, &current_exe)
}

pub fn uninstall_cli_symlink() -> Result<bool, String> {
    let bin_dir = default_cli_bin_dir()
        .ok_or_else(|| "Could not determine user bin directory".to_string())?;
    uninstall_cli_symlink_at(&bin_dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn cli_installer_install_inspect_outdated_uninstall_and_protects_regular_binary() {
        let tmp = tempfile::tempdir().unwrap();
        let bin_dir = tmp.path().join("bin");
        let exe_v1 = tmp.path().join("anakot-v1");
        let exe_v2 = tmp.path().join("anakot-v2");
        fs::write(&exe_v1, b"v1").unwrap();
        fs::write(&exe_v2, b"v2").unwrap();

        let status = inspect_cli_install_at(&bin_dir, &exe_v1, Some(bin_dir.as_os_str()));
        assert_eq!(
            status,
            CliInstallStatus::NotInstalled {
                target_link: bin_dir.join(cli_binary_name())
            }
        );

        let installed = install_cli_symlink_at(&bin_dir, &exe_v1).unwrap();
        assert_eq!(installed, bin_dir.join(cli_binary_name()));

        let status_on = inspect_cli_install_at(&bin_dir, &exe_v1, Some(bin_dir.as_os_str()));
        assert!(matches!(
            status_on,
            CliInstallStatus::Installed {
                on_path: true,
                is_symlink: true,
                ..
            }
        ));
        let status_off = inspect_cli_install_at(&bin_dir, &exe_v1, Some(OsStr::new("/usr/bin")));
        assert!(matches!(
            status_off,
            CliInstallStatus::Installed {
                on_path: false,
                is_symlink: true,
                ..
            }
        ));

        let outdated = inspect_cli_install_at(&bin_dir, &exe_v2, Some(bin_dir.as_os_str()));
        assert!(matches!(
            outdated,
            CliInstallStatus::Outdated {
                is_symlink: true,
                ..
            }
        ));

        install_cli_symlink_at(&bin_dir, &exe_v2).unwrap();
        assert!(matches!(
            inspect_cli_install_at(&bin_dir, &exe_v2, Some(bin_dir.as_os_str())),
            CliInstallStatus::Installed {
                on_path: true,
                is_symlink: true,
                ..
            }
        ));

        assert!(uninstall_cli_symlink_at(&bin_dir).unwrap());
        assert!(!uninstall_cli_symlink_at(&bin_dir).unwrap());
        assert!(matches!(
            inspect_cli_install_at(&bin_dir, &exe_v2, Some(bin_dir.as_os_str())),
            CliInstallStatus::NotInstalled { .. }
        ));

        // Regular file at target path must never be clobbered or removed.
        let link_path = bin_dir.join(cli_binary_name());
        fs::write(&link_path, b"system-binary").unwrap();
        assert!(install_cli_symlink_at(&bin_dir, &exe_v2).is_err());
        assert!(uninstall_cli_symlink_at(&bin_dir).is_err());
        assert_eq!(fs::read(&link_path).unwrap(), b"system-binary");
    }
}
