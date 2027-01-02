//! Embedded Anakot brand assets (Catppuccin Mocha logo) shared by the live
//! window icon, Welcome launcher, and Studio header.

use anakot_gpu::{UiBatchRenderer, UiRect};
use anakot_ui::icons::{draw_icon, Icon};
use anakot_ui::text::TextRenderer;
use anakot_ui::theme;
use std::io::Cursor;
#[cfg(target_os = "linux")]
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// 256×256 PNG brand logo (embedded so the single-file binary and window icon
/// are fully self-contained).
pub const LOGO_PNG_256: &[u8] = include_bytes!("../../../assets/branding/anakot-logo-256.png");

struct LogoBitmap {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
}

static LOGO_BITMAP: OnceLock<Option<LogoBitmap>> = OnceLock::new();

fn decode_png_rgba(bytes: &[u8]) -> Option<LogoBitmap> {
    let decoder = png::Decoder::new(Cursor::new(bytes));
    let mut reader = decoder.read_info().ok()?;
    let mut buf = vec![0u8; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).ok()?;
    let expected = (info.width as usize) * (info.height as usize) * 4;
    let rgba = match info.color_type {
        png::ColorType::Rgba => buf[..info.buffer_size()].to_vec(),
        png::ColorType::Rgb => {
            let mut out = Vec::with_capacity(expected);
            for px in buf[..info.buffer_size()].as_chunks::<3>().0 {
                out.extend_from_slice(&[px[0], px[1], px[2], 255]);
            }
            out
        }
        _ => return None,
    };
    if rgba.len() != expected {
        return None;
    }
    Some(LogoBitmap {
        width: info.width,
        height: info.height,
        rgba,
    })
}

/// Decoded 256×256 RGBA8 brand logo, cached for the lifetime of the process.
pub fn logo_rgba() -> Option<(u32, u32, &'static [u8])> {
    let cached = LOGO_BITMAP.get_or_init(|| decode_png_rgba(LOGO_PNG_256));
    cached
        .as_ref()
        .map(|bitmap| (bitmap.width, bitmap.height, bitmap.rgba.as_slice()))
}

/// Build a native window/desktop icon from the embedded logo.
pub fn window_icon() -> Option<winit::window::Icon> {
    let (width, height, rgba) = logo_rgba()?;
    winit::window::Icon::from_rgba(rgba.to_vec(), width, height).ok()
}

/// Sync `~/.local/share/icons/hicolor/256x256/apps/anakot.png` from the
/// embedded `LOGO_PNG_256` when a user-local Linux desktop installation
/// already exists and its icon is stale or missing.
///
/// This keeps the desktop launcher and taskbar icon up to date after in-app
/// self-updates (which replace only the executable binary).
#[cfg(target_os = "linux")]
pub fn sync_installed_desktop_icon() {
    let Some(data_dir) = resolve_xdg_data_dir() else {
        return;
    };
    if sync_desktop_icon_in_data_dir(&data_dir) {
        let hicolor_dir = data_dir.join("icons").join("hicolor");
        let _ = std::process::Command::new("gtk-update-icon-cache")
            .args(["-q", "-f", "-t"])
            .arg(&hicolor_dir)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();
    }
}

#[cfg(not(target_os = "linux"))]
pub fn sync_installed_desktop_icon() {}

#[cfg(target_os = "linux")]
fn resolve_xdg_data_dir() -> Option<PathBuf> {
    if let Some(raw) = std::env::var_os("XDG_DATA_HOME") {
        if !raw.is_empty() {
            return Some(PathBuf::from(raw));
        }
    }
    dirs::data_local_dir()
}

#[cfg(target_os = "linux")]
fn sync_desktop_icon_in_data_dir(data_dir: &Path) -> bool {
    let desktop_file = data_dir.join("applications").join("anakot.desktop");
    let icon_file = data_dir
        .join("icons")
        .join("hicolor")
        .join("256x256")
        .join("apps")
        .join("anakot.png");

    // Only touch user-local XDG icon dirs when Anakot already has an installed
    // desktop entry or icon file, so portable runs leave ~/.local/share untouched.
    if !icon_file.exists() && !desktop_file.exists() {
        return false;
    }

    if std::fs::read(&icon_file).ok().as_deref() == Some(LOGO_PNG_256) {
        return false;
    }

    let Some(icon_dir) = icon_file.parent() else {
        return false;
    };
    if std::fs::create_dir_all(icon_dir).is_err() {
        return false;
    }

    let tmp_file = icon_dir.join(format!(".anakot.png.{}.tmp", std::process::id()));
    if std::fs::write(&tmp_file, LOGO_PNG_256).is_err() {
        let _ = std::fs::remove_file(&tmp_file);
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&tmp_file, std::fs::Permissions::from_mode(0o644));
    }
    if std::fs::rename(&tmp_file, &icon_file).is_err() {
        let _ = std::fs::remove_file(&tmp_file);
        return false;
    }
    true
}

