//! Helper scanners for Haskell comments, pragmas, CPP lines, identifiers, and operators.

use crate::arena;
use crate::constants::{
    HS_B_SHEBANG, HS_CPP_DEFINE, HS_CPP_ELIF, HS_CPP_ENDIF, HS_CPP_ERROR, HS_CPP_IFDEF,
    HS_CPP_IFNDEF, HS_CPP_INCLUDE, HS_CPP_LINE, HS_CPP_PRAGMA, HS_CPP_UNDEF, HS_CPP_WARNING,
    HS_EXT_NO_QQ, HS_EXT_NO_TH, HS_EXT_NO_TH_QUOTES, HS_EXT_QQ, HS_EXT_TH, HS_EXT_TH_QUOTES,
    HS_FLAG_NO_QQ, HS_FLAG_NO_TH, HS_FLAG_NO_TH_QUOTES, HS_FLAG_QQ, HS_FLAG_TH, HS_FLAG_TH_QUOTES,
    HS_KW_ELSE, HS_KW_IF, HS_PRAGMA_CLOSE, HS_PRAGMA_LANGUAGE, HS_PRAGMA_OPEN, HS_PRAGMA_OPTIONS,
    HS_PRAGMA_OPTIONS_GHC, TOK_LINE_START, TOK_NO_SPACE_BEFORE,
};
use crate::fields::{HaskellCommentKind, HaskellCommentSpan};
use crate::lex_tokens::{HaskellLexKind, HaskellLexToken};
use crate::lexer_classify;
use crate::lexer_lit;
use crate::lexer_quote::{self, HsBracketQuoteScan, HsExtState};
use crate::schema::{
    ColWidth, HaskellLexFlags, HsAsciiByte, HsBytePos, HsSourceBytes, HsSourceSlice,
    HsUnicodeScalar, NestDepth, VisualCol,
};
use crate::syntax::{HaskellFlag, HaskellWhitespacePresence};
use crate::tokens::{HaskellTokenKind, HaskellTokenMask};
use ryo_parser::ParseError;

/// Mutable lexer cursor state passed across modular scanning helpers (single `&mut` parameter).
pub(crate) struct HsLexCursor<'a> {
    /// Full UTF-8 source text.
    pub(crate) source: HsSourceSlice<'a>,
    /// Raw UTF-8 bytes of `source`.
    pub(crate) bytes: HsSourceBytes<'a>,
    /// Current byte offset.
    pub(crate) pos: HsBytePos,
    /// Current 1-based visual column (tabs expanded to multiples of 8).
    pub(crate) col: VisualCol,
    /// Raised when the next token begins a new line.
    pub(crate) at_line_start: HaskellFlag,
    /// Raised when whitespace or trivia preceded the current position.
    pub(crate) had_gap: HaskellFlag,
    /// Nesting depth of open `(# ... #)` unboxed tuple/sum delimiters.
    pub(crate) unboxed_depth: NestDepth,
    /// `QuasiQuotes` extension state updated from `LANGUAGE` / `OPTIONS_GHC` pragmas.
    pub(crate) quasiquotes_ext: HsExtState,
    /// `TemplateHaskell` / `TemplateHaskellQuotes` extension state updated from pragmas.
    pub(crate) th_quotes_ext: HsExtState,
    /// Accumulated lexical token-kind bitmask.
    pub(crate) tokens_mask: HaskellTokenMask,
    /// Whether any whitespace or UTF-8 BOM was encountered.
    pub(crate) whitespace: HaskellWhitespacePresence,
    /// Destination pre-lexed token buffer.
    pub(crate) tokens: &'a mut Vec<HaskellLexToken>,
    /// Destination comment, haddock, pragma, and CPP span buffer.
    pub(crate) comment_spans: &'a mut Vec<HaskellCommentSpan>,
}

