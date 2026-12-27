//! Iterative O(1)-stack Elixir parser state, draft arena helpers, and delimiter-assisted lookahead.

use crate::blocks::ElixirBlockStep as _;
use crate::constants::{TOK_FLAG_FOLLOWED_BY_SPACE, TOK_FLAG_PRECEDED_BY_NEWLINE};
use crate::expr::ElixirExprStep as _;
use crate::frames::{ElixirBlockKind, ElixirDoBlockPolicy, ElixirParseFrame, ElixirSepState};
use crate::items::ElixirItemStep as _;
use crate::operators::ElixirOperator;
use crate::postfix::ElixirPostfixStep as _;
use crate::syntax::{ElixirField, ElixirFlag, ElixirNodeKind};
use crate::tokens::{ElixirLexKind, ElixirLexToken};
use ryo_parser::{
    DraftNode, DraftTreeArena, NO_NODE, NodeIndex, ParseError, SourceOffset, SourceSpan,
    offset_to_usize,
};

/// Draft node flag: `ElixirNodeKind::Call` already has an `Arguments` child.
pub(crate) const DRAFT_FLAG_HAS_ARGS: u8 = 1_u8 << 0_u8;
/// Draft node flag: `ElixirNodeKind::Call` already has a `DoBlock` child.
pub(crate) const DRAFT_FLAG_HAS_DO: u8 = 1_u8 << 1_u8;
/// Draft node flag: node is a `..` range expression (or parenthesized wrapper around one).
pub(crate) const DRAFT_FLAG_IS_RANGE: u8 = 1_u8 << 2_u8;

/// Language-specific draft metadata carried inside `ryo_parser::DraftNode` for Elixir.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ElixirDraftMeta {
    /// Operator tag carried by operator/dot/stab nodes.
    pub(crate) op: ElixirOperator,
    /// Packed call-attachment flags (`DRAFT_FLAG_HAS_ARGS`, `DRAFT_FLAG_HAS_DO`, `DRAFT_FLAG_IS_RANGE`).
    pub(crate) call_flags: u8,
}

/// Shared linked draft AST arena specialized for Elixir nodes, fields, and metadata.
pub(crate) type ElixirDraftArena = DraftTreeArena<ElixirNodeKind, ElixirField, ElixirDraftMeta>;

/// Shared linked draft AST node specialized for Elixir.
pub(crate) type ElixirDraftNode = DraftNode<ElixirNodeKind, ElixirField, ElixirDraftMeta>;

/// Convert a `u32` draft node index into `usize` via checked conversion.
#[inline]
pub(crate) fn draft_idx(raw: u32) -> Result<usize, ParseError> {
    offset_to_usize(SourceOffset::from(raw))
}

/// Strictly iterative O(1)-stack Elixir parser state writing into reusable draft storage.
pub(crate) struct ElixirParserState<'buf> {
    /// Validated full source byte length (`<= u32::MAX`).
    pub(crate) src_len: SourceOffset,
    /// Pre-lexed Elixir token stream ending with `ElixirLexKind::Eof`.
    pub(crate) tokens: &'buf [ElixirLexToken],
    /// Precomputed O(1) bidirectional matching delimiter indices (`open <-> close`).
    pub(crate) matching_delim: &'buf [u32],
    /// Current cursor inside `tokens`.
    pub(crate) pos: usize,
    /// Reusable shared linked draft AST node arena.
    pub(crate) draft: &'buf mut ElixirDraftArena,
    /// Reusable explicit iterative continuation stack.
    pub(crate) frames: &'buf mut Vec<ElixirParseFrame>,
    /// Reusable explicit completed-node result stack.
    pub(crate) values: &'buf mut Vec<u32>,
}

