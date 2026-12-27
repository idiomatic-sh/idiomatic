//! Single-pass pure-Rust Go 1.24 lexer with exact ASI and 128-bit `GoTokenMask` accumulation.

use crate::constants::{BYTES_PER_TOKEN_ESTIMATE, GO_BOM, MIN_TOKEN_CAP};
use crate::lexer_lit::{self, GoLitScan as _};
use crate::syntax::{GoFlag, GoParseSummary, GoWhitespacePresence};
use crate::tokens::{GoLexKind, GoLexToken, GoTokenKind, GoTokenMask};
use crate::unicode_tables;
use ryo_parser::{ParseError, ParserSource, checked_offset};

/// Bitmask with `0x01` in every lane of a 64-bit SWAR word.
const SWAR_LO: u64 = 0x0101_0101_0101_0101_u64;
/// Bitmask with `0x80` in every lane of a 64-bit SWAR word.
const SWAR_HI: u64 = 0x8080_8080_8080_8080_u64;
/// Replicated `\n` byte across 8 lanes.
const WORD_NEWLINE: u64 = 0x0a0a_0a0a_0a0a_0a0a_u64;

/// Lookahead byte without bare `Option`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum GoPeekByte {
    /// End of input buffer.
    Eof,
    /// Present byte at lookahead offset.
    Byte(u8),
}

/// Whether the previous significant token triggers Go automatic semicolon insertion at `\n`/EOF.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum GoAsiTrigger {
    /// Next newline or EOF inserts a synthetic `GoLexKind::AsiSemi`.
    Triggers,
    /// Next newline or EOF does not insert a semicolon.
    Silent,
}

/// Outcome of scanning a Go keyword or identifier.
#[derive(Clone, Copy, PartialEq, Eq)]
enum GoKeywordMatch {
    /// Reserved Go keyword alongside its vocabulary [`GoTokenKind`] and [`GoLexKind`].
    Keyword(GoLexKind, GoTokenKind),
    /// Ordinary identifier.
    Ident,
}

/// Outcome of classifying a Go operator byte sequence.
enum GoOpMatch {
    /// Matched operator kind, vocabulary token, and byte width.
    Found(GoLexKind, GoTokenKind, usize),
    /// Unrecognized operator byte.
    Invalid,
}

/// Flat trivia-skipper state avoiding nested loops inside `skip_trivia`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum GoTriviaState {
    /// Scanning ordinary ASCII whitespace or comment openers.
    Plain,
    /// Scanning `//...` until `\n` or EOF.
    LineComment,
    /// Scanning `/*...*/` started at byte offset `start`.
    BlockComment(usize),
}

/// Read the byte at `pos` as [`GoPeekByte`].
#[inline]
fn peek_byte(bytes: &[u8], pos: usize) -> GoPeekByte {
    match bytes.get(pos) {
        Some(&byte) => GoPeekByte::Byte(byte),
        None => GoPeekByte::Eof,
    }
}

