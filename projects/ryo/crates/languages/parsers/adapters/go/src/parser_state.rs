//! Iterative Go 1.24 parser state and draft arena helpers.

use crate::constants::{
    GO_EMPTY_STR, GO_ERR_MISSING_NODE, GO_ERR_UNEXPECTED_TOK, STR_FLAG_ESCAPED,
};
use crate::parser_frames::GoParseFrame;
use crate::parser_stmt_frames::GoSwitchGuardCtx;
#[cfg(test)]
use crate::schema::LookaheadSteps;
use crate::schema::{
    ExprNest, GoBytePos, GoDraftNodeId, GoDraftSpan, GoMatchDelim, GoSourceBytes, GoSourceSlice,
    GoSyntaxMsg, GoTokPos, LexFlags,
};
use crate::syntax::{Field, LexFlag, NodeKind};
use crate::tokens::{LexKind, LexToken, Operator, Token};
use ryo_parser::tree::errors::{InvariantError, ParseError};
use ryo_parser::tree::schema::{NO_NODE, NodeIndex, SOURCE_OFFSET_ZERO, SourceOffset};
use ryo_parser::tree::types::{BufferCapacity, NodeCount, SiblingLink, SourceSpan};

/// Whether a [`GoDraftNode`] is already linked as a child of a parent node.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum GoAttachState {
    /// Detached draft node available to attach to a parent.
    Detached,
    /// Already linked under a parent node.
    Attached,
}

/// Passive linked draft AST node owned by [`GoDraftArena`].
#[derive(Clone, Copy, Debug)]
pub(crate) struct GoDraftNode {
    /// Go 1.24 AST production kind.
    kind: NodeKind,
    /// Incoming structural parent field.
    field: Field,
    /// Inclusive UTF-8 start byte offset.
    start: SourceOffset,
    /// Exclusive UTF-8 end byte offset.
    end: SourceOffset,
    /// Operator tag carried by operator nodes.
    meta: Operator,
    /// First direct child link (`SiblingLink::None` for leaves).
    first_child: SiblingLink,
    /// Last direct child link (`SiblingLink::None` for leaves).
    last_child: SiblingLink,
    /// Next direct sibling link (`SiblingLink::None` for last child).
    next_sibling: SiblingLink,
    /// Whether this node is already attached under a parent.
    attached: GoAttachState,
}

impl GoDraftNode {
    /// Go AST production kind.
    #[inline]
    pub(crate) const fn kind(self) -> NodeKind {
        self.kind
    }

    /// Incoming structural parent field.
    #[inline]
    pub(crate) const fn field(self) -> Field {
        self.field
    }

    /// Inclusive start byte offset.
    #[inline]
    pub(crate) const fn start(self) -> SourceOffset {
        self.start
    }

    /// Exclusive end byte offset.
    #[inline]
    pub(crate) const fn end(self) -> SourceOffset {
        self.end
    }

    /// Operator metadata tag.
    #[inline]
    pub(crate) const fn meta(self) -> Operator {
        self.meta
    }

    /// First direct child link.
    #[inline]
    pub(crate) const fn first_child(self) -> SiblingLink {
        self.first_child
    }

    /// Last direct child link.
    #[inline]
    pub(crate) const fn last_child(self) -> SiblingLink {
        self.last_child
    }

    /// Next direct sibling link.
    #[inline]
    pub(crate) const fn next_sibling(self) -> SiblingLink {
        self.next_sibling
    }

    /// Update production kind in place.
    #[inline]
    pub(crate) const fn set_kind(&mut self, kind: NodeKind) {
        self.kind = kind;
    }

    /// Update incoming field in place.
    #[inline]
    pub(crate) const fn set_field(&mut self, field: Field) {
        self.field = field;
    }

    /// Update operator metadata in place.
    #[inline]
    pub(crate) const fn set_meta(&mut self, meta: Operator) {
        self.meta = meta;
    }

    /// Update exclusive end byte offset in place.
    #[inline]
    pub(crate) const fn set_end(&mut self, end: SourceOffset) {
        self.end = end;
    }
}

