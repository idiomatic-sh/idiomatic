//! Shared Bash quote-removal and string-escape decoding (double quotes, words, heredocs, ANSI-C).

use super::super::constants::ANSI_C_PREFIX;
use super::super::types::{
    BashTextSlice, CodePoint, DigitByte, DigitCount, EscChar, FactMiss, OwnedText,
};
use core::iter::Peekable;
use core::str::Chars;
use ryo_language::Flag;

/// Parsed single ASCII digit value (octal or hexadecimal), avoiding bare `Option`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum DigitVal {
    /// Next character is not a valid digit in the requested radix.
    Absent,
    /// Digit value (`0..=7` or `0..=15`).
    Val(DigitByte),
}

/// Active quote state during flat single-loop here-document delimiter unquoting.
#[derive(Clone, Copy, PartialEq, Eq)]
enum DelimQuoteMode {
    /// Unquoted text.
    Unquoted,
    /// Inside single quotes `'...'`.
    Single,
    /// Inside double quotes `"..."`.
    Double,
}

/// Active escape-digit accumulation state for flat single-loop ANSI-C decoding.
#[derive(Clone, Copy, PartialEq, Eq)]
enum AnsiMode {
    /// Reading normal characters and `\` introducers.
    Normal,
    /// Accumulating up to `remaining` hex digits for `\xHH`, `\uHHHH`, or `\UHHHHHHHH`.
    Hex {
        /// Introducer character (`x`, `u`, or `U`).
        esc: EscChar,
        /// Remaining hex digits allowed.
        remaining: DigitCount,
        /// Digits consumed so far.
        count: DigitCount,
        /// Accumulated numeric value.
        value: CodePoint,
    },
    /// Accumulating up to `remaining` octal digits for `\nnn`.
    Octal {
        /// Remaining octal digits allowed (`0..=2`).
        remaining: DigitCount,
        /// Accumulated byte value.
        value: CodePoint,
    },
}

/// Stateful double-quoted escape decoder borrowing `out` alongside its character cursor.
struct DoubleQuoteDecoder<'src, 'out> {
    /// Character iterator over raw double-quoted text.
    chars: Chars<'src>,
    /// Destination text buffer.
    out: &'out mut OwnedText,
}

impl DoubleQuoteDecoder<'_, '_> {
    /// Push the decoded result of a backslash escape inside Bash double quotes into `self.out`.
    fn push_escape(&mut self) {
        match self.chars.next() {
            Some('"') => self.out.0.push('"'),
            Some('\\') | None => self.out.0.push('\\'),
            Some('$') => self.out.0.push('$'),
            Some('`') => self.out.0.push('`'),
            Some('\n') => {}
            Some(other) => {
                self.out.0.push('\\');
                self.out.0.push(other);
            }
        }
    }

    /// Decode every character from `self.chars` into `self.out`.
    fn decode_all(&mut self) {
        while let Some(ch) = self.chars.next() {
            if ch == '\\' {
                self.push_escape();
            } else {
                self.out.0.push(ch);
            }
        }
    }
}

/// Append unescaped Bash double-quoted text (`\"`, `\\`, `\$`, `` \` ``, `\<newline>`) into `out`.
pub(super) fn unescape_double_quoted_into(raw: BashTextSlice<'_>, out: &mut OwnedText) {
    DoubleQuoteDecoder {
        chars: raw.0.chars(),
        out,
    }
    .decode_all();
}

/// Decode Bash double-quoted inner text (`\"`, `\\`, `\$`, `` \` ``, `\<newline>`).
pub(super) fn unescape_double_quoted(raw: BashTextSlice<'_>) -> OwnedText {
    let mut out = OwnedText(String::with_capacity(raw.0.len()));
    unescape_double_quoted_into(raw, &mut out);
    out
}