/// Classify arithmetic and bitwise Go operators (`+`, `-`, `*`, `/`, `%`, `&`, `|`, `^`).
#[inline]
const fn classify_arith_op(byte: u8, next: GoPeekByte, third: GoPeekByte) -> GoOpMatch {
    match (byte, next, third) {
        (b'+', GoPeekByte::Byte(b'='), _) => {
            GoOpMatch::Found(GoLexKind::AddAssign, GoTokenKind::AddAssign, 2_usize)
        }
        (b'+', GoPeekByte::Byte(b'+'), _) => {
            GoOpMatch::Found(GoLexKind::Inc, GoTokenKind::Inc, 2_usize)
        }
        (b'+', _, _) => GoOpMatch::Found(GoLexKind::Add, GoTokenKind::Add, 1_usize),
        (b'-', GoPeekByte::Byte(b'='), _) => {
            GoOpMatch::Found(GoLexKind::SubAssign, GoTokenKind::SubAssign, 2_usize)
        }
        (b'-', GoPeekByte::Byte(b'-'), _) => {
            GoOpMatch::Found(GoLexKind::Dec, GoTokenKind::Dec, 2_usize)
        }
        (b'-', _, _) => GoOpMatch::Found(GoLexKind::Sub, GoTokenKind::Sub, 1_usize),
        (b'*', GoPeekByte::Byte(b'='), _) => {
            GoOpMatch::Found(GoLexKind::MulAssign, GoTokenKind::MulAssign, 2_usize)
        }
        (b'*', _, _) => GoOpMatch::Found(GoLexKind::Mul, GoTokenKind::Mul, 1_usize),
        (b'/', GoPeekByte::Byte(b'='), _) => {
            GoOpMatch::Found(GoLexKind::QuoAssign, GoTokenKind::QuoAssign, 2_usize)
        }
        (b'/', _, _) => GoOpMatch::Found(GoLexKind::Quo, GoTokenKind::Quo, 1_usize),
        (b'%', GoPeekByte::Byte(b'='), _) => {
            GoOpMatch::Found(GoLexKind::RemAssign, GoTokenKind::RemAssign, 2_usize)
        }
        (b'%', _, _) => GoOpMatch::Found(GoLexKind::Rem, GoTokenKind::Rem, 1_usize),
        (b'&', GoPeekByte::Byte(b'^'), GoPeekByte::Byte(b'=')) => {
            GoOpMatch::Found(GoLexKind::AndNotAssign, GoTokenKind::AndNotAssign, 3_usize)
        }
        (b'&', GoPeekByte::Byte(b'^'), _) => {
            GoOpMatch::Found(GoLexKind::AndNot, GoTokenKind::AndNot, 2_usize)
        }
        (b'&', GoPeekByte::Byte(b'&'), _) => {
            GoOpMatch::Found(GoLexKind::Land, GoTokenKind::Land, 2_usize)
        }
        (b'&', GoPeekByte::Byte(b'='), _) => {
            GoOpMatch::Found(GoLexKind::AndAssign, GoTokenKind::AndAssign, 2_usize)
        }
        (b'&', _, _) => GoOpMatch::Found(GoLexKind::And, GoTokenKind::And, 1_usize),
        (b'|', GoPeekByte::Byte(b'|'), _) => {
            GoOpMatch::Found(GoLexKind::Lor, GoTokenKind::Lor, 2_usize)
        }
        (b'|', GoPeekByte::Byte(b'='), _) => {
            GoOpMatch::Found(GoLexKind::OrAssign, GoTokenKind::OrAssign, 2_usize)
        }
        (b'|', _, _) => GoOpMatch::Found(GoLexKind::Or, GoTokenKind::Or, 1_usize),
        (b'^', GoPeekByte::Byte(b'='), _) => {
            GoOpMatch::Found(GoLexKind::XorAssign, GoTokenKind::XorAssign, 2_usize)
        }
        (b'^', _, _) => GoOpMatch::Found(GoLexKind::Xor, GoTokenKind::Xor, 1_usize),
        _ => GoOpMatch::Invalid,
    }
}

