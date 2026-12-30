//! Context-aware Template Haskell quotation and quasiquote bracket scanners (`NP-16`, `NP-19`).

use crate::arena;
use crate::constants::{
    HS_B_BLOCK_CLOSE, HS_B_BLOCK_OPEN, HS_B_DOUBLE_PIPE, HS_B_LINE_COMMENT, HS_B_QUOTE_CLOSE,
    HS_B_TH_OPEN, HS_B_TH_TYPED_CLOSE, HS_B_TH_TYPED_OPEN, HS_TH_TAG_D, HS_TH_TAG_E, HS_TH_TAG_P,
    HS_TH_TAG_T,
};
use crate::lex_tokens::HaskellLexKind;
use crate::lexer_classify;
use crate::lexer_lit::{self, HsLitScan, HsTickScan};
use crate::schema::{
    HaskellLexFlags, HsAsciiByte, HsBytePos, HsSourceBytes, HsSourceSlice, HsUnicodeScalar,
    NestDepth, StepPosCol, VisualCol,
};
use crate::syntax::HaskellFlag;
use ryo_parser::ParseError;

/// Active extension state tracked from `{-# LANGUAGE ... #-}` / `{-# OPTIONS_GHC ... #-}` pragmas.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HsExtState {
    /// No explicit enable/disable pragma observed; disambiguate lexically.
    Auto,
    /// Explicitly enabled by a file pragma.
    Enabled,
    /// Explicitly disabled by a file pragma.
    Disabled,
}

/// Result of checking whether `[` begins a Template Haskell quote or quasiquote.
#[derive(Clone, Copy, Debug)]
pub(crate) enum HsBracketQuoteScan {
    /// Ordinary `[` bracket token (e.g., list literal or compact list comprehension).
    PlainBracket,
    /// Recognized TH quote or quasiquote scanned through its closing `|]` / `||]`.
    Quote(HsLitScan),
}

/// Untyped `[|...|]` / `[e|...|]` vs typed `[||...||]` Template Haskell quote style.
#[derive(Clone, Copy, PartialEq, Eq)]
enum HsThQuoteStyle {
    /// `[|...|]`, `[e|...|]`, `[p|...|]`, `[t|...|]`, `[d|...|]`.
    Untyped,
    /// `[||...||]`.
    Typed,
}

/// Whether an unmatched `]` at depth 0 aborts scanning back to `PlainBracket` (for `Auto` mode).
#[derive(Clone, Copy, PartialEq, Eq)]
enum HsBracketAbort {
    /// Strict quotation mode: unmatched `]` is ordinary body content, EOF without closer is a syntax error.
    Strict,
    /// Auto disambiguation mode: unmatched `]` at depth 0 before closer means a compact list comprehension.
    AbortOnUnmatchedRBracket,
}

/// Flat lexical state inside a Template Haskell quotation body (zero nested loops).
#[derive(Clone, Copy, PartialEq, Eq)]
enum HsQuoteBodyMode {
    /// Normal code tokens.
    Code,
    /// Consuming a run of `--...` dashes to distinguish line comments from symbolic operators (`-->`).
    Dashes,
    /// Line comment `-- ...` until newline.
    LineComment,
    /// Nested block comment `{- ... -}` at given nesting depth (`>= 1`).
    BlockComment(NestDepth),
}

/// Step outcome for one state-machine transition inside [`HsThQuoteScanner`].
#[derive(Clone, Copy)]
enum HsThStepOutcome {
    /// Keep scanning.
    Continue,
    /// Terminate scan and return the result.
    Finish(HsBracketQuoteScan),
}

