//! Single-pass pure-Rust Go 1.24 lexer with exact ASI and on-the-fly `KindMask` accumulation.

use super::super::constants::{BYTES_PER_TOKEN_ESTIMATE, MIN_TOKEN_CAP};
use super::super::schemas;
use super::super::types::{LexKind, LexToken, SourceText};
use super::lexer_lit;
use crate::domain::extras::types::Extra;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token;
use ryo_language::walk::concepts::syntax_tree::schema::KindMask;
use ryo_language::{ByteSpan, Flag, Offset};

/// Bit flag on [`LexToken::flags`] indicating an interpreted string contains backslash escapes.
pub(super) const STR_FLAG_ESCAPED: u8 = 1_u8;

/// Bitmask with `0x01` in every lane of a 64-bit SWAR word.
const SWAR_LO: u64 = 0x0101_0101_0101_0101_u64;
/// Bitmask with `0x80` in every lane of a 64-bit SWAR word.
const SWAR_HI: u64 = 0x8080_8080_8080_8080_u64;
/// Replicated `\n` byte across 8 lanes.
const WORD_NEWLINE: u64 = 0x0a0a_0a0a_0a0a_0a0a_u64;

/// Whether the previous significant token triggers Go automatic semicolon insertion at `\n`/EOF.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum AsiTrigger {
    /// Next newline or EOF inserts a synthetic `LexKind::AsiSemi`.
    Triggers,
    /// Next newline or EOF does not insert a semicolon.
    Silent,
}

/// Outcome of scanning a Go keyword or identifier.
#[derive(Clone, Copy, PartialEq, Eq)]
enum KeywordOrIdent {
    /// Reserved Go keyword alongside its vocabulary [`Token`] and [`LexKind`].
    Keyword(LexKind, Token),
    /// Ordinary identifier.
    Ident,
}

/// Outcome of classifying a Go operator byte sequence.
enum OpMatch {
    /// Matched operator kind, vocabulary token, and byte width.
    Found(LexKind, Token, usize),
    /// Unrecognized operator byte.
    Invalid,
}

/// Flat trivia-skipper state avoiding nested loops inside `skip_trivia`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum TriviaState {
    /// Scanning ordinary ASCII whitespace or comment openers.
    Plain,
    /// Scanning `//...` until `\n` or EOF.
    LineComment,
    /// Scanning `/*...*/` started at byte offset `start`.
    BlockComment(usize),
}

/// Classify arithmetic and bitwise Go operators (`+`, `-`, `*`, `/`, `%`, `&`, `|`, `^`).
#[inline]
const fn classify_arith_op(byte: u8, next: Option<u8>, third: Option<u8>) -> OpMatch {
    match (byte, next, third) {
        (b'+', Some(b'='), _) => OpMatch::Found(LexKind::AddAssign, Token::AddAssign, 2_usize),
        (b'+', Some(b'+'), _) => OpMatch::Found(LexKind::Inc, Token::Inc, 2_usize),
        (b'+', _, _) => OpMatch::Found(LexKind::Add, Token::Add, 1_usize),
        (b'-', Some(b'='), _) => OpMatch::Found(LexKind::SubAssign, Token::SubAssign, 2_usize),
        (b'-', Some(b'-'), _) => OpMatch::Found(LexKind::Dec, Token::Dec, 2_usize),
        (b'-', _, _) => OpMatch::Found(LexKind::Sub, Token::Sub, 1_usize),
        (b'*', Some(b'='), _) => OpMatch::Found(LexKind::MulAssign, Token::MulAssign, 2_usize),
        (b'*', _, _) => OpMatch::Found(LexKind::Mul, Token::Mul, 1_usize),
        (b'/', Some(b'='), _) => OpMatch::Found(LexKind::QuoAssign, Token::QuoAssign, 2_usize),
        (b'/', _, _) => OpMatch::Found(LexKind::Quo, Token::Quo, 1_usize),
        (b'%', Some(b'='), _) => OpMatch::Found(LexKind::RemAssign, Token::RemAssign, 2_usize),
        (b'%', _, _) => OpMatch::Found(LexKind::Rem, Token::Rem, 1_usize),
        (b'&', Some(b'^'), Some(b'=')) => {
            OpMatch::Found(LexKind::AndNotAssign, Token::AndNotAssign, 3_usize)
        }
        (b'&', Some(b'^'), _) => OpMatch::Found(LexKind::AndNot, Token::AndNot, 2_usize),
        (b'&', Some(b'&'), _) => OpMatch::Found(LexKind::Land, Token::Land, 2_usize),
        (b'&', Some(b'='), _) => OpMatch::Found(LexKind::AndAssign, Token::AndAssign, 2_usize),
        (b'&', _, _) => OpMatch::Found(LexKind::And, Token::And, 1_usize),
        (b'|', Some(b'|'), _) => OpMatch::Found(LexKind::Lor, Token::Lor, 2_usize),
        (b'|', Some(b'='), _) => OpMatch::Found(LexKind::OrAssign, Token::OrAssign, 2_usize),
        (b'|', _, _) => OpMatch::Found(LexKind::Or, Token::Or, 1_usize),
        (b'^', Some(b'='), _) => OpMatch::Found(LexKind::XorAssign, Token::XorAssign, 2_usize),
        (b'^', _, _) => OpMatch::Found(LexKind::Xor, Token::Xor, 1_usize),
        _ => OpMatch::Invalid,
    }
}