/// Classify relational, channel, assignment, and punctuation operators.
#[inline]
const fn classify_operator(byte: u8, next: GoPeekByte, third: GoPeekByte) -> GoOpMatch {
    match (byte, next, third) {
        (b'<', GoPeekByte::Byte(b'<'), GoPeekByte::Byte(b'=')) => {
            GoOpMatch::Found(GoLexKind::ShlAssign, GoTokenKind::ShlAssign, 3_usize)
        }
        (b'<', GoPeekByte::Byte(b'<'), _) => {
            GoOpMatch::Found(GoLexKind::Shl, GoTokenKind::Shl, 2_usize)
        }
        (b'<', GoPeekByte::Byte(b'-'), _) => {
            GoOpMatch::Found(GoLexKind::Arrow, GoTokenKind::Arrow, 2_usize)
        }
        (b'<', GoPeekByte::Byte(b'='), _) => {
            GoOpMatch::Found(GoLexKind::Leq, GoTokenKind::Leq, 2_usize)
        }
        (b'<', _, _) => GoOpMatch::Found(GoLexKind::Lss, GoTokenKind::Lss, 1_usize),
        (b'>', GoPeekByte::Byte(b'>'), GoPeekByte::Byte(b'=')) => {
            GoOpMatch::Found(GoLexKind::ShrAssign, GoTokenKind::ShrAssign, 3_usize)
        }
        (b'>', GoPeekByte::Byte(b'>'), _) => {
            GoOpMatch::Found(GoLexKind::Shr, GoTokenKind::Shr, 2_usize)
        }
        (b'>', GoPeekByte::Byte(b'='), _) => {
            GoOpMatch::Found(GoLexKind::Geq, GoTokenKind::Geq, 2_usize)
        }
        (b'>', _, _) => GoOpMatch::Found(GoLexKind::Gtr, GoTokenKind::Gtr, 1_usize),
        (b'=', GoPeekByte::Byte(b'='), _) => {
            GoOpMatch::Found(GoLexKind::Eql, GoTokenKind::Eql, 2_usize)
        }
        (b'=', _, _) => GoOpMatch::Found(GoLexKind::Assign, GoTokenKind::Assign, 1_usize),
        (b'!', GoPeekByte::Byte(b'='), _) => {
            GoOpMatch::Found(GoLexKind::Neq, GoTokenKind::Neq, 2_usize)
        }
        (b'!', _, _) => GoOpMatch::Found(GoLexKind::Not, GoTokenKind::Not, 1_usize),
        (b':', GoPeekByte::Byte(b'='), _) => {
            GoOpMatch::Found(GoLexKind::Define, GoTokenKind::Define, 2_usize)
        }
        (b':', _, _) => GoOpMatch::Found(GoLexKind::Colon, GoTokenKind::Colon, 1_usize),
        (b'.', GoPeekByte::Byte(b'.'), GoPeekByte::Byte(b'.')) => {
            GoOpMatch::Found(GoLexKind::Ellipsis, GoTokenKind::Ellipsis, 3_usize)
        }
        (b'.', _, _) => GoOpMatch::Found(GoLexKind::Period, GoTokenKind::Period, 1_usize),
        _ => classify_arith_op(byte, next, third),
    }
}

/// Mutable lexer state for one Go source file (offsets are directly in full source coordinates).
pub(crate) struct GoLexer<'src, 'buf> {
    /// Complete UTF-8 source text (including any leading UTF-8 BOM).
    pub(crate) text: &'src str,
    /// Raw byte view of `text`.
    pub(crate) bytes: &'src [u8],
    /// Current byte cursor position inside `text`.
    pub(crate) pos: usize,
    /// Compact 128-bit accumulator of present Go lexical [`GoTokenKind`] values.
    token_mask: GoTokenMask,
    /// Whether any ASCII whitespace byte was observed.
    has_ws: GoWhitespacePresence,
    /// Whether the most recently emitted non-comment token triggers ASI.
    pub(crate) asi: GoAsiTrigger,
    /// Reusable output buffer receiving pre-lexed Go tokens.
    pub(crate) out: &'buf mut Vec<GoLexToken>,
}

/// Non-zero when any byte lane in `word` is `0x00`.
#[inline]
const fn has_zero_byte(word: u64) -> u64 {
    word.wrapping_sub(SWAR_LO) & !word & SWAR_HI
}

/// Advance `pos` past contiguous bytes not equal to `target_word` using 8-byte SWAR chunks.
#[inline]
pub(crate) fn skip_until_byte_swar(bytes: &[u8], mut pos: usize, target_word: u64) -> usize {
    while let Some(chunk) = bytes.get(pos..pos.saturating_add(8_usize)) {
        let Ok(arr) = <[u8; 8]>::try_from(chunk) else {
            break;
        };
        let hit = has_zero_byte(u64::from_le_bytes(arr) ^ target_word);
        if hit != 0_u64 {
            let offset = match hit.trailing_zeros() / 8_u32 {
                0_u32 => 0_usize,
                1_u32 => 1_usize,
                2_u32 => 2_usize,
                3_u32 => 3_usize,
                4_u32 => 4_usize,
                5_u32 => 5_usize,
                6_u32 => 6_usize,
                7_u32 => 7_usize,
                _ => 8_usize,
            };
            return pos.saturating_add(offset);
        }
        pos = pos.saturating_add(8_usize);
    }
    pos
}

