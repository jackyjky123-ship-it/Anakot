//! Lightweight syntax highlighter & theme palettes for the AI Co-Editor live
//! code / manifest preview and the Settings → Appearance code theme swatch.

use anakot_gpu::{UiBatchRenderer, UiRect};
use anakot_settings::CodeTheme;
use anakot_ui::theme;
use anakot_ui::{TextRenderer, TextStyle};

/// Compact 3-line JSON manifest snippet displayed in Settings → Appearance.
pub const CODE_THEME_SAMPLE: &str =
    "// Scene manifest preview\n{ \"clip\": \"intro_title\", \"fps\": 60,\n  \"enabled\": true, \"opacity\": 0.95 }";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodeTokenKind {
    Plain,
    Key,
    String,
    Number,
    Keyword,
    Punctuation,
    Comment,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CodeToken<'a> {
    pub kind: CodeTokenKind,
    pub text: &'a str,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CodeThemePalette {
    pub bg: [f32; 4],
    pub border: [f32; 4],
    pub plain: [f32; 4],
    pub key: [f32; 4],
    pub string: [f32; 4],
    pub number: [f32; 4],
    pub keyword: [f32; 4],
    pub punctuation: [f32; 4],
    pub comment: [f32; 4],
}

impl CodeThemePalette {
    pub fn color_for(&self, kind: CodeTokenKind) -> [f32; 4] {
        match kind {
            CodeTokenKind::Plain => self.plain,
            CodeTokenKind::Key => self.key,
            CodeTokenKind::String => self.string,
            CodeTokenKind::Number => self.number,
            CodeTokenKind::Keyword => self.keyword,
            CodeTokenKind::Punctuation => self.punctuation,
            CodeTokenKind::Comment => self.comment,
        }
    }
}

pub fn palette_for_code_theme(code_theme: CodeTheme) -> CodeThemePalette {
    match code_theme {
        CodeTheme::CatppuccinMocha => CodeThemePalette {
            bg: theme::hex(0x11111b),
            border: theme::hex(0x313244),
            plain: theme::hex(0xcdd6f4),
            key: theme::hex(0x89b4fa),
            string: theme::hex(0xa6e3a1),
            number: theme::hex(0xfab387),
            keyword: theme::hex(0xcba6f7),
            punctuation: theme::hex(0x9399b2),
            comment: theme::hex(0x6c7086),
        },
        CodeTheme::CatppuccinLatte => CodeThemePalette {
            bg: theme::hex(0xeff1f5),
            border: theme::hex(0xbcc0cc),
            plain: theme::hex(0x4c4f69),
            key: theme::hex(0x1e66f5),
            string: theme::hex(0x40a02b),
            number: theme::hex(0xfe640b),
            keyword: theme::hex(0x8839ef),
            punctuation: theme::hex(0x6c6f85),
            comment: theme::hex(0x8c8fa1),
        },
        CodeTheme::OneDark => CodeThemePalette {
            bg: theme::hex(0x282c34),
            border: theme::hex(0x3e4451),
            plain: theme::hex(0xabb2bf),
            key: theme::hex(0xe06c75),
            string: theme::hex(0x98c379),
            number: theme::hex(0xd19a66),
            keyword: theme::hex(0xc678dd),
            punctuation: theme::hex(0x7f848e),
            comment: theme::hex(0x5c6370),
        },
        CodeTheme::Nord => CodeThemePalette {
            bg: theme::hex(0x2e3440),
            border: theme::hex(0x434c5e),
            plain: theme::hex(0xd8dee9),
            key: theme::hex(0x88c0d0),
            string: theme::hex(0xa3be8c),
            number: theme::hex(0xb48ead),
            keyword: theme::hex(0x81a1c1),
            punctuation: theme::hex(0x9099aa),
            comment: theme::hex(0x616e88),
        },
        CodeTheme::SolarizedDark => CodeThemePalette {
            bg: theme::hex(0x002b36),
            border: theme::hex(0x073642),
            plain: theme::hex(0x839496),
            key: theme::hex(0x268bd2),
            string: theme::hex(0x2aa198),
            number: theme::hex(0xd33682),
            keyword: theme::hex(0x859900),
            punctuation: theme::hex(0x657b83),
            comment: theme::hex(0x586e75),
        },
    }
}