impl HsLexCursor<'_> {
    /// Pack active line-start and no-space flags for a token starting at `self.pos`.
    #[inline]
    pub(crate) const fn current_flags(&self) -> HaskellLexFlags {
        let mut flags = 0_u8;
        if matches!(self.at_line_start, HaskellFlag::Yes) {
            flags |= TOK_LINE_START;
        }
        if matches!(self.had_gap, HaskellFlag::No) {
            flags |= TOK_NO_SPACE_BEFORE;
        }
        HaskellLexFlags(flags)
    }

    /// Push one token into `self.tokens` and record its vocabulary kind in `tokens_mask`.
    #[inline]
    pub(crate) fn push_token(
        &mut self,
        start: HsBytePos,
        end: HsBytePos,
        start_col: VisualCol,
        kind: HaskellLexKind,
        flags: HaskellLexFlags,
    ) -> Result<(), ParseError> {
        self.tokens.push(HaskellLexToken {
            start: arena::checked_source_offset(start)?,
            end: arena::checked_source_offset(end)?,
            col: start_col,
            kind,
            flags,
        });
        self.tokens_mask.insert(kind.to_token_kind());
        self.at_line_start = HaskellFlag::No;
        self.had_gap = HaskellFlag::No;
        Ok(())
    }

    /// Consume an optional leading `#!...` shebang line as a CPP trivia span.
    pub(crate) fn skip_shebang(&mut self) -> Result<(), ParseError> {
        if self.bytes.0.get(self.pos.0..self.pos.add_two().0) != Some(HS_B_SHEBANG) {
            return Ok(());
        }
        let start = self.pos;
        while self
            .bytes
            .0
            .get(self.pos.0)
            .is_some_and(|&byte| lexer_lit::is_newline_byte(HsAsciiByte(byte)) == HaskellFlag::No)
        {
            self.pos = self.pos.add_one();
        }
        self.comment_spans.push(HaskellCommentSpan {
            start: arena::checked_source_offset(start)?,
            end: arena::checked_source_offset(self.pos)?,
            kind: HaskellCommentKind::Cpp,
        });
        self.tokens_mask.insert(HaskellTokenKind::Cpp);
        self.had_gap = HaskellFlag::Yes;
        Ok(())
    }

    /// Consume ASCII whitespace starting at `self.pos` (treating CRLF, CR, LF, and FF as layout newlines).
    pub(crate) fn skip_ascii_whitespace(&mut self) {
        self.had_gap = HaskellFlag::Yes;
        self.whitespace = HaskellWhitespacePresence::Present;
        while let Some(&byte) = self.bytes.0.get(self.pos.0) {
            if byte == b'\r' && self.bytes.0.get(self.pos.add_one().0) == Some(&b'\n') {
                self.at_line_start = HaskellFlag::Yes;
                self.col = VisualCol::FIRST;
                self.pos = self.pos.add_two();
                continue;
            }
            if matches!(byte, b' ' | b'\t' | b'\n' | b'\r' | 0x0b_u8 | 0x0c_u8) {
                if lexer_lit::is_newline_byte(HsAsciiByte(byte)) == HaskellFlag::Yes {
                    self.at_line_start = HaskellFlag::Yes;
                }
                self.col = lexer_lit::advance_col_byte(self.col, HsAsciiByte(byte));
                self.pos = self.pos.add_one();
            } else {
                break;
            }
        }
    }

    /// Try to scan a Haskell line comment `-- ...` (2+ dashes followed by non-symbol or EOF).
    pub(crate) fn try_scan_line_comment(&mut self) -> Result<HaskellFlag, ParseError> {
        if self.bytes.0.get(self.pos.add_one().0) != Some(&b'-') {
            return Ok(HaskellFlag::No);
        }
        let mut dash_end = self.pos.add_two();
        while self.bytes.0.get(dash_end.0) == Some(&b'-') {
            dash_end = dash_end.add_one();
        }
        let next_is_sym = match self
            .source
            .0
            .get(dash_end.0..)
            .and_then(|rest| rest.chars().next())
        {
            Some(ch) => lexer_classify::is_unicode_symbol(HsUnicodeScalar(ch)),
            None => HaskellFlag::No,
        };
        if next_is_sym == HaskellFlag::Yes {
            return Ok(HaskellFlag::No);
        }
        let start = self.pos;
        let mut end = dash_end;
        while let Some(&byte) = self.bytes.0.get(end.0) {
            if lexer_lit::is_newline_byte(HsAsciiByte(byte)) == HaskellFlag::Yes {
                break;
            }
            end = end.add_one();
        }
        let Some(comment_body) = self.source.0.get(dash_end.0..end.0) else {
            return Err(lexer_lit::syntax_err(
                self.source,
                start,
                HsBytePos(self.bytes.0.len()),
            ));
        };
        let rest = comment_body.trim_start();
        let kind = if rest.starts_with('|') || rest.starts_with('^') {
            self.tokens_mask.insert(HaskellTokenKind::Haddock);
            HaskellCommentKind::Haddock
        } else {
            self.tokens_mask.insert(HaskellTokenKind::Comment);
            HaskellCommentKind::Comment
        };
        self.comment_spans.push(HaskellCommentSpan {
            start: arena::checked_source_offset(start)?,
            end: arena::checked_source_offset(end)?,
            kind,
        });
        let width = arena::checked_col_width(end.sub(start))?;
        self.col = self.col.add(VisualCol(width.0));
        self.pos = end;
        self.had_gap = HaskellFlag::Yes;
        Ok(HaskellFlag::Yes)
    }

    /// Scan a nested block comment `{- ... -}` (strictly iterative nesting counter) or GHC pragma `{-# ... #-}`.
    pub(crate) fn scan_block_comment_or_pragma(&mut self) -> Result<(), ParseError> {
        let start = self.pos;
        let start_col = self.col;
        let flags = self.current_flags();
        let third = self.bytes.0.get(start.add_two().0).copied();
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
        self.pos = self.pos.add_two();
        self.col = self.col.add_two();
        let mut depth = NestDepth::ONE;
        while depth.0 > 0_u32 {
            let Some(&byte) = self.bytes.0.get(self.pos.0) else {
                break;
            };
            if byte == b'{' && self.bytes.0.get(self.pos.add_one().0) == Some(&b'-') {
                depth = depth.inc();
                self.pos = self.pos.add_two();
                self.col = self.col.add_two();
                continue;
            }
            if byte == b'-' && self.bytes.0.get(self.pos.add_one().0) == Some(&b'}') {
                depth = depth.dec();
                self.pos = self.pos.add_two();
                self.col = self.col.add_two();
                continue;
            }
            if byte == b'\r' && self.bytes.0.get(self.pos.add_one().0) == Some(&b'\n') {
                self.at_line_start = HaskellFlag::Yes;
                self.col = VisualCol::FIRST;
                self.pos = self.pos.add_two();
                continue;
            }
            if lexer_lit::is_newline_byte(HsAsciiByte(byte)) == HaskellFlag::Yes {
                self.at_line_start = HaskellFlag::Yes;
            }
            if byte < 0x80_u8 {
                self.col = lexer_lit::advance_col_byte(self.col, HsAsciiByte(byte));
                self.pos = self.pos.add_one();
            } else if let Some(ch) = self
                .source
                .0
                .get(self.pos.0..)
                .and_then(|rest| rest.chars().next())
            {
                self.col = self.col.add_one();
                self.pos = self.pos.add(HsBytePos(ch.len_utf8()));
            } else {
                break;
            }
        }
        if depth != NestDepth::ZERO {
            return Err(lexer_lit::syntax_err(
                self.source,
                start,
                HsBytePos(self.bytes.0.len()),
            ));
        }
        let start_off = arena::checked_source_offset(start)?;
        let end_off = arena::checked_source_offset(self.pos)?;
        if is_pragma == HaskellFlag::Yes {
            if let Some(pragma_text) = self.source.0.get(start.0..self.pos.0) {
                self.update_pragma_extensions(HsSourceSlice(pragma_text));
            }
            self.comment_spans.push(HaskellCommentSpan {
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
            self.comment_spans.push(HaskellCommentSpan {
                start: start_off,
                end: end_off,
                kind: ckind,
            });
            self.had_gap = HaskellFlag::Yes;
        }
        Ok(())
    }

    /// Update lexer extension context (`QuasiQuotes`, `TemplateHaskell`) from a scanned pragma.
    fn update_pragma_extensions(&mut self, pragma_text: HsSourceSlice<'_>) {
        let Some(inner) = pragma_text
            .0
            .strip_prefix(HS_PRAGMA_OPEN)
            .and_then(|rest| rest.strip_suffix(HS_PRAGMA_CLOSE))
        else {
            return;
        };
        let trimmed = inner.trim();
        let mut parts = trimmed.split_whitespace();
        let Some(head) = parts.next() else {
            return;
        };
        if head.eq_ignore_ascii_case(HS_PRAGMA_LANGUAGE) {
            if let Some(rest) = trimmed.get(head.len()..) {
                for ext in rest.split([',', ' ', '\t', '\r', '\n']) {
                    match ext {
                        HS_EXT_QQ => self.quasiquotes_ext = HsExtState::Enabled,
                        HS_EXT_NO_QQ => self.quasiquotes_ext = HsExtState::Disabled,
                        HS_EXT_TH | HS_EXT_TH_QUOTES => {
                            self.th_quotes_ext = HsExtState::Enabled;
                        }
                        HS_EXT_NO_TH | HS_EXT_NO_TH_QUOTES => {
                            self.th_quotes_ext = HsExtState::Disabled;
                        }
                        _ => {}
                    }
                }
            }
        } else if head.eq_ignore_ascii_case(HS_PRAGMA_OPTIONS_GHC)
            || head.eq_ignore_ascii_case(HS_PRAGMA_OPTIONS)
        {
            for flag in parts {
                match flag {
                    HS_FLAG_QQ => self.quasiquotes_ext = HsExtState::Enabled,
                    HS_FLAG_NO_QQ => self.quasiquotes_ext = HsExtState::Disabled,
                    HS_FLAG_TH | HS_FLAG_TH_QUOTES => {
                        self.th_quotes_ext = HsExtState::Enabled;
                    }
                    HS_FLAG_NO_TH | HS_FLAG_NO_TH_QUOTES => {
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
        while let Some(&byte) = self.bytes.0.get(self.pos.0) {
            if lexer_lit::is_newline_byte(HsAsciiByte(byte)) == HaskellFlag::Yes {
                let prev_bs = self.pos.0 > start.0
                    && self.bytes.0.get(self.pos.sub(HsBytePos(1_usize)).0) == Some(&b'\\');
                if prev_bs {
                    if byte == b'\r' && self.bytes.0.get(self.pos.add_one().0) == Some(&b'\n') {
                        self.pos = self.pos.add_two();
                    } else {
                        self.pos = self.pos.add_one();
                    }
                    continue;
                }
                break;
            }
            self.pos = self.pos.add_one();
        }
        self.comment_spans.push(HaskellCommentSpan {
            start: arena::checked_source_offset(start)?,
            end: arena::checked_source_offset(self.pos)?,
            kind: HaskellCommentKind::Cpp,
        });
        self.tokens_mask.insert(HaskellTokenKind::Cpp);
        self.col = VisualCol::FIRST;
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
        let Some(text) = self.source.0.get(start.0..self.pos.0) else {
            return Err(lexer_lit::syntax_err(
                self.source,
                start,
                HsBytePos(self.bytes.0.len()),
            ));
        };
        let kind = lexer_classify::classify_keyword(HsSourceSlice(text));
        self.push_token(start, self.pos, start_col, kind, flags)?;
        self.col = start_col.add(VisualCol(width.0));
        Ok(())
    }

    /// Scan an ASCII uppercase constructor `ConId` with optional `MagicHash`.
    pub(crate) fn scan_ascii_con_ident(&mut self) -> Result<(), ParseError> {
        let start = self.pos;
        let start_col = self.col;
        let flags = self.current_flags();
        let width = self.advance_ascii_ident_body();
        self.push_token(start, self.pos, start_col, HaskellLexKind::ConId, flags)?;
        self.col = start_col.add(VisualCol(width.0));
        Ok(())
    }

    /// Advance past the body and optional `MagicHash` suffix of an ASCII-start identifier, returning column width.
    fn advance_ascii_ident_body(&mut self) -> ColWidth {
        self.pos = self.pos.add_one();
        let mut width = 1_u32;
        while let Some(&nb) = self.bytes.0.get(self.pos.0) {
            if lexer_classify::is_ascii_ident_cont(HsAsciiByte(nb)) == HaskellFlag::Yes {
                self.pos = self.pos.add_one();
                width = width.saturating_add(1_u32);
            } else if nb >= 0x80_u8
                && let Some(ch) = self
                    .source
                    .0
                    .get(self.pos.0..)
                    .and_then(|rest| rest.chars().next())
                && ch.is_alphanumeric()
            {
                self.pos = self.pos.add(HsBytePos(ch.len_utf8()));
                width = width.saturating_add(1_u32);
            } else {
                break;
            }
        }
        if self.bytes.0.get(self.pos.0) == Some(&b'#')
            && !(self.unboxed_depth.0 > 0_u32
                && self.bytes.0.get(self.pos.add_one().0) == Some(&b')'))
        {
            self.pos = self.pos.add_one();
            width = width.saturating_add(1_u32);
            if self.bytes.0.get(self.pos.0) == Some(&b'#')
                && !(self.unboxed_depth.0 > 0_u32
                    && self.bytes.0.get(self.pos.add_one().0) == Some(&b')'))
            {
                self.pos = self.pos.add_one();
                width = width.saturating_add(1_u32);
            }
        }
        ColWidth(width)
    }

    /// Scan symbol continuation across unified ASCII and Unicode symbolic operator characters (`NP-34`).
    fn scan_symbol_continuation(&mut self, mut chars_count: ColWidth) -> ColWidth {
        while let Some(nc) = self
            .source
            .0
            .get(self.pos.0..)
            .and_then(|rest| rest.chars().next())
        {
            if self.unboxed_depth.0 > 0_u32
                && nc == '#'
                && self.bytes.0.get(self.pos.add_one().0) == Some(&b')')
            {
                break;
            }
            if lexer_classify::is_unicode_symbol(HsUnicodeScalar(nc)) == HaskellFlag::Yes {
                self.pos = self.pos.add(HsBytePos(nc.len_utf8()));
                chars_count = ColWidth(chars_count.0.saturating_add(1_u32));
            } else {
                break;
            }
        }
        chars_count
    }

    /// Scan an ASCII-leading symbolic operator (handling mixed ASCII+Unicode symbols, qualified dots, and `#)`).
    pub(crate) fn scan_ascii_symbol(&mut self, first_byte: HsAsciiByte) -> Result<(), ParseError> {
        let start = self.pos;
        let start_col = self.col;
        let flags = self.current_flags();
        if first_byte.0 == b'.'
            && self.had_gap == HaskellFlag::No
            && self
                .tokens
                .last()
                .is_some_and(|prev| prev.kind == HaskellLexKind::ConId)
            && self
                .bytes
                .0
                .get(self.pos.add_one().0)
                .is_some_and(|&nb| !matches!(nb, b' ' | b'\t' | b'\n' | b'\r' | 0x0b_u8 | 0x0c_u8))
            && !(self.bytes.0.get(self.pos.add_one().0) == Some(&b'.')
                && self
                    .bytes
                    .0
                    .get(self.pos.add_two().0)
                    .is_some_and(|&nb| nb == b']' || nb.is_ascii_alphanumeric()))
        {
            self.pos = self.pos.add_one();
            self.push_token(start, self.pos, start_col, HaskellLexKind::Dot, flags)?;
            self.col = start_col.add_one();
            return Ok(());
        }
        self.pos = self.pos.add_one();
        let chars_count = self.scan_symbol_continuation(ColWidth(1_u32));
        let Some(text) = self.source.0.get(start.0..self.pos.0) else {
            return Err(lexer_lit::syntax_err(
                self.source,
                start,
                HsBytePos(self.bytes.0.len()),
            ));
        };
        let kind = lexer_classify::classify_symbol(HsSourceSlice(text));
        self.push_token(start, self.pos, start_col, kind, flags)?;
        self.col = start_col.add(VisualCol(chars_count.0));
        Ok(())
    }

    /// Scan one non-ASCII UTF-8 token (Unicode whitespace, identifier, or symbol).
    pub(crate) fn scan_unicode_token(&mut self) -> Result<(), ParseError> {
        let start = self.pos;
        let start_col = self.col;
        let flags = self.current_flags();
        let Some(ch) = self
            .source
            .0
            .get(self.pos.0..)
            .and_then(|rest| rest.chars().next())
        else {
            return Err(lexer_lit::syntax_err(
                self.source,
                self.pos,
                self.pos.add_one(),
            ));
        };
        if ch.is_whitespace() {
            self.had_gap = HaskellFlag::Yes;
            self.whitespace = HaskellWhitespacePresence::Present;
            self.pos = self.pos.add(HsBytePos(ch.len_utf8()));
            self.col = self.col.add_one();
            return Ok(());
        }
        if ch.is_uppercase() || ch.is_lowercase() || ch.is_alphabetic() {
            let kind = if ch.is_uppercase() {
                HaskellLexKind::ConId
            } else {
                HaskellLexKind::VarId
            };
            self.pos = self.pos.add(HsBytePos(ch.len_utf8()));
            let mut chars_count = 1_u32;
            while let Some(nc) = self
                .source
                .0
                .get(self.pos.0..)
                .and_then(|rest| rest.chars().next())
            {
                if nc.is_alphanumeric() || nc == '_' || nc == '\'' {
                    self.pos = self.pos.add(HsBytePos(nc.len_utf8()));
                    chars_count = chars_count.saturating_add(1_u32);
                } else {
                    break;
                }
            }
            self.push_token(start, self.pos, start_col, kind, flags)?;
            self.col = start_col.add(VisualCol(chars_count));
            return Ok(());
        }
        if lexer_classify::is_unicode_symbol(HsUnicodeScalar(ch)) == HaskellFlag::Yes {
            self.pos = self.pos.add(HsBytePos(ch.len_utf8()));
            let chars_count = self.scan_symbol_continuation(ColWidth(1_u32));
            let Some(text) = self.source.0.get(start.0..self.pos.0) else {
                return Err(lexer_lit::syntax_err(
                    self.source,
                    start,
                    HsBytePos(self.bytes.0.len()),
                ));
            };
            let kind = lexer_classify::classify_symbol(HsSourceSlice(text));
            self.push_token(start, self.pos, start_col, kind, flags)?;
            self.col = start_col.add(VisualCol(chars_count.0));
            return Ok(());
        }
        Err(lexer_lit::syntax_err(
            self.source,
            self.pos,
            self.pos.add(HsBytePos(ch.len_utf8())),
        ))
    }

    /// If `#` at column 1 begins a C preprocessor directive, consume the line and return `Yes`.
    pub(crate) fn try_scan_cpp_line(&mut self) -> Result<HaskellFlag, ParseError> {
        if self.col != VisualCol::FIRST {
            return Ok(HaskellFlag::No);
        }
        let Some(after_hash) = self.source.0.get(self.pos.add_one().0..) else {
            return Ok(HaskellFlag::No);
        };
        let rest = after_hash.trim_start_matches([' ', '\t']);
        let word_end = rest
            .bytes()
            .position(|byte| !byte.is_ascii_alphanumeric() && byte != b'_')
            .unwrap_or(rest.len());
        let Some(word) = rest.get(..word_end) else {
            return Ok(HaskellFlag::No);
        };
        let is_cpp = matches!(
            word,
            HS_KW_IF
                | HS_CPP_IFDEF
                | HS_CPP_IFNDEF
                | HS_KW_ELSE
                | HS_CPP_ELIF
                | HS_CPP_ENDIF
                | HS_CPP_DEFINE
                | HS_CPP_UNDEF
                | HS_CPP_INCLUDE
                | HS_CPP_LINE
                | HS_CPP_ERROR
                | HS_CPP_WARNING
                | HS_CPP_PRAGMA
        ) || word
            .bytes()
            .next()
            .is_some_and(|byte| byte.is_ascii_digit());
        if !is_cpp {
            return Ok(HaskellFlag::No);
        }
        self.scan_cpp_line()?;
        Ok(HaskellFlag::Yes)
    }

    /// Dispatch punctuation, delimiters, implicit params, labels, quotes, and symbols.
    pub(crate) fn scan_punct_or_sym(&mut self, byte: HsAsciiByte) -> Result<(), ParseError> {
        let start = self.pos;
        let start_col = self.col;
        let flags = self.current_flags();

        if byte.0 == b'?'
            && self
                .bytes
                .0
                .get(start.add_one().0)
                .is_some_and(|nb| nb.is_ascii_lowercase() || *nb == b'_')
        {
            return self.scan_prefixed_ident(HaskellLexKind::ImplicitVar);
        }

        if byte.0 == b'#'
            && (self.had_gap == HaskellFlag::Yes
                || self.tokens.last().is_some_and(|prev| {
                    matches!(
                        prev.kind,
                        HaskellLexKind::LParen
                            | HaskellLexKind::LBracket
                            | HaskellLexKind::LBrace
                            | HaskellLexKind::Comma
                            | HaskellLexKind::Semicolon
                    )
                }))
            && self
                .bytes
                .0
                .get(start.add_one().0)
                .is_some_and(|nb| nb.is_ascii_lowercase() || *nb == b'_')
        {
            return self.scan_prefixed_ident(HaskellLexKind::Label);
        }

        if byte.0 == b'#'
            && self.unboxed_depth.0 > 0_u32
            && self.bytes.0.get(start.add_one().0) == Some(&b')')
        {
            self.unboxed_depth = self.unboxed_depth.dec();
            self.pos = start.add_two();
            self.push_token(start, self.pos, start_col, HaskellLexKind::RUnboxed, flags)?;
            self.col = start_col.add_two();
            return Ok(());
        }

        if byte.0 == b'('
            && self.bytes.0.get(start.add_one().0) == Some(&b'#')
            && self.bytes.0.get(start.add_two().0).is_none_or(|&next| {
                next != b')'
                    && (lexer_classify::is_ascii_symbol(HsAsciiByte(next)) == HaskellFlag::No
                        || (next == b'#' && self.bytes.0.get(start.add_three().0) == Some(&b')')))
            })
        {
            self.unboxed_depth = self.unboxed_depth.inc();
            self.pos = start.add_two();
            self.push_token(start, self.pos, start_col, HaskellLexKind::LUnboxed, flags)?;
            self.col = start_col.add_two();
            return Ok(());
        }

        if byte.0 == b'[' {
            return self.scan_open_bracket(start, start_col, flags);
        }

        let single_punct = match byte.0 {
            b'(' => HaskellLexKind::LParen,
            b')' => HaskellLexKind::RParen,
            b']' => HaskellLexKind::RBracket,
            b'{' => HaskellLexKind::LBrace,
            b'}' => HaskellLexKind::RBrace,
            b',' => HaskellLexKind::Comma,
            b';' => HaskellLexKind::Semicolon,
            b'`' => HaskellLexKind::Backtick,
            _ => HaskellLexKind::Eof,
        };
        if single_punct != HaskellLexKind::Eof {
            self.pos = start.add_one();
            self.push_token(start, self.pos, start_col, single_punct, flags)?;
            self.col = start_col.add_one();
            return Ok(());
        }

        if lexer_classify::is_ascii_symbol(byte) == HaskellFlag::Yes {
            return self.scan_ascii_symbol(byte);
        }

        self.scan_unicode_token()
    }

    /// Scan `?foo` implicit variable or `#foo` overloaded label.
    fn scan_prefixed_ident(&mut self, kind: HaskellLexKind) -> Result<(), ParseError> {
        let start = self.pos;
        let start_col = self.col;
        let flags = self.current_flags();
        self.pos = start.add_two();
        while let Some(&nb) = self.bytes.0.get(self.pos.0) {
            if lexer_classify::is_ascii_ident_cont(HsAsciiByte(nb)) == HaskellFlag::Yes {
                self.pos = self.pos.add_one();
            } else {
                break;
            }
        }
        let width = arena::checked_col_width(self.pos.sub(start))?;
        self.push_token(start, self.pos, start_col, kind, flags)?;
        self.col = start_col.add(VisualCol(width.0));
        Ok(())
    }

    /// Scan `[` as a TH/quasiquote bracket or plain `[` token.
    fn scan_open_bracket(
        &mut self,
        start: HsBytePos,
        start_col: VisualCol,
        flags: HaskellLexFlags,
    ) -> Result<(), ParseError> {
        match lexer_quote::try_scan_bracket_quote(
            self.source,
            start,
            start_col,
            self.quasiquotes_ext,
            self.th_quotes_ext,
        )? {
            HsBracketQuoteScan::Quote(scan) => {
                self.push_token(
                    start,
                    scan.end,
                    start_col,
                    scan.kind,
                    flags.union(scan.flags),
                )?;
                self.pos = scan.end;
                self.col = scan.col;
            }
            HsBracketQuoteScan::PlainBracket => {
                self.pos = start.add_one();
                self.push_token(start, self.pos, start_col, HaskellLexKind::LBracket, flags)?;
                self.col = start_col.add_one();
            }
        }
        Ok(())
    }
}
