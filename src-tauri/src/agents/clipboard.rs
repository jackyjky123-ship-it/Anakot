//! Native OS clipboard image reader for desktop AI chat paste.
//!
//! Linux WebKitGTK `<textarea>` controls do not expose raw clipboard images
//! (`image/png`, screenshots, copied image files) via DOM `ClipboardEvent`
//! `items`/`files`. Reading the GTK clipboard directly on the main thread
//! provides reliable Ctrl+V image pasting without requiring external binaries
//! like `xclip` or `wl-paste`.

use std::fs;
use std::path::{Path, PathBuf};

use base64::Engine;

use crate::models::agent::{ClipboardImagePayload, CHAT_IMAGE_MAX_COUNT};
use crate::project::workspace::MAX_ATTACHMENT_BYTES;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DetectedImageFormat {
    Png,
    Jpeg,
    Webp,
    Gif,
}

impl DetectedImageFormat {
    fn from_magic_bytes(bytes: &[u8]) -> Option<Self> {
        if bytes.len() >= 8
            && bytes.starts_with(&[0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A])
        {
            return Some(Self::Png);
        }
        if bytes.len() >= 3 && bytes[0] == 0xFF && bytes[1] == 0xD8 && bytes[2] == 0xFF {
            return Some(Self::Jpeg);
        }
        if bytes.len() >= 6 && (bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a")) {
            return Some(Self::Gif);
        }
        if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
            return Some(Self::Webp);
        }
        None
    }

    fn extension(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpeg => "jpg",
            Self::Webp => "webp",
            Self::Gif => "gif",
        }
    }

    fn mime_type(self) -> &'static str {
        match self {
            Self::Png => "image/png",
            Self::Jpeg => "image/jpeg",
            Self::Webp => "image/webp",
            Self::Gif => "image/gif",
        }
    }
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex_str) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(val) = u8::from_str_radix(hex_str, 16) {
                    out.push(val);
                    i += 3;
                    continue;
                }
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Parse a `file://` URI or absolute path into a local filesystem `PathBuf`.
pub fn parse_clipboard_file_uri(raw: &str) -> Option<PathBuf> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.starts_with('#') {
        return None;
    }
    if let Some(rest) = trimmed.strip_prefix("file://") {
        let path_part = if let Some(after_localhost) = rest.strip_prefix("localhost/") {
            format!("/{after_localhost}")
        } else if rest.starts_with('/') {
            rest.to_string()
        } else {
            return None;
        };
        let decoded = percent_decode(&path_part);
        if decoded.is_empty() {
            return None;
        }
        return Some(PathBuf::from(decoded));
    }
    let path = Path::new(trimmed);
    if path.is_absolute() {
        return Some(path.to_path_buf());
    }
    None
}

/// Build a validated `ClipboardImagePayload` from raw image bytes.
pub fn image_payload_from_raw_bytes(
    bytes: &[u8],
    file_name: Option<&str>,
) -> Option<ClipboardImagePayload> {
    if bytes.is_empty() || bytes.len() > MAX_ATTACHMENT_BYTES {
        return None;
    }
    let format = DetectedImageFormat::from_magic_bytes(bytes)?;
    let ext = format.extension();
    let resolved_name = match file_name
        .and_then(|n| Path::new(n).file_name())
        .and_then(|n| n.to_str())
        .map(str::trim)
        .filter(|n| !n.is_empty())
    {
        Some(base) => {
            let stem = Path::new(base)
                .file_stem()
                .and_then(|s| s.to_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("pasted-image");
            format!("{stem}.{ext}")
        }
        None => format!("pasted-image.{ext}"),
    };

    let data_base64 = base64::engine::general_purpose::STANDARD.encode(bytes);
    Some(ClipboardImagePayload {
        file_name: resolved_name,
        mime_type: format.mime_type().to_string(),
        data_base64,
    })
}

/// Read an image file from disk if it exists, is a regular file within the
/// 10 MiB cap, and has valid image magic bytes (`png`/`jpg`/`webp`/`gif`).
pub fn load_image_file_payload(path: &Path) -> Option<ClipboardImagePayload> {
    let meta = fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() == 0 || meta.len() as usize > MAX_ATTACHMENT_BYTES {
        return None;
    }
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())?;
    if !matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp" | "gif") {
        return None;
    }
    let bytes = fs::read(path).ok()?;
    let file_name = path.file_name().and_then(|n| n.to_str());
    image_payload_from_raw_bytes(&bytes, file_name)
}