/// Single-pass O(N) lexical-context-aware Template Haskell quotation body scanner (`NP-19`).
struct HsThQuoteScanner<'a> {
    /// Full UTF-8 source text.
    source: HsSourceSlice<'a>,
    /// Raw UTF-8 bytes of `source`.
    bytes: HsSourceBytes<'a>,
    /// Current byte offset.
    pos: HsBytePos,
    /// Current 1-based visual column.
    col: VisualCol,
    /// Nesting depth of open TH quotations (`>= 1`).
    quote_depth: NestDepth,
    /// Nesting depth of plain `[` / `]` brackets for `Auto` disambiguation.
    bracket_depth: NestDepth,
    /// Current lexical mode.
    mode: HsQuoteBodyMode,
    /// Whether the immediately preceding byte continued an identifier (prevents treating `x'` as a char literal).
    prev_was_ident: HaskellFlag,
    /// Untyped `[|...|]` vs typed `[||...||]`.
    style: HsThQuoteStyle,
    /// Strict error vs auto-fallback to `PlainBracket`.
    abort_mode: HsBracketAbort,
}

impl HsThQuoteScanner<'_> {
    /// Execute one non-code mode step (`Dashes`, `LineComment`, or `BlockComment`).
    fn step_non_code(&mut self, byte: HsAsciiByte) {
        match self.mode {
            HsQuoteBodyMode::Dashes => {
                if byte.0 == b'-' {
                    self.pos = self.pos.add_one();
                    self.col = self.col.add_one();
                    return;
                }
                let next_is_sym = match self
                    .source
                    .0
                    .get(self.pos.0..)
                    .and_then(|rest| rest.chars().next())
                {
                    Some(ch) => lexer_classify::is_unicode_symbol(HsUnicodeScalar(ch)),
                    None => HaskellFlag::No,
                };
                self.mode = if next_is_sym == HaskellFlag::Yes {
                    HsQuoteBodyMode::Code
                } else {
                    HsQuoteBodyMode::LineComment
                };
                self.prev_was_ident = HaskellFlag::No;
            }
            HsQuoteBodyMode::LineComment => {
                let next = advance_one_step(self.source, self.bytes, self.pos, self.col);
                self.pos = next.pos;
                self.col = next.col;
                if lexer_lit::is_newline_byte(byte) == HaskellFlag::Yes {
                    self.mode = HsQuoteBodyMode::Code;
                    self.prev_was_ident = HaskellFlag::No;
                }
            }
            HsQuoteBodyMode::BlockComment(depth) => {
                if self.bytes.0.get(self.pos.0..self.pos.add_two().0) == Some(HS_B_BLOCK_OPEN) {
                    self.mode = HsQuoteBodyMode::BlockComment(depth.inc());
                    self.pos = self.pos.add_two();
                    self.col = self.col.add_two();
                } else if self.bytes.0.get(self.pos.0..self.pos.add_two().0)
                    == Some(HS_B_BLOCK_CLOSE)
                {
                    let next_depth = depth.dec();
                    self.mode = if next_depth == NestDepth::ZERO {
                        HsQuoteBodyMode::Code
                    } else {
                        HsQuoteBodyMode::BlockComment(next_depth)
                    };
                    self.pos = self.pos.add_two();
                    self.col = self.col.add_two();
                    self.prev_was_ident = HaskellFlag::No;
                } else {
                    let next = advance_one_step(self.source, self.bytes, self.pos, self.col);
                    self.pos = next.pos;
                    self.col = next.col;
                }
            }
            HsQuoteBodyMode::Code => {}
        }
    }

    /// Handle one byte in `HsQuoteBodyMode::Code` (comments, strings, chars, nested quotes, closers).
    fn step_code(&mut self, byte: HsAsciiByte) -> Result<HsThStepOutcome, ParseError> {
        if self.bytes.0.get(self.pos.0..self.pos.add_two().0) == Some(HS_B_LINE_COMMENT) {
            self.mode = HsQuoteBodyMode::Dashes;
            self.pos = self.pos.add_two();
            self.col = self.col.add_two();
            self.prev_was_ident = HaskellFlag::No;
            return Ok(HsThStepOutcome::Continue);
        }
        if self.bytes.0.get(self.pos.0..self.pos.add_two().0) == Some(HS_B_BLOCK_OPEN) {
            self.mode = HsQuoteBodyMode::BlockComment(NestDepth::ONE);
            self.pos = self.pos.add_two();
            self.col = self.col.add_two();
            self.prev_was_ident = HaskellFlag::No;
            return Ok(HsThStepOutcome::Continue);
        }
        if byte.0 == b'"' {
            return match lexer_lit::scan_string(self.source, self.pos, self.col) {
                Ok(scan) => {
                    self.pos = scan.end;
                    self.col = scan.col;
                    self.prev_was_ident = HaskellFlag::No;
                    Ok(HsThStepOutcome::Continue)
                }
                Err(err) => {
                    if self.abort_mode == HsBracketAbort::AbortOnUnmatchedRBracket {
                        Ok(HsThStepOutcome::Finish(HsBracketQuoteScan::PlainBracket))
                    } else {
                        Err(err)
                    }
                }
            };
        }
        if byte.0 == b'\'' && self.prev_was_ident == HaskellFlag::No {
            match lexer_lit::scan_tick_or_char(self.source, self.pos, self.col) {
                HsTickScan::Char(scan) => {
                    self.pos = scan.end;
                    self.col = scan.col;
                }
                HsTickScan::DoubleTick { end, col } | HsTickScan::SingleTick { end, col } => {
                    self.pos = end;
                    self.col = col;
                }
            }
            return Ok(HsThStepOutcome::Continue);
        }
        Ok(self.step_delims(byte))
    }

    /// Handle quote openers/closers and bracket balance in `HsQuoteBodyMode::Code`.
    fn step_delims(&mut self, byte: HsAsciiByte) -> HsThStepOutcome {
        if self.style == HsThQuoteStyle::Typed {
            if self.bytes.0.get(self.pos.0..self.pos.add_three().0) == Some(HS_B_TH_TYPED_OPEN) {
                self.quote_depth = self.quote_depth.inc();
                self.pos = self.pos.add_three();
                self.col = self.col.add_three();
                self.prev_was_ident = HaskellFlag::No;
                return HsThStepOutcome::Continue;
            }
            if self.bytes.0.get(self.pos.0..self.pos.add_three().0) == Some(HS_B_TH_TYPED_CLOSE) {
                self.quote_depth = self.quote_depth.dec();
                self.pos = self.pos.add_three();
                self.col = self.col.add_three();
                self.prev_was_ident = HaskellFlag::No;
                if self.quote_depth == NestDepth::ZERO {
                    return HsThStepOutcome::Finish(HsBracketQuoteScan::Quote(HsLitScan {
                        end: self.pos,
                        col: self.col,
                        kind: HaskellLexKind::ThTypedQuote,
                        flags: HaskellLexFlags::EMPTY,
                    }));
                }
                return HsThStepOutcome::Continue;
            }
        } else {
            if self.bytes.0.get(self.pos.0..self.pos.add_two().0) == Some(HS_B_TH_OPEN) {
                self.quote_depth = self.quote_depth.inc();
                self.pos = self.pos.add_two();
                self.col = self.col.add_two();
                self.prev_was_ident = HaskellFlag::No;
                return HsThStepOutcome::Continue;
            }
            if byte.0 == b'['
                && self
                    .bytes
                    .0
                    .get(self.pos.add_one().0)
                    .is_some_and(|&tag| matches!(tag, b'e' | b'p' | b't' | b'd'))
                && self.bytes.0.get(self.pos.add_two().0) == Some(&b'|')
            {
                self.quote_depth = self.quote_depth.inc();
                self.pos = self.pos.add_three();
                self.col = self.col.add_three();
                self.prev_was_ident = HaskellFlag::No;
                return HsThStepOutcome::Continue;
            }
            if self.bytes.0.get(self.pos.0..self.pos.add_two().0) == Some(HS_B_QUOTE_CLOSE) {
                self.quote_depth = self.quote_depth.dec();
                self.pos = self.pos.add_two();
                self.col = self.col.add_two();
                self.prev_was_ident = HaskellFlag::No;
                if self.quote_depth == NestDepth::ZERO {
                    return HsThStepOutcome::Finish(HsBracketQuoteScan::Quote(HsLitScan {
                        end: self.pos,
                        col: self.col,
                        kind: HaskellLexKind::ThQuote,
                        flags: HaskellLexFlags::EMPTY,
                    }));
                }
                return HsThStepOutcome::Continue;
            }
            if self.abort_mode == HsBracketAbort::AbortOnUnmatchedRBracket {
                if byte.0 == b'[' {
                    self.bracket_depth = self.bracket_depth.inc();
                } else if byte.0 == b']' {
                    if self.bracket_depth == NestDepth::ZERO && self.quote_depth == NestDepth::ONE {
                        return HsThStepOutcome::Finish(HsBracketQuoteScan::PlainBracket);
                    }
                    self.bracket_depth = self.bracket_depth.dec();
                } else {
                    // Ordinary byte inside auto-disambiguated body.
                }
            }
        }
        self.prev_was_ident = lexer_classify::is_ascii_ident_cont(byte);
        let next = advance_one_step(self.source, self.bytes, self.pos, self.col);
        self.pos = next.pos;
        self.col = next.col;
        HsThStepOutcome::Continue
    }
}