/// Whether `kind` triggers Go automatic semicolon insertion when followed by a newline or EOF.
#[inline]
const fn triggers_asi(kind: GoLexKind) -> GoAsiTrigger {
    if matches!(
        kind,
        GoLexKind::Ident
            | GoLexKind::IntLit
            | GoLexKind::FloatLit
            | GoLexKind::ImagLit
            | GoLexKind::RuneLit
            | GoLexKind::StringLit
            | GoLexKind::RawStringLit
            | GoLexKind::KwBreak
            | GoLexKind::KwContinue
            | GoLexKind::KwFallthrough
            | GoLexKind::KwReturn
            | GoLexKind::Inc
            | GoLexKind::Dec
            | GoLexKind::Rparen
            | GoLexKind::Rbrack
            | GoLexKind::Rbrace
    ) {
        GoAsiTrigger::Triggers
    } else {
        GoAsiTrigger::Silent
    }
}

/// Classify a 2..=11 byte identifier slice against the 25 Go keywords.
#[inline]
fn classify_keyword(word: &[u8]) -> GoKeywordMatch {
    match word {
        b"go" => GoKeywordMatch::Keyword(GoLexKind::KwGo, GoTokenKind::Go),
        b"if" => GoKeywordMatch::Keyword(GoLexKind::KwIf, GoTokenKind::If),
        b"for" => GoKeywordMatch::Keyword(GoLexKind::KwFor, GoTokenKind::For),
        b"map" => GoKeywordMatch::Keyword(GoLexKind::KwMap, GoTokenKind::Map),
        b"var" => GoKeywordMatch::Keyword(GoLexKind::KwVar, GoTokenKind::Var),
        b"case" => GoKeywordMatch::Keyword(GoLexKind::KwCase, GoTokenKind::Case),
        b"chan" => GoKeywordMatch::Keyword(GoLexKind::KwChan, GoTokenKind::Chan),
        b"else" => GoKeywordMatch::Keyword(GoLexKind::KwElse, GoTokenKind::Else),
        b"func" => GoKeywordMatch::Keyword(GoLexKind::KwFunc, GoTokenKind::Func),
        b"goto" => GoKeywordMatch::Keyword(GoLexKind::KwGoto, GoTokenKind::Goto),
        b"type" => GoKeywordMatch::Keyword(GoLexKind::KwType, GoTokenKind::Type),
        b"break" => GoKeywordMatch::Keyword(GoLexKind::KwBreak, GoTokenKind::Break),
        b"const" => GoKeywordMatch::Keyword(GoLexKind::KwConst, GoTokenKind::Const),
        b"defer" => GoKeywordMatch::Keyword(GoLexKind::KwDefer, GoTokenKind::Defer),
        b"range" => GoKeywordMatch::Keyword(GoLexKind::KwRange, GoTokenKind::Range),
        b"import" => GoKeywordMatch::Keyword(GoLexKind::KwImport, GoTokenKind::Import),
        b"return" => GoKeywordMatch::Keyword(GoLexKind::KwReturn, GoTokenKind::Return),
        b"select" => GoKeywordMatch::Keyword(GoLexKind::KwSelect, GoTokenKind::Select),
        b"struct" => GoKeywordMatch::Keyword(GoLexKind::KwStruct, GoTokenKind::Struct),
        b"switch" => GoKeywordMatch::Keyword(GoLexKind::KwSwitch, GoTokenKind::Switch),
        b"default" => GoKeywordMatch::Keyword(GoLexKind::KwDefault, GoTokenKind::Default),
        b"package" => GoKeywordMatch::Keyword(GoLexKind::KwPackage, GoTokenKind::Package),
        b"continue" => GoKeywordMatch::Keyword(GoLexKind::KwContinue, GoTokenKind::Continue),
        b"interface" => GoKeywordMatch::Keyword(GoLexKind::KwInterface, GoTokenKind::Interface),
        b"fallthrough" => {
            GoKeywordMatch::Keyword(GoLexKind::KwFallthrough, GoTokenKind::Fallthrough)
        }
        _ => GoKeywordMatch::Ident,
    }
}

