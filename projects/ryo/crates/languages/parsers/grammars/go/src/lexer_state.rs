//! Mutable cursor state, SWAR helpers, and core token emission for the Go 1.24 lexer.

use crate::constants::{
    GO_B_BREAK, GO_B_CASE, GO_B_CHAN, GO_B_CONST, GO_B_CONTINUE, GO_B_DEFAULT, GO_B_DEFER,
    GO_B_ELSE, GO_B_FALLTHROUGH, GO_B_FOR, GO_B_FUNC, GO_B_GO, GO_B_GOTO, GO_B_IF, GO_B_IMPORT,
    GO_B_INTERFACE, GO_B_MAP, GO_B_PACKAGE, GO_B_RANGE, GO_B_RETURN, GO_B_SELECT, GO_B_STRUCT,
    GO_B_SWITCH, GO_B_TYPE, GO_B_VAR, GO_ERR_BLOCK_COMMENT, GO_ERR_IDENT_START,
    GO_ERR_NUM_IDENT_SUFFIX, GO_ERR_UNICODE_IDENT_START, GO_ERR_UTF8_IDENT_START,
};
use crate::schema::{
    ExprNest, GoAsciiByte, GoBytePos, GoDraftNodeId, GoLexFlags, GoMatchDelim, GoPrec,
    GoSourceBytes, GoSourceSlice, GoSwarWord, GoSyntaxMsg, GoTokPos, GoUnicodeChar,
};
use crate::syntax::{GoFlag, GoWhitespacePresence};
use crate::tokens::{GoLexKind, GoLexToken, GoTokenKind, GoTokenMask};
use crate::unicode_tables;
use ryo_parser::{NO_NODE, ParseError};

impl GoDraftNodeId {
    /// Sentinel representing an absent draft node link.
    pub(crate) const NONE: Self = Self(NO_NODE);
}

impl GoBytePos {
    /// Zero byte offset.
    pub(crate) const ZERO: Self = Self(0_usize);

    /// Advance by 1 byte.
    #[inline]
    pub(crate) const fn add_one(self) -> Self {
        Self(self.0.saturating_add(1_usize))
    }

    /// Advance by 2 bytes.
    #[inline]
    pub(crate) const fn add_two(self) -> Self {
        Self(self.0.saturating_add(2_usize))
    }

    /// Advance by 3 bytes.
    #[inline]
    pub(crate) const fn add_three(self) -> Self {
        Self(self.0.saturating_add(3_usize))
    }

    /// Saturating forward byte advance.
    #[inline]
    pub(crate) const fn add(self, delta: Self) -> Self {
        Self(self.0.saturating_add(delta.0))
    }
}

impl GoTokPos {
    /// Zero token index.
    pub(crate) const ZERO: Self = Self(0_usize);

    /// Advance by 1 token.
    #[inline]
    pub(crate) const fn add_one(self) -> Self {
        Self(self.0.saturating_add(1_usize))
    }

    /// Advance by 2 tokens.
    #[inline]
    pub(crate) const fn add_two(self) -> Self {
        Self(self.0.saturating_add(2_usize))
    }

    /// Advance by 3 tokens.
    #[inline]
    pub(crate) const fn add_three(self) -> Self {
        Self(self.0.saturating_add(3_usize))
    }

    /// Saturating forward token advance.
    #[inline]
    pub(crate) const fn add(self, delta: Self) -> Self {
        Self(self.0.saturating_add(delta.0))
    }
}

impl GoMatchDelim {
    /// Sentinel representing an unpaired delimiter token.
    pub(crate) const NONE: Self = Self(NO_NODE);
}

impl ExprNest {
    /// Top-level expression nesting depth (`0`).
    pub(crate) const ZERO: Self = Self(0_i32);

    /// Control-header nesting depth (`-1`) suppressing composite literals.
    pub(crate) const HEADER: Self = Self(-1_i32);
}

impl GoPrec {
    /// Minimum binary precedence (`1`).
    pub(crate) const MIN: Self = Self(1_u8);
}

