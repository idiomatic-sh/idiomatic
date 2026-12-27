//! Helper scanners for Haskell comments, pragmas, CPP lines, identifiers, and operators.

use crate::arena::checked_u32;
use crate::constants::{TOK_LINE_START, TOK_NO_SPACE_BEFORE};
use crate::fields::{HaskellCommentKind, HaskellCommentSpan};
use crate::lex_tokens::{HaskellLexKind, HaskellLexToken};
use crate::lexer::{classify_keyword, classify_symbol, is_ascii_ident_cont, is_unicode_symbol};
use crate::lexer_lit::{advance_col_byte, is_newline_byte, syntax_err};
use crate::lexer_quote::HsExtState;
use crate::parser::HaskellParserStorage;
use crate::syntax::{HaskellFlag, HaskellWhitespacePresence};
use crate::tokens::{HaskellTokenKind, HaskellTokenMask};
use ryo_parser::{ParseError, SourceOffset};

/// Mutable lexer cursor state passed across modular scanning helpers (single `&mut` parameter).
pub(crate) struct HsLexCursor<'a> {
    /// Full UTF-8 source text.
    pub(crate) source: &'a str,
    /// Raw UTF-8 bytes of `source`.
    pub(crate) bytes: &'a [u8],
    /// Current byte offset.
    pub(crate) pos: usize,
    /// Current 1-based visual column (tabs expanded to multiples of 8).
    pub(crate) col: u32,
    /// Raised when the next token begins a new line.
    pub(crate) at_line_start: HaskellFlag,
    /// Raised when whitespace or trivia preceded the current position.
    pub(crate) had_gap: HaskellFlag,
    /// Nesting depth of open `(# ... #)` unboxed tuple/sum delimiters.
    pub(crate) unboxed_depth: u32,
    /// `QuasiQuotes` extension state updated from `LANGUAGE` / `OPTIONS_GHC` pragmas.
    pub(crate) quasiquotes_ext: HsExtState,
    /// `TemplateHaskell` / `TemplateHaskellQuotes` extension state updated from pragmas.
    pub(crate) th_quotes_ext: HsExtState,
    /// Accumulated lexical token-kind bitmask.
    pub(crate) tokens_mask: HaskellTokenMask,
    /// Whether any whitespace or UTF-8 BOM was encountered.
    pub(crate) whitespace: HaskellWhitespacePresence,
    /// Destination worker-local parser buffers.
    pub(crate) storage: &'a mut HaskellParserStorage,
}