/// Detect and scan `[||...||]`, `[|...|]`, `[e|...|]`, `[p|...|]`, `[t|...|]`, `[d|...|]`,
/// or `[quoter|...|]`, disambiguating compact list comprehensions `[x|x <- xs]` cleanly.
pub(crate) fn try_scan_bracket_quote(
    source: HsSourceSlice<'_>,
    start: HsBytePos,
    col: VisualCol,
    qq_ext: HsExtState,
    th_ext: HsExtState,
) -> Result<HsBracketQuoteScan, ParseError> {
    let bytes = source.0.as_bytes();
    let after_open = start.add_one();

    if bytes.get(after_open.0..after_open.add_two().0) == Some(HS_B_DOUBLE_PIPE) {
        return scan_th_quote_body(
            source,
            start,
            after_open.add_two(),
            col.add_three(),
            HsThQuoteStyle::Typed,
            HsBracketAbort::Strict,
        );
    }

    if bytes.get(after_open.0) == Some(&b'|') {
        return scan_th_quote_body(
            source,
            start,
            after_open.add_one(),
            col.add_two(),
            HsThQuoteStyle::Untyped,
            HsBracketAbort::Strict,
        );
    }

    let mut cur = after_open;
    let Some(&first) = bytes.get(cur.0) else {
        return Ok(HsBracketQuoteScan::PlainBracket);
    };
    if !(first.is_ascii_alphabetic() || first == b'_') {
        return Ok(HsBracketQuoteScan::PlainBracket);
    }
    let mut saw_dot = HaskellFlag::No;
    let mut last_seg_start = cur;
    while let Some(&byte) = bytes.get(cur.0) {
        if lexer_classify::is_ascii_ident_cont(HsAsciiByte(byte)) == HaskellFlag::Yes {
            cur = cur.add_one();
        } else if byte == b'.' {
            saw_dot = HaskellFlag::Yes;
            cur = cur.add_one();
            last_seg_start = cur;
        } else {
            break;
        }
    }
    if bytes.get(cur.0) != Some(&b'|') {
        return Ok(HsBracketQuoteScan::PlainBracket);
    }
    let Some(quoter) = source.0.get(after_open.0..cur.0) else {
        return Err(lexer_lit::syntax_err(source, start, HsBytePos(bytes.len())));
    };
    let Some(final_seg) = source.0.get(last_seg_start.0..cur.0) else {
        return Ok(HsBracketQuoteScan::PlainBracket);
    };
    let Some(&final_first) = final_seg.as_bytes().first() else {
        return Ok(HsBracketQuoteScan::PlainBracket);
    };
    if !(final_first.is_ascii_lowercase() || final_first == b'_') {
        return Ok(HsBracketQuoteScan::PlainBracket);
    }
    if lexer_classify::classify_keyword(HsSourceSlice(final_seg)) != HaskellLexKind::VarId {
        return Ok(HsBracketQuoteScan::PlainBracket);
    }

    let is_th_tag = saw_dot == HaskellFlag::No
        && matches!(
            quoter,
            HS_TH_TAG_E | HS_TH_TAG_P | HS_TH_TAG_T | HS_TH_TAG_D
        );
    let head_width = arena::checked_col_width(cur.add_one().sub(start))?;
    let body_start = cur.add_one();
    let body_col = col.add(VisualCol(head_width.0));

    if is_th_tag {
        return match th_ext {
            HsExtState::Disabled => Ok(HsBracketQuoteScan::PlainBracket),
            HsExtState::Enabled => scan_th_quote_body(
                source,
                start,
                body_start,
                body_col,
                HsThQuoteStyle::Untyped,
                HsBracketAbort::Strict,
            ),
            HsExtState::Auto => scan_th_quote_body(
                source,
                start,
                body_start,
                body_col,
                HsThQuoteStyle::Untyped,
                HsBracketAbort::AbortOnUnmatchedRBracket,
            ),
        };
    }

    match qq_ext {
        HsExtState::Disabled => Ok(HsBracketQuoteScan::PlainBracket),
        HsExtState::Enabled => scan_quasiquote_body_strict(source, start, body_start, body_col),
        HsExtState::Auto => Ok(scan_quasiquote_body_auto(source, body_start, body_col)),
    }
}