/// Draw the Anakot logo into `rect` (or a crisp vector fallback if the atlas
/// image is unavailable on this frame).
pub fn draw_logo(
    ui: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    rect: UiRect,
    logo_uv: Option<[f32; 4]>,
) {
    if let Some(uv) = logo_uv {
        ui.push_textured_quad(rect, uv, [1.0; 4], 0.0);
        return;
    }
    ui.push_rounded_rect(rect, theme::active_theme().bg_panel, 8.0, theme::active_theme().accent, 1.5);
    let inset = rect.w * 0.28;
    draw_icon(
        ui,
        text,
        Icon::Play,
        UiRect::new(rect.x + inset, rect.y + inset, rect.w - inset * 2.0, rect.h - inset * 2.0),
        theme::active_theme().accent_hover,
    );
    ui.push_circle(
        rect.x + rect.w * 0.76,
        rect.y + rect.h * 0.26,
        rect.w * 0.055,
        theme::active_theme().text_primary,
        [0.0; 4],
        0.0,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_logo_decodes_to_256_rgba_with_brand_colors() {
        let (w, h, rgba) = logo_rgba().expect("embedded logo PNG should decode");
        assert_eq!((w, h), (256, 256));
        assert_eq!(rgba.len(), 256 * 256 * 4);
        let px = |x: usize, y: usize| {
            let i = (y * 256 + x) * 4;
            [rgba[i], rgba[i + 1], rgba[i + 2], rgba[i + 3]]
        };
        // Outer rounded-squircle corner is transparent.
        assert_eq!(px(0, 0)[3], 0, "expected transparent rounded corner");
        // Badge interior is dark Catppuccin Mocha navy (~#1e1e2d).
        let bg = px(20, 128);
        assert_eq!(bg[3], 255);
        assert!(bg[0] < 45 && bg[1] < 45 && bg[2] < 60, "expected dark navy badge interior, got {bg:?}");
        // Upper ribbon carries Anakot mauve (~#cca5f7).
        let mauve = px(90, 70);
        assert!(mauve[0] > 180 && mauve[2] > 220 && mauve[3] == 255, "expected mauve ribbon, got {mauve:?}");
        // Lower-right play tip carries Anakot sky-cyan (~#89dae9).
        let sky = px(190, 145);
        assert!(sky[1] > 190 && sky[2] > 210 && sky[3] == 255, "expected sky-cyan tip, got {sky:?}");
    }

    #[test]
    fn window_icon_builds_from_embedded_logo() {
        assert!(window_icon().is_some());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn sync_desktop_icon_skips_when_not_installed() {
        let tmp = tempfile::tempdir().unwrap();
        assert!(!sync_desktop_icon_in_data_dir(tmp.path()));
        assert!(!tmp
            .path()
            .join("icons/hicolor/256x256/apps/anakot.png")
            .exists());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn sync_desktop_icon_updates_stale_icon_and_is_idempotent() {
        let tmp = tempfile::tempdir().unwrap();
        let icon_path = tmp.path().join("icons/hicolor/256x256/apps/anakot.png");
        std::fs::create_dir_all(icon_path.parent().unwrap()).unwrap();
        std::fs::write(&icon_path, b"old-icon-bytes").unwrap();

        assert!(sync_desktop_icon_in_data_dir(tmp.path()));
        assert_eq!(std::fs::read(&icon_path).unwrap(), LOGO_PNG_256);

        // Already up to date -> no rewrite on subsequent launches.
        assert!(!sync_desktop_icon_in_data_dir(tmp.path()));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn sync_desktop_icon_restores_missing_icon_when_desktop_entry_exists() {
        let tmp = tempfile::tempdir().unwrap();
        let desktop_path = tmp.path().join("applications/anakot.desktop");
        std::fs::create_dir_all(desktop_path.parent().unwrap()).unwrap();
        std::fs::write(&desktop_path, b"[Desktop Entry]\nName=Anakot\n").unwrap();

        assert!(sync_desktop_icon_in_data_dir(tmp.path()));
        let icon_path = tmp.path().join("icons/hicolor/256x256/apps/anakot.png");
        assert_eq!(std::fs::read(&icon_path).unwrap(), LOGO_PNG_256);
    }
}
