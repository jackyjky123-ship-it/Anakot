//! Sentence-aware script chunking for the Gemini TTS endpoint.

/// Maximum characters per synthesis request chunk.
pub const DEFAULT_MAX_CHUNK_CHARS: usize = 1200;

/// Vocal tags recognized by Gemini 3.8 TTS.
pub const VOCAL_TAGS: [&str; 4] = ["<short pause>", "<laugh>", "<sigh>", "<gasp>"];

#[derive(Debug, Clone, PartialEq, Eq)]
struct Token {
    text: String,
    is_tag: bool,
    is_ws: bool,
    is_terminator: bool,
}

impl Token {
    fn char_len(&self) -> usize {
        self.text.chars().count()
    }
}

fn is_sentence_terminator(ch: char) -> bool {
    matches!(
        ch,
        '.' | '!' | '?' | '。' | '！' | '？' | '\n' | '…' | '។' | '៕'
    )
}

fn is_closing_char(ch: char) -> bool {
    matches!(
        ch,
        '"' | '\'' | ')' | ']' | '}' | '”' | '’' | '»' | '」' | '』'
    )
}

fn is_tag_char(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || ch == ' ' || ch == '_' || ch == '-'
}

fn tokenize(script: &str) -> Vec<Token> {
    let chars: Vec<char> = script.chars().collect();
    let mut tokens = Vec::new();
    let mut i = 0usize;
    while i < chars.len() {
        if chars[i] == '<' {
            if let Some(rel_end) = chars[i + 1..].iter().position(|c| *c == '>') {
                let end = i + 1 + rel_end;
                let inner: String = chars[i + 1..end].iter().collect();
                let inner_trimmed = inner.trim();
                let looks_like_tag = !inner_trimmed.is_empty()
                    && inner_trimmed.len() <= 32
                    && inner_trimmed.chars().all(is_tag_char);
                if looks_like_tag {
                    let text: String = chars[i..=end].iter().collect();
                    tokens.push(Token {
                        text,
                        is_tag: true,
                        is_ws: false,
                        is_terminator: false,
                    });
                    i = end + 1;
                    continue;
                }
            }
        }

        let ch = chars[i];
        tokens.push(Token {
            text: ch.to_string(),
            is_tag: false,
            is_ws: ch.is_whitespace(),
            is_terminator: is_sentence_terminator(ch),
        });
        i += 1;
    }
    tokens
}

fn tokens_text(tokens: &[Token]) -> String {
    let mut out = String::new();
    for token in tokens {
        out.push_str(&token.text);
    }
    out
}

fn tokens_char_len(tokens: &[Token]) -> usize {
    tokens.iter().map(Token::char_len).sum()
}

fn split_sentences(tokens: &[Token]) -> Vec<Vec<Token>> {
    let mut sentences: Vec<Vec<Token>> = Vec::new();
    let mut current: Vec<Token> = Vec::new();
    let mut i = 0usize;

    while i < tokens.len() {
        let token = &tokens[i];
        current.push(token.clone());
        i += 1;

        if !token.is_tag && token.is_terminator {
            while i < tokens.len() {
                let next = &tokens[i];
                let attach = next.is_tag
                    || next.is_ws
                    || (!next.is_tag && next.text.chars().count() == 1 && {
                        let ch = next.text.chars().next().unwrap_or(' ');
                        is_closing_char(ch)
                    });
                if !attach {
                    break;
                }
                current.push(next.clone());
                i += 1;
            }
            sentences.push(std::mem::take(&mut current));
        }
    }

    if !current.is_empty() {
        sentences.push(current);
    }
    sentences
}

fn split_oversized_sentence(sentence: &[Token], max_chars: usize) -> Vec<Vec<Token>> {
    let max_chars = max_chars.max(1);
    let mut pieces: Vec<Vec<Token>> = Vec::new();
    let mut current: Vec<Token> = Vec::new();
    let mut current_len = 0usize;

    for token in sentence {
        let token_len = token.char_len();
        while current_len + token_len > max_chars && !current.is_empty() {
            if let Some(ws_idx) = current.iter().rposition(|t| t.is_ws) {
                let tail = current.split_off(ws_idx + 1);
                if !current.is_empty() {
                    pieces.push(std::mem::take(&mut current));
                    current = tail;
                    current_len = tokens_char_len(&current);
                } else {
                    current = tail;
                    current_len = tokens_char_len(&current);
                    break;
                }
            } else {
                pieces.push(std::mem::take(&mut current));
                current_len = 0;
            }
        }

        current_len += token_len;
        current.push(token.clone());
    }

    if !current.is_empty() {
        pieces.push(current);
    }
    if pieces.is_empty() {
        pieces.push(Vec::new());
    }
    pieces
}

/// Split a script into chunks of at most `max_chars` characters, preserving every
/// character in order and keeping vocal tags atomic.
pub fn chunk_script_with_limit(script: &str, max_chars: usize) -> Vec<String> {
    if script.trim().is_empty() {
        return Vec::new();
    }
    let max_chars = max_chars.max(1);
    if script.chars().count() <= max_chars {
        return vec![script.to_string()];
    }

    let tokens = tokenize(script);
    let sentences = split_sentences(&tokens);

    let mut chunks: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut current_len = 0usize;

    for sentence in sentences {
        let pieces: Vec<Vec<Token>> = if tokens_char_len(&sentence) <= max_chars {
            vec![sentence]
        } else {
            split_oversized_sentence(&sentence, max_chars)
        };

        for piece in pieces {
            let piece_len = tokens_char_len(&piece);
            let piece_text = tokens_text(&piece);
            if piece_text.is_empty() {
                continue;
            }
            if current_len > 0 && current_len + piece_len > max_chars {
                chunks.push(std::mem::take(&mut current));
                current_len = 0;
            }
            current.push_str(&piece_text);
            current_len += piece_len;
        }
    }

    if !current.is_empty() {
        chunks.push(current);
    }

    if chunks.is_empty() {
        chunks.push(script.to_string());
    }
    chunks
}

/// Split a script into chunks of at most [`DEFAULT_MAX_CHUNK_CHARS`] chars.
pub fn chunk_script(script: &str) -> Vec<String> {
    chunk_script_with_limit(script, DEFAULT_MAX_CHUNK_CHARS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserves_short_script_and_splits_long_scripts_without_breaking_tags() {
        let short = "Hello <short pause> world.";
        assert_eq!(chunk_script(short), vec![short.to_string()]);

        let mut long = String::new();
        for i in 0..55 {
            long.push_str(&format!(
                "Line {i} with <short pause> and <laugh> plus Khmer ។ "
            ));
        }
        let chunks = chunk_script(&long);
        assert!(chunks.len() >= 2);
        assert_eq!(chunks.concat(), long);
        assert!(chunks
            .iter()
            .all(|c| c.chars().count() <= DEFAULT_MAX_CHUNK_CHARS));
    }
}