/// Advance one step (CRLF, ASCII byte, or UTF-8 scalar) returning updated [`StepPosCol`].
#[inline]
fn advance_one_step(
    source: HsSourceSlice<'_>,
    bytes: HsSourceBytes<'_>,
    pos: HsBytePos,
    col: VisualCol,
) -> StepPosCol {
    let Some(&byte) = bytes.0.get(pos.0) else {
        return StepPosCol { pos, col };
    };
    if byte == b'\r' && bytes.0.get(pos.add_one().0) == Some(&b'\n') {
        return StepPosCol {
            pos: pos.add_two(),
            col: VisualCol::FIRST,
        };
    }
    if byte < 0x80_u8 {
        return StepPosCol {
            pos: pos.add_one(),
            col: lexer_lit::advance_col_byte(col, HsAsciiByte(byte)),
        };
    }
    if let Some(ch) = source.0.get(pos.0..).and_then(|rest| rest.chars().next()) {
        return StepPosCol {
            pos: pos.add(HsBytePos(ch.len_utf8())),
            col: col.add_one(),
        };
    }
    StepPosCol {
        pos: pos.add_one(),
        col: col.add_one(),
    }
}

/// Run [`HsThQuoteScanner`] over one Template Haskell quotation body (`NP-19`).
fn scan_th_quote_body(
    source: HsSourceSlice<'_>,
    start: HsBytePos,
    pos: HsBytePos,
    col: VisualCol,
    style: HsThQuoteStyle,
    abort_mode: HsBracketAbort,
) -> Result<HsBracketQuoteScan, ParseError> {
    let bytes = HsSourceBytes(source.0.as_bytes());
    let mut scanner = HsThQuoteScanner {
        source,
        bytes,
        pos,
        col,
        quote_depth: NestDepth::ONE,
        bracket_depth: NestDepth::ZERO,
        mode: HsQuoteBodyMode::Code,
        prev_was_ident: HaskellFlag::No,
        style,
        abort_mode,
    };
    while let Some(&byte) = scanner.bytes.0.get(scanner.pos.0) {
        if scanner.mode != HsQuoteBodyMode::Code {
            scanner.step_non_code(HsAsciiByte(byte));
            continue;
        }
        if let HsThStepOutcome::Finish(result) = scanner.step_code(HsAsciiByte(byte))? {
            return Ok(result);
        }
    }
    if abort_mode == HsBracketAbort::AbortOnUnmatchedRBracket {
        return Ok(HsBracketQuoteScan::PlainBracket);
    }
    Err(lexer_lit::syntax_err(
        source,
        start,
        HsBytePos(bytes.0.len()),
    ))
}

