//! Core `HsParserState` cursor, offside layout stack, lookahead, and checked draft helpers.

use crate::arena::{
    HsDraftArena, HsOptionalIdx, alloc_draft, append_child, expand_span, u32_to_usize,
};
use crate::fields::HaskellField;
use crate::frames::{
    HsDeclFrame, HsExprBlockFrame, HsExprFrame, HsParseFrame, HsPatFrame, HsTypeFrame,
};
use crate::lex_tokens::{
    HaskellLexKind, HaskellLexToken, HsLayoutEntry, HsLayoutKind, HsLayoutMode,
};
use crate::lexer_lit::syntax_err;
use crate::parser::HaskellParserStorage;
use crate::syntax::{HaskellFlag, HaskellNodeKind};
use ryo_parser::{NO_NODE, ParseError, SourceOffset, TreeInvariantError};

/// Stateful strictly-iterative Haskell parser borrowing `source` and worker-local `HaskellParserStorage`.
pub(crate) struct HsParserState<'a> {
    /// Full UTF-8 Haskell source text.
    pub(crate) source: &'a str,
    /// Pre-lexed token stream (always terminated by `HaskellLexKind::Eof`); mutable for contextual keyword promotion.
    pub(crate) tokens: &'a mut [HaskellLexToken],
    /// Precomputed bidirectional matching delimiter index table aligned with `tokens`.
    pub(crate) matching_delim: &'a [u32],
    /// Current token cursor index into `tokens`.
    pub(crate) pos: usize,
    /// Reusable draft AST arena.
    pub(crate) draft: &'a mut HsDraftArena,
    /// Unified explicit iterative continuation stack.
    pub(crate) frames: &'a mut Vec<HsParseFrame>,
    /// Explicit offside-rule / explicit-brace layout stack.
    pub(crate) layout: &'a mut Vec<HsLayoutEntry>,
    /// Most recently completed sub-parse draft node index.
    pub(crate) result: HsOptionalIdx,
}

impl<'a> HsParserState<'a> {
    /// Construct a parser borrowing slices from `storage`.
    pub(crate) fn new(source: &'a str, storage: &'a mut HaskellParserStorage) -> Self {
        storage.draft.clear();
        storage.frames.clear();
        storage.layout.clear();
        Self {
            source,
            tokens: storage.tokens.as_mut_slice(),
            matching_delim: storage.matching_delim.as_slice(),
            pos: 0_usize,
            draft: &mut storage.draft,
            frames: &mut storage.frames,
            layout: &mut storage.layout,
            result: HsOptionalIdx::Absent,
        }
    }

    /// Borrow the current token (or the trailing `Eof` sentinel).
    #[inline]
    pub(crate) fn cur(&self) -> HaskellLexToken {
        match self.tokens.get(self.pos) {
            Some(&tok) => tok,
            None => self.eof_token(),
        }
    }

    /// Peek `offset` tokens ahead of `self.pos`.
    #[inline]
    pub(crate) fn peek(&self, offset: usize) -> HaskellLexToken {
        match self.tokens.get(self.pos.saturating_add(offset)) {
            Some(&tok) => tok,
            None => self.eof_token(),
        }
    }

    /// Peek at an absolute token index.
    #[inline]
    pub(crate) fn tok_at(&self, idx: usize) -> HaskellLexToken {
        match self.tokens.get(idx) {
            Some(&tok) => tok,
            None => self.eof_token(),
        }
    }

    /// Synthetic EOF token at end of source.
    #[inline]
    fn eof_token(&self) -> HaskellLexToken {
        match self.tokens.last() {
            Some(&tok) => tok,
            None => HaskellLexToken {
                start: SourceOffset::ZERO,
                end: SourceOffset::ZERO,
                col: 0_u32,
                kind: HaskellLexKind::Eof,
                flags: 0_u8,
            },
        }
    }