/// Passive reusable linked draft AST arena owned by [`crate::Storage`].
#[derive(Debug)]
pub(crate) struct GoDraftArena {
    /// Linked draft nodes allocated during parsing.
    nodes: Vec<GoDraftNode>,
}

impl GoDraftArena {
    /// Allocate an empty draft arena with zero heap capacity.
    #[inline]
    pub(crate) const fn empty() -> Self {
        Self { nodes: Vec::new() }
    }

    /// Total retained element capacity.
    #[inline]
    pub(crate) fn retained_capacity(&self) -> BufferCapacity {
        BufferCapacity::from(self.nodes.capacity())
    }

    /// Total number of allocated draft nodes.
    #[inline]
    pub(crate) fn node_count(&self) -> NodeCount {
        NodeCount::from(self.nodes.len())
    }

    /// Ensure capacity for at least `min_capacity` draft nodes.
    #[inline]
    pub(crate) fn reserve(&mut self, min_capacity: BufferCapacity) {
        let target = usize::from(min_capacity);
        if self.nodes.capacity() < target {
            self.nodes.reserve(target.saturating_sub(self.nodes.len()));
        }
    }

    /// Clear all draft nodes and shrink retained capacity back to `max_node_cap`.
    #[inline]
    pub(crate) fn release_scratch(&mut self, max_node_cap: BufferCapacity) {
        let cap = usize::from(max_node_cap);
        self.nodes.clear();
        if self.nodes.capacity() > cap {
            self.nodes.shrink_to(cap);
        }
    }

    /// Checked read lookup of draft node `index`.
    #[inline]
    pub(crate) fn get(&self, index: NodeIndex) -> Result<&GoDraftNode, ParseError> {
        let pos = usize::try_from(u32::from(index)).map_err(|_| ParseError::NodeIndexOverflow { index: usize::MAX })?;
        self.nodes
            .get(pos)
            .ok_or(ParseError::InvalidTree(InvariantError::NodeOutOfBounds {
                index: u32::from(index),
                len: self.nodes.len(),
            }))
    }

    /// Checked mutable lookup of draft node `index`.
    #[inline]
    pub(crate) fn get_mut(&mut self, index: NodeIndex) -> Result<&mut GoDraftNode, ParseError> {
        let pos = usize::try_from(u32::from(index)).map_err(|_| ParseError::NodeIndexOverflow { index: usize::MAX })?;
        let len = self.nodes.len();
        self.nodes
            .get_mut(pos)
            .ok_or(ParseError::InvalidTree(InvariantError::NodeOutOfBounds {
                index: u32::from(index),
                len,
            }))
    }

    /// Checked span lookup of draft node `index`.
    #[inline]
    pub(crate) fn span(&self, index: NodeIndex) -> Result<SourceSpan, ParseError> {
        let node = self.get(index)?;
        Ok(SourceSpan { start: node.start, end: node.end })
    }

    /// Allocate one detached [`GoDraftNode`] and return its checked [`NodeIndex`].
    #[inline]
    pub(crate) fn alloc(
        &mut self,
        kind: NodeKind,
        field: Field,
        span: SourceSpan,
        meta: Operator,
    ) -> Result<NodeIndex, ParseError> {
        let idx = NodeIndex::try_from(self.nodes.len())?;
        self.nodes.push(GoDraftNode {
            kind,
            field,
            start: span.start,
            end: span.end,
            meta,
            first_child: SiblingLink::None,
            last_child: SiblingLink::None,
            next_sibling: SiblingLink::None,
            attached: GoAttachState::Detached,
        });
        Ok(idx)
    }