/// Scan a quasiquote body `[quoter| ... |]` strictly through closing `|]` (when `QuasiQuotes` is enabled).
fn scan_quasiquote_body_strict(
    source: HsSourceSlice<'_>,
    start: HsBytePos,
    mut pos: HsBytePos,
    mut cur_col: VisualCol,
) -> Result<HsBracketQuoteScan, ParseError> {
    let bytes = HsSourceBytes(source.0.as_bytes());
    while bytes.0.get(pos.0).is_some() {
        if bytes.0.get(pos.0..pos.add_two().0) == Some(HS_B_QUOTE_CLOSE) {
            pos = pos.add_two();
            cur_col = cur_col.add_two();
            return Ok(HsBracketQuoteScan::Quote(HsLitScan {
                end: pos,
                col: cur_col,
                kind: HaskellLexKind::Quasiquote,
                flags: HaskellLexFlags::EMPTY,
            }));
        }
        let next = advance_one_step(source, bytes, pos, cur_col);
        pos = next.pos;
        cur_col = next.col;
    }
    Err(lexer_lit::syntax_err(
        source,
        start,
        HsBytePos(bytes.0.len()),
    ))
}

/// Scan a quasiquote candidate in `Auto` mode (no explicit `QuasiQuotes` pragma), aborting back to
/// `PlainBracket` if an unmatched `]` closes a compact Haskell 2010 list comprehension before `|]`.
fn scan_quasiquote_body_auto(
    source: HsSourceSlice<'_>,
    mut pos: HsBytePos,
    mut cur_col: VisualCol,
) -> HsBracketQuoteScan {
    let bytes = HsSourceBytes(source.0.as_bytes());
    let mut bracket_depth = NestDepth::ZERO;
    let mut prev_was_ident = HaskellFlag::No;
    while let Some(&byte) = bytes.0.get(pos.0) {
        if bytes.0.get(pos.0..pos.add_two().0) == Some(HS_B_QUOTE_CLOSE) {
            pos = pos.add_two();
            cur_col = cur_col.add_two();
            return HsBracketQuoteScan::Quote(HsLitScan {
                end: pos,
                col: cur_col,
                kind: HaskellLexKind::Quasiquote,
                flags: HaskellLexFlags::EMPTY,
            });
        }
        if byte == b'"' {
            if let Ok(scan) = lexer_lit::scan_string(source, pos, cur_col) {
                pos = scan.end;
                cur_col = scan.col;
                prev_was_ident = HaskellFlag::No;
                continue;
            }
            pos = pos.add_one();
            cur_col = cur_col.add_one();
            prev_was_ident = HaskellFlag::No;
            continue;
        }
        if byte == b'\'' && prev_was_ident == HaskellFlag::No {
            match lexer_lit::scan_tick_or_char(source, pos, cur_col) {
                HsTickScan::Char(scan) => {
                    pos = scan.end;
                    cur_col = scan.col;
                    continue;
                }
                HsTickScan::DoubleTick { end, col } | HsTickScan::SingleTick { end, col } => {
                    pos = end;
                    cur_col = col;
                    continue;
                }
            }
        }
        if byte == b'[' {
            bracket_depth = bracket_depth.inc();
        } else if byte == b']' {
            if bracket_depth == NestDepth::ZERO {
                return HsBracketQuoteScan::PlainBracket;
            }
            bracket_depth = bracket_depth.dec();
        } else {
            // Ordinary quasiquote body byte.
        }
        prev_was_ident = lexer_classify::is_ascii_ident_cont(HsAsciiByte(byte));
        let next = advance_one_step(source, bytes, pos, cur_col);
        pos = next.pos;
        cur_col = next.col;
    }
    HsBracketQuoteScan::PlainBracket
}