impl HsLexCursor<'_> {
    /// Pack active line-start and no-space flags for a token starting at `self.pos`.
    #[inline]
    pub(crate) const fn current_flags(&self) -> u8 {
        let mut flags = 0_u8;
        if matches!(self.at_line_start, HaskellFlag::Yes) {
            flags |= TOK_LINE_START;
        }
        if matches!(self.had_gap, HaskellFlag::No) {
            flags |= TOK_NO_SPACE_BEFORE;
        }
        flags
    }

    /// Push one token into `storage.tokens` and record its vocabulary kind in `tokens_mask`.
    #[inline]
    pub(crate) fn push_token(
        &mut self,
        start: usize,
        end: usize,
        start_col: u32,
        kind: HaskellLexKind,
        flags: u8,
    ) -> Result<(), ParseError> {
        self.storage.tokens.push(HaskellLexToken {
            start: SourceOffset::from(checked_u32(start)?),
            end: SourceOffset::from(checked_u32(end)?),
            col: start_col,
            kind,
            flags,
        });
        self.tokens_mask.insert(kind.to_token_kind());
        self.at_line_start = HaskellFlag::No;
        self.had_gap = HaskellFlag::No;
        Ok(())
    }

    /// Consume ASCII whitespace starting at `self.pos` (treating CRLF, CR, LF, and FF as layout newlines).
    pub(crate) fn skip_ascii_whitespace(&mut self) {
        self.had_gap = HaskellFlag::Yes;
        self.whitespace = HaskellWhitespacePresence::Present;
        while let Some(&byte) = self.bytes.get(self.pos) {
            if byte == b'\r' && self.bytes.get(self.pos.saturating_add(1_usize)) == Some(&b'\n') {
                self.at_line_start = HaskellFlag::Yes;
                self.col = 1_u32;
                self.pos = self.pos.saturating_add(2_usize);
                continue;
            }
            if matches!(byte, b' ' | b'\t' | b'\n' | b'\r' | 0x0b_u8 | 0x0c_u8) {
                if is_newline_byte(byte) == HaskellFlag::Yes {
                    self.at_line_start = HaskellFlag::Yes;
                }
                self.col = advance_col_byte(self.col, byte);
                self.pos = self.pos.saturating_add(1_usize);
            } else {
                break;
            }
        }
    }

    /// Try to scan a Haskell line comment `-- ...` (2+ dashes followed by non-symbol or EOF).
    pub(crate) fn try_scan_line_comment(&mut self) -> Result<HaskellFlag, ParseError> {
        if self.bytes.get(self.pos.saturating_add(1_usize)) != Some(&b'-') {
            return Ok(HaskellFlag::No);
        }
        let mut dash_end = self.pos.saturating_add(2_usize);
        while self.bytes.get(dash_end) == Some(&b'-') {
            dash_end = dash_end.saturating_add(1_usize);
        }
        let next_is_sym = match self
            .source
            .get(dash_end..)
            .and_then(|rest| rest.chars().next())
        {
            Some(ch) => is_unicode_symbol(ch),
            None => HaskellFlag::No,
        };
        if next_is_sym == HaskellFlag::Yes {
            return Ok(HaskellFlag::No);
        }
        let start = self.pos;
        let mut end = dash_end;
        while let Some(&byte) = self.bytes.get(end) {
            if is_newline_byte(byte) == HaskellFlag::Yes {
                break;
            }
            end = end.saturating_add(1_usize);
        }
        let Some(comment_body) = self.source.get(dash_end..end) else {
            return Err(syntax_err(self.source, start, self.bytes.len()));
        };
        let rest = comment_body.trim_start();
        let kind = if rest.starts_with('|') || rest.starts_with('^') {
            self.tokens_mask.insert(HaskellTokenKind::Haddock);
            HaskellCommentKind::Haddock
        } else {
            self.tokens_mask.insert(HaskellTokenKind::Comment);
            HaskellCommentKind::Comment
        };
        self.storage.comment_spans.push(HaskellCommentSpan {
            start: SourceOffset::from(checked_u32(start)?),
            end: SourceOffset::from(checked_u32(end)?),
            kind,
        });
        let width = checked_u32(end.saturating_sub(start))?;
        self.col = self.col.saturating_add(width);
        self.pos = end;
        self.had_gap = HaskellFlag::Yes;
        Ok(HaskellFlag::Yes)
    }

    /// Scan a nested block comment `{- ... -}` (strictly iterative nesting counter) or GHC pragma `{-# ... #-}`.
    pub(crate) fn scan_block_comment_or_pragma(&mut self) -> Result<(), ParseError> {
        let start = self.pos;
        let start_col = self.col;
        let flags = self.current_flags();
        let third = self.bytes.get(start.saturating_add(2_usize)).copied();
        let is_pragma = if third == Some(b'#') {
            HaskellFlag::Yes
        } else {
            HaskellFlag::No
        };
        let is_haddock = if is_pragma == HaskellFlag::No && matches!(third, Some(b'|' | b'^')) {
            HaskellFlag::Yes
        } else {
            HaskellFlag::No
        };
        self.pos = self.pos.saturating_add(2_usize);
        self.col = self.col.saturating_add(2_u32);
        let mut depth = 1_u32;
        while depth > 0_u32 {
            let Some(&byte) = self.bytes.get(self.pos) else {
                break;
            };
            if byte == b'{' && self.bytes.get(self.pos.saturating_add(1_usize)) == Some(&b'-') {
                depth = depth.saturating_add(1_u32);
                self.pos = self.pos.saturating_add(2_usize);
                self.col = self.col.saturating_add(2_u32);
                continue;
            }
            if byte == b'-' && self.bytes.get(self.pos.saturating_add(1_usize)) == Some(&b'}') {
                depth = depth.saturating_sub(1_u32);
                self.pos = self.pos.saturating_add(2_usize);
                self.col = self.col.saturating_add(2_u32);
                continue;
            }
            if byte == b'\r' && self.bytes.get(self.pos.saturating_add(1_usize)) == Some(&b'\n') {
                self.at_line_start = HaskellFlag::Yes;
                self.col = 1_u32;
                self.pos = self.pos.saturating_add(2_usize);
                continue;
            }
            if is_newline_byte(byte) == HaskellFlag::Yes {
                self.at_line_start = HaskellFlag::Yes;
            }
            if byte < 0x80_u8 {
                self.col = advance_col_byte(self.col, byte);
                self.pos = self.pos.saturating_add(1_usize);
            } else if let Some(ch) = self
                .source
                .get(self.pos..)
                .and_then(|rest| rest.chars().next())
            {
                self.col = self.col.saturating_add(1_u32);
                self.pos = self.pos.saturating_add(ch.len_utf8());
            } else {
                break;
            }
        }
        if depth != 0_u32 {
            return Err(syntax_err(self.source, start, self.bytes.len()));
        }
        let start_off = SourceOffset::from(checked_u32(start)?);
        let end_off = SourceOffset::from(checked_u32(self.pos)?);
        if is_pragma == HaskellFlag::Yes {
            if let Some(pragma_text) = self.source.get(start..self.pos) {
                self.update_pragma_extensions(pragma_text);
            }
            self.storage.comment_spans.push(HaskellCommentSpan {
                start: start_off,
                end: end_off,
                kind: HaskellCommentKind::Pragma,
            });
            self.push_token(start, self.pos, start_col, HaskellLexKind::Pragma, flags)?;
        } else {
            let ckind = if is_haddock == HaskellFlag::Yes {
                self.tokens_mask.insert(HaskellTokenKind::Haddock);
                HaskellCommentKind::Haddock
            } else {
                self.tokens_mask.insert(HaskellTokenKind::Comment);
                HaskellCommentKind::Comment
            };
            self.storage.comment_spans.push(HaskellCommentSpan {
                start: start_off,
                end: end_off,
                kind: ckind,
            });
            self.had_gap = HaskellFlag::Yes;
        }
        Ok(())
    }

    /// Update lexer extension context (`QuasiQuotes`, `TemplateHaskell`) from a scanned pragma.
    fn update_pragma_extensions(&mut self, pragma_text: &str) {
        let Some(inner) = pragma_text
            .strip_prefix("{-#")
            .and_then(|rest| rest.strip_suffix("#-}"))
        else {
            return;
        };
        let trimmed = inner.trim();
        let mut parts = trimmed.split_whitespace();
        let Some(head) = parts.next() else {
            return;
        };
        if head.eq_ignore_ascii_case("LANGUAGE") {
            if let Some(rest) = trimmed.get(head.len()..) {
                for ext in rest.split(|ch: char| ch == ',' || ch.is_whitespace()) {
                    match ext {
                        "QuasiQuotes" => self.quasiquotes_ext = HsExtState::Enabled,
                        "NoQuasiQuotes" => self.quasiquotes_ext = HsExtState::Disabled,
                        "TemplateHaskell" | "TemplateHaskellQuotes" => {
                            self.th_quotes_ext = HsExtState::Enabled;
                        }
                        "NoTemplateHaskell" | "NoTemplateHaskellQuotes" => {
                            self.th_quotes_ext = HsExtState::Disabled;
                        }
                        _ => {}
                    }
                }
            }
        } else if head.eq_ignore_ascii_case("OPTIONS_GHC") || head.eq_ignore_ascii_case("OPTIONS") {
            for flag in parts {
                match flag {
                    "-XQuasiQuotes" => self.quasiquotes_ext = HsExtState::Enabled,
                    "-XNoQuasiQuotes" => self.quasiquotes_ext = HsExtState::Disabled,
                    "-XTemplateHaskell" | "-XTemplateHaskellQuotes" => {
                        self.th_quotes_ext = HsExtState::Enabled;
                    }
                    "-XNoTemplateHaskell" | "-XNoTemplateHaskellQuotes" => {
                        self.th_quotes_ext = HsExtState::Disabled;
                    }
                    _ => {}
                }
            }
        } else {
            // Other pragma kinds do not alter lexical quotation rules.
        }
    }

    /// Scan a CPP directive line starting at column 1, handling backslash line continuations.
    pub(crate) fn scan_cpp_line(&mut self) -> Result<(), ParseError> {
        let start = self.pos;
        while let Some(&byte) = self.bytes.get(self.pos) {
            if is_newline_byte(byte) == HaskellFlag::Yes {
                let prev_bs = self.pos > start
                    && self.bytes.get(self.pos.saturating_sub(1_usize)) == Some(&b'\\');
                if prev_bs {
                    if byte == b'\r'
                        && self.bytes.get(self.pos.saturating_add(1_usize)) == Some(&b'\n')
                    {
                        self.pos = self.pos.saturating_add(2_usize);
                    } else {
                        self.pos = self.pos.saturating_add(1_usize);
                    }
                    continue;
                }
                break;
            }
            self.pos = self.pos.saturating_add(1_usize);
        }
        self.storage.comment_spans.push(HaskellCommentSpan {
            start: SourceOffset::from(checked_u32(start)?),
            end: SourceOffset::from(checked_u32(self.pos)?),
            kind: HaskellCommentKind::Cpp,
        });
        self.tokens_mask.insert(HaskellTokenKind::Cpp);
        self.col = 1_u32;
        self.at_line_start = HaskellFlag::Yes;
        self.had_gap = HaskellFlag::Yes;
        Ok(())
    }

    /// Scan an ASCII lowercase/underscore keyword or `VarId` with optional `MagicHash`.
    pub(crate) fn scan_ascii_var_ident(&mut self) -> Result<(), ParseError> {
        let start = self.pos;
        let start_col = self.col;
        let flags = self.current_flags();
        let width = self.advance_ascii_ident_body();
        let Some(text) = self.source.get(start..self.pos) else {
            return Err(syntax_err(self.source, start, self.bytes.len()));
        };
        let kind = classify_keyword(text);
        self.push_token(start, self.pos, start_col, kind, flags)?;
        self.col = start_col.saturating_add(width);
        Ok(())
    }

    /// Scan an ASCII uppercase constructor `ConId` with optional `MagicHash`.
    pub(crate) fn scan_ascii_con_ident(&mut self) -> Result<(), ParseError> {
        let start = self.pos;
        let start_col = self.col;
        let flags = self.current_flags();
        let width = self.advance_ascii_ident_body();
        self.push_token(start, self.pos, start_col, HaskellLexKind::ConId, flags)?;
        self.col = start_col.saturating_add(width);
        Ok(())
    }

    /// Advance past the body and optional `MagicHash` suffix of an ASCII-start identifier, returning column width.
    fn advance_ascii_ident_body(&mut self) -> u32 {
        self.pos = self.pos.saturating_add(1_usize);
        let mut width = 1_u32;
        while let Some(&nb) = self.bytes.get(self.pos) {
            if is_ascii_ident_cont(nb) == HaskellFlag::Yes {
                self.pos = self.pos.saturating_add(1_usize);
                width = width.saturating_add(1_u32);
            } else if nb >= 0x80_u8
                && let Some(ch) = self
                    .source
                    .get(self.pos..)
                    .and_then(|rest| rest.chars().next())
                && ch.is_alphanumeric()
            {
                self.pos = self.pos.saturating_add(ch.len_utf8());
                width = width.saturating_add(1_u32);
            } else {
                break;
            }
        }
        if self.bytes.get(self.pos) == Some(&b'#')
            && !(self.unboxed_depth > 0_u32
                && self.bytes.get(self.pos.saturating_add(1_usize)) == Some(&b')'))
        {
            self.pos = self.pos.saturating_add(1_usize);
            width = width.saturating_add(1_u32);
            if self.bytes.get(self.pos) == Some(&b'#')
                && !(self.unboxed_depth > 0_u32
                    && self.bytes.get(self.pos.saturating_add(1_usize)) == Some(&b')'))
            {
                self.pos = self.pos.saturating_add(1_usize);
                width = width.saturating_add(1_u32);
            }
        }
        width
    }

    /// Scan symbol continuation across unified ASCII and Unicode symbolic operator characters (`NP-34`).
    fn scan_symbol_continuation(&mut self, mut chars_count: u32) -> u32 {
        while let Some(nc) = self
            .source
            .get(self.pos..)
            .and_then(|rest| rest.chars().next())
        {
            if self.unboxed_depth > 0_u32
                && nc == '#'
                && self.bytes.get(self.pos.saturating_add(1_usize)) == Some(&b')')
            {
                break;
            }
            if is_unicode_symbol(nc) == HaskellFlag::Yes {
                self.pos = self.pos.saturating_add(nc.len_utf8());
                chars_count = chars_count.saturating_add(1_u32);
            } else {
                break;
            }
        }
        chars_count
    }

    /// Scan an ASCII-leading symbolic operator (handling mixed ASCII+Unicode symbols, qualified dots, and `#)`).
    pub(crate) fn scan_ascii_symbol(&mut self, first_byte: u8) -> Result<(), ParseError> {
        let start = self.pos;
        let start_col = self.col;
        let flags = self.current_flags();
        if first_byte == b'.'
            && self.had_gap == HaskellFlag::No
            && self
                .storage
                .tokens
                .last()
                .is_some_and(|prev| prev.kind == HaskellLexKind::ConId)
            && self
                .bytes
                .get(self.pos.saturating_add(1_usize))
                .is_some_and(|&nb| !matches!(nb, b' ' | b'\t' | b'\n' | b'\r' | 0x0b_u8 | 0x0c_u8))
            && !(self.bytes.get(self.pos.saturating_add(1_usize)) == Some(&b'.')
                && self
                    .bytes
                    .get(self.pos.saturating_add(2_usize))
                    .is_some_and(|&nb| nb == b']' || nb.is_ascii_alphanumeric()))
        {
            self.pos = self.pos.saturating_add(1_usize);
            self.push_token(start, self.pos, start_col, HaskellLexKind::Dot, flags)?;
            self.col = start_col.saturating_add(1_u32);
            return Ok(());
        }
        self.pos = self.pos.saturating_add(1_usize);
        let chars_count = self.scan_symbol_continuation(1_u32);
        let Some(text) = self.source.get(start..self.pos) else {
            return Err(syntax_err(self.source, start, self.bytes.len()));
        };
        let kind = classify_symbol(text);
        self.push_token(start, self.pos, start_col, kind, flags)?;
        self.col = start_col.saturating_add(chars_count);
        Ok(())
    }

    /// Scan one non-ASCII UTF-8 token (Unicode whitespace, identifier, or symbol).
    pub(crate) fn scan_unicode_token(&mut self) -> Result<(), ParseError> {
        let start = self.pos;
        let start_col = self.col;
        let flags = self.current_flags();
        let Some(ch) = self
            .source
            .get(self.pos..)
            .and_then(|rest| rest.chars().next())
        else {
            return Err(syntax_err(
                self.source,
                self.pos,
                self.pos.saturating_add(1_usize),
            ));
        };
        if ch.is_whitespace() {
            self.had_gap = HaskellFlag::Yes;
            self.whitespace = HaskellWhitespacePresence::Present;
            self.pos = self.pos.saturating_add(ch.len_utf8());
            self.col = self.col.saturating_add(1_u32);
            return Ok(());
        }
        if ch.is_uppercase() || ch.is_lowercase() || ch.is_alphabetic() {
            let kind = if ch.is_uppercase() {
                HaskellLexKind::ConId
            } else {
                HaskellLexKind::VarId
            };
            self.pos = self.pos.saturating_add(ch.len_utf8());
            let mut chars_count = 1_u32;
            while let Some(nc) = self
                .source
                .get(self.pos..)
                .and_then(|rest| rest.chars().next())
            {
                if nc.is_alphanumeric() || nc == '_' || nc == '\'' {
                    self.pos = self.pos.saturating_add(nc.len_utf8());
                    chars_count = chars_count.saturating_add(1_u32);
                } else {
                    break;
                }
            }
            self.push_token(start, self.pos, start_col, kind, flags)?;
            self.col = start_col.saturating_add(chars_count);
            return Ok(());
        }
        if is_unicode_symbol(ch) == HaskellFlag::Yes {
            self.pos = self.pos.saturating_add(ch.len_utf8());
            let chars_count = self.scan_symbol_continuation(1_u32);
            let Some(text) = self.source.get(start..self.pos) else {
                return Err(syntax_err(self.source, start, self.bytes.len()));
            };
            let kind = classify_symbol(text);
            self.push_token(start, self.pos, start_col, kind, flags)?;
            self.col = start_col.saturating_add(chars_count);
            return Ok(());
        }
        Err(syntax_err(
            self.source,
            self.pos,
            self.pos.saturating_add(ch.len_utf8()),
        ))
    }
}
