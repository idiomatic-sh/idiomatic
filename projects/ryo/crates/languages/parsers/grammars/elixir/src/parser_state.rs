//! Iterative O(1)-stack Elixir parser state, draft arena helpers, and delimiter-assisted lookahead.

use crate::constants::{TOK_FLAG_FOLLOWED_BY_SPACE, TOK_FLAG_PRECEDED_BY_NEWLINE};
use crate::frames::{ElixirDoBlockPolicy, ElixirParseFrame};
use crate::operators::ElixirOperator;
use crate::schema::{
    DraftCallFlags, DraftSpanKind, ElixirLexFlags, ExDraftNodeId, ExMatchDelim, ExSyntaxMsg,
    ExTokPos,
};
use crate::syntax::{ElixirField, ElixirFlag, ElixirNodeKind};
use crate::tokens::{ElixirLexKind, ElixirLexToken};
use ryo_parser::{ArenaDraftNode, DraftTreeArena, NodeIndex, ParseError, SourceOffset, SourceSpan};

/// Draft node flag: `ElixirNodeKind::Call` already has an `Arguments` child.
pub(crate) const DRAFT_FLAG_HAS_ARGS: u8 = 1_u8 << 0_u8;
/// Draft node flag: `ElixirNodeKind::Call` already has a `DoBlock` child.
pub(crate) const DRAFT_FLAG_HAS_DO: u8 = 1_u8 << 1_u8;
/// Draft node flag: node is a `..` range expression (or parenthesized wrapper around one).
pub(crate) const DRAFT_FLAG_IS_RANGE: u8 = 1_u8 << 2_u8;

/// Language-specific draft metadata carried inside `ryo_parser::ArenaDraftNode` for Elixir.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ElixirDraftMeta {
    /// Operator tag carried by operator/dot/stab nodes.
    pub(crate) op: ElixirOperator,
    /// Packed call-attachment flags (`DRAFT_FLAG_HAS_ARGS`, `DRAFT_FLAG_HAS_DO`, `DRAFT_FLAG_IS_RANGE`).
    pub(crate) call_flags: DraftCallFlags,
}

/// Strictly iterative O(1)-stack Elixir parser state writing into reusable draft storage.
pub(crate) struct ElixirParserState<'buf> {
    /// Validated full source byte length (`<= u32::MAX`).
    pub(crate) src_len: SourceOffset,
    /// Pre-lexed Elixir token stream ending with `ElixirLexKind::Eof`.
    pub(crate) tokens: &'buf [ElixirLexToken],
    /// Precomputed O(1) bidirectional matching delimiter indices (`open <-> close`).
    pub(crate) matching_delim: &'buf [ExMatchDelim],
    /// Current cursor inside `tokens`.
    pub(crate) pos: ExTokPos,
    /// Reusable shared linked draft AST node arena.
    pub(crate) draft: &'buf mut DraftTreeArena<ElixirNodeKind, ElixirField, ElixirDraftMeta>,
    /// Reusable explicit iterative continuation stack.
    pub(crate) frames: &'buf mut Vec<ElixirParseFrame>,
    /// Reusable explicit completed-node result stack.
    pub(crate) values: &'buf mut Vec<ExDraftNodeId>,
}