/// Classify relational, channel, assignment, and punctuation operators.
#[inline]
const fn classify_operator(byte: u8, next: Option<u8>, third: Option<u8>) -> OpMatch {
    match (byte, next, third) {
        (b'<', Some(b'<'), Some(b'=')) => {
            OpMatch::Found(LexKind::ShlAssign, Token::ShlAssign, 3_usize)
        }
        (b'<', Some(b'<'), _) => OpMatch::Found(LexKind::Shl, Token::Shl, 2_usize),
        (b'<', Some(b'-'), _) => OpMatch::Found(LexKind::Arrow, Token::Arrow, 2_usize),
        (b'<', Some(b'='), _) => OpMatch::Found(LexKind::Leq, Token::Leq, 2_usize),
        (b'<', _, _) => OpMatch::Found(LexKind::Lss, Token::Lss, 1_usize),
        (b'>', Some(b'>'), Some(b'=')) => {
            OpMatch::Found(LexKind::ShrAssign, Token::ShrAssign, 3_usize)
        }
        (b'>', Some(b'>'), _) => OpMatch::Found(LexKind::Shr, Token::Shr, 2_usize),
        (b'>', Some(b'='), _) => OpMatch::Found(LexKind::Geq, Token::Geq, 2_usize),
        (b'>', _, _) => OpMatch::Found(LexKind::Gtr, Token::Gtr, 1_usize),
        (b'=', Some(b'='), _) => OpMatch::Found(LexKind::Eql, Token::Eql, 2_usize),
        (b'=', _, _) => OpMatch::Found(LexKind::Assign, Token::Assign, 1_usize),
        (b'!', Some(b'='), _) => OpMatch::Found(LexKind::Neq, Token::Neq, 2_usize),
        (b'!', _, _) => OpMatch::Found(LexKind::Not, Token::Not, 1_usize),
        (b':', Some(b'='), _) => OpMatch::Found(LexKind::Define, Token::Define, 2_usize),
        (b':', _, _) => OpMatch::Found(LexKind::Colon, Token::Colon, 1_usize),
        (b'.', Some(b'.'), Some(b'.')) => {
            OpMatch::Found(LexKind::Ellipsis, Token::Ellipsis, 3_usize)
        }
        (b'.', _, _) => OpMatch::Found(LexKind::Period, Token::Period, 1_usize),
        _ => classify_arith_op(byte, next, third),
    }
}

/// Mutable lexer state for one Go source file.
pub(super) struct Lexer<'src, 'buf> {
    /// Post-BOM UTF-8 source text.
    pub(super) text: &'src str,
    /// Raw byte view of `text`.
    pub(super) bytes: &'src [u8],
    /// Current byte cursor position.
    pub(super) pos: usize,
    /// Leading BOM byte shift for diagnostic spans.
    pub(super) bom: Offset,
    /// First `KindBits` code of `Token::Comment` for bitmask shifting.
    token_base: u16,
    /// Compact 128-bit accumulator of present Go lexical `Token` kinds.
    token_bits: u128,
    /// Whether any ASCII whitespace byte was observed.
    has_ws: Flag,
    /// Whether the most recently emitted non-comment token triggers ASI.
    pub(super) asi: AsiTrigger,
    /// Reusable output buffer receiving pre-lexed Go tokens.
    pub(super) out: &'buf mut Vec<LexToken>,
}

/// Non-zero when any byte lane in `word` is `0x00`.
#[inline]
const fn has_zero_byte(word: u64) -> u64 {
    word.wrapping_sub(SWAR_LO) & !word & SWAR_HI
}