/// Extract image file payloads from `text/uri-list` or `x-special/gnome-copied-files` lines.
pub fn load_image_payloads_from_uris<'a>(
    lines: impl IntoIterator<Item = &'a str>,
) -> Vec<ClipboardImagePayload> {
    let mut payloads = Vec::new();
    for line in lines {
        if payloads.len() >= CHAT_IMAGE_MAX_COUNT {
            break;
        }
        let trimmed = line.trim();
        if trimmed.is_empty()
            || trimmed.starts_with('#')
            || trimmed.eq_ignore_ascii_case("copy")
            || trimmed.eq_ignore_ascii_case("cut")
        {
            continue;
        }
        if let Some(path) = parse_clipboard_file_uri(trimmed) {
            if let Some(payload) = load_image_file_payload(&path) {
                payloads.push(payload);
            }
        }
    }
    payloads
}

#[cfg(target_os = "linux")]
fn read_gtk_clipboard_images_on_main_thread() -> Vec<ClipboardImagePayload> {
    let clipboard = gtk::Clipboard::get(&gdk::SELECTION_CLIPBOARD);
    let targets = match clipboard.wait_for_targets() {
        Some(list) => list,
        None => return Vec::new(),
    };
    let target_names: Vec<String> = targets.iter().map(|a| a.name().to_string()).collect();

    // 1. Prefer raw encoded image targets so PNG/JPEG/WEBP/GIF bytes stay lossless.
    for mime in ["image/png", "image/jpeg", "image/webp", "image/gif"] {
        if target_names.iter().any(|name| name.eq_ignore_ascii_case(mime)) {
            let atom = gdk::Atom::intern(mime);
            if let Some(selection) = clipboard.wait_for_contents(&atom) {
                let bytes = selection.data();
                if let Some(payload) = image_payload_from_raw_bytes(&bytes, None) {
                    return vec![payload];
                }
            }
        }
    }

    // 2. Fallback to GdkPixbuf for any other image/* target (e.g. image/bmp, image/tiff).
    if target_names
        .iter()
        .any(|name| name.to_ascii_lowercase().starts_with("image/"))
    {
        if let Some(pixbuf) = clipboard.wait_for_image() {
            if let Ok(png_bytes) = pixbuf.save_to_bufferv("png", &[]) {
                if let Some(payload) = image_payload_from_raw_bytes(&png_bytes, None) {
                    return vec![payload];
                }
            }
        }
    }

    // 3. File manager copied image files (`text/uri-list` / `x-special/gnome-copied-files`).
    if target_names
        .iter()
        .any(|name| name.eq_ignore_ascii_case("text/uri-list"))
    {
        let uris = clipboard.wait_for_uris();
        let payloads = load_image_payloads_from_uris(uris.iter().map(|u| u.as_str()));
        if !payloads.is_empty() {
            return payloads;
        }
    }

    if target_names
        .iter()
        .any(|name| name.eq_ignore_ascii_case("x-special/gnome-copied-files"))
    {
        let atom = gdk::Atom::intern("x-special/gnome-copied-files");
        if let Some(selection) = clipboard.wait_for_contents(&atom) {
            let raw = String::from_utf8_lossy(&selection.data()).into_owned();
            let payloads = load_image_payloads_from_uris(raw.lines());
            if !payloads.is_empty() {
                return payloads;
            }
        }
    }

    // 4. Plain-text file URI or absolute image path (e.g. copied path from terminal/file manager).
    if let Some(text) = clipboard.wait_for_text() {
        let raw = text.as_str();
        let non_empty: Vec<&str> = raw.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
        if !non_empty.is_empty() && non_empty.len() <= CHAT_IMAGE_MAX_COUNT {
            let all_image_paths = non_empty
                .iter()
                .all(|line| parse_clipboard_file_uri(line).is_some());
            if all_image_paths {
                let payloads = load_image_payloads_from_uris(non_empty);
                if !payloads.is_empty() {
                    return payloads;
                }
            }
        }
    }

    Vec::new()
}