    /// Advance cursor by one token and return the consumed token.
    #[inline]
    pub(crate) fn bump(&mut self) -> HaskellLexToken {
        let tok = self.cur();
        if tok.kind != HaskellLexKind::Eof {
            self.pos = self.pos.saturating_add(1_usize);
        }
        tok
    }

    /// Consume the current non-EOF token without returning it.
    #[inline]
    pub(crate) fn advance(&mut self) {
        if self.cur().kind != HaskellLexKind::Eof {
            self.pos = self.pos.saturating_add(1_usize);
        }
    }

    /// Consume `expected` without returning it, or fail with a syntax error at current token span.
    #[inline]
    pub(crate) fn expect_token(&mut self, expected: HaskellLexKind) -> Result<(), ParseError> {
        let tok = self.cur();
        if tok.kind == expected {
            self.pos = self.pos.saturating_add(1_usize);
            return Ok(());
        }
        Err(self.error_here())
    }

    /// Jump past the balanced delimiter opening at `self.pos` in O(1), clamped to the trailing `Eof` token.
    #[inline]
    pub(crate) fn jump_past_delim(&mut self) {
        let end_idx = self.skip_delim_at(self.pos);
        let max_pos = self.tokens.len().saturating_sub(1_usize);
        self.pos = end_idx.min(max_pos);
    }

