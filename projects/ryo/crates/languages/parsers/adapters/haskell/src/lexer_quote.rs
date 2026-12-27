//! Context-aware Template Haskell quotation and quasiquote bracket scanners (`NP-16`, `NP-19`).

use crate::arena::checked_u32;
use crate::lex_tokens::HaskellLexKind;
use crate::lexer::{classify_keyword, is_ascii_ident_cont, is_unicode_symbol};
use crate::lexer_lit::{
    HsLitScan, HsTickScan, advance_col_byte, is_newline_byte, scan_string, scan_tick_or_char,
    syntax_err,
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
    BlockComment(u32),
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
    source: &'a str,
    /// Raw UTF-8 bytes of `source`.
    bytes: &'a [u8],
    /// Current byte offset.
    pos: usize,
    /// Current 1-based visual column.
    col: u32,
    /// Nesting depth of open TH quotations (`>= 1`).
    quote_depth: u32,
    /// Nesting depth of plain `[` / `]` brackets for `Auto` disambiguation.
    bracket_depth: u32,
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
    fn step_non_code(&mut self, byte: u8) {
        match self.mode {
            HsQuoteBodyMode::Dashes => {
                if byte == b'-' {
                    self.pos = self.pos.saturating_add(1_usize);
                    self.col = self.col.saturating_add(1_u32);
                    return;
                }
                let next_is_sym = match self
                    .source
                    .get(self.pos..)
                    .and_then(|rest| rest.chars().next())
                {
                    Some(ch) => is_unicode_symbol(ch),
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
                (self.pos, self.col) =
                    advance_one_step(self.source, self.bytes, self.pos, self.col);
                if is_newline_byte(byte) == HaskellFlag::Yes {
                    self.mode = HsQuoteBodyMode::Code;
                    self.prev_was_ident = HaskellFlag::No;
                }
            }
            HsQuoteBodyMode::BlockComment(depth) => {
                if self.bytes.get(self.pos..self.pos.saturating_add(2_usize)) == Some(b"{-") {
                    self.mode = HsQuoteBodyMode::BlockComment(depth.saturating_add(1_u32));
                    self.pos = self.pos.saturating_add(2_usize);
                    self.col = self.col.saturating_add(2_u32);
                } else if self.bytes.get(self.pos..self.pos.saturating_add(2_usize)) == Some(b"-}")
                {
                    let next_depth = depth.saturating_sub(1_u32);
                    self.mode = if next_depth == 0_u32 {
                        HsQuoteBodyMode::Code
                    } else {
                        HsQuoteBodyMode::BlockComment(next_depth)
                    };
                    self.pos = self.pos.saturating_add(2_usize);
                    self.col = self.col.saturating_add(2_u32);
                    self.prev_was_ident = HaskellFlag::No;
                } else {
                    (self.pos, self.col) =
                        advance_one_step(self.source, self.bytes, self.pos, self.col);
                }
            }
            HsQuoteBodyMode::Code => {}
        }
    }

    /// Handle one byte in `HsQuoteBodyMode::Code` (comments, strings, chars, nested quotes, closers).
    fn step_code(&mut self, byte: u8) -> Result<HsThStepOutcome, ParseError> {
        if self.bytes.get(self.pos..self.pos.saturating_add(2_usize)) == Some(b"--") {
            self.mode = HsQuoteBodyMode::Dashes;
            self.pos = self.pos.saturating_add(2_usize);
            self.col = self.col.saturating_add(2_u32);
            self.prev_was_ident = HaskellFlag::No;
            return Ok(HsThStepOutcome::Continue);
        }
        if self.bytes.get(self.pos..self.pos.saturating_add(2_usize)) == Some(b"{-") {
            self.mode = HsQuoteBodyMode::BlockComment(1_u32);
            self.pos = self.pos.saturating_add(2_usize);
            self.col = self.col.saturating_add(2_u32);
            self.prev_was_ident = HaskellFlag::No;
            return Ok(HsThStepOutcome::Continue);
        }
        if byte == b'"' {
            return match scan_string(self.source, self.pos, self.col) {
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
        if byte == b'\'' && self.prev_was_ident == HaskellFlag::No {
            match scan_tick_or_char(self.source, self.pos, self.col) {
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
    fn step_delims(&mut self, byte: u8) -> HsThStepOutcome {
        if self.style == HsThQuoteStyle::Typed {
            if self.bytes.get(self.pos..self.pos.saturating_add(3_usize)) == Some(b"[||") {
                self.quote_depth = self.quote_depth.saturating_add(1_u32);
                self.pos = self.pos.saturating_add(3_usize);
                self.col = self.col.saturating_add(3_u32);
                self.prev_was_ident = HaskellFlag::No;
                return HsThStepOutcome::Continue;
            }
            if self.bytes.get(self.pos..self.pos.saturating_add(3_usize)) == Some(b"||]") {
                self.quote_depth = self.quote_depth.saturating_sub(1_u32);
                self.pos = self.pos.saturating_add(3_usize);
                self.col = self.col.saturating_add(3_u32);
                self.prev_was_ident = HaskellFlag::No;
                if self.quote_depth == 0_u32 {
                    return HsThStepOutcome::Finish(HsBracketQuoteScan::Quote(HsLitScan {
                        end: self.pos,
                        col: self.col,
                        kind: HaskellLexKind::ThTypedQuote,
                        flags: 0_u8,
                    }));
                }
                return HsThStepOutcome::Continue;
            }
        } else {
            if self.bytes.get(self.pos..self.pos.saturating_add(2_usize)) == Some(b"[|") {
                self.quote_depth = self.quote_depth.saturating_add(1_u32);
                self.pos = self.pos.saturating_add(2_usize);
                self.col = self.col.saturating_add(2_u32);
                self.prev_was_ident = HaskellFlag::No;
                return HsThStepOutcome::Continue;
            }
            if byte == b'['
                && self
                    .bytes
                    .get(self.pos.saturating_add(1_usize))
                    .is_some_and(|&tag| matches!(tag, b'e' | b'p' | b't' | b'd'))
                && self.bytes.get(self.pos.saturating_add(2_usize)) == Some(&b'|')
            {
                self.quote_depth = self.quote_depth.saturating_add(1_u32);
                self.pos = self.pos.saturating_add(3_usize);
                self.col = self.col.saturating_add(3_u32);
                self.prev_was_ident = HaskellFlag::No;
                return HsThStepOutcome::Continue;
            }
            if self.bytes.get(self.pos..self.pos.saturating_add(2_usize)) == Some(b"|]") {
                self.quote_depth = self.quote_depth.saturating_sub(1_u32);
                self.pos = self.pos.saturating_add(2_usize);
                self.col = self.col.saturating_add(2_u32);
                self.prev_was_ident = HaskellFlag::No;
                if self.quote_depth == 0_u32 {
                    return HsThStepOutcome::Finish(HsBracketQuoteScan::Quote(HsLitScan {
                        end: self.pos,
                        col: self.col,
                        kind: HaskellLexKind::ThQuote,
                        flags: 0_u8,
                    }));
                }
                return HsThStepOutcome::Continue;
            }
            if self.abort_mode == HsBracketAbort::AbortOnUnmatchedRBracket {
                if byte == b'[' {
                    self.bracket_depth = self.bracket_depth.saturating_add(1_u32);
                } else if byte == b']' {
                    if self.bracket_depth == 0_u32 && self.quote_depth == 1_u32 {
                        return HsThStepOutcome::Finish(HsBracketQuoteScan::PlainBracket);
                    }
                    self.bracket_depth = self.bracket_depth.saturating_sub(1_u32);
                } else {
                    // Ordinary byte inside auto-disambiguated body.
                }
            }
        }
        self.prev_was_ident = is_ascii_ident_cont(byte);
        (self.pos, self.col) = advance_one_step(self.source, self.bytes, self.pos, self.col);
        HsThStepOutcome::Continue
    }
}

/// Detect and scan `[||...||]`, `[|...|]`, `[e|...|]`, `[p|...|]`, `[t|...|]`, `[d|...|]`,
/// or `[quoter|...|]`, disambiguating compact list comprehensions `[x|x <- xs]` cleanly.
pub(crate) fn try_scan_bracket_quote(
    source: &str,
    start: usize,
    col: u32,
    qq_ext: HsExtState,
    th_ext: HsExtState,
) -> Result<HsBracketQuoteScan, ParseError> {
    let bytes = source.as_bytes();
    let after_open = start.saturating_add(1_usize);

    if bytes.get(after_open..after_open.saturating_add(2_usize)) == Some(b"||") {
        return scan_th_quote_body(
            source,
            start,
            after_open.saturating_add(2_usize),
            col.saturating_add(3_u32),
            HsThQuoteStyle::Typed,
            HsBracketAbort::Strict,
        );
    }

    if bytes.get(after_open) == Some(&b'|') {
        return scan_th_quote_body(
            source,
            start,
            after_open.saturating_add(1_usize),
            col.saturating_add(2_u32),
            HsThQuoteStyle::Untyped,
            HsBracketAbort::Strict,
        );
    }

    let mut cur = after_open;
    let Some(&first) = bytes.get(cur) else {
        return Ok(HsBracketQuoteScan::PlainBracket);
    };
    if !(first.is_ascii_alphabetic() || first == b'_') {
        return Ok(HsBracketQuoteScan::PlainBracket);
    }
    let mut saw_dot = HaskellFlag::No;
    let mut last_seg_start = cur;
    while let Some(&byte) = bytes.get(cur) {
        if is_ascii_ident_cont(byte) == HaskellFlag::Yes {
            cur = cur.saturating_add(1_usize);
        } else if byte == b'.' {
            saw_dot = HaskellFlag::Yes;
            cur = cur.saturating_add(1_usize);
            last_seg_start = cur;
        } else {
            break;
        }
    }
    if bytes.get(cur) != Some(&b'|') {
        return Ok(HsBracketQuoteScan::PlainBracket);
    }
    let Some(quoter) = source.get(after_open..cur) else {
        return Err(syntax_err(source, start, bytes.len()));
    };
    let Some(final_seg) = source.get(last_seg_start..cur) else {
        return Ok(HsBracketQuoteScan::PlainBracket);
    };
    let Some(&final_first) = final_seg.as_bytes().first() else {
        return Ok(HsBracketQuoteScan::PlainBracket);
    };
    if !(final_first.is_ascii_lowercase() || final_first == b'_') {
        return Ok(HsBracketQuoteScan::PlainBracket);
    }
    if classify_keyword(final_seg) != HaskellLexKind::VarId {
        return Ok(HsBracketQuoteScan::PlainBracket);
    }

    let is_th_tag = saw_dot == HaskellFlag::No && matches!(quoter, "e" | "p" | "t" | "d");
    let head_width = checked_u32(cur.saturating_add(1_usize).saturating_sub(start))?;
    let body_start = cur.saturating_add(1_usize);
    let body_col = col.saturating_add(head_width);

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

/// Advance one step (CRLF, ASCII byte, or UTF-8 scalar) updating `(pos, col)`.
#[inline]
fn advance_one_step(source: &str, bytes: &[u8], pos: usize, col: u32) -> (usize, u32) {
    let Some(&byte) = bytes.get(pos) else {
        return (pos, col);
    };
    if byte == b'\r' && bytes.get(pos.saturating_add(1_usize)) == Some(&b'\n') {
        return (pos.saturating_add(2_usize), 1_u32);
    }
    if byte < 0x80_u8 {
        return (pos.saturating_add(1_usize), advance_col_byte(col, byte));
    }
    if let Some(ch) = source.get(pos..).and_then(|rest| rest.chars().next()) {
        return (pos.saturating_add(ch.len_utf8()), col.saturating_add(1_u32));
    }
    (pos.saturating_add(1_usize), col.saturating_add(1_u32))
}

/// Run [`HsThQuoteScanner`] over one Template Haskell quotation body (`NP-19`).
fn scan_th_quote_body(
    source: &str,
    start: usize,
    pos: usize,
    col: u32,
    style: HsThQuoteStyle,
    abort_mode: HsBracketAbort,
) -> Result<HsBracketQuoteScan, ParseError> {
    let bytes = source.as_bytes();
    let mut scanner = HsThQuoteScanner {
        source,
        bytes,
        pos,
        col,
        quote_depth: 1_u32,
        bracket_depth: 0_u32,
        mode: HsQuoteBodyMode::Code,
        prev_was_ident: HaskellFlag::No,
        style,
        abort_mode,
    };
    while let Some(&byte) = scanner.bytes.get(scanner.pos) {
        if scanner.mode != HsQuoteBodyMode::Code {
            scanner.step_non_code(byte);
            continue;
        }
        if let HsThStepOutcome::Finish(result) = scanner.step_code(byte)? {
            return Ok(result);
        }
    }
    if abort_mode == HsBracketAbort::AbortOnUnmatchedRBracket {
        return Ok(HsBracketQuoteScan::PlainBracket);
    }
    Err(syntax_err(source, start, bytes.len()))
}

/// Scan a quasiquote body `[quoter| ... |]` strictly through closing `|]` (when `QuasiQuotes` is enabled).
fn scan_quasiquote_body_strict(
    source: &str,
    start: usize,
    mut pos: usize,
    mut cur_col: u32,
) -> Result<HsBracketQuoteScan, ParseError> {
    let bytes = source.as_bytes();
    while bytes.get(pos).is_some() {
        if bytes.get(pos..pos.saturating_add(2_usize)) == Some(b"|]") {
            pos = pos.saturating_add(2_usize);
            cur_col = cur_col.saturating_add(2_u32);
            return Ok(HsBracketQuoteScan::Quote(HsLitScan {
                end: pos,
                col: cur_col,
                kind: HaskellLexKind::Quasiquote,
                flags: 0_u8,
            }));
        }
        (pos, cur_col) = advance_one_step(source, bytes, pos, cur_col);
    }
    Err(syntax_err(source, start, bytes.len()))
}

/// Scan a quasiquote candidate in `Auto` mode (no explicit `QuasiQuotes` pragma), aborting back to
/// `PlainBracket` if an unmatched `]` closes a compact Haskell 2010 list comprehension before `|]`.
fn scan_quasiquote_body_auto(source: &str, mut pos: usize, mut cur_col: u32) -> HsBracketQuoteScan {
    let bytes = source.as_bytes();
    let mut bracket_depth = 0_u32;
    let mut prev_was_ident = HaskellFlag::No;
    while let Some(&byte) = bytes.get(pos) {
        if bytes.get(pos..pos.saturating_add(2_usize)) == Some(b"|]") {
            pos = pos.saturating_add(2_usize);
            cur_col = cur_col.saturating_add(2_u32);
            return HsBracketQuoteScan::Quote(HsLitScan {
                end: pos,
                col: cur_col,
                kind: HaskellLexKind::Quasiquote,
                flags: 0_u8,
            });
        }
        if byte == b'"' {
            if let Ok(scan) = scan_string(source, pos, cur_col) {
                pos = scan.end;
                cur_col = scan.col;
                prev_was_ident = HaskellFlag::No;
                continue;
            }
            pos = pos.saturating_add(1_usize);
            cur_col = cur_col.saturating_add(1_u32);
            prev_was_ident = HaskellFlag::No;
            continue;
        }
        if byte == b'\'' && prev_was_ident == HaskellFlag::No {
            match scan_tick_or_char(source, pos, cur_col) {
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
            bracket_depth = bracket_depth.saturating_add(1_u32);
        } else if byte == b']' {
            if bracket_depth == 0_u32 {
                return HsBracketQuoteScan::PlainBracket;
            }
            bracket_depth = bracket_depth.saturating_sub(1_u32);
        } else {
            // Ordinary quasiquote body byte.
        }
        prev_was_ident = is_ascii_ident_cont(byte);
        (pos, cur_col) = advance_one_step(source, bytes, pos, cur_col);
    }
    HsBracketQuoteScan::PlainBracket
}