/// Advance `pos` past contiguous bytes not equal to `target_word` using 8-byte SWAR chunks.
#[inline]
pub(super) fn skip_until_byte_swar(bytes: &[u8], mut pos: usize, target_word: u64) -> usize {
    while let Some(chunk) = bytes.get(pos..pos.saturating_add(8_usize)) {
        let Ok(arr) = <[u8; 8]>::try_from(chunk) else {
            break;
        };
        let hit = has_zero_byte(u64::from_le_bytes(arr) ^ target_word);
        if hit != 0_u64 {
            let offset = usize::try_from(hit.trailing_zeros() / 8_u32).unwrap_or(0_usize);
            return pos.saturating_add(offset);
        }
        pos = pos.saturating_add(8_usize);
    }
    pos
}

/// Whether `kind` triggers Go automatic semicolon insertion when followed by a newline or EOF.
#[inline]
const fn triggers_asi(kind: LexKind) -> AsiTrigger {
    if matches!(
        kind,
        LexKind::Ident
            | LexKind::IntLit
            | LexKind::FloatLit
            | LexKind::ImagLit
            | LexKind::RuneLit
            | LexKind::StringLit
            | LexKind::RawStringLit
            | LexKind::KwBreak
            | LexKind::KwContinue
            | LexKind::KwFallthrough
            | LexKind::KwReturn
            | LexKind::Inc
            | LexKind::Dec
            | LexKind::Rparen
            | LexKind::Rbrack
            | LexKind::Rbrace
    ) {
        AsiTrigger::Triggers
    } else {
        AsiTrigger::Silent
    }
}

/// Classify a 2..=11 byte identifier slice against the 25 Go keywords.
#[inline]
fn classify_keyword(word: &[u8]) -> KeywordOrIdent {
    match word {
        b"go" => KeywordOrIdent::Keyword(LexKind::KwGo, Token::Go),
        b"if" => KeywordOrIdent::Keyword(LexKind::KwIf, Token::If),
        b"for" => KeywordOrIdent::Keyword(LexKind::KwFor, Token::For),
        b"map" => KeywordOrIdent::Keyword(LexKind::KwMap, Token::Map),
        b"var" => KeywordOrIdent::Keyword(LexKind::KwVar, Token::Var),
        b"case" => KeywordOrIdent::Keyword(LexKind::KwCase, Token::Case),
        b"chan" => KeywordOrIdent::Keyword(LexKind::KwChan, Token::Chan),
        b"else" => KeywordOrIdent::Keyword(LexKind::KwElse, Token::Else),
        b"func" => KeywordOrIdent::Keyword(LexKind::KwFunc, Token::Func),
        b"goto" => KeywordOrIdent::Keyword(LexKind::KwGoto, Token::Goto),
        b"type" => KeywordOrIdent::Keyword(LexKind::KwType, Token::Type),
        b"break" => KeywordOrIdent::Keyword(LexKind::KwBreak, Token::Break),
        b"const" => KeywordOrIdent::Keyword(LexKind::KwConst, Token::Const),
        b"defer" => KeywordOrIdent::Keyword(LexKind::KwDefer, Token::Defer),
        b"range" => KeywordOrIdent::Keyword(LexKind::KwRange, Token::Range),
        b"import" => KeywordOrIdent::Keyword(LexKind::KwImport, Token::Import),
        b"return" => KeywordOrIdent::Keyword(LexKind::KwReturn, Token::Return),
        b"select" => KeywordOrIdent::Keyword(LexKind::KwSelect, Token::Select),
        b"struct" => KeywordOrIdent::Keyword(LexKind::KwStruct, Token::Struct),
        b"switch" => KeywordOrIdent::Keyword(LexKind::KwSwitch, Token::Switch),
        b"default" => KeywordOrIdent::Keyword(LexKind::KwDefault, Token::Default),
        b"package" => KeywordOrIdent::Keyword(LexKind::KwPackage, Token::Package),
        b"continue" => KeywordOrIdent::Keyword(LexKind::KwContinue, Token::Continue),
        b"interface" => KeywordOrIdent::Keyword(LexKind::KwInterface, Token::Interface),
        b"fallthrough" => KeywordOrIdent::Keyword(LexKind::KwFallthrough, Token::Fallthrough),
        _ => KeywordOrIdent::Ident,
    }
}

impl Lexer<'_, '_> {
    /// Set one `Token` bit in the compact 128-bit accumulator.
    #[inline]
    pub(super) fn mark_token(&mut self, tok: Token) {
        let offset =
            u16::from(syntax_types::kind_bits(Kind::Token(tok))).saturating_sub(self.token_base);
        self.token_bits |= 1_u128 << u32::from(offset);
    }