/// Unquote a raw here-document delimiter word into its expected closing-line spelling using
/// Bash's exact single-quote, double-quote, and unquoted backslash quote-removal rules.
pub(super) fn unquote_heredoc_delim(raw: BashTextSlice<'_>) -> OwnedText {
    let mut out = OwnedText(String::with_capacity(raw.0.len()));
    let mut chars = raw.0.chars();
    let mut mode = DelimQuoteMode::Unquoted;
    while let Some(ch) = chars.next() {
        match (mode, ch) {
            (DelimQuoteMode::Unquoted, '\'') => mode = DelimQuoteMode::Single,
            (DelimQuoteMode::Single, '\'') => mode = DelimQuoteMode::Unquoted,
            (DelimQuoteMode::Single, other) => out.0.push(other),
            (DelimQuoteMode::Unquoted, '"') => mode = DelimQuoteMode::Double,
            (DelimQuoteMode::Double, '"') => mode = DelimQuoteMode::Unquoted,
            (DelimQuoteMode::Double, '\\') => match chars.next() {
                Some('"') => out.0.push('"'),
                Some('\\') | None => out.0.push('\\'),
                Some('$') => out.0.push('$'),
                Some('`') => out.0.push('`'),
                Some('\n') => {}
                Some(other) => {
                    out.0.push('\\');
                    out.0.push(other);
                }
            },
            (DelimQuoteMode::Double, other) => out.0.push(other),
            (DelimQuoteMode::Unquoted, '\\') => match chars.next() {
                Some('\n') => {}
                Some(esc) => out.0.push(esc),
                None => out.0.push('\\'),
            },
            (DelimQuoteMode::Unquoted, other) => out.0.push(other),
        }
    }
    out
}

/// Decode an unquoted Bash `word` by stripping backslash escapes.
pub(super) fn decode_word(raw: BashTextSlice<'_>) -> OwnedText {
    let mut out = OwnedText(String::with_capacity(raw.0.len()));
    let mut chars = raw.0.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            match chars.next() {
                Some('\n') => {}
                Some(other) => out.0.push(other),
                None => out.0.push('\\'),
            }
        } else {
            out.0.push(ch);
        }
    }
    out
}

/// Parse one ASCII hexadecimal digit without integer `as` casts.
const fn parse_hex_digit(ch: EscChar) -> DigitVal {
    match ch.0 {
        '0' => DigitVal::Val(DigitByte(0_u8)),
        '1' => DigitVal::Val(DigitByte(1_u8)),
        '2' => DigitVal::Val(DigitByte(2_u8)),
        '3' => DigitVal::Val(DigitByte(3_u8)),
        '4' => DigitVal::Val(DigitByte(4_u8)),
        '5' => DigitVal::Val(DigitByte(5_u8)),
        '6' => DigitVal::Val(DigitByte(6_u8)),
        '7' => DigitVal::Val(DigitByte(7_u8)),
        '8' => DigitVal::Val(DigitByte(8_u8)),
        '9' => DigitVal::Val(DigitByte(9_u8)),
        'a' | 'A' => DigitVal::Val(DigitByte(10_u8)),
        'b' | 'B' => DigitVal::Val(DigitByte(11_u8)),
        'c' | 'C' => DigitVal::Val(DigitByte(12_u8)),
        'd' | 'D' => DigitVal::Val(DigitByte(13_u8)),
        'e' | 'E' => DigitVal::Val(DigitByte(14_u8)),
        'f' | 'F' => DigitVal::Val(DigitByte(15_u8)),
        _ => DigitVal::Absent,
    }
}

/// Parse one ASCII octal digit without integer `as` casts.
const fn parse_octal_digit(ch: EscChar) -> DigitVal {
    match ch.0 {
        '0' => DigitVal::Val(DigitByte(0_u8)),
        '1' => DigitVal::Val(DigitByte(1_u8)),
        '2' => DigitVal::Val(DigitByte(2_u8)),
        '3' => DigitVal::Val(DigitByte(3_u8)),
        '4' => DigitVal::Val(DigitByte(4_u8)),
        '5' => DigitVal::Val(DigitByte(5_u8)),
        '6' => DigitVal::Val(DigitByte(6_u8)),
        '7' => DigitVal::Val(DigitByte(7_u8)),
        _ => DigitVal::Absent,
    }
}

