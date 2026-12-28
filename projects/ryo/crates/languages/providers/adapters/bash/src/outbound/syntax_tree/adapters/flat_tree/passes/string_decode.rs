//! Shared Bash quote-removal and string-escape decoding (double quotes, words, heredocs, ANSI-C).

use super::super::types::FactMiss;
use core::iter::Peekable;
use core::str::Chars;

/// Parsed single ASCII digit value (octal or hexadecimal), avoiding bare `Option`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum DigitVal {
    /// Next character is not a valid digit in the requested radix.
    Absent,
    /// Digit value (`0..=7` or `0..=15`).
    Val(u8),
}

/// Push the decoded result of a backslash escape inside Bash double quotes into `out`.
///
/// Per GNU Bash Manual §3.1.2.3, inside double quotes `\` retains its special meaning ONLY when
/// followed by `$`, `` ` ``, `"`, `\`, or `<newline>`. All other `\X` sequences preserve the `\`.
fn push_double_quoted_escape(chars: &mut Chars<'_>, out: &mut String) {
    match chars.next() {
        Some('"') => out.push('"'),
        Some('\\') | None => out.push('\\'),
        Some('$') => out.push('$'),
        Some('`') => out.push('`'),
        Some('\n') => {}
        Some(other) => {
            out.push('\\');
            out.push(other);
        }
    }
}

/// Append unescaped Bash double-quoted text (`\"`, `\\`, `\$`, `` \` ``, `\<newline>`) into `out`.
pub(super) fn unescape_double_quoted_into(raw: &str, out: &mut String) {
    let mut chars = raw.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            push_double_quoted_escape(&mut chars, out);
        } else {
            out.push(ch);
        }
    }
}

/// Decode Bash double-quoted inner text (`\"`, `\\`, `\$`, `` \` ``, `\<newline>`).
pub(super) fn unescape_double_quoted(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    unescape_double_quoted_into(raw, &mut out);
    out
}

/// Unquote a raw here-document delimiter word into its expected closing-line spelling using
/// Bash's exact single-quote, double-quote, and unquoted backslash quote-removal rules.
pub(super) fn unquote_heredoc_delim(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars();
    while let Some(ch) = chars.next() {
        match ch {
            '\'' => {
                for inner in chars.by_ref() {
                    if inner == '\'' {
                        break;
                    }
                    out.push(inner);
                }
            }
            '"' => {
                while let Some(inner) = chars.next() {
                    if inner == '"' {
                        break;
                    }
                    if inner == '\\' {
                        push_double_quoted_escape(&mut chars, &mut out);
                    } else {
                        out.push(inner);
                    }
                }
            }
            '\\' => match chars.next() {
                Some('\n') => {}
                Some(esc) => out.push(esc),
                None => out.push('\\'),
            },
            other => out.push(other),
        }
    }
    out
}

/// Decode an unquoted Bash `word` by stripping backslash escapes.
pub(super) fn decode_word(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            match chars.next() {
                Some('\n') => {}
                Some(other) => out.push(other),
                None => out.push('\\'),
            }
        } else {
            out.push(ch);
        }
    }
    out
}

/// Parse one ASCII hexadecimal digit without integer `as` casts.
const fn parse_hex_digit(ch: char) -> DigitVal {
    match ch {
        '0' => DigitVal::Val(0_u8),
        '1' => DigitVal::Val(1_u8),
        '2' => DigitVal::Val(2_u8),
        '3' => DigitVal::Val(3_u8),
        '4' => DigitVal::Val(4_u8),
        '5' => DigitVal::Val(5_u8),
        '6' => DigitVal::Val(6_u8),
        '7' => DigitVal::Val(7_u8),
        '8' => DigitVal::Val(8_u8),
        '9' => DigitVal::Val(9_u8),
        'a' | 'A' => DigitVal::Val(10_u8),
        'b' | 'B' => DigitVal::Val(11_u8),
        'c' | 'C' => DigitVal::Val(12_u8),
        'd' | 'D' => DigitVal::Val(13_u8),
        'e' | 'E' => DigitVal::Val(14_u8),
        'f' | 'F' => DigitVal::Val(15_u8),
        _ => DigitVal::Absent,
    }
}

/// Parse one ASCII octal digit without integer `as` casts.
const fn parse_octal_digit(ch: char) -> DigitVal {
    match ch {
        '0' => DigitVal::Val(0_u8),
        '1' => DigitVal::Val(1_u8),
        '2' => DigitVal::Val(2_u8),
        '3' => DigitVal::Val(3_u8),
        '4' => DigitVal::Val(4_u8),
        '5' => DigitVal::Val(5_u8),
        '6' => DigitVal::Val(6_u8),
        '7' => DigitVal::Val(7_u8),
        _ => DigitVal::Absent,
    }
}

/// Append one UTF-8 encoded `char` onto `out`.
#[inline]
fn push_char_utf8(ch: char, out: &mut Vec<u8>) {
    let mut buf = [0_u8; 4_usize];
    out.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
}

/// Consume up to `max_digits` hexadecimal digits from `chars`, returning `(count, value)`.
fn take_hex_digits(chars: &mut Peekable<Chars<'_>>, max_digits: usize) -> (usize, u32) {
    let mut count = 0_usize;
    let mut value = 0_u32;
    while count < max_digits {
        let Some(&next) = chars.peek() else {
            break;
        };
        let DigitVal::Val(digit) = parse_hex_digit(next) else {
            break;
        };
        if chars.next().is_none() {
            break;
        }
        value = value.wrapping_shl(4_u32) | u32::from(digit);
        count = count.saturating_add(1_usize);
    }
    (count, value)
}

