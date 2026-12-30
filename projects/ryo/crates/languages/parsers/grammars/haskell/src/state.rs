//! Core `HsParserState` cursor, offside layout stack, lookahead, and checked draft helpers.

use crate::arena::{self, HsScratch};
use crate::constants::{DRAFT_RETAIN_CAP, FRAMES_RETAIN_CAP};
use crate::decl_frames::HsDeclFrame;
use crate::fields::HaskellField;
use crate::frames::{HsExprBlockFrame, HsExprFrame, HsParseFrame, HsPatFrame, HsTypeFrame};
use crate::lex_tokens::{
    HaskellLexKind, HaskellLexToken, HsLayoutEntry, HsLayoutKind, HsLayoutMode,
};
use crate::lexer_lit;
use crate::schema::{
    HaskellLexFlags, HsBytePos, HsDraftNodeId, HsOptionalIdx, HsPairedDelim, HsSourceSlice,
    HsTokPos, KeywordName, QualSegCount, VisualCol,
};
use crate::syntax::{HaskellFlag, HaskellNodeKind};
use ryo_parser::{BufferCapacity, DraftTreeArena, ParseError, SourceOffset, TreeInvariantError};

/// Stateful strictly-iterative Haskell parser borrowing `source` and worker-local [`HsScratch`].
pub(crate) struct HsParserState<'a> {
    /// Full UTF-8 Haskell source text.
    pub(crate) source: HsSourceSlice<'a>,
    /// Pre-lexed token stream (always terminated by `HaskellLexKind::Eof`); mutable for contextual keyword promotion.
    pub(crate) tokens: &'a mut [HaskellLexToken],
    /// Precomputed bidirectional matching delimiter index table aligned with `tokens`.
    pub(crate) matching_delim: &'a [HsPairedDelim],
    /// Current token cursor index into `tokens`.
    pub(crate) pos: HsTokPos,
    /// Reusable draft AST arena.
    pub(crate) draft: &'a mut DraftTreeArena<HaskellNodeKind, HaskellField>,
    /// Unified explicit iterative continuation stack.
    pub(crate) frames: &'a mut Vec<HsParseFrame>,
    /// Explicit offside-rule / explicit-brace layout stack.
    pub(crate) layout: &'a mut Vec<HsLayoutEntry>,
    /// Most recently completed sub-parse draft node index.
    pub(crate) result: HsOptionalIdx,
}

impl<'a> HsParserState<'a> {
    /// Construct a parser borrowing slices from `scratch`.
    pub(crate) fn new(source: HsSourceSlice<'a>, scratch: &'a mut HsScratch) -> Self {
        scratch.draft.release_scratch(
            BufferCapacity::from(DRAFT_RETAIN_CAP),
            BufferCapacity::from(FRAMES_RETAIN_CAP),
        );
        scratch.frames.clear();
        scratch.layout.clear();
        Self {
            source,
            tokens: scratch.tokens.as_mut_slice(),
            matching_delim: scratch.matching_delim.as_slice(),
            pos: HsTokPos::ZERO,
            draft: &mut scratch.draft,
            frames: &mut scratch.frames,
            layout: &mut scratch.layout,
            result: HsOptionalIdx::Absent,
        }
    }

    /// Borrow the current token (or the trailing `Eof` sentinel).
    #[inline]
    pub(crate) fn cur(&self) -> HaskellLexToken {
        match self.tokens.get(self.pos.0) {
            Some(&tok) => tok,
            None => self.eof_token(),
        }
    }

    /// Peek `offset` tokens ahead of `self.pos`.
    #[inline]
    pub(crate) fn peek(&self, offset: HsTokPos) -> HaskellLexToken {
        match self.tokens.get(self.pos.add(offset).0) {
            Some(&tok) => tok,
            None => self.eof_token(),
        }
    }