    /// Push a token and update Go's ASI trigger state.
    #[inline]
    pub(super) fn push_tok(&mut self, start: usize, end: usize, kind: LexKind) {
        self.asi = triggers_asi(kind);
        self.out.push(LexToken {
            start: schemas::usize_to_u32(start),
            end: schemas::usize_to_u32(end),
            kind,
            flags: 0_u8,
        });
    }

    /// Skip whitespace and comments in a single flat pass, inserting at most one `AsiSemi`.
    fn skip_trivia(&mut self) -> Result<(), ByteSpan> {
        let mut newline_at = usize::MAX;
        let mut state = TriviaState::Plain;
        while let Some(&byte) = self.bytes.get(self.pos) {
            match state {
                TriviaState::Plain => match byte {
                    b' ' | b'\t' | b'\r' => {
                        self.has_ws = Flag::Raised;
                        self.pos = self.pos.saturating_add(1_usize);
                    }
                    b'\n' => {
                        self.has_ws = Flag::Raised;
                        if newline_at == usize::MAX {
                            newline_at = self.pos;
                        }
                        self.pos = self.pos.saturating_add(1_usize);
                    }
                    b'/' => {
                        let next = self.bytes.get(self.pos.saturating_add(1_usize)).copied();
                        if next == Some(b'/') {
                            self.mark_token(Token::Comment);
                            self.pos = self.pos.saturating_add(2_usize);
                            state = TriviaState::LineComment;
                        } else if next == Some(b'*') {
                            self.mark_token(Token::Comment);
                            let start = self.pos;
                            self.pos = start.saturating_add(2_usize);
                            state = TriviaState::BlockComment(start);
                        } else {
                            break;
                        }
                    }
                    _ => break,
                },
                TriviaState::LineComment => {
                    if byte == b'\n' {
                        state = TriviaState::Plain;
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
                TriviaState::BlockComment(_) => {
                    if byte == b'\n' && newline_at == usize::MAX {
                        newline_at = self.pos;
                    }
                    if byte == b'*'
                        && self.bytes.get(self.pos.saturating_add(1_usize)) == Some(&b'/')
                    {
                        self.pos = self.pos.saturating_add(2_usize);
                        state = TriviaState::Plain;
                    } else {
                        self.pos = self.pos.saturating_add(1_usize);
                    }
                }
            }
        }
        if let TriviaState::BlockComment(start) = state {
            return Err(lexer_lit::err_span(start, self.bytes.len(), self.bom));
        }
        if newline_at != usize::MAX && self.asi == AsiTrigger::Triggers {
            self.asi = AsiTrigger::Silent;
            let nl = schemas::usize_to_u32(newline_at);
            self.out.push(LexToken {
                start: nl,
                end: nl,
                kind: LexKind::AsiSemi,
                flags: 0_u8,
            });
        }
        Ok(())
    }

    /// Scan a Go identifier or keyword (ASCII fast path + Unicode fallback).
    fn scan_ident(&mut self) -> Result<(), ByteSpan> {
        let start = self.pos;
        let Some(&first) = self.bytes.get(start) else {
            return Err(lexer_lit::err_char_span(self.text, start, self.bom));
        };
        let mut pos = if first < 0x80_u8 {
            start.saturating_add(1_usize)
        } else {
            let Some(ch) = self.text.get(start..).and_then(|rest| rest.chars().next()) else {
                return Err(lexer_lit::err_char_span(self.text, start, self.bom));
            };
            if !ch.is_alphabetic() {
                return Err(lexer_lit::err_char_span(self.text, start, self.bom));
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
                if ch.is_alphanumeric() {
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
            && let KeywordOrIdent::Keyword(kind, tok) = classify_keyword(word)
        {
            self.mark_token(tok);
            self.push_tok(start, pos, kind);
            return Ok(());
        }
        self.push_tok(start, pos, LexKind::Ident);
        Ok(())
    }

    /// Scan a Go multi-character or single-character operator.
    #[inline]
    fn scan_operator(&mut self, byte: u8) -> Result<(), ByteSpan> {
        let start = self.pos;
        let next = self.bytes.get(start.saturating_add(1_usize)).copied();
        let third = self.bytes.get(start.saturating_add(2_usize)).copied();
        if byte == b'.' && matches!(next, Some(b'0'..=b'9')) {
            return lexer_lit::scan_dot_float(self);
        }
        let OpMatch::Found(kind, tok, width) = classify_operator(byte, next, third) else {
            return Err(lexer_lit::err_char_span(self.text, start, self.bom));
        };
        let end = start.saturating_add(width);
        self.pos = end;
        self.mark_token(tok);
        self.push_tok(start, end, kind);
        Ok(())
    }

    /// Emit a single-byte delimiter token.
    #[inline]
    fn push_delim(&mut self, kind: LexKind, tok: Token) {
        let start = self.pos;
        let end = start.saturating_add(1_usize);
        self.pos = end;
        self.mark_token(tok);
        self.push_tok(start, end, kind);
    }

    /// Materialize the accumulated 128-bit lexical token bitset into a [`KindMask`].
    fn build_mask(&self) -> KindMask {
        let mut mask = KindMask::EMPTY;
        if self.has_ws == Flag::Raised {
            mask.extend([syntax_types::kind_bits(Kind::Extra(Extra::Whitespace))]);
        }
        let mut remaining = self.token_bits;
        while remaining != 0_u128 {
            let shift = remaining.trailing_zeros();
            if let Ok(offset) = u16::try_from(shift)
                && let Some(tok) = Token::from_repr(offset)
            {
                mask.extend([syntax_types::kind_bits(Kind::Token(tok))]);
            }
            remaining &= remaining - 1_u128;
        }
        mask
    }
}

/// Lex `source` into `out` with Go's exact ASI rules and return its lexical [`KindMask`].
pub(in super::super) fn lex_go(
    source: SourceText<'_>,
    bom: Offset,
    out: &mut Vec<LexToken>,
) -> Result<KindMask, ByteSpan> {
    out.clear();
    let estimated = (source.0.len() / BYTES_PER_TOKEN_ESTIMATE).max(MIN_TOKEN_CAP);
    if out.capacity() < estimated {
        out.reserve(estimated.saturating_sub(out.len()));
    }
    let token_base = u16::from(syntax_types::kind_bits(Kind::Token(Token::Comment)));
    let mut lexer = Lexer {
        text: source.0,
        bytes: source.0.as_bytes(),
        pos: 0_usize,
        bom,
        token_base,
        token_bits: 0_u128,
        has_ws: Flag::Lowered,
        asi: AsiTrigger::Silent,
        out,
    };

    loop {
        lexer.skip_trivia()?;
        let Some(&byte) = lexer.bytes.get(lexer.pos) else {
            break;
        };
        match byte {
            b'"' => lexer_lit::scan_interpreted_string(&mut lexer)?,
            b'`' => lexer_lit::scan_raw_string(&mut lexer)?,
            b'\'' => lexer_lit::scan_rune(&mut lexer)?,
            b'0'..=b'9' => lexer_lit::scan_number(&mut lexer)?,
            b'a'..=b'z' | b'A'..=b'Z' | b'_' | 0x80_u8..=0xff_u8 => lexer.scan_ident()?,
            b'(' => lexer.push_delim(LexKind::Lparen, Token::Lparen),
            b')' => lexer.push_delim(LexKind::Rparen, Token::Rparen),
            b'[' => lexer.push_delim(LexKind::Lbrack, Token::Lbrack),
            b']' => lexer.push_delim(LexKind::Rbrack, Token::Rbrack),
            b'{' => lexer.push_delim(LexKind::Lbrace, Token::Lbrace),
            b'}' => lexer.push_delim(LexKind::Rbrace, Token::Rbrace),
            b',' => lexer.push_delim(LexKind::Comma, Token::Comma),
            b';' => lexer.push_delim(LexKind::Semi, Token::Semicolon),
            b'~' => lexer.push_delim(LexKind::Tilde, Token::Tilde),
            b'+' | b'-' | b'*' | b'/' | b'%' | b'&' | b'|' | b'^' | b'<' | b'>' | b'=' | b'!'
            | b':' | b'.' => lexer.scan_operator(byte)?,
            _ => return Err(lexer_lit::err_char_span(lexer.text, lexer.pos, lexer.bom)),
        }
    }

    let eof_pos = schemas::usize_to_u32(lexer.bytes.len());
    if lexer.asi == AsiTrigger::Triggers {
        lexer.out.push(LexToken {
            start: eof_pos,
            end: eof_pos,
            kind: LexKind::AsiSemi,
            flags: 0_u8,
        });
    }
    lexer.out.push(LexToken {
        start: eof_pos,
        end: eof_pos,
        kind: LexKind::Eof,
        flags: 0_u8,
    });
    Ok(lexer.build_mask())
}