    /// Append `child` to the tail of `parent`'s direct children in O(1) with `field`.
    #[inline]
    pub(crate) fn append_child_with_field(
        &mut self,
        parent: NodeIndex,
        child: NodeIndex,
        field: Field,
    ) -> Result<(), ParseError> {
        let len = self.nodes.len();
        if parent == child {
            return Err(ParseError::InvalidTree(InvariantError::NodeOutOfBounds {
                index: u32::from(child),
                len,
            }));
        }
        let parent_pos = usize::try_from(u32::from(parent)).map_err(|_| ParseError::NodeIndexOverflow { index: usize::MAX })?;
        if parent_pos >= len {
            return Err(ParseError::InvalidTree(InvariantError::NodeOutOfBounds {
                index: u32::from(parent),
                len,
            }));
        }
        let child_pos = usize::try_from(u32::from(child)).map_err(|_| ParseError::NodeIndexOverflow { index: usize::MAX })?;
        let Some(child_slot) = self.nodes.get_mut(child_pos) else {
            return Err(ParseError::InvalidTree(InvariantError::NodeOutOfBounds {
                index: u32::from(child),
                len,
            }));
        };
        if child_slot.attached == GoAttachState::Attached {
            return Err(ParseError::InvalidTree(InvariantError::NodeOutOfBounds {
                index: u32::from(child),
                len,
            }));
        }
        child_slot.field = field;
        child_slot.next_sibling = SiblingLink::None;
        child_slot.attached = GoAttachState::Attached;
        let (child_start, child_end) = (child_slot.start, child_slot.end);
        let Some(parent_slot) = self.nodes.get_mut(parent_pos) else {
            return Err(ParseError::InvalidTree(InvariantError::NodeOutOfBounds {
                index: u32::from(parent),
                len,
            }));
        };
        if child_start < parent_slot.start {
            parent_slot.start = child_start;
        }
        if child_end > parent_slot.end {
            parent_slot.end = child_end;
        }
        let prev_last = parent_slot.last_child;
        if parent_slot.first_child == SiblingLink::None {
            parent_slot.first_child = SiblingLink::Node(child);
        }
        parent_slot.last_child = SiblingLink::Node(child);
        if let SiblingLink::Node(prev_idx) = prev_last {
            let prev_pos = usize::try_from(u32::from(prev_idx)).map_err(|_| ParseError::NodeIndexOverflow { index: usize::MAX })?;
            if let Some(prev_slot) = self.nodes.get_mut(prev_pos) {
                prev_slot.next_sibling = SiblingLink::Node(child);
            }
        }
        Ok(())
    }

    /// Detach and return the first direct child of `parent` in O(1).
    #[inline]
    pub(crate) fn detach_first_child(
        &mut self,
        parent: NodeIndex,
    ) -> Result<SiblingLink, ParseError> {
        let len = self.nodes.len();
        let parent_pos = usize::try_from(u32::from(parent)).map_err(|_| ParseError::NodeIndexOverflow { index: usize::MAX })?;
        let Some(&parent_node) = self.nodes.get(parent_pos) else {
            return Err(ParseError::InvalidTree(InvariantError::NodeOutOfBounds {
                index: u32::from(parent),
                len,
            }));
        };
        let SiblingLink::Node(first_idx) = parent_node.first_child else {
            return Ok(SiblingLink::None);
        };
        let first_pos = usize::try_from(u32::from(first_idx)).map_err(|_| ParseError::NodeIndexOverflow { index: usize::MAX })?;
        let Some(first_slot) = self.nodes.get_mut(first_pos) else {
            return Err(ParseError::InvalidTree(InvariantError::NodeOutOfBounds {
                index: u32::from(first_idx),
                len,
            }));
        };
        let next = first_slot.next_sibling;
        first_slot.next_sibling = SiblingLink::None;
        first_slot.attached = GoAttachState::Detached;
        if let Some(parent_slot) = self.nodes.get_mut(parent_pos) {
            parent_slot.first_child = next;
            if next == SiblingLink::None {
                parent_slot.last_child = SiblingLink::None;
            }
        }
        Ok(SiblingLink::Node(first_idx))
    }
}

/// Whether draft AST arena operations have preserved every structural invariant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GoDraftInvariant {
    /// Every node allocation and child/parent link succeeded within bounds.
    Valid,
    /// An index overflow or missing draft record occurred and must fail loudly.
    Violated,
}

/// Convert a [`SourceOffset`] byte offset into a [`GoBytePos`] without lossy `.unwrap_or*`.
#[inline]
pub(crate) fn offset_to_byte_pos(offset: SourceOffset) -> GoBytePos {
    match usize::try_from(u32::from(offset)) {
        Ok(wide) => GoBytePos(wide),
        Err(_) => GoBytePos(usize::MAX),
    }
}

