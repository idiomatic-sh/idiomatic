//! Strictly iterative O(1)-stack Haskell 2010 + GHC lexer.

use crate::arena;
use crate::constants::{COMMENTS_RETAIN_CAP, HASKELL_BOM, TOK_LINE_START, TOKENS_RETAIN_CAP};
use crate::fields::{HaskellCommentSpan, HaskellParseSummary};
use crate::lex_tokens::{HaskellLexKind, HaskellLexToken};
use crate::lexer_lit::{self, HsTickScan};
use crate::lexer_quote::HsExtState;
use crate::lexer_scan::HsLexCursor;
use crate::schema::{
    HaskellLexFlags, HsAsciiByte, HsBytePos, HsSourceBytes, HsSourceSlice, NestDepth, VisualCol,
};
use crate::syntax::{HaskellFlag, HaskellWhitespacePresence};
use crate::tokens::HaskellTokenMask;
use ryo_parser::{ParseError, ParserSource, SourceOffset};

/// Borrowed lexical output buffers filled by [`HsLexOut::lex`].
pub(crate) struct HsLexOut<'a> {
    /// Destination pre-lexed token vector.
    pub(crate) tokens: &'a mut Vec<HaskellLexToken>,
    /// Destination comment, haddock, pragma, and CPP span vector.
    pub(crate) comment_spans: &'a mut Vec<HaskellCommentSpan>,
}

impl HsLexOut<'_> {
    /// Strictly iterative O(1)-stack Haskell 2010 + GHC lexer filling `self.tokens` and `self.comment_spans`.
    ///
    /// # Errors
    /// Returns [`ParseError::Syntax`] on unterminated strings, block comments, or quotes,
    /// or [`ParseError::SourceTooLarge`] / [`ParseError::NodeIndexOverflow`] if bounds exceed `u32`.
    pub(crate) fn lex(
        &mut self,
        source: ParserSource<'_>,
    ) -> Result<HaskellParseSummary, ParseError> {
        let text = source.as_ref();
        self.tokens.clear();
        if self.tokens.capacity() > TOKENS_RETAIN_CAP {
            self.tokens.shrink_to(TOKENS_RETAIN_CAP);
        }
        self.comment_spans.clear();
        if self.comment_spans.capacity() > COMMENTS_RETAIN_CAP {
            self.comment_spans.shrink_to(COMMENTS_RETAIN_CAP);
        }

        let mut bom_len = SourceOffset::ZERO;
        let mut cur = HsLexCursor {
            source: HsSourceSlice(text),
            bytes: HsSourceBytes(text.as_bytes()),
            pos: HsBytePos::ZERO,
            col: VisualCol::FIRST,
            at_line_start: HaskellFlag::Yes,
            had_gap: HaskellFlag::Yes,
            unboxed_depth: NestDepth::ZERO,
            quasiquotes_ext: HsExtState::Auto,
            th_quotes_ext: HsExtState::Auto,
            tokens_mask: HaskellTokenMask::EMPTY,
            whitespace: HaskellWhitespacePresence::Absent,
            tokens: self.tokens,
            comment_spans: self.comment_spans,
        };

        if cur.bytes.0.starts_with(&HASKELL_BOM) {
            cur.pos = HsBytePos(3_usize);
            bom_len = SourceOffset::from(3_u32);
            cur.whitespace = HaskellWhitespacePresence::Present;
        }
        cur.skip_shebang()?;

        while let Some(&byte) = cur.bytes.0.get(cur.pos.0) {
            if matches!(byte, b' ' | b'\t' | b'\n' | b'\r' | 0x0b_u8 | 0x0c_u8) {
                cur.skip_ascii_whitespace();
            } else if byte.is_ascii_lowercase() || byte == b'_' {
                cur.scan_ascii_var_ident()?;
            } else if byte.is_ascii_uppercase() {
                cur.scan_ascii_con_ident()?;
            } else if byte == b'-' && cur.try_scan_line_comment()? == HaskellFlag::Yes {
                // Line comment consumed.
            } else if byte == b'{' && cur.bytes.0.get(cur.pos.add_one().0) == Some(&b'-') {
                cur.scan_block_comment_or_pragma()?;
            } else if byte == b'#' && cur.try_scan_cpp_line()? == HaskellFlag::Yes {
                // C preprocessor directive consumed.
            } else if byte.is_ascii_digit() {
                let start = cur.pos;
                let start_col = cur.col;
                let flags = cur.current_flags();
                let scan = lexer_lit::scan_number(cur.bytes, start, start_col)?;
                cur.push_token(
                    start,
                    scan.end,
                    start_col,
                    scan.kind,
                    flags.union(scan.flags),
                )?;
                cur.pos = scan.end;
                cur.col = scan.col;
            } else if byte == b'"' {
                let start = cur.pos;
                let start_col = cur.col;
                let flags = cur.current_flags();
                let scan = lexer_lit::scan_string(cur.source, start, start_col)?;
                cur.push_token(
                    start,
                    scan.end,
                    start_col,
                    HaskellLexKind::StringLit,
                    flags.union(scan.flags),
                )?;
                cur.pos = scan.end;
                cur.col = scan.col;
            } else if byte == b'\'' {
                lex_tick_or_char(&mut cur)?;
            } else {
                cur.scan_punct_or_sym(HsAsciiByte(byte))?;
            }
        }

        let eof_pos = arena::checked_source_offset(HsBytePos(cur.bytes.0.len()))?;
        cur.tokens.push(HaskellLexToken {
            start: eof_pos,
            end: eof_pos,
            col: VisualCol::ZERO,
            kind: HaskellLexKind::Eof,
            flags: HaskellLexFlags(TOK_LINE_START),
        });
        Ok(HaskellParseSummary {
            tokens: cur.tokens_mask,
            whitespace: cur.whitespace,
            bom_len,
        })
    }
}

/// Scan a character literal `'a'` or Template Haskell quote ticks `'` / `''`.
pub(super) fn lex_tick_or_char(cur: &mut HsLexCursor<'_>) -> Result<(), ParseError> {
    let start = cur.pos;
    let start_col = cur.col;
    let flags = cur.current_flags();
    match lexer_lit::scan_tick_or_char(cur.source, start, start_col) {
        HsTickScan::Char(scan) => {
            cur.push_token(
                start,
                scan.end,
                start_col,
                HaskellLexKind::CharLit,
                flags.union(scan.flags),
            )?;
            cur.pos = scan.end;
            cur.col = scan.col;
        }
        HsTickScan::DoubleTick { end, col } => {
            cur.push_token(start, end, start_col, HaskellLexKind::DoubleTick, flags)?;
            cur.pos = end;
            cur.col = col;
        }
        HsTickScan::SingleTick { end, col } => {
            cur.push_token(start, end, start_col, HaskellLexKind::Tick, flags)?;
            cur.pos = end;
            cur.col = col;
        }
    }
    Ok(())
}
