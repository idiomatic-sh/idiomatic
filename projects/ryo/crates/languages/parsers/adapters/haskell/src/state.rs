//! Core `HsParserState` cursor, offside layout stack, lookahead, and checked draft helpers.

use crate::arena::{self, HsScratch};
use crate::constants::{DRAFT_RETAIN_CAP, FRAMES_RETAIN_CAP};
use crate::decl_frames::HsDeclFrame;
use crate::draft_arena::HsDraftArena;
use crate::fields::Field;
use crate::frames::{HsExprBlockFrame, HsExprFrame, HsParseFrame, HsPatFrame, HsTypeFrame};
use crate::lex_tokens::{HsLayoutEntry, HsLayoutKind, HsLayoutMode, LexKind, LexToken};
use crate::lexer_lit;
use crate::schema::{
    HsBytePos, HsDraftNodeId, HsOptionalIdx, HsPairedDelim, HsSourceSlice, HsTokPos, KeywordName,
    LexFlags, QualSegCount, VisualCol,
};
use crate::syntax::{LexFlag, NodeKind};
use ryo_parser::tree::errors::{InvariantError, ParseError};
use ryo_parser::tree::schema::{SOURCE_OFFSET_ZERO, SourceOffset};
use ryo_parser::tree::types::BufferCapacity;