/// Convert a [`GoMatchDelim`] token index into a [`GoTokPos`] without lossy `.unwrap_or*`.
#[inline]
fn delim_to_tok_pos(delim: GoMatchDelim) -> GoTokPos {
    match usize::try_from(delim.0) {
        Ok(wide) => GoTokPos(wide),
        Err(_) => GoTokPos(usize::MAX),
    }
}

/// Compute end byte offset of one Go escape sequence starting at `\` at `pos` inside `bytes[..limit]`.
fn escape_len(bytes: GoSourceBytes<'_>, pos: GoBytePos, limit: GoBytePos) -> GoBytePos {
    let next = pos.add_one();
    let len = match bytes.0.get(next.0).copied() {
        Some(b'x' | b'0'..=b'7') => 4_usize,
        Some(b'u') => 6_usize,
        Some(b'U') => 10_usize,
        Some(_) => 2_usize,
        None => 1_usize,
    };
    GoBytePos(pos.add(GoBytePos(len)).0.min(limit.0))
}

/// Iterative Go 1.24 parser state writing directly into reusable draft node storage.
pub(crate) struct GoParserState<'src, 'buf> {
    /// Borrowed full UTF-8 source text (all offsets are directly in `source` byte coordinates).
    pub(crate) source: GoSourceSlice<'src>,
    /// Validated source byte length (`<= u32::MAX`).
    pub(crate) src_len: SourceOffset,
    /// Borrowed pre-lexed Go token stream ending with `LexKind::Eof`.
    pub(crate) tokens: &'buf [LexToken],
    /// Precomputed O(1) bidirectional matching delimiter indices (`open <-> close`).
    pub(crate) matching_delim: &'buf [GoMatchDelim],
    /// Current cursor index inside `tokens`.
    pub(crate) pos: GoTokPos,
    /// Reusable passive linked draft AST node arena.
    pub(crate) draft: &'buf mut GoDraftArena,
    /// Reusable explicit iterative continuation stack.
    pub(crate) frames: &'buf mut Vec<GoParseFrame>,
    /// Reusable explicit completed-node result stack.
    pub(crate) values: &'buf mut Vec<GoDraftNodeId>,
    /// Expression nesting depth (`< 0` suppresses `T{...}` composite literals in control headers).
    pub(crate) xnest: ExprNest,
    /// Whether `.(type)` stops postfix parsing inside a type-switch guard.
    pub(crate) guard_ctx: GoSwitchGuardCtx,
    /// Sticky structural invariant tracker failing loudly on any draft corruption or overflow.
    pub(crate) draft_invariant: GoDraftInvariant,
    /// Test-only counter of lookahead token inspections proving linear O(D) delimiter work.
    #[cfg(test)]
    pub(crate) lookahead_steps: LookaheadSteps,
}

