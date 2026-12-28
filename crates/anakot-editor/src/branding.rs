//! Embedded Anakot brand assets (Catppuccin Mocha logo) shared by the live
//! window icon, Welcome launcher, and Studio header.

use anakot_gpu::{UiBatchRenderer, UiRect};
use anakot_ui::icons::{draw_icon, Icon};
use anakot_ui::theme::{ACCENT_LAVENDER, ACCENT_MAUVE, BG_PANEL, TEXT_PRIMARY};
use std::io::Cursor;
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

/// Draw the Anakot logo into `rect` (or a crisp vector fallback if the atlas
/// image is unavailable on this frame).
pub fn draw_logo(ui: &mut UiBatchRenderer, rect: UiRect, logo_uv: Option<[f32; 4]>) {
    if let Some(uv) = logo_uv {
        ui.push_textured_quad(rect, uv, [1.0; 4], 0.0);
        return;
    }
    ui.push_rounded_rect(rect, BG_PANEL, 8.0, ACCENT_MAUVE, 1.5);
    let inset = rect.w * 0.28;
    draw_icon(
        ui,
        Icon::Play,
        UiRect::new(rect.x + inset, rect.y + inset, rect.w - inset * 2.0, rect.h - inset * 2.0),
        ACCENT_LAVENDER,
    );
    ui.push_circle(
        rect.x + rect.w * 0.76,
        rect.y + rect.h * 0.26,
        rect.w * 0.055,
        TEXT_PRIMARY,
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
        // Center of the supplied logo is the lavender/periwinkle play mark.
        let center = ((128 * 256 + 128) * 4) as usize;
        assert!(rgba[center + 2] > rgba[center], "expected cool purple/blue center");
        // Outer background is Catppuccin Mocha base (#1e1e2e).
        assert_eq!(&rgba[0..3], &[0x1e, 0x1e, 0x2e]);
    }

    #[test]
    fn window_icon_builds_from_embedded_logo() {
        assert!(window_icon().is_some());
    }
}