/// Read image(s) from the native OS clipboard if present.
/// Returns an empty vector when the clipboard holds plain text or non-image data.
#[cfg(target_os = "linux")]
pub fn read_clipboard_images(app: &tauri::AppHandle) -> Result<Vec<ClipboardImagePayload>, String> {
    let (tx, rx) = std::sync::mpsc::channel();
    app.run_on_main_thread(move || {
        let payloads = read_gtk_clipboard_images_on_main_thread();
        let _ = tx.send(payloads);
    })
    .map_err(|err| format!("Failed to dispatch clipboard read to main thread: {err}"))?;

    rx.recv_timeout(std::time::Duration::from_secs(3))
        .map_err(|err| format!("Timed out reading clipboard image: {err}"))
}

#[cfg(not(target_os = "linux"))]
pub fn read_clipboard_images(_app: &tauri::AppHandle) -> Result<Vec<ClipboardImagePayload>, String> {
    Ok(Vec::new())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    const TINY_PNG: &[u8] = &[
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44,
        0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F,
        0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0A, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0x00,
        0x01, 0x00, 0x00, 0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00, 0x00, 0x00, 0x00, 0x49,
        0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
    ];

    #[test]
    fn parses_file_uris_with_percent_encoding_and_rejects_plain_text() {
        assert_eq!(
            parse_clipboard_file_uri("file:///tmp/my%20photo.png"),
            Some(PathBuf::from("/tmp/my photo.png"))
        );
        assert_eq!(
            parse_clipboard_file_uri("file://localhost/home/user/a%2Bb.jpg"),
            Some(PathBuf::from("/home/user/a+b.jpg"))
        );
        assert_eq!(
            parse_clipboard_file_uri("/home/user/shot.webp"),
            Some(PathBuf::from("/home/user/shot.webp"))
        );
        assert_eq!(parse_clipboard_file_uri("hello world"), None);
        assert_eq!(parse_clipboard_file_uri("https://example.com/a.png"), None);
        assert_eq!(parse_clipboard_file_uri("# comment"), None);
    }

    #[test]
    fn builds_payload_from_raw_png_bytes_and_rejects_invalid_data() {
        let payload = image_payload_from_raw_bytes(TINY_PNG, None).expect("valid png");
        assert_eq!(payload.file_name, "pasted-image.png");
        assert_eq!(payload.mime_type, "image/png");
        assert!(!payload.data_base64.is_empty());

        let renamed =
            image_payload_from_raw_bytes(TINY_PNG, Some("screenshot.bmp")).expect("normalized ext");
        assert_eq!(renamed.file_name, "screenshot.png");

        assert!(image_payload_from_raw_bytes(b"", None).is_none());
        assert!(image_payload_from_raw_bytes(b"not an image", None).is_none());
    }

    #[test]
    fn loads_image_files_from_gnome_copied_files_and_caps_at_four() {
        let dir = tempdir().expect("tempdir");
        let mut lines = vec!["copy".to_string()];
        for idx in 0..5 {
            let p = dir.path().join(format!("shot {idx}.png"));
            fs::write(&p, TINY_PNG).expect("write png");
            lines.push(format!(
                "file://{}",
                p.to_string_lossy().replace(' ', "%20")
            ));
        }
        let txt = dir.path().join("notes.txt");
        fs::write(&txt, b"hello").expect("write txt");
        lines.push(format!("file://{}", txt.to_string_lossy()));

        let payloads = load_image_payloads_from_uris(lines.iter().map(String::as_str));
        assert_eq!(payloads.len(), CHAT_IMAGE_MAX_COUNT);
        assert_eq!(payloads[0].file_name, "shot 0.png");
        assert_eq!(payloads[0].mime_type, "image/png");
    }
}