impl<'src> GoParserState<'src, '_> {
    /// Record one lookahead token inspection under unit tests.
    #[cfg(test)]
    #[inline]
    pub(crate) fn note_lookahead_step(&mut self) {
        self.lookahead_steps = LookaheadSteps(self.lookahead_steps.0.saturating_add(1_usize));
    }

    /// Look up the [`LexKind`] at token index `idx`, returning [`LexKind::Eof`] past end.
    #[inline]
    pub(crate) fn token_kind_at(&self, idx: GoTokPos) -> LexKind {
        match self.tokens.get(idx.0) {
            Some(&tok) => tok.kind,
            None => LexKind::Eof,
        }
    }

    /// Look up [`GoDraftSpan`] for draft node `idx` without fabricating sentinels.
    #[inline]
    pub(crate) fn draft_span(&self, idx: GoDraftNodeId) -> GoDraftSpan {
        match NodeIndex::try_from(idx.0).and_then(|node_idx| self.draft.span(node_idx)) {
            Ok(span) => GoDraftSpan {
                start: span.start,
                end: span.end,
            },
            Err(_) => GoDraftSpan {
                start: SOURCE_OFFSET_ZERO,
                end: SOURCE_OFFSET_ZERO,
            },
        }
    }

    /// Look up the inclusive start byte offset for draft node `idx`, defaulting to `fallback` if absent.
    #[inline]
    pub(crate) fn draft_start_or(
        &self,
        idx: GoDraftNodeId,
        fallback: SourceOffset,
    ) -> SourceOffset {
        match NodeIndex::try_from(idx.0).and_then(|node_idx| self.draft.span(node_idx)) {
            Ok(span) => span.start,
            Err(_) => fallback,
        }
    }

    /// Look up the exclusive end byte offset for draft node `idx`, defaulting to `fallback` if absent.
    #[inline]
    pub(crate) fn draft_end_or(&self, idx: GoDraftNodeId, fallback: SourceOffset) -> SourceOffset {
        match NodeIndex::try_from(idx.0).and_then(|node_idx| self.draft.span(node_idx)) {
            Ok(span) => span.end,
            Err(_) => fallback,
        }
    }

    /// Peek the current lexical token (returns synthetic EOF token if past end).
    #[inline]
    pub(crate) fn cur(&self) -> LexToken {
        if let Some(&tok) = self.tokens.get(self.pos.0) {
            tok
        } else {
            LexToken {
                start: self.src_len,
                end: self.src_len,
                kind: LexKind::Eof,
                flags: LexFlags::EMPTY,
            }
        }
    }

    /// Peek the token `offset` positions ahead of `self.pos`.
    #[inline]
    pub(crate) fn peek(&self, offset: GoTokPos) -> LexToken {
        if let Some(&tok) = self.tokens.get(self.pos.add(offset).0) {
            tok
        } else {
            LexToken {
                start: self.src_len,
                end: self.src_len,
                kind: LexKind::Eof,
                flags: LexFlags::EMPTY,
            }
        }
    }

    /// Advance past and return the current token.
    #[inline]
    pub(crate) fn bump(&mut self) -> LexToken {
        let tok = self.cur();
        if self.pos.0 < self.tokens.len() {
            self.pos = self.pos.add_one();
        }
        tok
    }

    /// Advance `self.pos` by one token when the token itself is not needed.
    #[inline]
    pub(crate) fn advance(&mut self) {
        self.pos = self.pos.add_one();
    }

    /// Borrow source text covered by `tok`.
    #[inline]
    pub(crate) fn tok_text(&self, tok: LexToken) -> GoSourceSlice<'src> {
        let Some(text) = self
            .source
            .0
            .get(offset_to_byte_pos(tok.start).0..offset_to_byte_pos(tok.end).0)
        else {
            return GoSourceSlice(GO_EMPTY_STR);
        };
        GoSourceSlice(text)
    }

    /// Build a [`ParseError::Syntax`] diagnostic at the current token.
    #[inline]
    pub(crate) fn err_here(&self, message: GoSyntaxMsg) -> ParseError {
        let tok = self.cur();
        ParseError::Syntax {
            start: u32::from(tok.start),
            end: u32::from(tok.end),
            message: message.0,
        }
    }

    /// Expect and consume `expected`, returning its [`LexToken`] or a diagnostic error.
    #[inline]
    pub(crate) fn expect(&mut self, expected: LexKind) -> Result<LexToken, ParseError> {
        let tok = self.cur();
        if tok.kind == expected {
            self.pos = self.pos.add_one();
            Ok(tok)
        } else {
            Err(self.err_here(GoSyntaxMsg(GO_ERR_UNEXPECTED_TOK)))
        }
    }

    /// Expect and consume `expected` when its token span is not needed.
    #[inline]
    pub(crate) fn expect_kind(&mut self, expected: LexKind) -> Result<(), ParseError> {
        if self.cur().kind == expected {
            self.pos = self.pos.add_one();
            Ok(())
        } else {
            Err(self.err_here(GoSyntaxMsg(GO_ERR_UNEXPECTED_TOK)))
        }
    }

    /// Consume a single `Semi` or `AsiSemi` if present.
    #[inline]
    pub(crate) fn eat_semi(&mut self) -> LexFlag {
        if matches!(self.cur().kind, LexKind::Semi | LexKind::AsiSemi) {
            self.pos = self.pos.add_one();
            LexFlag::Yes
        } else {
            LexFlag::No
        }
    }

    /// Skip any consecutive synthetic `AsiSemi` tokens.
    #[inline]
    pub(crate) fn skip_asi_semis(&mut self) {
        while self.cur().kind == LexKind::AsiSemi {
            self.pos = self.pos.add_one();
        }
    }

    /// Allocate one new draft AST node and return its checked non-sentinel index.
    #[inline]
    pub(crate) fn alloc_node(
        &mut self,
        kind: NodeKind,
        start: SourceOffset,
        end: SourceOffset,
    ) -> GoDraftNodeId {
        if let Ok(idx) = self.draft.alloc(
            kind,
            Field::None,
            SourceSpan { start: start, end: end },
            Operator::None,
        ) {
            GoDraftNodeId(u32::from(idx))
        } else {
            self.draft_invariant = GoDraftInvariant::Violated;
            GoDraftNodeId::NONE
        }
    }

    /// Append `child` as the next child of `parent` with structural `field`, returning the new `last_child`.
    #[inline]
    pub(crate) fn append_child(
        &mut self,
        parent: GoDraftNodeId,
        last_child: GoDraftNodeId,
        child: GoDraftNodeId,
        field: Field,
    ) -> GoDraftNodeId {
        let (Ok(parent_idx), Ok(child_idx)) =
            (NodeIndex::try_from(parent.0), NodeIndex::try_from(child.0))
        else {
            self.draft_invariant = GoDraftInvariant::Violated;
            return child;
        };
        debug_assert_eq!(
            self.draft
                .get(parent_idx)
                .map(|node| u32::from(node.last_child())),
            Ok(last_child.0),
            "tracked last_child must agree with GoDraftArena tail"
        );
        if self
            .draft
            .append_child_with_field(parent_idx, child_idx, field)
            .is_err()
        {
            self.draft_invariant = GoDraftInvariant::Violated;
        }
        child
    }

    /// Append `child` as the final child of `parent` when its trailing handle is not needed again.
    #[inline]
    pub(crate) fn append_final_child(
        &mut self,
        parent: GoDraftNodeId,
        last_child: GoDraftNodeId,
        child: GoDraftNodeId,
        field: Field,
    ) {
        let appended = self.append_child(parent, last_child, child, field);
        debug_assert_eq!(
            appended, child,
            "append_child must return the newly appended child index"
        );
    }

    /// Set the operator token tag on draft node `idx`.
    #[inline]
    pub(crate) fn set_op(&mut self, idx: GoDraftNodeId, op: Token) {
        if let Ok(node_idx) = NodeIndex::try_from(idx.0)
            && let Ok(node) = self.draft.get_mut(node_idx)
        {
            node.set_meta(Operator::Token(op));
        } else {
            self.draft_invariant = GoDraftInvariant::Violated;
        }
    }

    /// Set the operator enum directly on draft node `idx`.
    #[inline]
    pub(crate) fn set_operator(&mut self, idx: GoDraftNodeId, op: Operator) {
        if let Ok(node_idx) = NodeIndex::try_from(idx.0)
            && let Ok(node) = self.draft.get_mut(node_idx)
        {
            node.set_meta(op);
        } else {
            self.draft_invariant = GoDraftInvariant::Violated;
        }
    }

    /// Set the exclusive end byte offset on draft node `idx`.
    #[inline]
    pub(crate) fn set_end(&mut self, idx: GoDraftNodeId, end: SourceOffset) {
        if let Ok(node_idx) = NodeIndex::try_from(idx.0)
            && let Ok(node) = self.draft.get_mut(node_idx)
        {
            node.set_end(end);
        } else {
            self.draft_invariant = GoDraftInvariant::Violated;
        }
    }

    /// Pop one completed draft node index from `self.values`.
    #[inline]
    pub(crate) fn pop_val(&mut self) -> Result<GoDraftNodeId, ParseError> {
        self.values
            .pop()
            .ok_or_else(|| self.err_here(GoSyntaxMsg(GO_ERR_MISSING_NODE)))
    }

    /// Emit a `RawStringLiteral` or `InterpretedStringLiteral` with its exact content/escape children.
    pub(crate) fn emit_string_literal(&mut self, tok: LexToken) -> GoDraftNodeId {
        let tok_start = tok.start;
        let tok_end = tok.end;
        let inner_start = SourceOffset::from(u32::from(tok_start).saturating_add(1_u32));
        let inner_end = SourceOffset::from(
            u32::from(tok_end)
                .saturating_sub(1_u32)
                .max(u32::from(inner_start)),
        );
        if tok.kind == LexKind::RawStringLit {
            let node = self.alloc_node(NodeKind::RawStringLiteral, tok_start, tok_end);
            if inner_end > inner_start {
                let content =
                    self.alloc_node(NodeKind::RawStringLiteralContent, inner_start, inner_end);
                self.append_final_child(node, GoDraftNodeId::NONE, content, Field::None);
                self.set_end(node, tok_end);
            }
            return node;
        }
        let node = self.alloc_node(NodeKind::InterpretedStringLiteral, tok_start, tok_end);
        if inner_end <= inner_start {
            return node;
        }
        let mut last = GoDraftNodeId::NONE;
        if tok.flags.has_any(LexFlags(STR_FLAG_ESCAPED)) == LexFlag::No {
            let content = self.alloc_node(
                NodeKind::InterpretedStringLiteralContent,
                inner_start,
                inner_end,
            );
            self.append_final_child(node, last, content, Field::None);
            self.set_end(node, tok_end);
            return node;
        }
        let bytes = GoSourceBytes(self.source.0.as_bytes());
        let mut scan = offset_to_byte_pos(inner_start);
        let limit = offset_to_byte_pos(inner_end);
        let mut chunk_start = scan;
        while scan.0 < limit.0 {
            if bytes.0.get(scan.0) == Some(&b'\\') {
                if scan.0 > chunk_start.0 {
                    let (Ok(cstart), Ok(cend)) = (
                        SourceOffset::try_from(chunk_start.0),
                        SourceOffset::try_from(scan.0),
                    ) else {
                        self.draft_invariant = GoDraftInvariant::Violated;
                        return node;
                    };
                    let content =
                        self.alloc_node(NodeKind::InterpretedStringLiteralContent, cstart, cend);
                    last = self.append_child(node, last, content, Field::None);
                }
                let esc_end = escape_len(bytes, scan, limit);
                let (Ok(estart), Ok(eend)) = (
                    SourceOffset::try_from(scan.0),
                    SourceOffset::try_from(esc_end.0),
                ) else {
                    self.draft_invariant = GoDraftInvariant::Violated;
                    return node;
                };
                let esc = self.alloc_node(NodeKind::EscapeSequence, estart, eend);
                last = self.append_child(node, last, esc, Field::None);
                scan = esc_end;
                chunk_start = scan;
            } else {
                scan = scan.add_one();
            }
        }
        if limit.0 > chunk_start.0 {
            let (Ok(cstart), Ok(cend)) = (
                SourceOffset::try_from(chunk_start.0),
                SourceOffset::try_from(limit.0),
            ) else {
                self.draft_invariant = GoDraftInvariant::Violated;
                return node;
            };
            let content = self.alloc_node(NodeKind::InterpretedStringLiteralContent, cstart, cend);
            self.append_final_child(node, last, content, Field::None);
        }
        self.set_end(node, tok_end);
        node
    }

    /// Look up the matching delimiter index (`open <-> close`) in O(1) from precomputed `matching_delim`.
    #[inline]
    pub(crate) fn find_matching_delim(&mut self, delim_idx: GoTokPos) -> GoTokPos {
        #[cfg(test)]
        self.note_lookahead_step();
        let Some(&paired) = self.matching_delim.get(delim_idx.0) else {
            return GoTokPos(self.tokens.len());
        };
        if paired.0 == NO_NODE {
            GoTokPos(self.tokens.len())
        } else {
            delim_to_tok_pos(paired)
        }
    }
}