fn is_keyword(ident: &str) -> bool {
    matches!(
        ident,
        "true"
            | "false"
            | "null"
            | "let"
            | "const"
            | "fn"
            | "pub"
            | "struct"
            | "enum"
            | "return"
            | "if"
            | "else"
            | "for"
            | "match"
            | "in"
            | "import"
            | "export"
            | "type"
            | "async"
            | "await"
    )
}

fn is_punctuation(ch: char) -> bool {
    matches!(
        ch,
        '{' | '}'
            | '['
            | ']'
            | '('
            | ')'
            | ':'
            | ','
            | ';'
            | '.'
            | '='
            | '+'
            | '-'
            | '*'
            | '/'
            | '<'
            | '>'
            | '!'
            | '&'
            | '|'
    )
}

/// Tokenize a single line of JSON, manifest, or light scripting code for coloring.
pub fn tokenize_code_line(line: &str) -> Vec<CodeToken<'_>> {
    let mut tokens = Vec::new();
    let bytes = line.as_bytes();
    let mut i = 0;

    while i < bytes.len() {
        let ch = line[i..].chars().next().unwrap();

        // Line comment (`// ...`)
        if ch == '/' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
            tokens.push(CodeToken {
                kind: CodeTokenKind::Comment,
                text: &line[i..],
            });
            break;
        }

        // Quoted string (double-quoted strings followed by `:` classify as JSON keys)
        if ch == '"' || ch == '\'' {
            let quote = ch;
            let start = i;
            i += ch.len_utf8();
            let mut escaped = false;
            while i < bytes.len() {
                let c = line[i..].chars().next().unwrap();
                i += c.len_utf8();
                if escaped {
                    escaped = false;
                } else if c == '\\' {
                    escaped = true;
                } else if c == quote {
                    break;
                }
            }
            let kind = if quote == '"' {
                let rest = line[i..].trim_start();
                if rest.starts_with(':') {
                    CodeTokenKind::Key
                } else {
                    CodeTokenKind::String
                }
            } else {
                CodeTokenKind::String
            };
            tokens.push(CodeToken {
                kind,
                text: &line[start..i],
            });
            continue;
        }

        // Whitespace
        if ch.is_whitespace() {
            let start = i;
            while i < bytes.len() {
                let c = line[i..].chars().next().unwrap();
                if !c.is_whitespace() {
                    break;
                }
                i += c.len_utf8();
            }
            tokens.push(CodeToken {
                kind: CodeTokenKind::Plain,
                text: &line[start..i],
            });
            continue;
        }

        // Numbers (optional leading `-` followed by ASCII digit)
        if ch.is_ascii_digit()
            || (ch == '-' && i + 1 < bytes.len() && bytes[i + 1].is_ascii_digit())
        {
            let start = i;
            if ch == '-' {
                i += 1;
            }
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
            }
            if i + 1 < bytes.len() && bytes[i] == b'.' && bytes[i + 1].is_ascii_digit() {
                i += 1;
                while i < bytes.len() && bytes[i].is_ascii_digit() {
                    i += 1;
                }
            }
            tokens.push(CodeToken {
                kind: CodeTokenKind::Number,
                text: &line[start..i],
            });
            continue;
        }

        // Identifiers & keywords
        if ch.is_ascii_alphabetic() || ch == '_' {
            let start = i;
            i += ch.len_utf8();
            while i < bytes.len() {
                let c = line[i..].chars().next().unwrap();
                if !(c.is_ascii_alphanumeric() || c == '_') {
                    break;
                }
                i += c.len_utf8();
            }
            let ident = &line[start..i];
            let kind = if is_keyword(ident) {
                CodeTokenKind::Keyword
            } else {
                CodeTokenKind::Plain
            };
            tokens.push(CodeToken { kind, text: ident });
            continue;
        }

        // Punctuation
        if is_punctuation(ch) {
            let start = i;
            i += ch.len_utf8();
            tokens.push(CodeToken {
                kind: CodeTokenKind::Punctuation,
                text: &line[start..i],
            });
            continue;
        }

        // Fallback single character
        let start = i;
        i += ch.len_utf8();
        tokens.push(CodeToken {
            kind: CodeTokenKind::Plain,
            text: &line[start..i],
        });
    }

    tokens
}