impl GoLexer<'_, '_> {
    /// Record one [`GoTokenKind`] bit in the compact 128-bit accumulator.
    #[inline]
    pub(crate) fn mark_token(&mut self, tok: GoTokenKind) {
        self.token_mask.insert(tok);
    }

    /// Push a token with `flags` and update Go's ASI trigger state.
    #[inline]
    pub(crate) fn push_tok_with_flags(
        &mut self,
        start: usize,
        end: usize,
        kind: GoLexKind,
        flags: u8,
    ) -> Result<(), ParseError> {
        self.asi = triggers_asi(kind);
        let start_off = checked_offset(start)?;
        let end_off = checked_offset(end)?;
        self.out.push(GoLexToken {
            start: start_off,
            end: end_off,
            kind,
            flags,
        });
        Ok(())
    }

    /// Push a token with zero flags and update Go's ASI trigger state.
    #[inline]
    pub(crate) fn push_tok(
        &mut self,
        start: usize,
        end: usize,
        kind: GoLexKind,
    ) -> Result<(), ParseError> {
        self.push_tok_with_flags(start, end, kind, 0_u8)
    }

    /// Skip whitespace and comments in a single flat pass, inserting at most one `AsiSemi`.
    fn skip_trivia(&mut self) -> Result<(), ParseError> {
        let mut newline_at = usize::MAX;
        let mut state = GoTriviaState::Plain;
        while let Some(&byte) = self.bytes.get(self.pos) {
            match state {
                GoTriviaState::Plain => match byte {
                    b' ' | b'\t' | b'\r' => {
                        self.has_ws = GoWhitespacePresence::Present;
                        self.pos = self.pos.saturating_add(1_usize);
                    }
                    b'\n' => {
                        self.has_ws = GoWhitespacePresence::Present;
                        if newline_at == usize::MAX {
                            newline_at = self.pos;
                        }
                        self.pos = self.pos.saturating_add(1_usize);
                    }
                    b'/' => {
                        let next = peek_byte(self.bytes, self.pos.saturating_add(1_usize));
                        if next == GoPeekByte::Byte(b'/') {
                            self.mark_token(GoTokenKind::Comment);
                            self.pos = self.pos.saturating_add(2_usize);
                            state = GoTriviaState::LineComment;
                        } else if next == GoPeekByte::Byte(b'*') {
                            self.mark_token(GoTokenKind::Comment);
                            let start = self.pos;
                            self.pos = start.saturating_add(2_usize);
                            state = GoTriviaState::BlockComment(start);
                        } else {
                            break;
                        }
                    }
                    _ => break,
                },
                GoTriviaState::LineComment => {
                    if byte == b'\n' {
                        state = GoTriviaState::Plain;
                        continue;
                    }
                    if let Some(chunk) = self.bytes.get(self.pos..self.pos.saturating_add(8_usize))
                        && let Ok(arr) = <[u8; 8]>::try_from(chunk)
                    {
                        let hit = has_zero_byte(u64::from_le_bytes(arr) ^ WORD_NEWLINE);
                        if hit == 0_u64 {
                            self.pos = self.pos.saturating_add(8_usize);
                            continue;
                        }
                    }
                    self.pos = self.pos.saturating_add(1_usize);
                }
                GoTriviaState::BlockComment(_) => {
                    if byte == b'\n' && newline_at == usize::MAX {
                        newline_at = self.pos;
                    }
                    if byte == b'*'
                        && self.bytes.get(self.pos.saturating_add(1_usize)) == Some(&b'/')
                    {
                        self.pos = self.pos.saturating_add(2_usize);
                        state = GoTriviaState::Plain;
                    } else {
                        self.pos = self.pos.saturating_add(1_usize);
                    }
                }
            }
        }
        if let GoTriviaState::BlockComment(start) = state {
            return Err(lexer_lit::syntax_err(
                start,
                self.bytes.len(),
                "unterminated block comment",
            )?);
        }
        if newline_at != usize::MAX && self.asi == GoAsiTrigger::Triggers {
            self.asi = GoAsiTrigger::Silent;
            let nl = checked_offset(newline_at)?;
            self.out.push(GoLexToken {
                start: nl,
                end: nl,
                kind: GoLexKind::AsiSemi,
                flags: 0_u8,
            });
        }
        Ok(())
    }

