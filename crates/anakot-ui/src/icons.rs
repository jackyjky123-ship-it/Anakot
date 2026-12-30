//! Crisp original geometric vector icons rendered directly through
//! [`anakot_gpu::UiBatchRenderer`] using antialiased SDF lines, circles, and
//! rounded rectangles. Zero external SVG/image dependencies.

use anakot_gpu::{UiBatchRenderer, UiRect};

/// Complete icon vocabulary for the Anakot native studio chrome.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Icon {
    PanelLeft,
    PanelBottom,
    PanelRight,
    Export,
    Menu,
    Play,
    Pause,
    Rewind,
    FastForward,
    Fullscreen,
    Magnet,
    Keyframes,
    Pointer,
    Cut,
    SelectObject,
    Overwrite,
    Block,
    NewTrack,
    Eye,
    EyeOff,
    Volume,
    VolumeMute,
    Plus,
    Video,
    Mic,
    Sparkles,
    Send,
    Stop,
    Check,
    ChevronDown,
    ChevronLeft,
    ChevronRight,
    Guides,
    FollowAi,
    Sliders,
    Info,
    Folder,
    Close,
    Bolt,
    Undo,
    Redo,
    ArrowUp,
    ArrowDown,
    Copy,
    Paste,
    Reset,
    Trash,
    Search,
    Link,
    Download,
    Activity,
    Lock,
    Unlock,
    Stopwatch,
    FolderPlus,
    Minus,
    Ruler,
    TextLayer,
    Shapes,
    Palette,
    Image,
    Cube,
    CodeBrackets,
    Caption,
    Playback,
    VisualLayer,
    Settings,
    Wallpaper,
    Layout,
    MoreHorizontal,
    Edit,
}