/// Owned decoded byte buffer used during ANSI-C escape decoding.
#[repr(transparent)]
struct DecodedBytes(Vec<u8>);

/// Flat single-loop ANSI-C `$'...'` decoder holding its own output buffer and cursor.
struct AnsiCDecoder<'src> {
    /// Peekable character stream over the interior of `$'...'`.
    chars: Peekable<Chars<'src>>,
    /// Decoded raw bytes before final UTF-8 validation.
    out: DecodedBytes,
    /// Current multi-digit escape accumulation mode.
    mode: AnsiMode,
}

impl AnsiCDecoder<'_> {
    /// Append one UTF-8 encoded `char` onto `self.out`.
    #[inline]
    fn push_char(&mut self, ch: EscChar) {
        let mut buf = [0_u8; 4_usize];
        self.out
            .0
            .extend_from_slice(ch.0.encode_utf8(&mut buf).as_bytes());
    }

    /// Flush a completed `\x`, `\u`, or `\U` hex escape into `self.out`.
    fn flush_hex(
        &mut self,
        esc: EscChar,
        count: DigitCount,
        value: CodePoint,
    ) -> Result<(), FactMiss> {
        if count.0 == 0_usize {
            self.out.0.push(b'\\');
            self.push_char(esc);
            return Ok(());
        }
        if esc.0 == 'x' {
            if let Ok(byte) = u8::try_from(value.0 & 0xFF_u32) {
                self.out.0.push(byte);
                return Ok(());
            }
            return Err(FactMiss::Inapplicable);
        }
        let Some(scalar) = char::from_u32(value.0) else {
            return Err(FactMiss::Inapplicable);
        };
        self.push_char(EscChar(scalar));
        Ok(())
    }

    /// Decode one ANSI-C control escape (`\cx`) into `self.out`.
    fn decode_ctrl(&mut self) -> Result<(), FactMiss> {
        let Some(ctrl_ch) = self.chars.next() else {
            self.out.0.push(b'\\');
            self.out.0.push(b'c');
            return Ok(());
        };
        let effective = if ctrl_ch == '\\' && self.chars.peek() == Some(&'\\') {
            self.chars.next().unwrap_or('\\')
        } else {
            ctrl_ch
        };
        let Ok(ascii) = u8::try_from(u32::from(effective)) else {
            return Err(FactMiss::Inapplicable);
        };
        if ascii > 0x7F_u8 {
            return Err(FactMiss::Inapplicable);
        }
        let upper = if ascii.is_ascii_lowercase() {
            ascii.saturating_sub(32_u8)
        } else {
            ascii
        };
        self.out.0.push(upper ^ 0x40_u8);
        Ok(())
    }

    /// Consume one character in `AnsiMode::Normal`, returning `Flag::Raised` at EOF.
    fn step_normal(&mut self) -> Result<Flag, FactMiss> {
        let Some(ch) = self.chars.next() else {
            return Ok(Flag::Raised);
        };
        if ch != '\\' {
            self.push_char(EscChar(ch));
            return Ok(Flag::Lowered);
        }
        match self.chars.next() {
            Some('a') => self.out.0.push(0x07_u8),
            Some('b') => self.out.0.push(0x08_u8),
            Some('e' | 'E') => self.out.0.push(0x1B_u8),
            Some('f') => self.out.0.push(0x0C_u8),
            Some('n') => self.out.0.push(b'\n'),
            Some('r') => self.out.0.push(b'\r'),
            Some('t') => self.out.0.push(b'\t'),
            Some('v') => self.out.0.push(0x0B_u8),
            Some('\\') | None => self.out.0.push(b'\\'),
            Some('\'') => self.out.0.push(b'\''),
            Some('"') => self.out.0.push(b'"'),
            Some('?') => self.out.0.push(b'?'),
            Some('x') => {
                self.mode = AnsiMode::Hex {
                    esc: EscChar('x'),
                    remaining: DigitCount(2_usize),
                    count: DigitCount(0_usize),
                    value: CodePoint(0_u32),
                };
            }
            Some('u') => {
                self.mode = AnsiMode::Hex {
                    esc: EscChar('u'),
                    remaining: DigitCount(4_usize),
                    count: DigitCount(0_usize),
                    value: CodePoint(0_u32),
                };
            }
            Some('U') => {
                self.mode = AnsiMode::Hex {
                    esc: EscChar('U'),
                    remaining: DigitCount(8_usize),
                    count: DigitCount(0_usize),
                    value: CodePoint(0_u32),
                };
            }
            Some('c') => self.decode_ctrl()?,
            Some(first @ '0'..='7') => {
                let DigitVal::Val(d0) = parse_octal_digit(EscChar(first)) else {
                    return Err(FactMiss::Inapplicable);
                };
                self.mode = AnsiMode::Octal {
                    remaining: DigitCount(2_usize),
                    value: CodePoint(u32::from(d0.0)),
                };
            }
            Some(other) => {
                self.out.0.push(b'\\');
                self.push_char(EscChar(other));
            }
        }
        Ok(Flag::Lowered)
    }

    /// Run the flat single-loop ANSI-C decoder until EOF.
    fn decode_all(mut self) -> Result<OwnedText, FactMiss> {
        loop {
            match self.mode {
                AnsiMode::Hex {
                    esc,
                    remaining,
                    count,
                    value,
                } => {
                    if remaining.0 > 0_usize
                        && let Some(&next) = self.chars.peek()
                        && let DigitVal::Val(digit) = parse_hex_digit(EscChar(next))
                        && self.chars.next().is_some()
                    {
                        self.mode = AnsiMode::Hex {
                            esc,
                            remaining: DigitCount(remaining.0.saturating_sub(1_usize)),
                            count: DigitCount(count.0.saturating_add(1_usize)),
                            value: CodePoint(value.0.wrapping_shl(4_u32) | u32::from(digit.0)),
                        };
                        continue;
                    }
                    self.flush_hex(esc, count, value)?;
                    self.mode = AnsiMode::Normal;
                }
                AnsiMode::Octal { remaining, value } => {
                    if remaining.0 > 0_usize
                        && let Some(&next) = self.chars.peek()
                        && let DigitVal::Val(digit) = parse_octal_digit(EscChar(next))
                        && self.chars.next().is_some()
                    {
                        self.mode = AnsiMode::Octal {
                            remaining: DigitCount(remaining.0.saturating_sub(1_usize)),
                            value: CodePoint(value.0.wrapping_shl(3_u32) | u32::from(digit.0)),
                        };
                        continue;
                    }
                    let Ok(byte) = u8::try_from(value.0 & 0xFF_u32) else {
                        return Err(FactMiss::Inapplicable);
                    };
                    self.out.0.push(byte);
                    self.mode = AnsiMode::Normal;
                }
                AnsiMode::Normal => {
                    if self.step_normal()? == Flag::Raised {
                        break;
                    }
                }
            }
        }
        match String::from_utf8(self.out.0) {
            Ok(decoded) => Ok(OwnedText(decoded)),
            Err(_) => Err(FactMiss::Inapplicable),
        }
    }
}

/// Decode ANSI-C `$'...'` string escapes per GNU Bash Manual §3.1.2.4.
pub(super) fn decode_ansi_c(raw: BashTextSlice<'_>) -> Result<OwnedText, FactMiss> {
    let inner = raw
        .0
        .strip_prefix(ANSI_C_PREFIX)
        .and_then(|rest| rest.strip_suffix('\''))
        .unwrap_or(raw.0);
    AnsiCDecoder {
        chars: inner.chars().peekable(),
        out: DecodedBytes(Vec::with_capacity(inner.len())),
        mode: AnsiMode::Normal,
    }
    .decode_all()
}