/// Decode one ANSI-C Unicode escape (`\uHHHH` or `\UHHHHHHHH`) into `out`.
fn decode_ansi_c_unicode(
    esc: char,
    max_digits: usize,
    chars: &mut Peekable<Chars<'_>>,
    out: &mut Vec<u8>,
) -> Result<(), FactMiss> {
    let (count, codepoint) = take_hex_digits(chars, max_digits);
    if count == 0_usize {
        out.push(b'\\');
        push_char_utf8(esc, out);
        return Ok(());
    }
    let Some(scalar) = char::from_u32(codepoint) else {
        return Err(FactMiss::Inapplicable);
    };
    push_char_utf8(scalar, out);
    Ok(())
}

/// Decode one ANSI-C control escape (`\cx`) into `out`.
fn decode_ansi_c_ctrl(chars: &mut Peekable<Chars<'_>>, out: &mut Vec<u8>) -> Result<(), FactMiss> {
    let Some(ctrl_ch) = chars.next() else {
        out.push(b'\\');
        out.push(b'c');
        return Ok(());
    };
    let effective = if ctrl_ch == '\\' && chars.peek() == Some(&'\\') {
        chars.next().unwrap_or('\\')
    } else {
        ctrl_ch
    };
    let Ok(ascii) = u8::try_from(u32::from(effective)) else {
        return Err(FactMiss::Inapplicable);
    };
    if ascii > 0x7F_u8 {
        return Err(FactMiss::Inapplicable);
    }
    out.push(ascii.to_ascii_uppercase() ^ 0x40_u8);
    Ok(())
}

/// Decode ANSI-C `$'...'` string escapes per GNU Bash Manual §3.1.2.4.
///
/// Supports named escapes (`\a`, `\b`, `\e`, `\E`, `\f`, `\n`, `\r`, `\t`, `\v`, `\\`, `\'`,
/// `\"`, `\?`), 1–3 digit octal escapes (`\nnn`), 1–2 digit hex byte escapes (`\xHH`), Unicode
/// scalar escapes (`\uHHHH`, `\UHHHHHHHH`), and control escapes (`\cx`).
///
/// Non-UTF-8 raw byte results (such as `$'\xff'` or `$'\377'`) and invalid Unicode scalar
/// escapes (such as surrogates `$'\ud800'`) have no valid UTF-8 `StringDecoded` text value and
/// return `Err(FactMiss::Inapplicable)` (mapped to `SyntaxValue::Absent`).
pub(super) fn decode_ansi_c(raw: &str) -> Result<String, FactMiss> {
    let inner = raw
        .strip_prefix("$'")
        .and_then(|rest| rest.strip_suffix('\''))
        .unwrap_or(raw);
    let mut out = Vec::with_capacity(inner.len());
    let mut chars = inner.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch != '\\' {
            push_char_utf8(ch, &mut out);
            continue;
        }
        match chars.next() {
            Some('a') => out.push(0x07_u8),
            Some('b') => out.push(0x08_u8),
            Some('e' | 'E') => out.push(0x1B_u8),
            Some('f') => out.push(0x0C_u8),
            Some('n') => out.push(b'\n'),
            Some('r') => out.push(b'\r'),
            Some('t') => out.push(b'\t'),
            Some('v') => out.push(0x0B_u8),
            Some('\\') | None => out.push(b'\\'),
            Some('\'') => out.push(b'\''),
            Some('"') => out.push(b'"'),
            Some('?') => out.push(b'?'),
            Some('x') => {
                let (count, value) = take_hex_digits(&mut chars, 2_usize);
                if count == 0_usize {
                    out.push(b'\\');
                    out.push(b'x');
                } else if let Ok(byte) = u8::try_from(value & 0xFF_u32) {
                    out.push(byte);
                } else {
                    return Err(FactMiss::Inapplicable);
                }
            }
            Some('u') => decode_ansi_c_unicode('u', 4_usize, &mut chars, &mut out)?,
            Some('U') => decode_ansi_c_unicode('U', 8_usize, &mut chars, &mut out)?,
            Some('c') => decode_ansi_c_ctrl(&mut chars, &mut out)?,
            Some(first @ '0'..='7') => {
                let DigitVal::Val(d0) = parse_octal_digit(first) else {
                    return Err(FactMiss::Inapplicable);
                };
                let mut val = u32::from(d0);
                for _ in 0_usize..2_usize {
                    let Some(&next) = chars.peek() else {
                        break;
                    };
                    let DigitVal::Val(digit) = parse_octal_digit(next) else {
                        break;
                    };
                    if chars.next().is_none() {
                        break;
                    }
                    val = val.wrapping_shl(3_u32) | u32::from(digit);
                }
                if let Ok(byte) = u8::try_from(val & 0xFF_u32) {
                    out.push(byte);
                } else {
                    return Err(FactMiss::Inapplicable);
                }
            }
            Some(other) => {
                out.push(b'\\');
                push_char_utf8(other, &mut out);
            }
        }
    }
    match String::from_utf8(out) {
        Ok(decoded) => Ok(decoded),
        Err(_) => Err(FactMiss::Inapplicable),
    }
}