impl ElixirParserState<'_> {
    /// Peek current token (or synthetic EOF).
    #[inline]
    pub(crate) fn cur(&self) -> ElixirLexToken {
        if let Some(&tok) = self.tokens.get(self.pos.0) {
            tok
        } else {
            ElixirLexToken {
                start: self.src_len,
                end: self.src_len,
                kind: ElixirLexKind::Eof,
                flags: ElixirLexFlags::EMPTY,
            }
        }
    }

    /// Peek token at `self.pos + offset`.
    #[inline]
    pub(crate) fn peek(&self, offset: ExTokPos) -> ElixirLexToken {
        if let Some(&tok) = self.tokens.get(self.pos.0.saturating_add(offset.0)) {
            tok
        } else {
            ElixirLexToken {
                start: self.src_len,
                end: self.src_len,
                kind: ElixirLexKind::Eof,
                flags: ElixirLexFlags::EMPTY,
            }
        }
    }

    /// Advance and return current token.
    #[inline]
    pub(crate) fn bump(&mut self) -> ElixirLexToken {
        let tok = self.cur();
        if self.pos.0 < self.tokens.len() {
            self.pos = self.pos.add_one();
        }
        tok
    }

    /// Advance past the current token without returning it.
    #[inline]
    pub(crate) fn advance(&mut self) {
        if self.pos.0 < self.tokens.len() {
            self.pos = self.pos.add_one();
        }
    }

    /// Build a diagnostic [`ParseError::Syntax`] at the current token.
    #[inline]
    pub(crate) fn err_here(&self, message: ExSyntaxMsg) -> ParseError {
        let tok = self.cur();
        ParseError::Syntax {
            start: u32::from(tok.start),
            end: u32::from(tok.end),
            message: message.0,
        }
    }

    /// Expect and consume `expected`, returning its token or a syntax error at `self.cur()`.
    #[inline]
    pub(crate) fn expect(
        &mut self,
        expected: ElixirLexKind,
        message: ExSyntaxMsg,
    ) -> Result<ElixirLexToken, ParseError> {
        let tok = self.cur();
        if tok.kind == expected {
            self.pos = self.pos.add_one();
            Ok(tok)
        } else {
            Err(self.err_here(message))
        }
    }

    /// Return whether the immediately preceding token was a semicolon (`;`).
    #[inline]
    pub(crate) fn prev_was_semicolon(&self) -> ElixirFlag {
        if self.pos.0 > 0_usize
            && let Some(&prev) = self.tokens.get(self.pos.0.saturating_sub(1_usize))
            && prev.kind == ElixirLexKind::Semicolon
        {
            ElixirFlag::Yes
        } else {
            ElixirFlag::No
        }
    }

    /// Checked read-only lookup of a draft node by [`ExDraftNodeId`].
    #[inline]
    pub(crate) fn draft_slot(
        &self,
        node: ExDraftNodeId,
    ) -> Result<&ArenaDraftNode<ElixirNodeKind, ElixirField, ElixirDraftMeta>, ParseError> {
        self.draft.get(NodeIndex::try_from(node.0)?)
    }

    /// Checked mutable lookup of a draft node by [`ExDraftNodeId`].
    #[inline]
    pub(crate) fn draft_slot_mut(
        &mut self,
        node: ExDraftNodeId,
    ) -> Result<&mut ArenaDraftNode<ElixirNodeKind, ElixirField, ElixirDraftMeta>, ParseError> {
        self.draft.get_mut(NodeIndex::try_from(node.0)?)
    }

    /// Allocate one new draft node and return its checked [`ExDraftNodeId`].
    #[inline]
    pub(crate) fn alloc_node(
        &mut self,
        kind: ElixirNodeKind,
        start: SourceOffset,
        end: SourceOffset,
        op: ElixirOperator,
    ) -> Result<ExDraftNodeId, ParseError> {
        let idx = self.draft.alloc(
            kind,
            ElixirField::None,
            SourceSpan::new(start, end),
            ElixirDraftMeta {
                op,
                call_flags: DraftCallFlags::EMPTY,
            },
        )?;
        Ok(ExDraftNodeId(u32::from(idx)))
    }

    /// Mark `flag` (`DRAFT_FLAG_HAS_ARGS`, `DRAFT_FLAG_HAS_DO`, or `DRAFT_FLAG_IS_RANGE`) on `node`.
    #[inline]
    pub(crate) fn mark_call_flag(
        &mut self,
        node: ExDraftNodeId,
        flag: DraftCallFlags,
    ) -> Result<(), ParseError> {
        self.draft_slot_mut(node)?.meta_mut().call_flags.set(flag);
        Ok(())
    }

    /// Set the incoming structural [`ElixirField`] on draft node `node`.
    #[inline]
    pub(crate) fn set_field(
        &mut self,
        node: ExDraftNodeId,
        field: ElixirField,
    ) -> Result<(), ParseError> {
        self.draft_slot_mut(node)?.set_field(field);
        Ok(())
    }

    /// Update the exclusive end byte offset of draft node `node` (never shrinking below `end`).
    #[inline]
    pub(crate) fn set_end(
        &mut self,
        node: ExDraftNodeId,
        end: SourceOffset,
    ) -> Result<(), ParseError> {
        self.draft.expand_end(NodeIndex::try_from(node.0)?, end)
    }

    /// Update the `start` and `end` span of `parent` to cover `child` if needed.
    #[inline]
    pub(crate) fn expand_span_to_child(
        &mut self,
        parent: ExDraftNodeId,
        child: ExDraftNodeId,
    ) -> Result<(), ParseError> {
        let child_span = self.draft.span(NodeIndex::try_from(child.0)?)?;
        self.draft
            .expand_span(NodeIndex::try_from(parent.0)?, child_span)
    }

    /// Link `child` as the sole/first child of `parent` without returning an unused handle.
    #[inline]
    pub(crate) fn link_first_child(
        &mut self,
        parent: ExDraftNodeId,
        child: ExDraftNodeId,
    ) -> Result<(), ParseError> {
        self.draft.append_child(
            NodeIndex::try_from(parent.0)?,
            NodeIndex::try_from(child.0)?,
        )
    }

    /// Link two direct children `first` and `second` onto `parent`.
    #[inline]
    pub(crate) fn link_two_children(
        &mut self,
        parent: ExDraftNodeId,
        first: ExDraftNodeId,
        second: ExDraftNodeId,
    ) -> Result<(), ParseError> {
        let parent_idx = NodeIndex::try_from(parent.0)?;
        self.draft
            .append_child(parent_idx, NodeIndex::try_from(first.0)?)?;
        self.draft
            .append_child(parent_idx, NodeIndex::try_from(second.0)?)
    }

    /// Append `child` as the next child of `parent` in O(1), verifying `last_child` and returning `child`.
    #[inline]
    pub(crate) fn append_child(
        &mut self,
        parent: ExDraftNodeId,
        last_child: ExDraftNodeId,
        child: ExDraftNodeId,
    ) -> Result<ExDraftNodeId, ParseError> {
        let parent_idx = NodeIndex::try_from(parent.0)?;
        debug_assert_eq!(
            u32::from(self.draft.get(parent_idx)?.last_child()),
            last_child.0,
            "tracked last_child must match DraftTreeArena tail"
        );
        self.draft
            .append_child(parent_idx, NodeIndex::try_from(child.0)?)?;
        Ok(child)
    }

    /// Append `child` to the tail of `parent`'s child list in O(1).
    #[inline]
    pub(crate) fn push_tail_child(
        &mut self,
        parent: ExDraftNodeId,
        child: ExDraftNodeId,
    ) -> Result<(), ParseError> {
        self.draft.append_child(
            NodeIndex::try_from(parent.0)?,
            NodeIndex::try_from(child.0)?,
        )
    }

    /// Read a draft node's span and kind, failing loudly if `idx` is invalid.
    #[inline]
    pub(crate) fn draft_info(&self, idx: ExDraftNodeId) -> Result<DraftSpanKind, ParseError> {
        let node = *self.draft_slot(idx)?;
        Ok(DraftSpanKind {
            start: node.start(),
            end: node.end(),
            kind: node.kind(),
        })
    }

    /// Pop one completed draft node index from `self.values`, failing cleanly if empty.
    #[inline]
    pub(crate) fn pop_value(&mut self) -> Result<ExDraftNodeId, ParseError> {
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
        let mut idx = self.pos.0;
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
                    && matched != ExMatchDelim::NONE
                    && let Ok(close_idx) = matched.to_tok_pos()
                    && close_idx.0 >= idx
                {
                    let close_kind = match self.tokens.get(close_idx.0) {
                        Some(ctok) => ctok.kind,
                        None => tok.kind,
                    };
                    idx = close_idx.0.saturating_add(1_usize);
                    close_kind
                } else {
                    return ElixirFlag::No;
                }
            } else {
                idx = idx.saturating_add(1_usize);
                tok.kind
            };
            if let Some(&next) = self.tokens.get(idx)
                && next
                    .flags
                    .has_any(ElixirLexFlags(TOK_FLAG_PRECEDED_BY_NEWLINE))
                    == ElixirFlag::Yes
                && continues_stab_lhs_across_newline(prev_kind, next) == ElixirFlag::No
            {
                return ElixirFlag::No;
            }
        }
        ElixirFlag::No
    }

    /// Check whether a `KwDo` appears at depth 0 before any enclosing delimiter or unrelated newline.
    pub(crate) fn has_do_before_delim(&self) -> ElixirFlag {
        let mut idx = self.pos.0;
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
                    && matched != ExMatchDelim::NONE
                    && let Ok(close_idx) = matched.to_tok_pos()
                    && close_idx.0 >= idx
                {
                    let close_kind = match self.tokens.get(close_idx.0) {
                        Some(ctok) => ctok.kind,
                        None => tok.kind,
                    };
                    idx = close_idx.0.saturating_add(1_usize);
                    close_kind
                } else {
                    return ElixirFlag::No;
                }
            } else {
                idx = idx.saturating_add(1_usize);
                tok.kind
            };
            if let Some(&next) = self.tokens.get(idx)
                && next
                    .flags
                    .has_any(ElixirLexFlags(TOK_FLAG_PRECEDED_BY_NEWLINE))
                    == ElixirFlag::Yes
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
        node: ExDraftNodeId,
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
            && dnode
                .meta()
                .call_flags
                .has_any(DraftCallFlags(DRAFT_FLAG_HAS_DO))
                == ElixirFlag::No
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
        && next
            .flags
            .has_any(ElixirLexFlags(TOK_FLAG_FOLLOWED_BY_SPACE))
            == ElixirFlag::Yes
    {
        return ElixirFlag::Yes;
    }
    ElixirFlag::No
}