/// Draw a rounded, syntax-highlighted code box clipped to `box_rect`.
pub fn draw_highlighted_code_block(
    ui: &mut UiBatchRenderer,
    text: &mut TextRenderer,
    box_rect: UiRect,
    code: &str,
    max_lines: usize,
    font_size: f32,
    code_theme: CodeTheme,
) {
    let pal = palette_for_code_theme(code_theme);
    ui.push_rounded_rect(box_rect, pal.bg, 6.0, pal.border, 1.0);

    let pad_x = 8.0;
    let pad_y = 6.0;
    let line_h = font_size * 1.48;
    let max_x = box_rect.x + box_rect.w - pad_x;
    let max_y = box_rect.y + box_rect.h - 4.0;
    if max_x <= box_rect.x + pad_x || max_y <= box_rect.y + pad_y {
        return;
    }

    let base_style = TextStyle::mono(font_size, pal.plain);
    let space_w = (text.measure_line("x x", base_style).0 - text.measure_line("xx", base_style).0)
        .max(font_size * 0.52);

    ui.push_clip(UiRect::new(
        box_rect.x + 2.0,
        box_rect.y + 2.0,
        (box_rect.w - 4.0).max(0.0),
        (box_rect.h - 4.0).max(0.0),
    ));

    let mut ly = box_rect.y + pad_y;
    for line in code.lines().take(max_lines) {
        if ly >= max_y {
            break;
        }
        let mut cx = box_rect.x + pad_x;
        for tok in tokenize_code_line(line) {
            if cx >= max_x {
                break;
            }
            if tok.text.chars().all(char::is_whitespace) {
                let spaces: usize = tok
                    .text
                    .chars()
                    .map(|c| if c == '\t' { 2 } else { 1 })
                    .sum();
                cx += spaces as f32 * space_w;
                continue;
            }
            let style = TextStyle::mono(font_size, pal.color_for(tok.kind));
            let tok_w = text.measure_line(tok.text, style).0;
            let avail_w = (max_x - cx).max(0.0);
            if avail_w > 1.0 {
                text.draw_label(
                    ui,
                    UiRect::new(cx, ly, avail_w, line_h),
                    tok.text,
                    style,
                );
            }
            cx += tok_w;
        }
        ly += line_h;
    }

    ui.pop_clip();
}

#[cfg(test)]
mod tests {
    use super::*;
    use anakot_settings::ChoicePreference;

    #[test]
    fn code_highlight_tokenizes_json_keys_strings_numbers_keywords_and_comments() {
        let toks = tokenize_code_line(r#"  "clip": "intro", "fps": 60, "ok": true // note"#);
        assert!(toks.contains(&CodeToken {
            kind: CodeTokenKind::Key,
            text: "\"clip\""
        }));
        assert!(toks.contains(&CodeToken {
            kind: CodeTokenKind::String,
            text: "\"intro\""
        }));
        assert!(toks.contains(&CodeToken {
            kind: CodeTokenKind::Number,
            text: "60"
        }));
        assert!(toks.contains(&CodeToken {
            kind: CodeTokenKind::Keyword,
            text: "true"
        }));
        assert!(toks.contains(&CodeToken {
            kind: CodeTokenKind::Comment,
            text: "// note"
        }));

        let neg = tokenize_code_line("let x = -3.14;");
        assert!(neg.contains(&CodeToken {
            kind: CodeTokenKind::Keyword,
            text: "let"
        }));
        assert!(neg.contains(&CodeToken {
            kind: CodeTokenKind::Number,
            text: "-3.14"
        }));
        assert!(neg.contains(&CodeToken {
            kind: CodeTokenKind::Plain,
            text: "x"
        }));
    }

    #[test]
    fn code_highlight_all_five_palettes_have_distinct_backgrounds_or_accents() {
        let mut seen = Vec::new();
        for &t in CodeTheme::ALL {
            let p = palette_for_code_theme(t);
            assert!(
                !seen.iter().any(|(bg, key)| *bg == p.bg && *key == p.key),
                "duplicate palette for {t:?}"
            );
            seen.push((p.bg, p.key));
        }
        assert_eq!(seen.len(), 5);
    }
}
