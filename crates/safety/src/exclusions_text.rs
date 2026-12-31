//! Text helpers for the exclusion file: decoding a hand-edited
//! user text file and PowerShell `-like` wildcard matching.
//! Both are pure string work with no filesystem access. The
//! licence and reference notes live in the module doc of
//! `[crate::exclusions]`.

use crate::lexical::fold_case;

/// Decode a hand-edited user text file: a UTF-16 BOM (either
/// endianness) or strict UTF-8, with the BOM stripped. Returns
/// `None` for anything else, including a NUL byte in a
/// BOM-less file, so the caller retains everything rather
/// than judging a garbled reading.
pub(crate) fn decode_user_text(bytes: &[u8]) -> Option<String> {
    if bytes.len() >= 2 && bytes[0] == 0xFF && bytes[1] == 0xFE {
        return decode_utf16(&bytes[2..], true);
    }
    if bytes.len() >= 2 && bytes[0] == 0xFE && bytes[1] == 0xFF {
        return decode_utf16(&bytes[2..], false);
    }
    if bytes.contains(&0) {
        return None;
    }
    let text = std::str::from_utf8(bytes).ok()?;
    Some(text.strip_prefix('\u{FEFF}').unwrap_or(text).to_owned())
}

fn decode_utf16(bytes: &[u8], little_endian: bool) -> Option<String> {
    if !bytes.len().is_multiple_of(2) {
        return None;
    }
    let mut units = Vec::with_capacity(bytes.len() / 2);
    for pair in bytes.as_chunks::<2>().0 {
        units.push(if little_endian {
            u16::from_le_bytes([pair[0], pair[1]])
        } else {
            u16::from_be_bytes([pair[0], pair[1]])
        });
    }
    String::from_utf16(&units).ok()
}

/// Split on CRLF, LF and lone CR, as Mole's line reader does.
pub(crate) fn split_lines(text: &str) -> Vec<&str> {
    text.split(['\r', '\n']).collect()
}

/// PowerShell `-like` matching, case-folded: `*` any sequence
/// (including backslashes), `?` any single character, `[...]` a
/// class with `a-z` ranges and a leading `!` negating it, and a
/// backtick escaping the next character. An unclosed `[` is a
/// literal `[`, so a malformed pattern still matches deterministically.
pub fn wildcard_match(pattern: &str, text: &str) -> bool {
    let tokens = tokenize(pattern);
    let chars: Vec<char> = fold_case(text).chars().collect();
    // Dynamic programming over tokens x characters: dp[i][j]
    // means tokens[..i] match chars[..j].
    let mut dp = vec![vec![false; chars.len() + 1]; tokens.len() + 1];
    dp[0][0] = true;
    for i in 1..=tokens.len() {
        dp[i][0] = dp[i - 1][0] && matches!(tokens[i - 1], Token::AnySequence);
    }
    for i in 1..=tokens.len() {
        for j in 1..=chars.len() {
            dp[i][j] = match &tokens[i - 1] {
                Token::AnySequence => dp[i - 1][j] || dp[i][j - 1],
                Token::AnyChar => dp[i - 1][j - 1],
                Token::Literal(c) => dp[i - 1][j - 1] && *c == chars[j - 1],
                Token::Class { negated, ranges } => {
                    dp[i - 1][j - 1]
                        && ((*negated)
                            != ranges
                                .iter()
                                .any(|(lo, hi)| *lo <= chars[j - 1] && chars[j - 1] <= *hi))
                }
            };
        }
    }
    dp[tokens.len()][chars.len()]
}

enum Token {
    AnySequence,
    AnyChar,
    Literal(char),
    Class {
        negated: bool,
        ranges: Vec<(char, char)>,
    },
}

fn tokenize(pattern: &str) -> Vec<Token> {
    let chars: Vec<char> = fold_case(pattern).chars().collect();
    let mut tokens = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        match chars[i] {
            '*' => {
                tokens.push(Token::AnySequence);
                i += 1;
            }
            '?' => {
                tokens.push(Token::AnyChar);
                i += 1;
            }
            '`' if i + 1 < chars.len() => {
                tokens.push(Token::Literal(chars[i + 1]));
                i += 2;
            }
            '`' => {
                tokens.push(Token::Literal('`'));
                i += 1;
            }
            '[' => match parse_class(&chars, i) {
                Some((token, next)) => {
                    tokens.push(token);
                    i = next;
                }
                None => {
                    tokens.push(Token::Literal('['));
                    i += 1;
                }
            },
            c => {
                tokens.push(Token::Literal(c));
                i += 1;
            }
        }
    }
    tokens
}

/// Parse a `[...]` class starting at `start`. Returns the token
/// and the index just past the closing `]`, or `None` when the
/// class is never closed.
fn parse_class(chars: &[char], start: usize) -> Option<(Token, usize)> {
    let mut i = start + 1;
    let mut negated = false;
    if i < chars.len() && chars[i] == '!' {
        negated = true;
        i += 1;
    }
    let mut ranges: Vec<(char, char)> = Vec::new();
    let mut first = true;
    while i < chars.len() {
        if chars[i] == ']' && !first {
            return Some((Token::Class { negated, ranges }, i + 1));
        }
        first = false;
        let lo = chars[i];
        if i + 2 < chars.len() && chars[i + 1] == '-' && chars[i + 2] != ']' {
            ranges.push((lo, chars[i + 2]));
            i += 3;
        } else {
            ranges.push((lo, lo));
            i += 1;
        }
    }
    None
}