/// Stateful strictly-iterative Haskell parser borrowing `source` and worker-local [`HsScratch`].
pub(crate) struct HsParserState<'a> {
    /// Full UTF-8 Haskell source text.
    pub(crate) source: HsSourceSlice<'a>,
    /// Pre-lexed token stream (always terminated by `LexKind::Eof`); mutable for contextual keyword promotion.
    pub(crate) tokens: &'a mut [LexToken],
    /// Precomputed bidirectional matching delimiter index table aligned with `tokens`.
    pub(crate) matching_delim: &'a [HsPairedDelim],
    /// Current token cursor index into `tokens`.
    pub(crate) pos: HsTokPos,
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
    pub(crate) fn cur(&self) -> LexToken {
        match self.tokens.get(self.pos.0) {
            Some(&tok) => tok,
            None => self.eof_token(),
        }
    }

    /// Peek `offset` tokens ahead of `self.pos`.
    #[inline]
    pub(crate) fn peek(&self, offset: HsTokPos) -> LexToken {
        match self.tokens.get(self.pos.add(offset).0) {
            Some(&tok) => tok,
            None => self.eof_token(),
        }
    }

    /// Peek at an absolute token index.
    #[inline]
    pub(crate) fn tok_at(&self, idx: HsTokPos) -> LexToken {
        match self.tokens.get(idx.0) {
            Some(&tok) => tok,
            None => self.eof_token(),
        }
    }

    /// Synthetic EOF token at end of source.
    #[inline]
    fn eof_token(&self) -> LexToken {
        match self.tokens.last() {
            Some(&tok) => tok,
            None => LexToken {
                start: SOURCE_OFFSET_ZERO,
                end: SOURCE_OFFSET_ZERO,
                col: VisualCol::ZERO,
                kind: LexKind::Eof,
                flags: LexFlags::EMPTY,
            },
        }
    }

    /// Advance cursor by one token and return the consumed token.
    #[inline]
    pub(crate) fn bump(&mut self) -> LexToken {
        let tok = self.cur();
        if tok.kind != LexKind::Eof {
            self.pos = self.pos.add_one();
        }
        tok
    }

    /// Consume the current non-EOF token without returning it.
    #[inline]
    pub(crate) fn advance(&mut self) {
        if self.cur().kind != LexKind::Eof {
            self.pos = self.pos.add_one();
        }
    }

    /// Consume `expected` without returning it, or fail with a syntax error at current token span.
    #[inline]
    pub(crate) fn expect_token(&mut self, expected: LexKind) -> Result<(), ParseError> {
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
    pub(crate) fn tok_text(&self, tok: LexToken) -> Result<HsSourceSlice<'a>, ParseError> {
        let start_u32 = u32::from(tok.start);
        let end_u32 = u32::from(tok.end);
        let start = arena::offset_to_byte_pos(tok.start).0;
        let end = arena::offset_to_byte_pos(tok.end).0;
        if start > end {
            return Err(ParseError::InvalidTree(InvariantError::InvertedSpan {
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
                InvariantError::SpanOutOfSourceBounds {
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
        Err(ParseError::InvalidTree(InvariantError::NonUtf8Boundary {
            index: 0_u32,
            offset: bad_offset,
        }))
    }

    /// Test whether current token is `LexKind::VarId` with exact contextual keyword spelling `kw`.
    #[inline]
    pub(crate) fn is_contextual(&self, kw: KeywordName) -> Result<LexFlag, ParseError> {
        let tok = self.cur();
        if tok.kind == LexKind::VarId && self.tok_text(tok)?.0 == kw.0 {
            Ok(LexFlag::Yes)
        } else {
            Ok(LexFlag::No)
        }
    }

    /// Promote the current token in `self.tokens` to `promoted_kind` and consume it.
    #[inline]
    pub(crate) fn bump_as_contextual(
        &mut self,
        promoted_kind: LexKind,
    ) -> Result<LexToken, ParseError> {
        let pos = self.pos;
        let Some(slot) = self.tokens.get_mut(pos.0) else {
            return Err(ParseError::NodeIndexOverflow { index: pos.0 });
        };
        if slot.kind == LexKind::Eof {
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
        promoted_kind: LexKind,
    ) -> Result<(), ParseError> {
        let pos = self.pos;
        let Some(slot) = self.tokens.get_mut(pos.0) else {
            return Err(ParseError::NodeIndexOverflow { index: pos.0 });
        };
        if slot.kind == LexKind::Eof {
            return Err(self.error_here());
        }
        slot.kind = promoted_kind;
        self.pos = pos.add_one();
        Ok(())
    }

    /// Consume `expected` or return `Err(ParseError::Syntax(...))` at current token span.
    #[inline]
    pub(crate) fn expect(&mut self, expected: LexKind) -> Result<LexToken, ParseError> {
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
        kind: NodeKind,
        field: Field,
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
        field: Field,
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
    pub(crate) fn at_layout_boundary(&self) -> LexFlag {
        let tok = self.cur();
        if tok.kind == LexKind::Eof {
            return LexFlag::Yes;
        }
        let col = self.active_implicit_col();
        if col.0 > 0_u32 && tok.is_line_start() == LexFlag::Yes && tok.col.0 <= col.0 {
            return LexFlag::Yes;
        }
        LexFlag::No
    }

    /// Whether the current token terminates the innermost layout block (either `}` for explicit,
    /// or `col < indent` / closer token for implicit).
    pub(crate) fn at_block_end(&self) -> LexFlag {
        let tok = self.cur();
        let Some(&entry) = self.layout.last() else {
            return if tok.kind == LexKind::Eof {
                LexFlag::Yes
            } else {
                LexFlag::No
            };
        };
        match entry.mode {
            HsLayoutMode::Explicit => {
                if matches!(tok.kind, LexKind::RBrace | LexKind::Eof) {
                    LexFlag::Yes
                } else {
                    LexFlag::No
                }
            }
            HsLayoutMode::Implicit(col) => {
                if tok.kind == LexKind::Eof {
                    return LexFlag::Yes;
                }
                if tok.is_line_start() == LexFlag::Yes && tok.col.0 < col.0 {
                    return LexFlag::Yes;
                }
                if matches!(
                    tok.kind,
                    LexKind::RParen
                        | LexKind::RBracket
                        | LexKind::RBrace
                        | LexKind::RUnboxed
                        | LexKind::Comma
                ) {
                    return LexFlag::Yes;
                }
                if entry.kind == HsLayoutKind::Let
                    && matches!(tok.kind, LexKind::KwIn | LexKind::KwWhere | LexKind::Pipe)
                {
                    return LexFlag::Yes;
                }
                if matches!(entry.kind, HsLayoutKind::Case | HsLayoutKind::Do)
                    && matches!(
                        tok.kind,
                        LexKind::KwIn | LexKind::KwThen | LexKind::KwElse | LexKind::KwWhere
                    )
                {
                    return LexFlag::Yes;
                }
                if matches!(entry.kind, HsLayoutKind::Where | HsLayoutKind::DeclBlock)
                    && tok.kind == LexKind::KwIn
                {
                    return LexFlag::Yes;
                }
                LexFlag::No
            }
        }
    }

    /// Open a layout block (explicit `{` or implicit at current token's column).
    /// Returns `LexFlag::Yes` if a block was opened and pushed onto `self.layout`, or `LexFlag::No` if empty.
    pub(crate) fn open_layout(&mut self, kind: HsLayoutKind) -> LexFlag {
        let tok = self.cur();
        if tok.kind == LexKind::LBrace {
            self.advance();
            self.layout.push(HsLayoutEntry {
                mode: HsLayoutMode::Explicit,
                kind,
            });
            return LexFlag::Yes;
        }
        if tok.kind == LexKind::Eof {
            return LexFlag::No;
        }
        if matches!(
            tok.kind,
            LexKind::RParen
                | LexKind::RBracket
                | LexKind::RBrace
                | LexKind::RUnboxed
                | LexKind::Comma
        ) {
            return LexFlag::No;
        }
        if kind == HsLayoutKind::Let
            && matches!(tok.kind, LexKind::KwIn | LexKind::KwWhere | LexKind::Pipe)
        {
            return LexFlag::No;
        }
        if matches!(kind, HsLayoutKind::Case | HsLayoutKind::Do)
            && matches!(
                tok.kind,
                LexKind::KwIn | LexKind::KwThen | LexKind::KwElse | LexKind::KwWhere
            )
        {
            return LexFlag::No;
        }
        let outer = self.enclosing_implicit_col();
        // Per Haskell 2010 §10.3: an implicit nested block must be indented strictly more than
        // its enclosing implicit block (except at top-level Module where outer == 0).
        if kind != HsLayoutKind::Module && outer.0 > 0_u32 && tok.col.0 <= outer.0 {
            return LexFlag::No;
        }
        self.layout.push(HsLayoutEntry {
            mode: HsLayoutMode::Implicit(tok.col),
            kind,
        });
        LexFlag::Yes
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
                let rbrace = self.expect(LexKind::RBrace)?;
                Ok(rbrace.end)
            }
            HsLayoutMode::Implicit(_) => Ok(self.prev_end()),
        }
    }

    /// End byte offset of the token immediately preceding `self.pos`.
    #[inline]
    pub(crate) fn prev_end(&self) -> SourceOffset {
        if self.pos.0 == 0_usize {
            return SOURCE_OFFSET_ZERO;
        }
        match self.tokens.get(self.pos.0.saturating_sub(1_usize)) {
            Some(&tok) => tok.end,
            None => SOURCE_OFFSET_ZERO,
        }
    }

    /// Consume any consecutive explicit `;` tokens.
    #[inline]
    pub(crate) fn eat_semis(&mut self) {
        while self.cur().kind == LexKind::Semicolon {
            self.advance();
        }
    }

    /// Check whether `start_idx` starts a qualified identifier `M.N.ident` (`ConId` `.` no-space `...`).
    /// Returns the number of `ConId .` prefix pairs (0 if not qualified).
    #[inline]
    pub(crate) fn count_qual_prefix_at(&self, start_idx: HsTokPos) -> QualSegCount {
        if self.tok_at(start_idx).kind != LexKind::ConId {
            return QualSegCount(0_usize);
        }
        let mut idx = start_idx;
        let mut segments = 0_usize;
        loop {
            let t1 = self.tok_at(idx.add_one());
            if t1.kind != LexKind::Dot || t1.no_space_before() == LexFlag::No {
                return QualSegCount(segments);
            }
            let t2 = self.tok_at(idx.add_two());
            if t2.no_space_before() == LexFlag::No {
                return QualSegCount(segments);
            }
            if t2.kind == LexKind::ConId {
                segments = segments.saturating_add(1_usize);
                idx = idx.add_two();
                continue;
            }
            if matches!(
                t2.kind,
                LexKind::VarId
                    | LexKind::VarSym
                    | LexKind::ConSym
                    | LexKind::Bang
                    | LexKind::Dot
                    | LexKind::Minus
                    | LexKind::Dollar
                    | LexKind::Tilde
                    | LexKind::KwDo
                    | LexKind::KwMdo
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