    /// Scan a Go identifier or keyword (ASCII fast path + exact Go Unicode `L`/`Nd` categories).
    fn scan_ident(&mut self) -> Result<(), ParseError> {
        let start = self.pos;
        let Some(&first) = self.bytes.get(start) else {
            return Err(lexer_lit::syntax_char_err(
                self.text,
                start,
                "invalid identifier start",
            )?);
        };
        let mut pos = if first < 0x80_u8 {
            start.saturating_add(1_usize)
        } else {
            let Some(ch) = self.text.get(start..).and_then(|rest| rest.chars().next()) else {
                return Err(lexer_lit::syntax_char_err(
                    self.text,
                    start,
                    "invalid UTF-8 identifier start",
                )?);
            };
            if unicode_tables::is_go_unicode_letter(ch) == GoFlag::No {
                return Err(lexer_lit::syntax_char_err(
                    self.text,
                    start,
                    "invalid non-letter Unicode identifier start",
                )?);
            }
            start.saturating_add(ch.len_utf8())
        };
        while let Some(&byte) = self.bytes.get(pos) {
            if byte.is_ascii_alphanumeric() || byte == b'_' {
                pos = pos.saturating_add(1_usize);
            } else if byte >= 0x80_u8 {
                let Some(ch) = self.text.get(pos..).and_then(|rest| rest.chars().next()) else {
                    break;
                };
                if unicode_tables::is_go_unicode_letter(ch) == GoFlag::Yes
                    || unicode_tables::is_go_unicode_digit(ch) == GoFlag::Yes
                {
                    pos = pos.saturating_add(ch.len_utf8());
                } else {
                    break;
                }
            } else {
                break;
            }
        }
        self.pos = pos;
        let len = pos.saturating_sub(start);
        if (2_usize..=11_usize).contains(&len)
            && let Some(word) = self.bytes.get(start..pos)
            && let GoKeywordMatch::Keyword(kind, tok) = classify_keyword(word)
        {
            self.mark_token(tok);
            self.push_tok(start, pos, kind)?;
            return Ok(());
        }
        self.push_tok(start, pos, GoLexKind::Ident)
    }

    /// Scan a Go multi-character or single-character operator.
    #[inline]
    fn scan_operator(&mut self, byte: u8) -> Result<(), ParseError> {
        let start = self.pos;
        let next = peek_byte(self.bytes, start.saturating_add(1_usize));
        let third = peek_byte(self.bytes, start.saturating_add(2_usize));
        if byte == b'.' && matches!(next, GoPeekByte::Byte(b'0'..=b'9')) {
            return self.scan_dot_float();
        }
        let GoOpMatch::Found(kind, tok, width) = classify_operator(byte, next, third) else {
            return Err(lexer_lit::syntax_char_err(
                self.text,
                start,
                "invalid operator token",
            )?);
        };
        let end = start.saturating_add(width);
        self.pos = end;
        self.mark_token(tok);
        self.push_tok(start, end, kind)
    }

    /// Emit a single-byte delimiter token.
    #[inline]
    fn push_delim(&mut self, kind: GoLexKind, tok: GoTokenKind) -> Result<(), ParseError> {
        let start = self.pos;
        let end = start.saturating_add(1_usize);
        self.pos = end;
        self.mark_token(tok);
        self.push_tok(start, end, kind)
    }
}

