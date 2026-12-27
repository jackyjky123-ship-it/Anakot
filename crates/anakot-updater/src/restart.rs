//! Clean process relaunch into the newly installed Anakot binary.

use crate::types::UpdateError;
use std::path::Path;
use std::process::Command;

/// Filter raw CLI arguments (`std::env::args().skip(1)`) for relaunch after a self-update:
/// preserves `--project <dir>` (and `--project=<dir>`) while dropping one-shot flags
/// such as `--snapshot`, `--demo-ai-streaming`, or `--demo-update-modal`.
pub fn preserve_restart_args(raw_args: &[String]) -> Vec<String> {
    let mut kept = Vec::new();
    let mut i = 0usize;
    while i < raw_args.len() {
        let arg = &raw_args[i];
        if arg == "--project" {
            if let Some(dir) = raw_args.get(i + 1) {
                kept.push(arg.clone());
                kept.push(dir.clone());
                i += 2;
                continue;
            }
        } else if arg.starts_with("--project=") {
            kept.push(arg.clone());
        }
        i += 1;
    }
    kept
}

/// Relaunch into `exe_path`, preserving `--project` arguments from `args`.
///
/// On Unix, replaces the current process image in-place via `execv` (`CommandExt::exec`),
/// so this function only returns if `execv` fails. On non-Unix platforms, spawns the
/// updated executable and exits cleanly.
pub fn restart_into_updated_binary(exe_path: &Path, args: &[String]) -> Result<(), UpdateError> {
    if !exe_path.exists() {
        return Err(UpdateError::RestartFailed(format!(
            "updated binary not found at `{}`",
            exe_path.display()
        )));
    }

    let preserved = preserve_restart_args(args);

    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        let err = Command::new(exe_path).args(&preserved).exec();
        Err(UpdateError::RestartFailed(format!(
            "execv(`{}`) failed: {err}",
            exe_path.display()
        )))
    }

    #[cfg(not(unix))]
    {
        Command::new(exe_path)
            .args(&preserved)
            .spawn()
            .map_err(|err| {
                UpdateError::RestartFailed(format!(
                    "spawn(`{}`) failed: {err}",
                    exe_path.display()
                ))
            })?;
        std::process::exit(0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserve_restart_args_keeps_project_and_drops_one_shot_flags() {
        let raw = vec![
            "--project".to_string(),
            "/tmp/my-edit".to_string(),
            "--snapshot".to_string(),
            "/tmp/shot.png".to_string(),
            "--demo-update-modal".to_string(),
        ];
        assert_eq!(
            preserve_restart_args(&raw),
            vec!["--project".to_string(), "/tmp/my-edit".to_string()]
        );

        let eq_form = vec!["--project=/tmp/other".to_string(), "--width".to_string(), "1280".to_string()];
        assert_eq!(
            preserve_restart_args(&eq_form),
            vec!["--project=/tmp/other".to_string()]
        );
    }

    #[test]
    fn restart_fails_cleanly_for_missing_binary() {
        let missing = Path::new("/nonexistent/anakot-does-not-exist");
        assert!(matches!(
            restart_into_updated_binary(missing, &[]),
            Err(UpdateError::RestartFailed(_))
        ));
    }
}