    /// Borrow the checked UTF-8 source slice of `tok`, failing loudly on any invalid token span.
    #[inline]
    pub(crate) fn tok_text(&self, tok: HaskellLexToken) -> Result<&'a str, ParseError> {
        let start_u32 = tok.start_u32();
        let end_u32 = tok.end_u32();
        let start = u32_to_usize(start_u32);
        let end = u32_to_usize(end_u32);
        if start > end {
            return Err(ParseError::InvalidTree(TreeInvariantError::InvertedSpan {
                index: 0_u32,
                start: start_u32,
                end: end_u32,
            }));
        }
        if let Some(slice) = self.source.get(start..end) {
            return Ok(slice);
        }
        let Ok(src_len) = u32::try_from(self.source.len()) else {
            return Err(ParseError::SourceTooLarge {
                byte_len: self.source.len(),
            });
        };
        if end > self.source.len() {
            return Err(ParseError::InvalidTree(
                TreeInvariantError::SpanOutOfSourceBounds {
                    index: 0_u32,
                    end: end_u32,
                    source_len: src_len,
                },
            ));
        }
        let bad_offset = if self.source.is_char_boundary(start) {
            end_u32
        } else {
            start_u32
        };
        Err(ParseError::InvalidTree(
            TreeInvariantError::NonUtf8Boundary {
                index: 0_u32,
                offset: bad_offset,
            },
        ))
    }

    /// Test whether current token is `HaskellLexKind::VarId` with exact contextual keyword spelling `kw`.
    #[inline]
    pub(crate) fn is_contextual(&self, kw: &str) -> Result<HaskellFlag, ParseError> {
        let tok = self.cur();
        if tok.kind == HaskellLexKind::VarId && self.tok_text(tok)? == kw {
            Ok(HaskellFlag::Yes)
        } else {
            Ok(HaskellFlag::No)
        }
    }

    /// Promote the current token in `self.tokens` to `promoted_kind` and consume it.
    #[inline]
    pub(crate) fn bump_as_contextual(
        &mut self,
        promoted_kind: HaskellLexKind,
    ) -> Result<HaskellLexToken, ParseError> {
        let pos = self.pos;
        let Some(slot) = self.tokens.get_mut(pos) else {
            return Err(ParseError::NodeIndexOverflow { index: pos });
        };
        if slot.kind == HaskellLexKind::Eof {
            return Err(self.error_here());
        }
        slot.kind = promoted_kind;
        let tok = *slot;
        self.pos = pos.saturating_add(1_usize);
        Ok(tok)
    }

    /// Promote the current token in `self.tokens` to `promoted_kind` and consume it without returning it.
    #[inline]
    pub(crate) fn advance_as_contextual(
        &mut self,
        promoted_kind: HaskellLexKind,
    ) -> Result<(), ParseError> {
        let _tok = self.bump_as_contextual(promoted_kind)?;
        Ok(())
    }

    /// Consume `expected` or return `Err(ParseError::Syntax(...))` at current token span.
    #[inline]
    pub(crate) fn expect(
        &mut self,
        expected: HaskellLexKind,
    ) -> Result<HaskellLexToken, ParseError> {
        let tok = self.cur();
        if tok.kind == expected {
            Ok(self.bump())
        } else {
            Err(self.error_here())
        }
    }

    /// Construct a valid UTF-8 syntax error at the current token.
    #[inline]
    pub(crate) fn error_here(&self) -> ParseError {
        let tok = self.cur();
        syntax_err(
            self.source,
            u32_to_usize(tok.start_u32()),
            u32_to_usize(tok.end_u32()).max(u32_to_usize(tok.start_u32())),
        )
    }

    /// Take the most recent sub-parse result node index, failing loudly if absent.
    #[inline]
    pub(crate) fn take_result(&mut self) -> Result<u32, ParseError> {
        let res = self.result;
        self.result = HsOptionalIdx::Absent;
        match res {
            HsOptionalIdx::At(idx) => Ok(idx),
            HsOptionalIdx::Absent => Err(ParseError::EmptyTree),
        }
    }

    /// Allocate a new draft node in `self.draft`.
    #[inline]
    pub(crate) fn alloc(
        &mut self,
        kind: HaskellNodeKind,
        field: HaskellField,
        start: u32,
        end: u32,
    ) -> Result<u32, ParseError> {
        alloc_draft(self.draft, kind, field, start, end)
    }

    /// Append `child` to `parent` with `field` in O(1), failing loudly on invalid indices or cycles.
    #[inline]
    pub(crate) fn attach(
        &mut self,
        parent: u32,
        child: u32,
        field: HaskellField,
    ) -> Result<(), ParseError> {
        append_child(self.draft, parent, child, field)
    }

    /// Expand `node`'s span to cover `start..self.prev_end()`.
    #[inline]
    pub(crate) fn expand_to_prev(&mut self, node: u32, start: u32) -> Result<(), ParseError> {
        let end = self.prev_end();
        expand_span(self.draft, node, start, end)
    }

    /// Jump past an opening delimiter at `idx` in O(1) using `matching_delim`, returning the index AFTER the closer.
    #[inline]
    pub(crate) fn skip_delim_at(&self, idx: usize) -> usize {
        if let Some(&match_u32) = self.matching_delim.get(idx)
            && match_u32 != NO_NODE
        {
            return u32_to_usize(match_u32).saturating_add(1_usize);
        }
        idx.saturating_add(1_usize)
    }

    /// Return the innermost active implicit layout column, or `0` if none (or explicit braces active).
    #[inline]
    pub(crate) fn active_implicit_col(&self) -> u32 {
        match self.layout.last() {
            Some(HsLayoutEntry {
                mode: HsLayoutMode::Implicit(col),
                ..
            }) => *col,
            Some(HsLayoutEntry {
                mode: HsLayoutMode::Explicit,
                ..
            })
            | None => 0_u32,
        }
    }

    /// Return the nearest enclosing implicit layout column for opening a nested implicit block.
    #[inline]
    pub(crate) fn enclosing_implicit_col(&self) -> u32 {
        self.active_implicit_col()
    }

    /// Whether the current token is at or to the left of the active implicit layout column on a new line,
    /// meaning the current expression/item MUST stop here.
    #[inline]
    pub(crate) fn at_layout_boundary(&self) -> HaskellFlag {
        let tok = self.cur();
        if tok.kind == HaskellLexKind::Eof {
            return HaskellFlag::Yes;
        }
        let col = self.active_implicit_col();
        if col > 0_u32 && tok.is_line_start() == HaskellFlag::Yes && tok.col <= col {
            return HaskellFlag::Yes;
        }
        HaskellFlag::No
    }

    /// Whether the current token terminates the innermost layout block (either `}` for explicit,
    /// or `col < indent` / closer token for implicit).
    pub(crate) fn at_block_end(&self) -> HaskellFlag {
        let tok = self.cur();
        let Some(&entry) = self.layout.last() else {
            return if tok.kind == HaskellLexKind::Eof {
                HaskellFlag::Yes
            } else {
                HaskellFlag::No
            };
        };
        match entry.mode {
            HsLayoutMode::Explicit => {
                if matches!(tok.kind, HaskellLexKind::RBrace | HaskellLexKind::Eof) {
                    HaskellFlag::Yes
                } else {
                    HaskellFlag::No
                }
            }
            HsLayoutMode::Implicit(col) => {
                if tok.kind == HaskellLexKind::Eof {
                    return HaskellFlag::Yes;
                }
                if tok.is_line_start() == HaskellFlag::Yes && tok.col < col {
                    return HaskellFlag::Yes;
                }
                if matches!(
                    tok.kind,
                    HaskellLexKind::RParen
                        | HaskellLexKind::RBracket
                        | HaskellLexKind::RBrace
                        | HaskellLexKind::RUnboxed
                        | HaskellLexKind::Comma
                ) {
                    return HaskellFlag::Yes;
                }
                if entry.kind == HsLayoutKind::Let
                    && matches!(
                        tok.kind,
                        HaskellLexKind::KwIn | HaskellLexKind::KwWhere | HaskellLexKind::Pipe
                    )
                {
                    return HaskellFlag::Yes;
                }
                if matches!(entry.kind, HsLayoutKind::Case | HsLayoutKind::Do)
                    && matches!(
                        tok.kind,
                        HaskellLexKind::KwIn
                            | HaskellLexKind::KwThen
                            | HaskellLexKind::KwElse
                            | HaskellLexKind::KwWhere
                    )
                {
                    return HaskellFlag::Yes;
                }
                if matches!(entry.kind, HsLayoutKind::Where | HsLayoutKind::DeclBlock)
                    && tok.kind == HaskellLexKind::KwIn
                {
                    return HaskellFlag::Yes;
                }
                HaskellFlag::No
            }
        }
    }

    /// Open a layout block (explicit `{` or implicit at current token's column).
    /// Returns `HaskellFlag::Yes` if a block was opened and pushed onto `self.layout`, or `HaskellFlag::No` if empty.
    pub(crate) fn open_layout(&mut self, kind: HsLayoutKind) -> HaskellFlag {
        let tok = self.cur();
        if tok.kind == HaskellLexKind::LBrace {
            self.advance();
            self.layout.push(HsLayoutEntry {
                mode: HsLayoutMode::Explicit,
                kind,
            });
            return HaskellFlag::Yes;
        }
        if tok.kind == HaskellLexKind::Eof {
            return HaskellFlag::No;
        }
        if matches!(
            tok.kind,
            HaskellLexKind::RParen
                | HaskellLexKind::RBracket
                | HaskellLexKind::RBrace
                | HaskellLexKind::RUnboxed
                | HaskellLexKind::Comma
        ) {
            return HaskellFlag::No;
        }
        if kind == HsLayoutKind::Let
            && matches!(
                tok.kind,
                HaskellLexKind::KwIn | HaskellLexKind::KwWhere | HaskellLexKind::Pipe
            )
        {
            return HaskellFlag::No;
        }
        if matches!(kind, HsLayoutKind::Case | HsLayoutKind::Do)
            && matches!(
                tok.kind,
                HaskellLexKind::KwIn
                    | HaskellLexKind::KwThen
                    | HaskellLexKind::KwElse
                    | HaskellLexKind::KwWhere
            )
        {
            return HaskellFlag::No;
        }
        let outer = self.enclosing_implicit_col();
        // Per Haskell 2010 §10.3: an implicit nested block must be indented strictly more than
        // its enclosing implicit block (except at top-level Module where outer == 0).
        if kind != HsLayoutKind::Module && outer > 0_u32 && tok.col <= outer {
            return HaskellFlag::No;
        }
        self.layout.push(HsLayoutEntry {
            mode: HsLayoutMode::Implicit(tok.col),
            kind,
        });
        HaskellFlag::Yes
    }

    /// Close the innermost layout block (consuming `}` if explicit), failing loudly if no layout is open.
    pub(crate) fn close_layout(&mut self) -> Result<u32, ParseError> {
        let Some(entry) = self.layout.pop() else {
            return Err(ParseError::UnbalancedBuilderFrame {
                expected: 1_u32,
                actual: 0_u32,
            });
        };
        match entry.mode {
            HsLayoutMode::Explicit => {
                let rbrace = self.expect(HaskellLexKind::RBrace)?;
                Ok(rbrace.end_u32())
            }
            HsLayoutMode::Implicit(_) => Ok(self.prev_end()),
        }
    }

    /// End byte offset of the token immediately preceding `self.pos`.
    #[inline]
    pub(crate) fn prev_end(&self) -> u32 {
        if self.pos == 0_usize {
            return 0_u32;
        }
        match self.tokens.get(self.pos.saturating_sub(1_usize)) {
            Some(&tok) => tok.end_u32(),
            None => 0_u32,
        }
    }

    /// Consume any consecutive explicit `;` tokens.
    #[inline]
    pub(crate) fn eat_semis(&mut self) {
        while self.cur().kind == HaskellLexKind::Semicolon {
            self.advance();
        }
    }

    /// Check whether `start_idx` starts a qualified identifier `M.N.ident` (`ConId` `.` no-space `...`).
    /// Returns the number of `ConId .` prefix pairs (0 if not qualified).
    #[inline]
    pub(crate) fn count_qual_prefix_at(&self, start_idx: usize) -> usize {
        if self.tok_at(start_idx).kind != HaskellLexKind::ConId {
            return 0_usize;
        }
        let mut idx = start_idx;
        let mut segments = 0_usize;
        loop {
            let t1 = self.tok_at(idx.saturating_add(1_usize));
            if t1.kind != HaskellLexKind::Dot || t1.no_space_before() == HaskellFlag::No {
                return segments;
            }
            let t2 = self.tok_at(idx.saturating_add(2_usize));
            if t2.no_space_before() == HaskellFlag::No {
                return segments;
            }
            if t2.kind == HaskellLexKind::ConId {
                segments = segments.saturating_add(1_usize);
                idx = idx.saturating_add(2_usize);
                continue;
            }
            if matches!(
                t2.kind,
                HaskellLexKind::VarId
                    | HaskellLexKind::VarSym
                    | HaskellLexKind::ConSym
                    | HaskellLexKind::Bang
                    | HaskellLexKind::Dot
                    | HaskellLexKind::Minus
                    | HaskellLexKind::Dollar
                    | HaskellLexKind::Tilde
                    | HaskellLexKind::KwDo
                    | HaskellLexKind::KwMdo
            ) {
                return segments.saturating_add(1_usize);
            }
            return segments;
        }
    }

    /// Push a declaration continuation frame.
    #[inline]
    pub(crate) fn push_decl(&mut self, frame: HsDeclFrame) {
        self.frames.push(HsParseFrame::Decl(frame));
    }

    /// Push a core expression continuation frame.
    #[inline]
    pub(crate) fn push_expr(&mut self, frame: HsExprFrame) {
        self.frames.push(HsParseFrame::Expr(frame));
    }

    /// Push a block-expression continuation frame.
    #[inline]
    pub(crate) fn push_block(&mut self, frame: HsExprBlockFrame) {
        self.frames.push(HsParseFrame::ExprBlock(frame));
    }

    /// Push a pattern continuation frame.
    #[inline]
    pub(crate) fn push_pat(&mut self, frame: HsPatFrame) {
        self.frames.push(HsParseFrame::Pat(frame));
    }

    /// Push a type continuation frame.
    #[inline]
    pub(crate) fn push_type(&mut self, frame: HsTypeFrame) {
        self.frames.push(HsParseFrame::Type(frame));
    }
}