/// Draw `icon` centered inside `rect` using `color`.
pub fn draw_icon(ui: &mut UiBatchRenderer, icon: Icon, rect: UiRect, color: [f32; 4]) {
    let s = rect.w.min(rect.h);
    let cx = rect.x + rect.w * 0.5;
    let cy = rect.y + rect.h * 0.5;
    let r = s * 0.42;
    let stroke = (s * 0.105).clamp(1.25, 2.2);

    match icon {
        Icon::PanelLeft => {
            let box_r = UiRect::new(cx - r, cy - r * 0.85, r * 2.0, r * 1.7);
            ui.push_rounded_rect(box_r, [0.0; 4], 2.5, color, stroke);
            let div_x = box_r.x + box_r.w * 0.36;
            ui.push_line([div_x, box_r.y + 1.0], [div_x, box_r.y + box_r.h - 1.0], stroke, color);
        }
        Icon::PanelBottom => {
            let box_r = UiRect::new(cx - r, cy - r * 0.85, r * 2.0, r * 1.7);
            ui.push_rounded_rect(box_r, [0.0; 4], 2.5, color, stroke);
            let div_y = box_r.y + box_r.h * 0.62;
            ui.push_line([box_r.x + 1.0, div_y], [box_r.x + box_r.w - 1.0, div_y], stroke, color);
        }
        Icon::PanelRight => {
            let box_r = UiRect::new(cx - r, cy - r * 0.85, r * 2.0, r * 1.7);
            ui.push_rounded_rect(box_r, [0.0; 4], 2.5, color, stroke);
            let div_x = box_r.x + box_r.w * 0.64;
            ui.push_line([div_x, box_r.y + 1.0], [div_x, box_r.y + box_r.h - 1.0], stroke, color);
        }
        Icon::Export => {
            // Upward arrow out of tray
            let tray_y = cy + r * 0.72;
            ui.push_line([cx - r * 0.8, tray_y], [cx + r * 0.8, tray_y], stroke, color);
            ui.push_line([cx - r * 0.8, tray_y - r * 0.45], [cx - r * 0.8, tray_y], stroke, color);
            ui.push_line([cx + r * 0.8, tray_y - r * 0.45], [cx + r * 0.8, tray_y], stroke, color);
            ui.push_line([cx, cy + r * 0.25], [cx, cy - r * 0.82], stroke, color);
            ui.push_line([cx - r * 0.42, cy - r * 0.4], [cx, cy - r * 0.85], stroke, color);
            ui.push_line([cx + r * 0.42, cy - r * 0.4], [cx, cy - r * 0.85], stroke, color);
        }
        Icon::Menu => {
            for dy in [-0.58, 0.0, 0.58] {
                ui.push_line(
                    [cx - r * 0.82, cy + r * dy],
                    [cx + r * 0.82, cy + r * dy],
                    stroke,
                    color,
                );
            }
        }
        Icon::Play => {
            draw_triangle_right(ui, cx - r * 0.42, cy, r * 1.15, r * 1.35, color);
        }
        Icon::Pause => {
            let bw = (r * 0.46).max(2.5);
            let bh = r * 1.45;
            ui.push_rounded_rect(
                UiRect::new(cx - bw - r * 0.2, cy - bh * 0.5, bw, bh),
                color,
                1.5,
                [0.0; 4],
                0.0,
            );
            ui.push_rounded_rect(
                UiRect::new(cx + r * 0.2, cy - bh * 0.5, bw, bh),
                color,
                1.5,
                [0.0; 4],
                0.0,
            );
        }
        Icon::Rewind => {
            draw_triangle_left(ui, cx - r * 0.08, cy, r * 0.72, r * 1.05, color);
            draw_triangle_left(ui, cx + r * 0.68, cy, r * 0.72, r * 1.05, color);
        }
        Icon::FastForward => {
            draw_triangle_right(ui, cx - r * 0.72, cy, r * 0.72, r * 1.05, color);
            draw_triangle_right(ui, cx + r * 0.04, cy, r * 0.72, r * 1.05, color);
        }
        Icon::Fullscreen => {
            let arm = r * 0.48;
            let k = r * 0.82;
            // Four crisp corner brackets
            ui.push_line([cx - k, cy - k], [cx - k + arm, cy - k], stroke, color);
            ui.push_line([cx - k, cy - k], [cx - k, cy - k + arm], stroke, color);
            ui.push_line([cx + k, cy - k], [cx + k - arm, cy - k], stroke, color);
            ui.push_line([cx + k, cy - k], [cx + k, cy - k + arm], stroke, color);
            ui.push_line([cx - k, cy + k], [cx - k + arm, cy + k], stroke, color);
            ui.push_line([cx - k, cy + k], [cx - k, cy + k - arm], stroke, color);
            ui.push_line([cx + k, cy + k], [cx + k - arm, cy + k], stroke, color);
            ui.push_line([cx + k, cy + k], [cx + k, cy + k - arm], stroke, color);
        }
        Icon::Magnet => {
            // U-shaped horseshoe magnet
            let x0 = cx - r * 0.58;
            let x1 = cx + r * 0.58;
            let top = cy - r * 0.72;
            let mid = cy + r * 0.22;
            let bot = cy + r * 0.75;
            ui.push_line([x0, top], [x0, mid], stroke * 1.15, color);
            ui.push_line([x1, top], [x1, mid], stroke * 1.15, color);
            ui.push_line([x0, mid], [cx - r * 0.3, bot], stroke * 1.15, color);
            ui.push_line([cx - r * 0.3, bot], [cx + r * 0.3, bot], stroke * 1.15, color);
            ui.push_line([cx + r * 0.3, bot], [x1, mid], stroke * 1.15, color);
            // Pole tips
            ui.push_line([x0 - 1.2, top + r * 0.32], [x0 + 1.2, top + r * 0.32], stroke, color);
            ui.push_line([x1 - 1.2, top + r * 0.32], [x1 + 1.2, top + r * 0.32], stroke, color);
        }
        Icon::Keyframes => {
            // Diamond outline + center dot
            let d = r * 0.8;
            ui.push_line([cx, cy - d], [cx + d, cy], stroke, color);
            ui.push_line([cx + d, cy], [cx, cy + d], stroke, color);
            ui.push_line([cx, cy + d], [cx - d, cy], stroke, color);
            ui.push_line([cx - d, cy], [cx, cy - d], stroke, color);
            ui.push_circle(cx, cy, stroke * 0.9, color, [0.0; 4], 0.0);
        }
        Icon::Pointer => {
            // Clean arrow cursor
            let tip = [cx - r * 0.45, cy - r * 0.8];
            let bot = [cx - r * 0.45, cy + r * 0.65];
            let mid = [cx - r * 0.02, cy + r * 0.28];
            let wing = [cx + r * 0.58, cy + r * 0.2];
            let tail = [cx + r * 0.35, cy + r * 0.82];
            ui.push_line(tip, bot, stroke * 1.1, color);
            ui.push_line(tip, wing, stroke * 1.1, color);
            ui.push_line(bot, mid, stroke * 1.0, color);
            ui.push_line(wing, mid, stroke * 1.0, color);
            ui.push_line(mid, tail, stroke * 1.1, color);
        }
        Icon::Cut => {
            // Scissors: two rings + crossing blades
            let r_ring = r * 0.28;
            ui.push_circle(cx - r * 0.48, cy + r * 0.52, r_ring, [0.0; 4], color, stroke);
            ui.push_circle(cx + r * 0.48, cy + r * 0.52, r_ring, [0.0; 4], color, stroke);
            ui.push_line([cx - r * 0.34, cy + r * 0.3], [cx + r * 0.55, cy - r * 0.78], stroke, color);
            ui.push_line([cx + r * 0.34, cy + r * 0.3], [cx - r * 0.55, cy - r * 0.78], stroke, color);
        }
        Icon::SelectObject => {
            // Adobe-style Object Selection: marquee corner brackets + target object + cursor
            let k = r * 0.86;
            let arm = r * 0.40;
            ui.push_line([cx - k, cy - k], [cx - k + arm, cy - k], stroke, color);
            ui.push_line([cx - k, cy - k], [cx - k, cy - k + arm], stroke, color);
            ui.push_line([cx + k, cy - k], [cx + k - arm, cy - k], stroke, color);
            ui.push_line([cx + k, cy - k], [cx + k, cy - k + arm], stroke, color);
            ui.push_line([cx - k, cy + k], [cx - k + arm, cy + k], stroke, color);
            ui.push_line([cx - k, cy + k], [cx - k, cy + k - arm], stroke, color);
            ui.push_line([cx + k, cy + k], [cx + k - arm, cy + k], stroke, color);
            ui.push_line([cx + k, cy + k], [cx + k, cy + k - arm], stroke, color);
            // Target object circle
            ui.push_circle(cx - r * 0.18, cy - r * 0.12, r * 0.26, [0.0; 4], color, stroke);
            // Selection cursor arrow
            let tip = [cx + r * 0.10, cy + r * 0.10];
            let tail = [cx + r * 0.66, cy + r * 0.66];
            ui.push_line(tip, tail, stroke * 1.15, color);
            ui.push_line(tip, [cx + r * 0.34, cy + r * 0.16], stroke * 1.05, color);
            ui.push_line([cx + r * 0.34, cy + r * 0.16], [cx + r * 0.16, cy + r * 0.34], stroke * 1.05, color);
            ui.push_line([cx + r * 0.16, cy + r * 0.34], tip, stroke * 1.05, color);
        }
        Icon::Overwrite => {
            // Overlapping clip bar inside frame
            let frame = UiRect::new(cx - r * 0.85, cy - r * 0.62, r * 1.7, r * 1.24);
            ui.push_rounded_rect(frame, [0.0; 4], 2.5, color, stroke);
            ui.push_rounded_rect(
                UiRect::new(cx - r * 0.38, cy - r * 0.34, r * 0.76, r * 0.68),
                color,
                1.5,
                [0.0; 4],
                0.0,
            );
        }
        Icon::Block => {
            // Two adjacent non-overlapping blocks with stop wall
            let gap = r * 0.16;
            let bw = r * 0.68;
            let bh = r * 1.15;
            ui.push_rounded_rect(
                UiRect::new(cx - gap - bw, cy - bh * 0.5, bw, bh),
                [0.0; 4],
                2.0,
                color,
                stroke,
            );
            ui.push_rounded_rect(
                UiRect::new(cx + gap, cy - bh * 0.5, bw, bh),
                [0.0; 4],
                2.0,
                color,
                stroke,
            );
        }
        Icon::NewTrack => {
            // Stacked track + upward fork arrow
            ui.push_line([cx - r * 0.78, cy + r * 0.45], [cx + r * 0.78, cy + r * 0.45], stroke, color);
            ui.push_line([cx, cy + r * 0.45], [cx, cy - r * 0.55], stroke, color);
            ui.push_line([cx - r * 0.38, cy - r * 0.18], [cx, cy - r * 0.62], stroke, color);
            ui.push_line([cx + r * 0.38, cy - r * 0.18], [cx, cy - r * 0.62], stroke, color);
        }
        Icon::Eye => {
            ui.push_circle(cx, cy, r * 0.34, color, [0.0; 4], 0.0);
            ui.push_line([cx - r * 0.88, cy], [cx - r * 0.38, cy - r * 0.52], stroke, color);
            ui.push_line([cx - r * 0.38, cy - r * 0.52], [cx + r * 0.38, cy - r * 0.52], stroke, color);
            ui.push_line([cx + r * 0.38, cy - r * 0.52], [cx + r * 0.88, cy], stroke, color);
            ui.push_line([cx - r * 0.88, cy], [cx - r * 0.38, cy + r * 0.52], stroke, color);
            ui.push_line([cx - r * 0.38, cy + r * 0.52], [cx + r * 0.38, cy + r * 0.52], stroke, color);
            ui.push_line([cx + r * 0.38, cy + r * 0.52], [cx + r * 0.88, cy], stroke, color);
        }
        Icon::EyeOff => {
            draw_icon(ui, Icon::Eye, rect, [color[0], color[1], color[2], color[3] * 0.45]);
            ui.push_line([cx - r * 0.82, cy + r * 0.72], [cx + r * 0.82, cy - r * 0.72], stroke, color);
        }
        Icon::Volume => {
            // Speaker cone + sound wave
            ui.push_rounded_rect(
                UiRect::new(cx - r * 0.78, cy - r * 0.32, r * 0.42, r * 0.64),
                color,
                1.0,
                [0.0; 4],
                0.0,
            );
            ui.push_line([cx - r * 0.38, cy - r * 0.32], [cx + r * 0.15, cy - r * 0.72], stroke, color);
            ui.push_line([cx - r * 0.38, cy + r * 0.32], [cx + r * 0.15, cy + r * 0.72], stroke, color);
            ui.push_line([cx + r * 0.15, cy - r * 0.72], [cx + r * 0.15, cy + r * 0.72], stroke, color);
            ui.push_line([cx + r * 0.5, cy - r * 0.38], [cx + r * 0.5, cy + r * 0.38], stroke, color);
            ui.push_line([cx + r * 0.82, cy - r * 0.62], [cx + r * 0.82, cy + r * 0.62], stroke, color);
        }
        Icon::VolumeMute => {
            ui.push_rounded_rect(
                UiRect::new(cx - r * 0.78, cy - r * 0.32, r * 0.42, r * 0.64),
                color,
                1.0,
                [0.0; 4],
                0.0,
            );
            ui.push_line([cx + r * 0.12, cy - r * 0.38], [cx + r * 0.78, cy + r * 0.38], stroke, color);
            ui.push_line([cx + r * 0.78, cy - r * 0.38], [cx + r * 0.12, cy + r * 0.38], stroke, color);
        }
        Icon::Plus => {
            ui.push_line([cx - r * 0.68, cy], [cx + r * 0.68, cy], stroke, color);
            ui.push_line([cx, cy - r * 0.68], [cx, cy + r * 0.68], stroke, color);
        }
        Icon::Video => {
            let body = UiRect::new(cx - r * 0.85, cy - r * 0.55, r * 1.15, r * 1.1);
            ui.push_rounded_rect(body, [0.0; 4], 2.0, color, stroke);
            ui.push_line([body.x + body.w, cy - r * 0.25], [cx + r * 0.88, cy - r * 0.5], stroke, color);
            ui.push_line([body.x + body.w, cy + r * 0.25], [cx + r * 0.88, cy + r * 0.5], stroke, color);
            ui.push_line([cx + r * 0.88, cy - r * 0.5], [cx + r * 0.88, cy + r * 0.5], stroke, color);
        }
        Icon::Mic => {
            let cap = UiRect::new(cx - r * 0.34, cy - r * 0.82, r * 0.68, r * 1.0);
            ui.push_rounded_rect(cap, [0.0; 4], r * 0.34, color, stroke);
            ui.push_line([cx - r * 0.6, cy + r * 0.05], [cx - r * 0.6, cy + r * 0.32], stroke, color);
            ui.push_line([cx + r * 0.6, cy + r * 0.05], [cx + r * 0.6, cy + r * 0.32], stroke, color);
            ui.push_line([cx - r * 0.6, cy + r * 0.32], [cx + r * 0.6, cy + r * 0.32], stroke, color);
            ui.push_line([cx, cy + r * 0.32], [cx, cy + r * 0.8], stroke, color);
            ui.push_line([cx - r * 0.36, cy + r * 0.8], [cx + r * 0.36, cy + r * 0.8], stroke, color);
        }
        Icon::Sparkles => {
            // 4-point crisp star + satellite dot
            let d = r * 0.85;
            ui.push_line([cx, cy - d], [cx, cy + d], stroke, color);
            ui.push_line([cx - d, cy], [cx + d, cy], stroke, color);
            ui.push_line([cx - d * 0.45, cy - d * 0.45], [cx + d * 0.45, cy + d * 0.45], stroke * 0.85, color);
            ui.push_line([cx + d * 0.45, cy - d * 0.45], [cx - d * 0.45, cy + d * 0.45], stroke * 0.85, color);
            ui.push_circle(cx + r * 0.68, cy - r * 0.68, stroke * 0.8, color, [0.0; 4], 0.0);
        }
        Icon::Send => {
            ui.push_line([cx - r * 0.78, cy - r * 0.68], [cx + r * 0.85, cy], stroke, color);
            ui.push_line([cx + r * 0.85, cy], [cx - r * 0.78, cy + r * 0.68], stroke, color);
            ui.push_line([cx - r * 0.78, cy - r * 0.68], [cx - r * 0.32, cy], stroke, color);
            ui.push_line([cx - r * 0.78, cy + r * 0.68], [cx - r * 0.32, cy], stroke, color);
            ui.push_line([cx - r * 0.32, cy], [cx + r * 0.55, cy], stroke, color);
        }
        Icon::Stop => {
            let side = r * 1.25;
            ui.push_rounded_rect(
                UiRect::new(cx - side * 0.5, cy - side * 0.5, side, side),
                color,
                2.5,
                [0.0; 4],
                0.0,
            );
        }
        Icon::Check => {
            ui.push_line([cx - r * 0.72, cy + r * 0.05], [cx - r * 0.16, cy + r * 0.6], stroke * 1.15, color);
            ui.push_line([cx - r * 0.16, cy + r * 0.6], [cx + r * 0.78, cy - r * 0.55], stroke * 1.15, color);
        }
        Icon::ChevronDown => {
            ui.push_line([cx - r * 0.6, cy - r * 0.25], [cx, cy + r * 0.38], stroke, color);
            ui.push_line([cx, cy + r * 0.38], [cx + r * 0.6, cy - r * 0.25], stroke, color);
        }
        Icon::ChevronLeft => {
            ui.push_line([cx + r * 0.25, cy - r * 0.6], [cx - r * 0.38, cy], stroke, color);
            ui.push_line([cx - r * 0.38, cy], [cx + r * 0.25, cy + r * 0.6], stroke, color);
        }
        Icon::ChevronRight => {
            ui.push_line([cx - r * 0.25, cy - r * 0.6], [cx + r * 0.38, cy], stroke, color);
            ui.push_line([cx + r * 0.38, cy], [cx - r * 0.25, cy + r * 0.6], stroke, color);
        }
        Icon::Guides => {
            let box_r = UiRect::new(cx - r * 0.85, cy - r * 0.68, r * 1.7, r * 1.36);
            ui.push_rounded_rect(box_r, [0.0; 4], 2.0, color, stroke);
            let inner = UiRect::new(cx - r * 0.48, cy - r * 0.36, r * 0.96, r * 0.72);
            ui.push_rounded_rect(inner, [0.0; 4], 1.5, color, stroke * 0.8);
        }
        Icon::FollowAi => {
            // Target reticle + center pulse dot
            ui.push_circle(cx, cy, r * 0.68, [0.0; 4], color, stroke);
            ui.push_circle(cx, cy, r * 0.24, color, [0.0; 4], 0.0);
            ui.push_line([cx, cy - r * 0.95], [cx, cy - r * 0.52], stroke, color);
            ui.push_line([cx, cy + r * 0.52], [cx, cy + r * 0.95], stroke, color);
            ui.push_line([cx - r * 0.95, cy], [cx - r * 0.52, cy], stroke, color);
            ui.push_line([cx + r * 0.52, cy], [cx + r * 0.95, cy], stroke, color);
        }
        Icon::Sliders => {
            for (dy, knob_x) in [(-0.48, -0.25), (0.0, 0.32), (0.48, -0.1)] {
                ui.push_line([cx - r * 0.82, cy + r * dy], [cx + r * 0.82, cy + r * dy], stroke, color);
                ui.push_circle(cx + r * knob_x, cy + r * dy, r * 0.2, color, [0.0; 4], 0.0);
            }
        }
        Icon::Settings => {
            // Gear: ring + center hub + 8 radial teeth
            ui.push_circle(cx, cy, r * 0.48, [0.0; 4], color, stroke);
            ui.push_circle(cx, cy, r * 0.16, color, [0.0; 4], 0.0);
            for i in 0..8 {
                let angle = i as f32 * std::f32::consts::TAU / 8.0;
                let (sin, cos) = angle.sin_cos();
                ui.push_line(
                    [cx + cos * r * 0.46, cy + sin * r * 0.46],
                    [cx + cos * r * 0.86, cy + sin * r * 0.86],
                    stroke * 1.25,
                    color,
                );
            }
        }
        Icon::Info => {
            ui.push_circle(cx, cy, r * 0.82, [0.0; 4], color, stroke);
            ui.push_circle(cx, cy - r * 0.38, stroke * 0.75, color, [0.0; 4], 0.0);
            ui.push_line([cx, cy - r * 0.06], [cx, cy + r * 0.45], stroke, color);
        }
        Icon::Folder => {
            let body = UiRect::new(cx - r * 0.85, cy - r * 0.45, r * 1.7, r * 1.15);
            ui.push_rounded_rect(body, [0.0; 4], 2.0, color, stroke);
            ui.push_line([cx - r * 0.85, cy - r * 0.45], [cx - r * 0.65, cy - r * 0.72], stroke, color);
            ui.push_line([cx - r * 0.65, cy - r * 0.72], [cx - r * 0.1, cy - r * 0.72], stroke, color);
            ui.push_line([cx - r * 0.1, cy - r * 0.72], [cx + r * 0.12, cy - r * 0.45], stroke, color);
        }
        Icon::Close => {
            let d = r * 0.62;
            ui.push_line([cx - d, cy - d], [cx + d, cy + d], stroke, color);
            ui.push_line([cx + d, cy - d], [cx - d, cy + d], stroke, color);
        }
        Icon::Bolt => {
            ui.push_line([cx + r * 0.15, cy - r * 0.88], [cx - r * 0.45, cy + r * 0.06], stroke * 1.1, color);
            ui.push_line([cx - r * 0.45, cy + r * 0.06], [cx + r * 0.45, cy + r * 0.06], stroke * 1.1, color);
            ui.push_line([cx + r * 0.45, cy + r * 0.06], [cx - r * 0.15, cy + r * 0.88], stroke * 1.1, color);
        }
        Icon::Undo => {
            ui.push_line([cx - r * 0.7, cy - r * 0.15], [cx + r * 0.35, cy - r * 0.15], stroke, color);
            ui.push_line([cx + r * 0.35, cy - r * 0.15], [cx + r * 0.68, cy + r * 0.25], stroke, color);
            ui.push_line([cx + r * 0.68, cy + r * 0.25], [cx + r * 0.35, cy + r * 0.62], stroke, color);
            ui.push_line([cx - r * 0.7, cy - r * 0.15], [cx - r * 0.32, cy - r * 0.55], stroke, color);
            ui.push_line([cx - r * 0.7, cy - r * 0.15], [cx - r * 0.32, cy + r * 0.25], stroke, color);
        }
        Icon::Redo => {
            ui.push_line([cx + r * 0.7, cy - r * 0.15], [cx - r * 0.35, cy - r * 0.15], stroke, color);
            ui.push_line([cx - r * 0.35, cy - r * 0.15], [cx - r * 0.68, cy + r * 0.25], stroke, color);
            ui.push_line([cx - r * 0.68, cy + r * 0.25], [cx - r * 0.35, cy + r * 0.62], stroke, color);
            ui.push_line([cx + r * 0.7, cy - r * 0.15], [cx + r * 0.32, cy - r * 0.55], stroke, color);
            ui.push_line([cx + r * 0.7, cy - r * 0.15], [cx + r * 0.32, cy + r * 0.25], stroke, color);
        }
        Icon::ArrowUp => {
            ui.push_line([cx, cy + r * 0.65], [cx, cy - r * 0.65], stroke, color);
            ui.push_line([cx - r * 0.45, cy - r * 0.15], [cx, cy - r * 0.65], stroke, color);
            ui.push_line([cx + r * 0.45, cy - r * 0.15], [cx, cy - r * 0.65], stroke, color);
        }
        Icon::ArrowDown => {
            ui.push_line([cx, cy - r * 0.65], [cx, cy + r * 0.65], stroke, color);
            ui.push_line([cx - r * 0.45, cy + r * 0.15], [cx, cy + r * 0.65], stroke, color);
            ui.push_line([cx + r * 0.45, cy + r * 0.15], [cx, cy + r * 0.65], stroke, color);
        }
        Icon::Copy => {
            let front = UiRect::new(cx - r * 0.22, cy - r * 0.22, r * 1.05, r * 1.05);
            ui.push_rounded_rect(front, [0.0; 4], 2.0, color, stroke);
            ui.push_line([cx - r * 0.78, cy + r * 0.32], [cx - r * 0.78, cy - r * 0.78], stroke, color);
            ui.push_line([cx - r * 0.78, cy - r * 0.78], [cx + r * 0.32, cy - r * 0.78], stroke, color);
        }
        Icon::Paste => {
            let board = UiRect::new(cx - r * 0.65, cy - r * 0.55, r * 1.3, r * 1.45);
            ui.push_rounded_rect(board, [0.0; 4], 2.0, color, stroke);
            let clip = UiRect::new(cx - r * 0.32, cy - r * 0.82, r * 0.64, r * 0.4);
            ui.push_rounded_rect(clip, [0.0; 4], 1.5, color, stroke);
        }
        Icon::Reset => {
            // Counter-clockwise reset arc + arrowhead
            ui.push_circle(cx, cy, r * 0.62, [0.0; 4], color, stroke);
            ui.push_line([cx - r * 0.75, cy - r * 0.52], [cx - r * 0.45, cy - r * 0.1], stroke, color);
            ui.push_line([cx - r * 0.45, cy - r * 0.1], [cx - r * 0.05, cy - r * 0.36], stroke, color);
        }
        Icon::Trash => {
            ui.push_line([cx - r * 0.78, cy - r * 0.52], [cx + r * 0.78, cy - r * 0.52], stroke, color);
            ui.push_line([cx - r * 0.28, cy - r * 0.82], [cx + r * 0.28, cy - r * 0.82], stroke, color);
            let body = UiRect::new(cx - r * 0.55, cy - r * 0.48, r * 1.1, r * 1.32);
            ui.push_rounded_rect(body, [0.0; 4], 2.0, color, stroke);
            ui.push_line([cx - r * 0.18, cy - r * 0.18], [cx - r * 0.18, cy + r * 0.55], stroke * 0.85, color);
            ui.push_line([cx + r * 0.18, cy - r * 0.18], [cx + r * 0.18, cy + r * 0.55], stroke * 0.85, color);
        }
        Icon::Search => {
            ui.push_circle(cx - r * 0.18, cy - r * 0.18, r * 0.55, [0.0; 4], color, stroke);
            ui.push_line([cx + r * 0.22, cy + r * 0.22], [cx + r * 0.82, cy + r * 0.82], stroke * 1.15, color);
        }
        Icon::Link => {
            let left = UiRect::new(cx - r * 0.85, cy - r * 0.35, r * 0.85, r * 0.7);
            let right = UiRect::new(cx, cy - r * 0.35, r * 0.85, r * 0.7);
            ui.push_rounded_rect(left, [0.0; 4], r * 0.35, color, stroke);
            ui.push_rounded_rect(right, [0.0; 4], r * 0.35, color, stroke);
        }
        Icon::Download => {
            let tray_y = cy + r * 0.75;
            ui.push_line([cx - r * 0.8, tray_y], [cx + r * 0.8, tray_y], stroke, color);
            ui.push_line([cx - r * 0.8, tray_y - r * 0.4], [cx - r * 0.8, tray_y], stroke, color);
            ui.push_line([cx + r * 0.8, tray_y - r * 0.4], [cx + r * 0.8, tray_y], stroke, color);
            ui.push_line([cx, cy - r * 0.82], [cx, cy + r * 0.35], stroke, color);
            ui.push_line([cx - r * 0.42, cy - r * 0.05], [cx, cy + r * 0.42], stroke, color);
            ui.push_line([cx + r * 0.42, cy - r * 0.05], [cx, cy + r * 0.42], stroke, color);
        }
        Icon::Activity => {
            ui.push_line([cx - r * 0.9, cy], [cx - r * 0.45, cy], stroke, color);
            ui.push_line([cx - r * 0.45, cy], [cx - r * 0.18, cy - r * 0.7], stroke, color);
            ui.push_line([cx - r * 0.18, cy - r * 0.7], [cx + r * 0.18, cy + r * 0.7], stroke, color);
            ui.push_line([cx + r * 0.18, cy + r * 0.7], [cx + r * 0.45, cy], stroke, color);
            ui.push_line([cx + r * 0.45, cy], [cx + r * 0.9, cy], stroke, color);
        }
        Icon::Lock => {
            let body = UiRect::new(cx - r * 0.62, cy - r * 0.12, r * 1.24, r * 0.95);
            ui.push_rounded_rect(body, [0.0; 4], 2.0, color, stroke);
            let shackle = UiRect::new(cx - r * 0.38, cy - r * 0.78, r * 0.76, r * 0.75);
            ui.push_rounded_rect(shackle, [0.0; 4], r * 0.36, color, stroke);
        }
        Icon::Unlock => {
            let body = UiRect::new(cx - r * 0.62, cy - r * 0.12, r * 1.24, r * 0.95);
            ui.push_rounded_rect(body, [0.0; 4], 2.0, color, stroke);
            // Open shackle on left side
            ui.push_line([cx - r * 0.36, cy - r * 0.12], [cx - r * 0.36, cy - r * 0.68], stroke, color);
            ui.push_line([cx - r * 0.36, cy - r * 0.68], [cx + r * 0.28, cy - r * 0.68], stroke, color);
            ui.push_line([cx + r * 0.28, cy - r * 0.68], [cx + r * 0.28, cy - r * 0.45], stroke, color);
        }
        Icon::Stopwatch => {
            // Crystal-clear After Effects / Shrimply clock-stopwatch icon:
            // thick round bezel, distinct crown button + stem, side pusher, bold hands.
            let st = (s * 0.125).clamp(1.5, 2.5);
            let dial_cy = cy + r * 0.16;
            let dial_r = r * 0.68;
            // Top flat crown button & stem
            ui.push_line(
                [cx - r * 0.34, cy - r * 0.88],
                [cx + r * 0.34, cy - r * 0.88],
                st * 1.15,
                color,
            );
            ui.push_line(
                [cx, cy - r * 0.88],
                [cx, dial_cy - dial_r],
                st,
                color,
            );
            // Upper-right angled pusher button
            ui.push_line(
                [cx + dial_r * 0.64, dial_cy - dial_r * 0.64],
                [cx + dial_r * 0.96, dial_cy - dial_r * 0.96],
                st * 1.05,
                color,
            );
            // Crisp circular clock face bezel
            ui.push_circle(cx, dial_cy, dial_r, [0.0; 4], color, st);
            // Center dot + high-contrast clock hands (12 o'clock and ~2 o'clock)
            ui.push_circle(cx, dial_cy, (st * 0.65).max(1.2), color, [0.0; 4], 0.0);
            ui.push_line([cx, dial_cy], [cx, dial_cy - dial_r * 0.54], st, color);
            ui.push_line(
                [cx, dial_cy],
                [cx + dial_r * 0.42, dial_cy - dial_r * 0.18],
                st * 0.95,
                color,
            );
        }
        Icon::Ruler => {
            // Diagonal tilted ruler matching reference image 3 (with crisp edge ticks)
            let ux = 0.707_106_77_f32;
            let uy = -0.707_106_77_f32;
            let nx = 0.707_106_77_f32;
            let ny = 0.707_106_77_f32;
            let hl = r * 0.88;
            let hw = r * 0.34;
            let pt = |u: f32, v: f32| [cx + ux * u + nx * v, cy + uy * u + ny * v];
            let p0 = pt(-hl, -hw);
            let p1 = pt(hl, -hw);
            let p2 = pt(hl, hw);
            let p3 = pt(-hl, hw);
            ui.push_line(p0, p1, stroke * 1.05, color);
            ui.push_line(p1, p2, stroke * 1.05, color);
            ui.push_line(p2, p3, stroke * 1.05, color);
            ui.push_line(p3, p0, stroke * 1.05, color);
            // Crisp measurement ticks along the upper-left edge
            for (idx, frac) in [-0.55_f32, -0.22, 0.11, 0.44].iter().enumerate() {
                let u = hl * *frac;
                let depth = if idx % 2 == 0 { hw * 0.95 } else { hw * 0.52 };
                ui.push_line(pt(u, -hw), pt(u, -hw + depth), stroke * 0.9, color);
            }
        }
        Icon::TextLayer => {
            // Bold geometric capital 'A' matching track header & text clips in reference image 4
            let top = [cx, cy - r * 0.78];
            let bl = [cx - r * 0.62, cy + r * 0.78];
            let br = [cx + r * 0.62, cy + r * 0.78];
            ui.push_line(top, bl, stroke * 1.35, color);
            ui.push_line(top, br, stroke * 1.35, color);
            ui.push_line(
                [cx - r * 0.38, cy + r * 0.24],
                [cx + r * 0.38, cy + r * 0.24],
                stroke * 1.25,
                color,
            );
        }
        Icon::Shapes => {
            // Cluster of 3 geometric primitives (triangle, circle, square) matching reference image 4
            // Top-left triangle
            ui.push_line([cx - r * 0.45, cy - r * 0.72], [cx - r * 0.85, cy - r * 0.08], stroke, color);
            ui.push_line([cx - r * 0.45, cy - r * 0.72], [cx - r * 0.05, cy - r * 0.08], stroke, color);
            ui.push_line([cx - r * 0.85, cy - r * 0.08], [cx - r * 0.05, cy - r * 0.08], stroke, color);
            // Bottom-left circle
            ui.push_circle(cx - r * 0.32, cy + r * 0.44, r * 0.32, color, [0.0; 4], 0.0);
            // Right square
            ui.push_rounded_rect(
                UiRect::new(cx + r * 0.14, cy - r * 0.36, r * 0.66, r * 0.66),
                color,
                1.0,
                [0.0; 4],
                0.0,
            );
        }
        Icon::Palette => {
            // Artist palette + brush stroke matching Effect Layer icon in reference image 4
            ui.push_circle(cx, cy + r * 0.04, r * 0.76, [0.0; 4], color, stroke);
            ui.push_circle(cx - r * 0.32, cy - r * 0.22, stroke * 0.72, color, [0.0; 4], 0.0);
            ui.push_circle(cx + r * 0.12, cy - r * 0.34, stroke * 0.72, color, [0.0; 4], 0.0);
            ui.push_circle(cx + r * 0.38, cy + r * 0.04, stroke * 0.72, color, [0.0; 4], 0.0);
            ui.push_circle(cx - r * 0.22, cy + r * 0.34, stroke * 0.72, color, [0.0; 4], 0.0);
            // Diagonal brush handle
            ui.push_line(
                [cx + r * 0.08, cy + r * 0.56],
                [cx + r * 0.86, cy - r * 0.72],
                stroke * 1.05,
                color,
            );
        }
        Icon::Image => {
            // Framed landscape picture icon matching Image clip in reference image 4
            let frame = UiRect::new(cx - r * 0.84, cy - r * 0.68, r * 1.68, r * 1.36);
            ui.push_rounded_rect(frame, [0.0; 4], 2.0, color, stroke);
            ui.push_circle(cx - r * 0.36, cy - r * 0.26, r * 0.16, color, [0.0; 4], 0.0);
            ui.push_line([frame.x + 1.5, frame.y + frame.h - 2.0], [cx - r * 0.16, cy + r * 0.08], stroke, color);
            ui.push_line([cx - r * 0.16, cy + r * 0.08], [cx + r * 0.22, cy + r * 0.38], stroke, color);
            ui.push_line([cx + r * 0.22, cy + r * 0.38], [cx + r * 0.52, cy + r * 0.06], stroke, color);
            ui.push_line([cx + r * 0.52, cy + r * 0.06], [frame.x + frame.w - 1.5, frame.y + frame.h - 2.0], stroke, color);
        }
        Icon::Cube => {
            // Isometric 3D cube matching reference image 4
            let top = [cx, cy - r * 0.82];
            let tl = [cx - r * 0.72, cy - r * 0.42];
            let tr = [cx + r * 0.72, cy - r * 0.42];
            let mid = [cx, cy];
            let bl = [cx - r * 0.72, cy + r * 0.42];
            let br = [cx + r * 0.72, cy + r * 0.42];
            let bot = [cx, cy + r * 0.82];
            ui.push_line(top, tl, stroke, color);
            ui.push_line(top, tr, stroke, color);
            ui.push_line(tl, bl, stroke, color);
            ui.push_line(tr, br, stroke, color);
            ui.push_line(bl, bot, stroke, color);
            ui.push_line(br, bot, stroke, color);
            ui.push_line(tl, mid, stroke * 0.9, color);
            ui.push_line(tr, mid, stroke * 0.9, color);
            ui.push_line(mid, bot, stroke * 0.9, color);
        }
        Icon::CodeBrackets => {
            // Crisp `< >` expression/keyframe graph toggle matching reference image 2
            let d = r * 0.44;
            ui.push_line([cx - r * 0.22, cy - d], [cx - r * 0.72, cy], stroke * 1.1, color);
            ui.push_line([cx - r * 0.72, cy], [cx - r * 0.22, cy + d], stroke * 1.1, color);
            ui.push_line([cx + r * 0.22, cy - d], [cx + r * 0.72, cy], stroke * 1.1, color);
            ui.push_line([cx + r * 0.72, cy], [cx + r * 0.22, cy + d], stroke * 1.1, color);
        }
        Icon::Caption => {
            // Rounded CC badge icon matching S0 track header in reference image 1
            let box_r = UiRect::new(cx - r * 0.86, cy - r * 0.62, r * 1.72, r * 1.24);
            ui.push_rounded_rect(box_r, [0.0; 4], 2.5, color, stroke);
            // Left C
            ui.push_line([cx - r * 0.14, cy - r * 0.28], [cx - r * 0.48, cy - r * 0.28], stroke, color);
            ui.push_line([cx - r * 0.48, cy - r * 0.28], [cx - r * 0.48, cy + r * 0.28], stroke, color);
            ui.push_line([cx - r * 0.48, cy + r * 0.28], [cx - r * 0.14, cy + r * 0.28], stroke, color);
            // Right C
            ui.push_line([cx + r * 0.48, cy - r * 0.28], [cx + r * 0.14, cy - r * 0.28], stroke, color);
            ui.push_line([cx + r * 0.14, cy - r * 0.28], [cx + r * 0.14, cy + r * 0.28], stroke, color);
            ui.push_line([cx + r * 0.14, cy + r * 0.28], [cx + r * 0.48, cy + r * 0.28], stroke, color);
        }
        Icon::Playback => {
            // Speedometer / gauge arc + needle matching Playback tab icon in reference image 2
            ui.push_circle(cx, cy + r * 0.1, r * 0.72, [0.0; 4], color, stroke);
            ui.push_line([cx, cy + r * 0.1], [cx + r * 0.42, cy - r * 0.34], stroke * 1.05, color);
            ui.push_circle(cx, cy + r * 0.1, stroke * 0.75, color, [0.0; 4], 0.0);
        }
        Icon::VisualLayer => {
            // Framed visual split icon matching Visual tab icon in reference image 2
            let box_r = UiRect::new(cx - r * 0.82, cy - r * 0.72, r * 1.64, r * 1.44);
            ui.push_rounded_rect(box_r, [0.0; 4], 2.0, color, stroke);
            ui.push_rounded_rect(
                UiRect::new(box_r.x + 1.5, box_r.y + 1.5, box_r.w * 0.45, box_r.h - 3.0),
                color,
                1.0,
                [0.0; 4],
                0.0,
            );
        }
        Icon::FolderPlus => {
            let body = UiRect::new(cx - r * 0.85, cy - r * 0.42, r * 1.7, r * 1.15);
            ui.push_rounded_rect(body, [0.0; 4], 2.0, color, stroke);
            ui.push_line([cx - r * 0.85, cy - r * 0.42], [cx - r * 0.65, cy - r * 0.72], stroke, color);
            ui.push_line([cx - r * 0.65, cy - r * 0.72], [cx - r * 0.1, cy - r * 0.72], stroke, color);
            ui.push_line([cx - r * 0.1, cy - r * 0.72], [cx + r * 0.12, cy - r * 0.42], stroke, color);
            // Small plus inside folder
            let pcy = cy + r * 0.16;
            ui.push_line([cx - r * 0.34, pcy], [cx + r * 0.34, pcy], stroke * 0.95, color);
            ui.push_line([cx, pcy - r * 0.34], [cx, pcy + r * 0.34], stroke * 0.95, color);
        }
        Icon::Minus => {
            ui.push_line([cx - r * 0.68, cy], [cx + r * 0.68, cy], stroke, color);
        }
        Icon::Wallpaper => {
            // Framed backdrop with diagonal horizon/sun accent (Background clip action)
            let frame = UiRect::new(cx - r * 0.88, cy - r * 0.72, r * 1.76, r * 1.44);
            ui.push_rounded_rect(frame, [0.0; 4], 2.0, color, stroke);
            // Subtle horizon ridge & top-left dot
            ui.push_line(
                [frame.x + stroke, frame.y + frame.h * 0.74],
                [cx - r * 0.14, cy + r * 0.04],
                stroke * 0.9,
                color,
            );
            ui.push_line(
                [cx - r * 0.14, cy + r * 0.04],
                [cx + r * 0.24, cy + r * 0.36],
                stroke * 0.9,
                color,
            );
            ui.push_line(
                [cx + r * 0.24, cy + r * 0.36],
                [frame.x + frame.w - stroke, cy - r * 0.06],
                stroke * 0.9,
                color,
            );
            ui.push_circle(
                cx - r * 0.36,
                cy - r * 0.26,
                (stroke * 0.9).max(1.3),
                color,
                [0.0; 4],
                0.0,
            );
        }
        Icon::Layout => {
            let box_r = UiRect::new(cx - r, cy - r * 0.86, r * 2.0, r * 1.72);
            ui.push_rounded_rect(box_r, [0.0; 4], 2.5, color, stroke);
            let div_x = box_r.x + box_r.w * 0.38;
            let div_y = box_r.y + box_r.h * 0.62;
            ui.push_line([box_r.x + 1.0, div_y], [box_r.x + box_r.w - 1.0, div_y], stroke, color);
            ui.push_line([div_x, box_r.y + 1.0], [div_x, div_y], stroke, color);
        }
        Icon::MoreHorizontal => {
            let dot_r = (s * 0.095).clamp(1.2, 2.0);
            for dx in [-0.55, 0.0, 0.55] {
                ui.push_circle(cx + r * dx, cy, dot_r, color, [0.0; 4], 0.0);
            }
        }
        Icon::Edit => {
            // Diagonal pencil body + tip + baseline
            ui.push_line(
                [cx - r * 0.58, cy + r * 0.58],
                [cx + r * 0.54, cy - r * 0.54],
                stroke * 1.15,
                color,
            );
            ui.push_line(
                [cx - r * 0.78, cy + r * 0.78],
                [cx - r * 0.52, cy + r * 0.52],
                stroke * 0.9,
                color,
            );
            ui.push_line(
                [cx + r * 0.28, cy - r * 0.74],
                [cx + r * 0.74, cy - r * 0.28],
                stroke,
                color,
            );
        }
    }
}

/// Filled right-pointing triangle approximated with tightly stacked SDF segments.
fn draw_triangle_right(
    ui: &mut UiBatchRenderer,
    left_x: f32,
    cy: f32,
    width: f32,
    height: f32,
    color: [f32; 4],
) {
    let steps = 7;
    let half_h = height * 0.5;
    for i in 0..steps {
        let t = i as f32 / (steps - 1) as f32;
        let x = left_x + width * t;
        let span = half_h * (1.0 - t);
        ui.push_line(
            [x, cy - span],
            [x, cy + span],
            (width / steps as f32 * 1.45).max(1.5),
            color,
        );
    }
}

/// Filled left-pointing triangle approximated with tightly stacked SDF segments.
fn draw_triangle_left(
    ui: &mut UiBatchRenderer,
    right_x: f32,
    cy: f32,
    width: f32,
    height: f32,
    color: [f32; 4],
) {
    let steps = 7;
    let half_h = height * 0.5;
    for i in 0..steps {
        let t = i as f32 / (steps - 1) as f32;
        let x = right_x - width * t;
        let span = half_h * (1.0 - t);
        ui.push_line(
            [x, cy - span],
            [x, cy + span],
            (width / steps as f32 * 1.45).max(1.5),
            color,
        );
    }
}