    /// Peek at an absolute token index.
    #[inline]
    pub(crate) fn tok_at(&self, idx: HsTokPos) -> HaskellLexToken {
        match self.tokens.get(idx.0) {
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
                col: VisualCol::ZERO,
                kind: HaskellLexKind::Eof,
                flags: HaskellLexFlags::EMPTY,
            },
        }
    }

    /// Advance cursor by one token and return the consumed token.
    #[inline]
    pub(crate) fn bump(&mut self) -> HaskellLexToken {
        let tok = self.cur();
        if tok.kind != HaskellLexKind::Eof {
            self.pos = self.pos.add_one();
        }
        tok
    }

    /// Consume the current non-EOF token without returning it.
    #[inline]
    pub(crate) fn advance(&mut self) {
        if self.cur().kind != HaskellLexKind::Eof {
            self.pos = self.pos.add_one();
        }
    }

    /// Consume `expected` without returning it, or fail with a syntax error at current token span.
    #[inline]
    pub(crate) fn expect_token(&mut self, expected: HaskellLexKind) -> Result<(), ParseError> {
        let tok = self.cur();
        if tok.kind == expected {
            self.pos = self.pos.add_one();
            return Ok(());
        }
        Err(self.error_here())
    }

    /// Jump past the balanced delimiter opening at `self.pos` in O(1), clamped to the trailing `Eof` token.
    #[inline]
    pub(crate) fn jump_past_delim(&mut self) {
        let end_idx = self.skip_delim_at(self.pos);
        let max_pos = self.tokens.len().saturating_sub(1_usize);
        self.pos = HsTokPos(end_idx.0.min(max_pos));
    }

    /// Borrow the checked UTF-8 source slice of `tok`, failing loudly on any invalid token span.
    #[inline]
    pub(crate) fn tok_text(&self, tok: HaskellLexToken) -> Result<HsSourceSlice<'a>, ParseError> {
        let start_u32 = u32::from(tok.start);
        let end_u32 = u32::from(tok.end);
        let start = arena::offset_to_byte_pos(tok.start).0;
        let end = arena::offset_to_byte_pos(tok.end).0;
        if start > end {
            return Err(ParseError::InvalidTree(TreeInvariantError::InvertedSpan {
                index: 0_u32,
                start: start_u32,
                end: end_u32,
            }));
        }
        if let Some(slice) = self.source.0.get(start..end) {
            return Ok(HsSourceSlice(slice));
        }
        let Ok(src_len) = u32::try_from(self.source.0.len()) else {
            return Err(ParseError::SourceTooLarge {
                byte_len: self.source.0.len(),
            });
        };
        if end > self.source.0.len() {
            return Err(ParseError::InvalidTree(
                TreeInvariantError::SpanOutOfSourceBounds {
                    index: 0_u32,
                    end: end_u32,
                    source_len: src_len,
                },
            ));
        }
        let bad_offset = if self.source.0.is_char_boundary(start) {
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
    pub(crate) fn is_contextual(&self, kw: KeywordName) -> Result<HaskellFlag, ParseError> {
        let tok = self.cur();
        if tok.kind == HaskellLexKind::VarId && self.tok_text(tok)?.0 == kw.0 {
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
        let Some(slot) = self.tokens.get_mut(pos.0) else {
            return Err(ParseError::NodeIndexOverflow { index: pos.0 });
        };
        if slot.kind == HaskellLexKind::Eof {
            return Err(self.error_here());
        }
        slot.kind = promoted_kind;
        let tok = *slot;
        self.pos = pos.add_one();
        Ok(tok)
    }

    /// Promote the current token in `self.tokens` to `promoted_kind` and consume it without returning it.
    #[inline]
    pub(crate) fn advance_as_contextual(
        &mut self,
        promoted_kind: HaskellLexKind,
    ) -> Result<(), ParseError> {
        let pos = self.pos;
        let Some(slot) = self.tokens.get_mut(pos.0) else {
            return Err(ParseError::NodeIndexOverflow { index: pos.0 });
        };
        if slot.kind == HaskellLexKind::Eof {
            return Err(self.error_here());
        }
        slot.kind = promoted_kind;
        self.pos = pos.add_one();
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
        let start = arena::offset_to_byte_pos(tok.start);
        let end = HsBytePos(arena::offset_to_byte_pos(tok.end).0.max(start.0));
        lexer_lit::syntax_err(self.source, start, end)
    }

    /// Take the most recent sub-parse result node index, failing loudly if absent.
    #[inline]
    pub(crate) fn take_result(&mut self) -> Result<HsDraftNodeId, ParseError> {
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
        start: SourceOffset,
        end: SourceOffset,
    ) -> Result<HsDraftNodeId, ParseError> {
        arena::alloc_draft(self.draft, kind, field, start, end)
    }

    /// Append `child` to `parent` with `field` in O(1), failing loudly on invalid indices or cycles.
    #[inline]
    pub(crate) fn attach(
        &mut self,
        parent: HsDraftNodeId,
        child: HsDraftNodeId,
        field: HaskellField,
    ) -> Result<(), ParseError> {
        arena::append_child(self.draft, parent, child, field)
    }

    /// Expand `node`'s span to cover `start..self.prev_end()`.
    #[inline]
    pub(crate) fn expand_to_prev(
        &mut self,
        node: HsDraftNodeId,
        start: SourceOffset,
    ) -> Result<(), ParseError> {
        let end = self.prev_end();
        arena::expand_span(self.draft, node, start, end)
    }

    /// Jump past an opening delimiter at `idx` in O(1) using `matching_delim`, returning the index AFTER the closer.
    #[inline]
    pub(crate) fn skip_delim_at(&self, idx: HsTokPos) -> HsTokPos {
        if let Some(&paired) = self.matching_delim.get(idx.0)
            && paired != HsPairedDelim::NONE
        {
            return arena::delim_to_tok_pos(paired).add_one();
        }
        idx.add_one()
    }

    /// Return the innermost active implicit layout column, or `VisualCol::ZERO` if none (or explicit braces active).
    #[inline]
    pub(crate) fn active_implicit_col(&self) -> VisualCol {
        match self.layout.last() {
            Some(HsLayoutEntry {
                mode: HsLayoutMode::Implicit(col),
                ..
            }) => *col,
            Some(HsLayoutEntry {
                mode: HsLayoutMode::Explicit,
                ..
            })
            | None => VisualCol::ZERO,
        }
    }

    /// Return the nearest enclosing implicit layout column for opening a nested implicit block.
    #[inline]
    pub(crate) fn enclosing_implicit_col(&self) -> VisualCol {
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
        if col.0 > 0_u32 && tok.is_line_start() == HaskellFlag::Yes && tok.col.0 <= col.0 {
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
                if tok.is_line_start() == HaskellFlag::Yes && tok.col.0 < col.0 {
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
        if kind != HsLayoutKind::Module && outer.0 > 0_u32 && tok.col.0 <= outer.0 {
            return HaskellFlag::No;
        }
        self.layout.push(HsLayoutEntry {
            mode: HsLayoutMode::Implicit(tok.col),
            kind,
        });
        HaskellFlag::Yes
    }

    /// Close the innermost layout block (consuming `}` if explicit), failing loudly if no layout is open.
    pub(crate) fn close_layout(&mut self) -> Result<SourceOffset, ParseError> {
        let Some(entry) = self.layout.pop() else {
            return Err(ParseError::UnbalancedBuilderFrame {
                expected: 1_u32,
                actual: 0_u32,
            });
        };
        match entry.mode {
            HsLayoutMode::Explicit => {
                let rbrace = self.expect(HaskellLexKind::RBrace)?;
                Ok(rbrace.end)
            }
            HsLayoutMode::Implicit(_) => Ok(self.prev_end()),
        }
    }

    /// End byte offset of the token immediately preceding `self.pos`.
    #[inline]
    pub(crate) fn prev_end(&self) -> SourceOffset {
        if self.pos.0 == 0_usize {
            return SourceOffset::ZERO;
        }
        match self.tokens.get(self.pos.0.saturating_sub(1_usize)) {
            Some(&tok) => tok.end,
            None => SourceOffset::ZERO,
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
    pub(crate) fn count_qual_prefix_at(&self, start_idx: HsTokPos) -> QualSegCount {
        if self.tok_at(start_idx).kind != HaskellLexKind::ConId {
            return QualSegCount(0_usize);
        }
        let mut idx = start_idx;
        let mut segments = 0_usize;
        loop {
            let t1 = self.tok_at(idx.add_one());
            if t1.kind != HaskellLexKind::Dot || t1.no_space_before() == HaskellFlag::No {
                return QualSegCount(segments);
            }
            let t2 = self.tok_at(idx.add_two());
            if t2.no_space_before() == HaskellFlag::No {
                return QualSegCount(segments);
            }
            if t2.kind == HaskellLexKind::ConId {
                segments = segments.saturating_add(1_usize);
                idx = idx.add_two();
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
                return QualSegCount(segments.saturating_add(1_usize));
            }
            return QualSegCount(segments);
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