impl GoLexFlags {
    /// Empty lexical flag mask (`0`).
    pub const EMPTY: Self = Self(0_u8);

    /// Return whether any bit in `mask` is set.
    #[inline]
    pub(crate) const fn has_any(self, mask: Self) -> GoFlag {
        if (self.0 & mask.0) != 0_u8 {
            GoFlag::Yes
        } else {
            GoFlag::No
        }
    }
}

/// Bitmask with `0x01` in every lane of a 64-bit SWAR word.
const SWAR_LO: u64 = 0x0101_0101_0101_0101_u64;
/// Bitmask with `0x80` in every lane of a 64-bit SWAR word.
const SWAR_HI: u64 = 0x8080_8080_8080_8080_u64;
/// Replicated `\n` byte across 8 lanes.
const WORD_NEWLINE: u64 = 0x0a0a_0a0a_0a0a_0a0a_u64;

/// Lookahead byte without bare `Option`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum GoPeekByte {
    /// End of input buffer.
    Eof,
    /// Present byte at lookahead offset.
    Byte(GoAsciiByte),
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

/// Flat trivia-skipper state avoiding nested loops inside `skip_trivia`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum GoTriviaState {
    /// Scanning ordinary ASCII whitespace or comment openers.
    Plain,
    /// Scanning `//...` until `\n` or EOF.
    LineComment,
    /// Scanning `/*...*/` started at byte offset `start`.
    BlockComment(GoBytePos),
}

/// Read the byte at `pos` as [`GoPeekByte`].
#[inline]
pub(crate) fn peek_byte(bytes: GoSourceBytes<'_>, pos: GoBytePos) -> GoPeekByte {
    match bytes.0.get(pos.0) {
        Some(&byte) => GoPeekByte::Byte(GoAsciiByte(byte)),
        None => GoPeekByte::Eof,
    }
}

/// Non-zero when any byte lane in `word` is `0x00`.
#[inline]
const fn has_zero_byte(word: GoSwarWord) -> GoSwarWord {
    GoSwarWord(word.0.wrapping_sub(SWAR_LO) & !word.0 & SWAR_HI)
}