impl ElixirParserState<'_> {
    /// Parse a complete Elixir file into a draft `ElixirNodeKind::Source` using the iterative trampoline.
    pub(crate) fn parse_source(&mut self) -> Result<u32, ParseError> {
        let root = self.alloc_node(
            ElixirNodeKind::Source,
            SourceOffset::ZERO,
            self.src_len,
            ElixirOperator::None,
        )?;
        self.frames.push(ElixirParseFrame::BlockSeq {
            container: root,
            last_child: NO_NODE,
            kind: ElixirBlockKind::Source,
            sep: ElixirSepState::Start,
        });
        while let Some(frame) = self.frames.pop() {
            self.step_frame(frame)?;
        }
        if self.cur().kind != ElixirLexKind::Eof {
            return Err(self.err_here("unexpected trailing token"));
        }
        Ok(root)
    }

    /// Dispatch one iterative [`ElixirParseFrame`] without recursion.
    fn step_frame(&mut self, frame: ElixirParseFrame) -> Result<(), ParseError> {
        match frame {
            ElixirParseFrame::BlockSeq {
                container,
                last_child,
                kind,
                sep,
            } => self.step_block_seq(container, last_child, kind, sep),
            ElixirParseFrame::BlockSeqAfter {
                container,
                last_child,
                kind,
            } => self.step_block_seq_after(container, last_child, kind),
            ElixirParseFrame::StabAfterArgs { stab, owner, form } => {
                self.step_stab_after_args(stab, owner, form)
            }
            ElixirParseFrame::StabAfterEmptyArgs { stab, owner } => {
                self.step_stab_after_empty_args(stab, owner)
            }
            ElixirParseFrame::StabAfterGuard { stab, args, owner } => {
                self.step_stab_after_guard(stab, args, owner)
            }
            ElixirParseFrame::StabFinish { stab, body } => self.step_stab_finish(stab, body),
            ElixirParseFrame::ExprStart {
                min_bp,
                do_policy,
                comma_policy,
            } => self.step_expr_start(min_bp, do_policy, comma_policy),
            ElixirParseFrame::ExprLoop {
                min_bp,
                do_policy,
                comma_policy,
            } => self.step_expr_loop(min_bp, do_policy, comma_policy),
            ElixirParseFrame::UnaryFinish { node } => self.step_unary_finish(node),
            ElixirParseFrame::BinaryFinish { node } => self.step_binary_finish(node),
            ElixirParseFrame::AccessFinish { node } => self.step_access_finish(node),
            ElixirParseFrame::DotTupleFinish { dot } => self.step_dot_tuple_finish(dot),
            ElixirParseFrame::DotQuotedFinish { dot, call } => {
                self.step_dot_quoted_finish(dot, call)
            }
            ElixirParseFrame::CallArgsFinish { call } => self.step_call_args_finish(call),
            ElixirParseFrame::DoBlockFinish { call } => self.step_do_block_finish(call),
            ElixirParseFrame::StructAfterMod { map, struct_node } => {
                self.step_struct_after_mod(map, struct_node)
            }
            ElixirParseFrame::MapFinish { map } => self.step_map_finish(map),
            ElixirParseFrame::ItemList { cursor } => self.step_item_list(cursor),
            ElixirParseFrame::ItemListAfter { cursor } => self.step_item_list_after(cursor),
            ElixirParseFrame::PairFinish { pair } => self.step_pair_finish(pair),
            ElixirParseFrame::BarKeywordsFinish { bar } => self.step_bar_keywords_finish(bar),
            ElixirParseFrame::QuotedLit {
                node,
                last_child,
                kind,
            } => self.step_quoted_lit(node, last_child, kind),
            ElixirParseFrame::QuotedLitAfterInterp {
                node,
                last_child,
                kind,
            } => self.step_quoted_lit_after_interp(node, last_child, kind),
        }
    }

    /// Peek current token (or synthetic EOF).
    #[inline]
    pub(crate) fn cur(&self) -> ElixirLexToken {
        if let Some(&tok) = self.tokens.get(self.pos) {
            tok
        } else {
            ElixirLexToken {
                start: self.src_len,
                end: self.src_len,
                kind: ElixirLexKind::Eof,
                flags: 0_u8,
            }
        }
    }

    /// Peek token at `self.pos + offset`.
    #[inline]
    pub(crate) fn peek(&self, offset: usize) -> ElixirLexToken {
        if let Some(&tok) = self.tokens.get(self.pos.saturating_add(offset)) {
            tok
        } else {
            ElixirLexToken {
                start: self.src_len,
                end: self.src_len,
                kind: ElixirLexKind::Eof,
                flags: 0_u8,
            }
        }
    }

    /// Advance and return current token.
    #[inline]
    pub(crate) fn bump(&mut self) -> ElixirLexToken {
        let tok = self.cur();
        if self.pos < self.tokens.len() {
            self.pos = self.pos.saturating_add(1_usize);
        }
        tok
    }

    /// Advance past the current token without returning it.
    #[inline]
    pub(crate) fn advance(&mut self) {
        if self.pos < self.tokens.len() {
            self.pos = self.pos.saturating_add(1_usize);
        }
    }

    /// Build a diagnostic [`ParseError::Syntax`] at the current token.
    #[inline]
    pub(crate) fn err_here(&self, message: &'static str) -> ParseError {
        let tok = self.cur();
        ParseError::Syntax {
            start: u32::from(tok.start),
            end: u32::from(tok.end),
            message,
        }
    }

    /// Expect and consume `expected`, returning its token or a syntax error at `self.cur()`.
    #[inline]
    pub(crate) fn expect(
        &mut self,
        expected: ElixirLexKind,
        message: &'static str,
    ) -> Result<ElixirLexToken, ParseError> {
        let tok = self.cur();
        if tok.kind == expected {
            self.pos = self.pos.saturating_add(1_usize);
            Ok(tok)
        } else {
            Err(self.err_here(message))
        }
    }

    /// Return whether the immediately preceding token was a semicolon (`;`).
    #[inline]
    pub(crate) fn prev_was_semicolon(&self) -> ElixirFlag {
        if self.pos > 0_usize
            && let Some(&prev) = self.tokens.get(self.pos.saturating_sub(1_usize))
            && prev.kind == ElixirLexKind::Semicolon
        {
            ElixirFlag::Yes
        } else {
            ElixirFlag::No
        }
    }

    /// Checked read-only lookup of a draft node by `u32` index.
    #[inline]
    pub(crate) fn draft_slot(&self, node: u32) -> Result<&ElixirDraftNode, ParseError> {
        self.draft.get(NodeIndex::try_from(node)?)
    }

    /// Checked mutable lookup of a draft node by `u32` index.
    #[inline]
    pub(crate) fn draft_slot_mut(&mut self, node: u32) -> Result<&mut ElixirDraftNode, ParseError> {
        self.draft.get_mut(NodeIndex::try_from(node)?)
    }

    /// Allocate one new [`ElixirDraftNode`] and return its checked `u32` index.
    #[inline]
    pub(crate) fn alloc_node(
        &mut self,
        kind: ElixirNodeKind,
        start: SourceOffset,
        end: SourceOffset,
        op: ElixirOperator,
    ) -> Result<u32, ParseError> {
        let idx = self.draft.alloc(
            kind,
            ElixirField::None,
            SourceSpan::new(start, end),
            ElixirDraftMeta {
                op,
                call_flags: 0_u8,
            },
        )?;
        Ok(u32::from(idx))
    }

    /// Mark `flag` (`DRAFT_FLAG_HAS_ARGS` or `DRAFT_FLAG_HAS_DO`) on draft node `node` in O(1).
    #[inline]
    pub(crate) fn mark_call_flag(&mut self, node: u32, flag: u8) -> Result<(), ParseError> {
        self.draft_slot_mut(node)?.meta_mut().call_flags |= flag;
        Ok(())
    }

    /// Set the incoming structural [`ElixirField`] on draft node `node`.
    #[inline]
    pub(crate) fn set_field(&mut self, node: u32, field: ElixirField) -> Result<(), ParseError> {
        self.draft_slot_mut(node)?.set_field(field);
        Ok(())
    }

    /// Update the exclusive end byte offset of draft node `node` (never shrinking below `end`).
    #[inline]
    pub(crate) fn set_end(&mut self, node: u32, end: SourceOffset) -> Result<(), ParseError> {
        self.draft.expand_end(NodeIndex::try_from(node)?, end)
    }

    /// Update the `start` and `end` span of `parent` to cover `child` if needed.
    #[inline]
    pub(crate) fn expand_span_to_child(
        &mut self,
        parent: u32,
        child: u32,
    ) -> Result<(), ParseError> {
        let child_span = self.draft.span(NodeIndex::try_from(child)?)?;
        self.draft
            .expand_span(NodeIndex::try_from(parent)?, child_span)
    }

    /// Link `child` as the sole/first child of `parent` without returning an unused handle.
    #[inline]
    pub(crate) fn link_first_child(&mut self, parent: u32, child: u32) -> Result<(), ParseError> {
        self.draft
            .append_child(NodeIndex::try_from(parent)?, NodeIndex::try_from(child)?)
    }

    /// Link two direct children `first` and `second` onto `parent`.
    #[inline]
    pub(crate) fn link_two_children(
        &mut self,
        parent: u32,
        first: u32,
        second: u32,
    ) -> Result<(), ParseError> {
        let parent_idx = NodeIndex::try_from(parent)?;
        self.draft
            .append_child(parent_idx, NodeIndex::try_from(first)?)?;
        self.draft
            .append_child(parent_idx, NodeIndex::try_from(second)?)
    }

    /// Append `child` as the next child of `parent` in O(1), verifying `last_child` and returning `child`.
    #[inline]
    pub(crate) fn append_child(
        &mut self,
        parent: u32,
        last_child: u32,
        child: u32,
    ) -> Result<u32, ParseError> {
        let parent_idx = NodeIndex::try_from(parent)?;
        debug_assert_eq!(
            u32::from(self.draft.get(parent_idx)?.last_child()),
            last_child,
            "tracked last_child must match DraftTreeArena tail"
        );
        self.draft
            .append_child(parent_idx, NodeIndex::try_from(child)?)?;
        Ok(child)
    }

    /// Append `child` to the tail of `parent`'s child list in O(1).
    #[inline]
    pub(crate) fn push_tail_child(&mut self, parent: u32, child: u32) -> Result<(), ParseError> {
        self.draft
            .append_child(NodeIndex::try_from(parent)?, NodeIndex::try_from(child)?)
    }

    /// Read a draft node's `(start, end, kind)` tuple, failing loudly if `idx` is invalid.
    #[inline]
    pub(crate) fn draft_info(
        &self,
        idx: u32,
    ) -> Result<(SourceOffset, SourceOffset, ElixirNodeKind), ParseError> {
        let node = *self.draft_slot(idx)?;
        Ok((node.start(), node.end(), node.kind()))
    }

    /// Pop one completed draft node index from `self.values`, failing cleanly if empty.
    #[inline]
    pub(crate) fn pop_value(&mut self) -> Result<u32, ParseError> {
        if let Some(val) = self.values.pop() {
            Ok(val)
        } else {
            Err(ParseError::EmptyTree)
        }
    }

    /// Check whether a statement starting at `self.pos` is a `stab_clause` (`... -> ...`).
    ///
    /// Uses precomputed O(1) `matching_delim` jumps so lookahead is strictly linear overall.
    pub(crate) fn starts_stab_clause(&self) -> ElixirFlag {
        let mut idx = self.pos;
        if let Some(&tok) = self.tokens.get(idx)
            && tok.kind == ElixirLexKind::OpArrow
        {
            return ElixirFlag::Yes;
        }
        while let Some(&tok) = self.tokens.get(idx) {
            if tok.kind == ElixirLexKind::OpArrow {
                return ElixirFlag::Yes;
            }
            if matches!(
                tok.kind,
                ElixirLexKind::Eof
                    | ElixirLexKind::Semicolon
                    | ElixirLexKind::KwEnd
                    | ElixirLexKind::KwElse
                    | ElixirLexKind::KwRescue
                    | ElixirLexKind::KwCatch
                    | ElixirLexKind::KwAfter
                    | ElixirLexKind::RParen
                    | ElixirLexKind::RBracket
                    | ElixirLexKind::RBrace
                    | ElixirLexKind::RBitstring
                    | ElixirLexKind::InterpEnd
            ) {
                return ElixirFlag::No;
            }
            let prev_kind = if matches!(
                tok.kind,
                ElixirLexKind::LParen
                    | ElixirLexKind::LBracket
                    | ElixirLexKind::LBrace
                    | ElixirLexKind::LBitstring
                    | ElixirLexKind::KwDo
                    | ElixirLexKind::KwFn
                    | ElixirLexKind::InterpStart
            ) {
                if let Some(&matched) = self.matching_delim.get(idx)
                    && matched != NO_NODE
                    && let Ok(close_idx) = draft_idx(matched)
                    && close_idx >= idx
                {
                    let close_kind = match self.tokens.get(close_idx) {
                        Some(ctok) => ctok.kind,
                        None => tok.kind,
                    };
                    idx = close_idx.saturating_add(1_usize);
                    close_kind
                } else {
                    return ElixirFlag::No;
                }
            } else {
                idx = idx.saturating_add(1_usize);
                tok.kind
            };
            if let Some(&next) = self.tokens.get(idx)
                && (next.flags & TOK_FLAG_PRECEDED_BY_NEWLINE) != 0_u8
                && continues_stab_lhs_across_newline(prev_kind, next) == ElixirFlag::No
            {
                return ElixirFlag::No;
            }
        }
        ElixirFlag::No
    }

    /// Check whether a `KwDo` appears at depth 0 before any enclosing delimiter or unrelated newline.
    pub(crate) fn has_do_before_delim(&self) -> ElixirFlag {
        let mut idx = self.pos;
        while let Some(&tok) = self.tokens.get(idx) {
            if tok.kind == ElixirLexKind::KwDo {
                return ElixirFlag::Yes;
            }
            if matches!(
                tok.kind,
                ElixirLexKind::Eof
                    | ElixirLexKind::Semicolon
                    | ElixirLexKind::KwEnd
                    | ElixirLexKind::KwElse
                    | ElixirLexKind::KwRescue
                    | ElixirLexKind::KwCatch
                    | ElixirLexKind::KwAfter
                    | ElixirLexKind::RParen
                    | ElixirLexKind::RBracket
                    | ElixirLexKind::RBrace
                    | ElixirLexKind::RBitstring
                    | ElixirLexKind::InterpEnd
                    | ElixirLexKind::OpArrow
            ) {
                return ElixirFlag::No;
            }
            let prev_kind = if matches!(
                tok.kind,
                ElixirLexKind::LParen
                    | ElixirLexKind::LBracket
                    | ElixirLexKind::LBrace
                    | ElixirLexKind::LBitstring
                    | ElixirLexKind::KwFn
                    | ElixirLexKind::InterpStart
            ) {
                if let Some(&matched) = self.matching_delim.get(idx)
                    && matched != NO_NODE
                    && let Ok(close_idx) = draft_idx(matched)
                    && close_idx >= idx
                {
                    let close_kind = match self.tokens.get(close_idx) {
                        Some(ctok) => ctok.kind,
                        None => tok.kind,
                    };
                    idx = close_idx.saturating_add(1_usize);
                    close_kind
                } else {
                    return ElixirFlag::No;
                }
            } else {
                idx = idx.saturating_add(1_usize);
                tok.kind
            };
            if let Some(&next) = self.tokens.get(idx)
                && (next.flags & TOK_FLAG_PRECEDED_BY_NEWLINE) != 0_u8
                && next.kind != ElixirLexKind::KwDo
                && continues_stab_lhs_across_newline(prev_kind, next) == ElixirFlag::No
            {
                return ElixirFlag::No;
            }
        }
        ElixirFlag::No
    }

    /// Check whether `self.cur()` is a `do_block` attachable target (`Identifier` or `Call` without `do_block`).
    pub(crate) fn can_attach_do_block(
        &self,
        node: u32,
        do_policy: ElixirDoBlockPolicy,
    ) -> Result<ElixirFlag, ParseError> {
        if do_policy == ElixirDoBlockPolicy::DeferToOuter || self.cur().kind != ElixirLexKind::KwDo
        {
            return Ok(ElixirFlag::No);
        }
        let dnode = *self.draft_slot(node)?;
        if dnode.kind() == ElixirNodeKind::Identifier {
            return Ok(ElixirFlag::Yes);
        }
        if dnode.kind() == ElixirNodeKind::Call
            && (dnode.meta().call_flags & DRAFT_FLAG_HAS_DO) == 0_u8
        {
            return Ok(ElixirFlag::Yes);
        }
        Ok(ElixirFlag::No)
    }
}