/// Lex `source` into `out` with Go's exact ASI rules and return its lexical [`GoParseSummary`].
///
/// Leading UTF-8 BOM bytes are skipped while preserving exact byte offsets relative to `source`.
///
/// # Errors
/// Returns [`ParseError::SourceTooLarge`] if `source` exceeds `u32::MAX` bytes, or
/// [`ParseError::Syntax`] with a UTF-8 char-boundary span on any lexical violation.
pub fn lex_go(
    source: ParserSource<'_>,
    out: &mut Vec<GoLexToken>,
) -> Result<GoParseSummary, ParseError> {
    let text = source.as_ref();
    let eof_pos = checked_offset(text.len())?;
    let bom_width = if text.starts_with(GO_BOM) {
        GO_BOM.len_utf8()
    } else {
        0_usize
    };
    let bom_len = checked_offset(bom_width)?;
    out.clear();
    let estimated = (text.len() / BYTES_PER_TOKEN_ESTIMATE).max(MIN_TOKEN_CAP);
    if out.capacity() < estimated {
        out.reserve(estimated.saturating_sub(out.len()));
    }
    let mut lexer = GoLexer {
        text,
        bytes: text.as_bytes(),
        pos: bom_width,
        token_mask: GoTokenMask::EMPTY,
        has_ws: GoWhitespacePresence::Absent,
        asi: GoAsiTrigger::Silent,
        out,
    };

    loop {
        lexer.skip_trivia()?;
        let Some(&byte) = lexer.bytes.get(lexer.pos) else {
            break;
        };
        match byte {
            b'"' => lexer.scan_interpreted_string()?,
            b'`' => lexer.scan_raw_string()?,
            b'\'' => lexer.scan_rune()?,
            b'0'..=b'9' => lexer.scan_number()?,
            b'a'..=b'z' | b'A'..=b'Z' | b'_' | 0x80_u8..=0xff_u8 => lexer.scan_ident()?,
            b'(' => lexer.push_delim(GoLexKind::Lparen, GoTokenKind::Lparen)?,
            b')' => lexer.push_delim(GoLexKind::Rparen, GoTokenKind::Rparen)?,
            b'[' => lexer.push_delim(GoLexKind::Lbrack, GoTokenKind::Lbrack)?,
            b']' => lexer.push_delim(GoLexKind::Rbrack, GoTokenKind::Rbrack)?,
            b'{' => lexer.push_delim(GoLexKind::Lbrace, GoTokenKind::Lbrace)?,
            b'}' => lexer.push_delim(GoLexKind::Rbrace, GoTokenKind::Rbrace)?,
            b',' => lexer.push_delim(GoLexKind::Comma, GoTokenKind::Comma)?,
            b';' => lexer.push_delim(GoLexKind::Semi, GoTokenKind::Semicolon)?,
            b'~' => lexer.push_delim(GoLexKind::Tilde, GoTokenKind::Tilde)?,
            b'+' | b'-' | b'*' | b'/' | b'%' | b'&' | b'|' | b'^' | b'<' | b'>' | b'=' | b'!'
            | b':' | b'.' => lexer.scan_operator(byte)?,
            _ => {
                return Err(lexer_lit::syntax_char_err(
                    lexer.text,
                    lexer.pos,
                    "unexpected character in Go source",
                )?);
            }
        }
    }

    if lexer.asi == GoAsiTrigger::Triggers {
        lexer.out.push(GoLexToken {
            start: eof_pos,
            end: eof_pos,
            kind: GoLexKind::AsiSemi,
            flags: 0_u8,
        });
    }
    lexer.out.push(GoLexToken {
        start: eof_pos,
        end: eof_pos,
        kind: GoLexKind::Eof,
        flags: 0_u8,
    });
    Ok(GoParseSummary {
        tokens: lexer.token_mask,
        whitespace: lexer.has_ws,
        bom_len,
    })
}