/// Advance `pos` past contiguous bytes not equal to `target_word` using 8-byte SWAR chunks.
#[inline]
pub(crate) fn skip_until_byte_swar(
    bytes: GoSourceBytes<'_>,
    mut pos: GoBytePos,
    target_word: GoSwarWord,
) -> GoBytePos {
    while let Some(chunk) = bytes.0.get(pos.0..pos.0.saturating_add(8_usize)) {
        let Ok(arr) = <[u8; 8]>::try_from(chunk) else {
            break;
        };
        let hit = has_zero_byte(GoSwarWord(u64::from_le_bytes(arr) ^ target_word.0));
        if hit.0 != 0_u64 {
            let offset = match hit.0.trailing_zeros() / 8_u32 {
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
            return pos.add(GoBytePos(offset));
        }
        pos = pos.add(GoBytePos(8_usize));
    }
    pos
}

/// Construct a checked UTF-8 [`ParseError::Syntax`] covering `start..end`.
#[inline]
pub(crate) fn syntax_err(
    start: GoBytePos,
    end: GoBytePos,
    message: GoSyntaxMsg,
) -> Result<ParseError, ParseError> {
    let start_off = ryo_parser::checked_offset(start.0)?;
    let end_off = ryo_parser::checked_offset(end.0.max(start.0))?;
    Ok(ParseError::Syntax {
        start: u32::from(start_off),
        end: u32::from(end_off),
        message: message.0,
    })
}

/// Advance `pos` to the end of the UTF-8 character starting at `pos` (preserving char boundaries).
pub(crate) fn utf8_char_end(text: GoSourceSlice<'_>, pos: GoBytePos) -> GoBytePos {
    text.0
        .get(pos.0..)
        .and_then(|rest| rest.chars().next())
        .map_or(pos, |ch| pos.add(GoBytePos(ch.len_utf8())))
}

/// Construct a checked UTF-8 [`ParseError::Syntax`] covering the character at `pos`.
pub(crate) fn syntax_char_err(
    text: GoSourceSlice<'_>,
    pos: GoBytePos,
    message: GoSyntaxMsg,
) -> Result<ParseError, ParseError> {
    syntax_err(pos, utf8_char_end(text, pos), message)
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
fn classify_keyword(word: GoSourceBytes<'_>) -> GoKeywordMatch {
    match word.0 {
        GO_B_GO => GoKeywordMatch::Keyword(GoLexKind::KwGo, GoTokenKind::Go),
        GO_B_IF => GoKeywordMatch::Keyword(GoLexKind::KwIf, GoTokenKind::If),
        GO_B_FOR => GoKeywordMatch::Keyword(GoLexKind::KwFor, GoTokenKind::For),
        GO_B_MAP => GoKeywordMatch::Keyword(GoLexKind::KwMap, GoTokenKind::Map),
        GO_B_VAR => GoKeywordMatch::Keyword(GoLexKind::KwVar, GoTokenKind::Var),
        GO_B_CASE => GoKeywordMatch::Keyword(GoLexKind::KwCase, GoTokenKind::Case),
        GO_B_CHAN => GoKeywordMatch::Keyword(GoLexKind::KwChan, GoTokenKind::Chan),
        GO_B_ELSE => GoKeywordMatch::Keyword(GoLexKind::KwElse, GoTokenKind::Else),
        GO_B_FUNC => GoKeywordMatch::Keyword(GoLexKind::KwFunc, GoTokenKind::Func),
        GO_B_GOTO => GoKeywordMatch::Keyword(GoLexKind::KwGoto, GoTokenKind::Goto),
        GO_B_TYPE => GoKeywordMatch::Keyword(GoLexKind::KwType, GoTokenKind::Type),
        GO_B_BREAK => GoKeywordMatch::Keyword(GoLexKind::KwBreak, GoTokenKind::Break),
        GO_B_CONST => GoKeywordMatch::Keyword(GoLexKind::KwConst, GoTokenKind::Const),
        GO_B_DEFER => GoKeywordMatch::Keyword(GoLexKind::KwDefer, GoTokenKind::Defer),
        GO_B_RANGE => GoKeywordMatch::Keyword(GoLexKind::KwRange, GoTokenKind::Range),
        GO_B_IMPORT => GoKeywordMatch::Keyword(GoLexKind::KwImport, GoTokenKind::Import),
        GO_B_RETURN => GoKeywordMatch::Keyword(GoLexKind::KwReturn, GoTokenKind::Return),
        GO_B_SELECT => GoKeywordMatch::Keyword(GoLexKind::KwSelect, GoTokenKind::Select),
        GO_B_STRUCT => GoKeywordMatch::Keyword(GoLexKind::KwStruct, GoTokenKind::Struct),
        GO_B_SWITCH => GoKeywordMatch::Keyword(GoLexKind::KwSwitch, GoTokenKind::Switch),
        GO_B_DEFAULT => GoKeywordMatch::Keyword(GoLexKind::KwDefault, GoTokenKind::Default),
        GO_B_PACKAGE => GoKeywordMatch::Keyword(GoLexKind::KwPackage, GoTokenKind::Package),
        GO_B_CONTINUE => GoKeywordMatch::Keyword(GoLexKind::KwContinue, GoTokenKind::Continue),
        GO_B_INTERFACE => GoKeywordMatch::Keyword(GoLexKind::KwInterface, GoTokenKind::Interface),
        GO_B_FALLTHROUGH => {
            GoKeywordMatch::Keyword(GoLexKind::KwFallthrough, GoTokenKind::Fallthrough)
        }
        _ => GoKeywordMatch::Ident,
    }
}

/// Mutable lexer state for one Go source file (offsets are directly in full source coordinates).
pub(crate) struct GoLexer<'src, 'buf> {
    /// Complete UTF-8 source text (including any leading UTF-8 BOM).
    pub(crate) text: GoSourceSlice<'src>,
    /// Raw byte view of `text`.
    pub(crate) bytes: GoSourceBytes<'src>,
    /// Current byte cursor position inside `text`.
    pub(crate) pos: GoBytePos,
    /// Compact 128-bit accumulator of present Go lexical [`GoTokenKind`] values.
    pub(crate) token_mask: GoTokenMask,
    /// Whether any ASCII whitespace byte was observed.
    pub(crate) has_ws: GoWhitespacePresence,
    /// Whether the most recently emitted non-comment token triggers ASI.
    pub(crate) asi: GoAsiTrigger,
    /// Reusable output buffer receiving pre-lexed Go tokens.
    pub(crate) out: &'buf mut Vec<GoLexToken>,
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
        start: GoBytePos,
        end: GoBytePos,
        kind: GoLexKind,
        flags: GoLexFlags,
    ) -> Result<(), ParseError> {
        self.asi = triggers_asi(kind);
        let start_off = ryo_parser::checked_offset(start.0)?;
        let end_off = ryo_parser::checked_offset(end.0)?;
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
        start: GoBytePos,
        end: GoBytePos,
        kind: GoLexKind,
    ) -> Result<(), ParseError> {
        self.push_tok_with_flags(start, end, kind, GoLexFlags::EMPTY)
    }

    /// Emit a single-byte delimiter token.
    #[inline]
    pub(crate) fn push_delim(
        &mut self,
        kind: GoLexKind,
        tok: GoTokenKind,
    ) -> Result<(), ParseError> {
        let start = self.pos;
        let end = start.add_one();
        self.pos = end;
        self.mark_token(tok);
        self.push_tok(start, end, kind)
    }

    /// Finish a numeric literal, consuming optional trailing `i` imaginary suffix.
    pub(crate) fn finish_number(
        &mut self,
        start: GoBytePos,
        mut end: GoBytePos,
        mut kind: GoLexKind,
    ) -> Result<(), ParseError> {
        if self.bytes.0.get(end.0) == Some(&b'i') {
            end = end.add_one();
            kind = GoLexKind::ImagLit;
        }
        if let Some(&next) = self.bytes.0.get(end.0)
            && (next.is_ascii_alphanumeric() || next == b'_')
        {
            return Err(syntax_err(
                start,
                end.add_one(),
                GoSyntaxMsg(GO_ERR_NUM_IDENT_SUFFIX),
            )?);
        }
        self.pos = end;
        self.push_tok(start, end, kind)
    }

    /// Skip whitespace and comments in a single flat pass, inserting at most one `AsiSemi`.
    pub(crate) fn skip_trivia(&mut self) -> Result<(), ParseError> {
        let mut newline_at = GoBytePos(usize::MAX);
        let mut state = GoTriviaState::Plain;
        while let Some(&byte) = self.bytes.0.get(self.pos.0) {
            match state {
                GoTriviaState::Plain => match byte {
                    b' ' | b'\t' | b'\r' => {
                        self.has_ws = GoWhitespacePresence::Present;
                        self.pos = self.pos.add_one();
                    }
                    b'\n' => {
                        self.has_ws = GoWhitespacePresence::Present;
                        if newline_at.0 == usize::MAX {
                            newline_at = self.pos;
                        }
                        self.pos = self.pos.add_one();
                    }
                    b'/' => {
                        let next = peek_byte(self.bytes, self.pos.add_one());
                        if next == GoPeekByte::Byte(GoAsciiByte(b'/')) {
                            self.mark_token(GoTokenKind::Comment);
                            self.pos = self.pos.add_two();
                            state = GoTriviaState::LineComment;
                        } else if next == GoPeekByte::Byte(GoAsciiByte(b'*')) {
                            self.mark_token(GoTokenKind::Comment);
                            let start = self.pos;
                            self.pos = start.add_two();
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
                    if let Some(chunk) = self
                        .bytes
                        .0
                        .get(self.pos.0..self.pos.add(GoBytePos(8_usize)).0)
                        && let Ok(arr) = <[u8; 8]>::try_from(chunk)
                    {
                        let hit = has_zero_byte(GoSwarWord(u64::from_le_bytes(arr) ^ WORD_NEWLINE));
                        if hit.0 == 0_u64 {
                            self.pos = self.pos.add(GoBytePos(8_usize));
                            continue;
                        }
                    }
                    self.pos = self.pos.add_one();
                }
                GoTriviaState::BlockComment(_) => {
                    if byte == b'\n' && newline_at.0 == usize::MAX {
                        newline_at = self.pos;
                    }
                    if byte == b'*' && self.bytes.0.get(self.pos.add_one().0) == Some(&b'/') {
                        self.pos = self.pos.add_two();
                        state = GoTriviaState::Plain;
                    } else {
                        self.pos = self.pos.add_one();
                    }
                }
            }
        }
        if let GoTriviaState::BlockComment(start) = state {
            return Err(syntax_err(
                start,
                GoBytePos(self.bytes.0.len()),
                GoSyntaxMsg(GO_ERR_BLOCK_COMMENT),
            )?);
        }
        if newline_at.0 != usize::MAX && self.asi == GoAsiTrigger::Triggers {
            self.asi = GoAsiTrigger::Silent;
            let nl = ryo_parser::checked_offset(newline_at.0)?;
            self.out.push(GoLexToken {
                start: nl,
                end: nl,
                kind: GoLexKind::AsiSemi,
                flags: GoLexFlags::EMPTY,
            });
        }
        Ok(())
    }

    /// Scan a Go identifier or keyword (ASCII fast path + exact Go Unicode `L`/`Nd` categories).
    pub(crate) fn scan_ident(&mut self) -> Result<(), ParseError> {
        let start = self.pos;
        let Some(&first) = self.bytes.0.get(start.0) else {
            return Err(syntax_char_err(
                self.text,
                start,
                GoSyntaxMsg(GO_ERR_IDENT_START),
            )?);
        };
        let mut pos = if first < 0x80_u8 {
            start.add_one()
        } else {
            let Some(ch) = self
                .text
                .0
                .get(start.0..)
                .and_then(|rest| rest.chars().next())
            else {
                return Err(syntax_char_err(
                    self.text,
                    start,
                    GoSyntaxMsg(GO_ERR_UTF8_IDENT_START),
                )?);
            };
            if unicode_tables::is_go_unicode_letter(GoUnicodeChar(ch)) == GoFlag::No {
                return Err(syntax_char_err(
                    self.text,
                    start,
                    GoSyntaxMsg(GO_ERR_UNICODE_IDENT_START),
                )?);
            }
            start.add(GoBytePos(ch.len_utf8()))
        };
        while let Some(&byte) = self.bytes.0.get(pos.0) {
            if byte.is_ascii_alphanumeric() || byte == b'_' {
                pos = pos.add_one();
            } else if byte >= 0x80_u8 {
                let Some(ch) = self
                    .text
                    .0
                    .get(pos.0..)
                    .and_then(|rest| rest.chars().next())
                else {
                    break;
                };
                if unicode_tables::is_go_unicode_letter(GoUnicodeChar(ch)) == GoFlag::Yes
                    || unicode_tables::is_go_unicode_digit(GoUnicodeChar(ch)) == GoFlag::Yes
                {
                    pos = pos.add(GoBytePos(ch.len_utf8()));
                } else {
                    break;
                }
            } else {
                break;
            }
        }
        self.pos = pos;
        let len = pos.0.saturating_sub(start.0);
        if (2_usize..=11_usize).contains(&len)
            && let Some(word) = self.bytes.0.get(start.0..pos.0)
            && let GoKeywordMatch::Keyword(kind, tok) = classify_keyword(GoSourceBytes(word))
        {
            self.mark_token(tok);
            self.push_tok(start, pos, kind)?;
            return Ok(());
        }
        self.push_tok(start, pos, GoLexKind::Ident)
    }
}