/// Whether a newline between `prev` and `next` continues a stab-clause LHS or parenless head.
fn continues_stab_lhs_across_newline(prev: ElixirLexKind, next: ElixirLexToken) -> ElixirFlag {
    if matches!(
        prev,
        ElixirLexKind::Comma
            | ElixirLexKind::OpWhen
            | ElixirLexKind::OpAnd
            | ElixirLexKind::OpOr
            | ElixirLexKind::OpKwAnd
            | ElixirLexKind::OpKwOr
            | ElixirLexKind::OpEq
            | ElixirLexKind::OpNeq
            | ElixirLexKind::OpStrictEq
            | ElixirLexKind::OpStrictNeq
            | ElixirLexKind::OpLt
            | ElixirLexKind::OpGt
            | ElixirLexKind::OpLe
            | ElixirLexKind::OpGe
            | ElixirLexKind::OpIn
            | ElixirLexKind::OpKwNot
            | ElixirLexKind::OpMatch
            | ElixirLexKind::OpBar
            | ElixirLexKind::OpPlus
            | ElixirLexKind::OpMinus
            | ElixirLexKind::OpStar
            | ElixirLexKind::OpSlash
            | ElixirLexKind::OpConcat
            | ElixirLexKind::OpPlusPlus
            | ElixirLexKind::OpMinusMinus
            | ElixirLexKind::OpPipe
            | ElixirLexKind::OpDoubleColon
            | ElixirLexKind::OpDot
            | ElixirLexKind::OpFatArrow
            | ElixirLexKind::OpDefault
            | ElixirLexKind::OpLeftArrow
    ) {
        return ElixirFlag::Yes;
    }
    if matches!(
        next.kind,
        ElixirLexKind::OpArrow
            | ElixirLexKind::OpWhen
            | ElixirLexKind::OpAnd
            | ElixirLexKind::OpOr
            | ElixirLexKind::OpKwAnd
            | ElixirLexKind::OpKwOr
            | ElixirLexKind::OpEq
            | ElixirLexKind::OpNeq
            | ElixirLexKind::OpStrictEq
            | ElixirLexKind::OpStrictNeq
            | ElixirLexKind::OpLt
            | ElixirLexKind::OpGt
            | ElixirLexKind::OpLe
            | ElixirLexKind::OpGe
            | ElixirLexKind::OpIn
            | ElixirLexKind::OpPipe
            | ElixirLexKind::OpDot
            | ElixirLexKind::OpBar
            | ElixirLexKind::OpConcat
            | ElixirLexKind::OpPlusPlus
            | ElixirLexKind::OpMinusMinus
            | ElixirLexKind::OpStar
            | ElixirLexKind::OpSlash
            | ElixirLexKind::OpDoubleColon
    ) {
        return ElixirFlag::Yes;
    }
    if matches!(next.kind, ElixirLexKind::OpPlus | ElixirLexKind::OpMinus)
        && (next.flags & TOK_FLAG_FOLLOWED_BY_SPACE) != 0_u8
    {
        return ElixirFlag::Yes;
    }
    ElixirFlag::No
}
