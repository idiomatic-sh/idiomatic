//! Core stateful driver [`YamlFlatParser`] owning lookahead, token helpers, and passive preorder tree buffering.

use crate::constants::ERR_INVALID_YAML;
use crate::scanner::YamlScanner;
use crate::scanner_chars::YamlMatch;
use crate::scanner_dispatch;
use crate::syntax::{BlockScalarInfo, Field, LexToken, NodeFlagEntry, NodeKind, TokenPresence};
use crate::types::{
    NodeFlagBitWords, TokenSeq, YamlOpenFrame, YamlOpenHandle, YamlOptionalNode, YamlParseFrame,
    YamlScanToken, YamlScanTokenKind, YamlSource, YamlStreamPhase, YamlTreeBuffer,
};
use ryo_parser::tree::errors::{InvariantError, ParseError, SiblingPosition};
use ryo_parser::tree::schema::{NodeIndex, SourceOffset};
use ryo_parser::tree::types::{
    BufferCapacity, BuilderCapacity, FlatNode, FlatNodeParts, FlatTree, NodeCount, ParserSource,
    SiblingLink, SourceSpan,
};

/// Advance the previous sibling's [`SiblingPosition`] when appending a following sibling.
#[inline]
const fn append_following_sibling(prev: SiblingPosition) -> SiblingPosition {
    match prev {
        SiblingPosition::Only | SiblingPosition::First => SiblingPosition::First,
        SiblingPosition::Last | SiblingPosition::Middle => SiblingPosition::Middle,
    }
}

impl YamlOpenHandle {
    /// Preorder index of the opened branch node.
    #[inline]
    pub(crate) const fn index(self) -> NodeIndex {
        self.index
    }
}

impl YamlTreeBuffer {
    /// Construct an empty preorder tree buffer with zero heap allocations.
    #[inline]
    pub(crate) const fn empty() -> Self {
        Self {
            nodes: Vec::new(),
            frames: Vec::new(),
            last_root: SiblingLink::None,
        }
    }

    /// Clear all nodes and frames, shrinking capacities to bounded caps.
    #[inline]
    pub(crate) fn reset(&mut self, caps: BuilderCapacity) {
        let max_nodes = usize::from(caps.nodes);
        let max_frames = usize::from(caps.frames);
        self.nodes.clear();
        if self.nodes.capacity() > max_nodes {
            self.nodes.shrink_to(max_nodes);
        }
        self.frames.clear();
        if self.frames.capacity() > max_frames {
            self.frames.shrink_to(max_frames);
        }
        self.last_root = SiblingLink::None;
    }

    /// Total retained capacity across buffered nodes and open frames.
    #[inline]
    pub(crate) fn retained_capacity(&self) -> BufferCapacity {
        BufferCapacity::from(self.nodes.capacity().saturating_add(self.frames.capacity()))
    }

    /// Reserve exact capacity for at least `min_capacity` nodes.
    #[inline]
    pub(crate) fn reserve_nodes_exact(&mut self, min_capacity: BufferCapacity) {
        let target = usize::from(min_capacity);
        if self.nodes.capacity() < target {
            self.nodes
                .reserve_exact(target.saturating_sub(self.nodes.len()));
        }
    }

    /// Number of emitted preorder nodes.
    #[inline]
    pub(crate) fn node_count(&self) -> NodeCount {
        NodeCount::from(self.nodes.len())
    }

    /// Checked index that will be assigned to the next emitted node.
    #[inline]
    pub(crate) fn next_index(&self) -> Result<NodeIndex, ParseError> {
        NodeIndex::try_from(self.nodes.len())
    }

    /// Borrow emitted flat preorder nodes slice.
    #[inline]
    pub(crate) fn nodes(&self) -> &[FlatNode<NodeKind, Field>] {
        self.nodes.as_slice()
    }

    /// Borrow the flat preorder tree view.
    #[inline]
    pub(crate) fn as_tree(&self) -> FlatTree<'_, NodeKind, Field> {
        FlatTree::from(self.nodes.as_slice())
    }

    /// Validate all structural and UTF-8 span invariants against `source`.
    #[inline]
    pub(crate) fn validate_finished(&self, source: ParserSource<'_>) -> Result<(), ParseError> {
        if !self.frames.is_empty() {
            return Err(ParseError::UnclosedBuilderFrames {
                remaining: self.frames.len(),
            });
        }
        if self.nodes.is_empty() {
            return Err(ParseError::EmptyTree);
        }
        let tree = FlatTree::from(self.nodes.as_slice());
        let validated = tree.validate(source)?;
        debug_assert_eq!(
            validated.as_slice().len(),
            self.nodes.len(),
            "validated flat tree preserves node count"
        );
        Ok(())
    }

    /// Borrow the finished [`FlatTree`] when all open frames are closed and non-empty.
    #[inline]
    pub(crate) fn finish(&self) -> Result<FlatTree<'_, NodeKind, Field>, ParseError> {
        if !self.frames.is_empty() {
            return Err(ParseError::UnclosedBuilderFrames {
                remaining: self.frames.len(),
            });
        }
        if self.nodes.is_empty() {
            return Err(ParseError::EmptyTree);
        }
        Ok(FlatTree::from(self.nodes.as_slice()))
    }

    /// Checked O(1) span lookup of an already-emitted node.
    #[inline]
    pub(crate) fn node_span(&self, index: NodeIndex) -> Result<SourceSpan, ParseError> {
        let pos = index.to_count().map(usize::from)?;
        let node = self.nodes.get(pos).ok_or(ParseError::InvalidTree(
            InvariantError::NodeOutOfBounds {
                index: u32::from(index),
                len: self.nodes.len(),
            },
        ))?;
        Ok(node.span())
    }

    /// Link a newly pushed node at `new_index` into its enclosing parent's direct sibling chain in O(1).
    #[inline]
    fn link_next_child(&mut self, new_index: NodeIndex) -> Result<SiblingPosition, ParseError> {
        let prev_link = if let Some(frame) = self.frames.last_mut() {
            let prev = frame.last_child;
            frame.last_child = SiblingLink::Node(new_index);
            prev
        } else {
            let prev = self.last_root;
            self.last_root = SiblingLink::Node(new_index);
            prev
        };
        match prev_link {
            SiblingLink::None => Ok(SiblingPosition::Only),
            SiblingLink::Node(prev_index) => {
                let prev_pos = prev_index.to_count().map(usize::from)?;
                if let Some(prev_slot) = self.nodes.get_mut(prev_pos) {
                    let prev = *prev_slot;
                    *prev_slot = FlatNode::from(FlatNodeParts {
                        kind: prev.kind(),
                        field: prev.field(),
                        span: prev.span(),
                        subtree_end: prev.subtree_end(),
                        sibling_position: append_following_sibling(prev.sibling_position()),
                    });
                }
                Ok(SiblingPosition::Last)
            }
        }
    }

    /// Open a branch node in preorder, incrementally linking it with any preceding sibling in O(1).
    #[inline]
    pub(crate) fn open_node(
        &mut self,
        kind: NodeKind,
        field: Field,
        start: SourceOffset,
    ) -> Result<YamlOpenHandle, ParseError> {
        let index = NodeIndex::try_from(self.nodes.len())?;
        let next = index.checked_next()?;
        let sibling_position = self.link_next_child(index)?;
        self.nodes.push(FlatNode::from(FlatNodeParts {
            kind,
            field,
            span: SourceSpan::range(start, start),
            subtree_end: next,
            sibling_position,
        }));
        self.frames.push(YamlOpenFrame {
            index,
            last_child: SiblingLink::None,
        });
        Ok(YamlOpenHandle { index })
    }

    /// Update the production kind of an open branch node in O(1).
    #[inline]
    pub(crate) fn set_open_kind(
        &mut self,
        handle: YamlOpenHandle,
        kind: NodeKind,
    ) -> Result<(), ParseError> {
        let pos = handle.index.to_count().map(usize::from)?;
        let len = self.nodes.len();
        let slot = self.nodes.get_mut(pos).ok_or(ParseError::InvalidTree(
            InvariantError::NodeOutOfBounds {
                index: u32::from(handle.index),
                len,
            },
        ))?;
        let cur = *slot;
        *slot = FlatNode::from(FlatNodeParts {
            kind,
            field: cur.field(),
            span: cur.span(),
            subtree_end: cur.subtree_end(),
            sibling_position: cur.sibling_position(),
        });
        Ok(())
    }

    /// Update the span of an open branch node in O(1).
    #[inline]
    pub(crate) fn update_open_span(
        &mut self,
        handle: YamlOpenHandle,
        span: SourceSpan,
    ) -> Result<(), ParseError> {
        let pos = handle.index.to_count().map(usize::from)?;
        let len = self.nodes.len();
        let slot = self.nodes.get_mut(pos).ok_or(ParseError::InvalidTree(
            InvariantError::NodeOutOfBounds {
                index: u32::from(handle.index),
                len,
            },
        ))?;
        let cur = *slot;
        *slot = FlatNode::from(FlatNodeParts {
            kind: cur.kind(),
            field: cur.field(),
            span,
            subtree_end: cur.subtree_end(),
            sibling_position: cur.sibling_position(),
        });
        Ok(())
    }

    /// Extend the exclusive end offset of an already-emitted node in O(1).
    #[inline]
    pub(crate) fn extend_node_end(
        &mut self,
        index: NodeIndex,
        end: SourceOffset,
    ) -> Result<(), ParseError> {
        let pos = index.to_count().map(usize::from)?;
        let len = self.nodes.len();
        let slot = self.nodes.get_mut(pos).ok_or(ParseError::InvalidTree(
            InvariantError::NodeOutOfBounds {
                index: u32::from(index),
                len,
            },
        ))?;
        let cur = *slot;
        if end > cur.end() {
            *slot = FlatNode::from(FlatNodeParts {
                kind: cur.kind(),
                field: cur.field(),
                span: SourceSpan::range(cur.start(), end),
                subtree_end: cur.subtree_end(),
                sibling_position: cur.sibling_position(),
            });
        }
        Ok(())
    }

    /// Close the innermost open branch node, updating its end offset and `subtree_end`.
    #[inline]
    pub(crate) fn close_node(
        &mut self,
        handle: YamlOpenHandle,
        end: SourceOffset,
    ) -> Result<NodeIndex, ParseError> {
        let Some(top) = self.frames.pop() else {
            return Err(ParseError::UnbalancedBuilderFrame {
                expected: u32::from(NodeIndex::ROOT),
                actual: u32::from(handle.index),
            });
        };
        if top.index != handle.index {
            self.frames.push(top);
            return Err(ParseError::UnbalancedBuilderFrame {
                expected: u32::from(top.index),
                actual: u32::from(handle.index),
            });
        }
        let subtree_end = NodeIndex::try_from(self.nodes.len())?;
        let pos = handle.index.to_count().map(usize::from)?;
        let len = self.nodes.len();
        let slot = self.nodes.get_mut(pos).ok_or(ParseError::InvalidTree(
            InvariantError::NodeOutOfBounds {
                index: u32::from(handle.index),
                len,
            },
        ))?;
        let cur = *slot;
        *slot = FlatNode::from(FlatNodeParts {
            kind: cur.kind(),
            field: cur.field(),
            span: SourceSpan::range(cur.start(), end),
            subtree_end,
            sibling_position: cur.sibling_position(),
        });
        Ok(handle.index)
    }

    /// Close the innermost open branch node, updating both its span and `subtree_end`.
    #[inline]
    pub(crate) fn close_node_with_span(
        &mut self,
        handle: YamlOpenHandle,
        span: SourceSpan,
    ) -> Result<NodeIndex, ParseError> {
        self.update_open_span(handle, span)?;
        self.close_node(handle, span.end)
    }

    /// Push a complete leaf node in preorder, incrementally linking it with any preceding sibling in O(1).
    #[inline]
    pub(crate) fn push_leaf(
        &mut self,
        kind: NodeKind,
        field: Field,
        span: SourceSpan,
    ) -> Result<NodeIndex, ParseError> {
        let index = NodeIndex::try_from(self.nodes.len())?;
        let next = index.checked_next()?;
        let sibling_position = self.link_next_child(index)?;
        self.nodes.push(FlatNode::from(FlatNodeParts {
            kind,
            field,
            span,
            subtree_end: next,
            sibling_position,
        }));
        Ok(index)
    }
}

/// Optional peeked token without bare `Option`.
#[derive(Clone, Copy, Debug)]
pub(crate) enum YamlPeekSlot {
    /// No token buffered in lookahead.
    Empty,
    /// One lookahead token buffered.
    Ready(YamlScanToken),
}

/// Strictly iterative O(1)-stack YAML 1.2 parser writing directly into [`YamlTreeBuffer`].
pub(crate) struct YamlFlatParser<'src, 'buf> {
    /// Borrowed UTF-8 YAML source text.
    pub(crate) source: YamlSource<'src>,
    /// Validated total UTF-8 source byte length.
    pub(crate) source_len: SourceOffset,
    /// Streaming YAML 1.2 scanner.
    pub(crate) scanner: YamlScanner<'src, 'buf>,
    /// One-token lookahead buffer.
    pub(crate) peeked: YamlPeekSlot,
    /// Reusable explicit iterative continuation stack (zero recursion).
    pub(crate) frames: &'buf mut Vec<YamlParseFrame>,
    /// Target passive preorder AST node buffer.
    pub(crate) builder: &'buf mut YamlTreeBuffer,
    /// Sparse sorted per-node scalar/document auxiliary flags buffer (`Plain` omitted).
    pub(crate) node_flags: &'buf mut Vec<NodeFlagEntry>,
    /// Dense 1-bit-per-node auxiliary flag bitset (`Plain` clear, non-`Plain` set).
    pub(crate) node_flag_bits: &'buf mut NodeFlagBitWords,
    /// Target sorted block-scalar metadata buffer.
    pub(crate) block_scalars: &'buf mut Vec<BlockScalarInfo>,
    /// Exact bitset of lexical tokens observed during parsing.
    pub(crate) present_tokens: &'buf mut TokenPresence,
}

impl YamlFlatParser<'_, '_> {
    /// Build a `ParseError::Syntax` at valid UTF-8 byte span `(start, end)`.
    #[inline]
    pub(crate) fn syntax_err(start: SourceOffset, end: SourceOffset) -> ParseError {
        ParseError::Syntax {
            start: u32::from(start),
            end: u32::from(end),
            message: ERR_INVALID_YAML,
        }
    }

    /// Peek the next token without consuming it.
    #[inline]
    pub(crate) fn peek(&mut self) -> Result<YamlScanToken, ParseError> {
        if let YamlPeekSlot::Ready(tok) = self.peeked {
            return Ok(tok);
        }
        let tok = self.read_scanner_token()?;
        self.peeked = YamlPeekSlot::Ready(tok);
        Ok(tok)
    }

    /// Consume and discard the next token.
    #[inline]
    pub(crate) fn eat_tok(&mut self) -> Result<(), ParseError> {
        let YamlScanToken { .. } = self.next_tok()?;
        Ok(())
    }

    /// Consume and return the next token.
    #[inline]
    pub(crate) fn next_tok(&mut self) -> Result<YamlScanToken, ParseError> {
        if let YamlPeekSlot::Ready(tok) = self.peeked {
            self.peeked = YamlPeekSlot::Empty;
            return Ok(tok);
        }
        self.read_scanner_token()
    }

    /// Poll one raw token from `self.scanner`.
    #[inline]
    fn read_scanner_token(&mut self) -> Result<YamlScanToken, ParseError> {
        if self.scanner.stream_phase == YamlStreamPhase::Finished {
            return Err(Self::syntax_err(self.source_len, self.source_len));
        }
        loop {
            let need_more = if self.scanner.buf.tokens.is_empty() {
                YamlMatch::Matched
            } else {
                self.scanner.stale_simple_keys().map_err(ParseError::from)?;
                self.scanner.has_blocking_simple_key()
            };
            if need_more == YamlMatch::Unmatched {
                break;
            }
            scanner_dispatch::fetch_next_token(&mut self.scanner).map_err(ParseError::from)?;
        }
        let Some(token) = self.scanner.buf.tokens.pop_front() else {
            return Err(ParseError::from(
                self.scanner.syntax_error(self.scanner.pos),
            ));
        };
        self.scanner.tokens_parsed = TokenSeq(self.scanner.tokens_parsed.0.saturating_add(1_usize));
        if token.kind == YamlScanTokenKind::StreamEnd {
            self.scanner.stream_phase = YamlStreamPhase::Finished;
        }
        Ok(token)
    }

    /// Record that `token` appeared in this YAML stream.
    #[inline]
    pub(crate) fn mark_token(&mut self, token: LexToken) {
        self.present_tokens.mark(token);
    }

    /// Record a non-`Plain` auxiliary flag bit for `index` in the dense O(1) bitset.
    #[inline]
    pub(crate) fn mark_node_flag_bit(&mut self, index: NodeIndex) -> Result<(), ParseError> {
        let idx = index.to_count().map(usize::from)?;
        let word_idx = idx >> 6_u32;
        let needed = word_idx.saturating_add(1_usize);
        if self.node_flag_bits.0.len() < needed {
            self.node_flag_bits.0.resize(needed, 0_u64);
        }
        if let Some(word) = self.node_flag_bits.0.get_mut(word_idx) {
            *word |= 1_u64 << (idx & 63_usize);
        }
        Ok(())
    }

    /// Finalize a container span from its start offset and first/last emitted children.
    pub(crate) fn close_container(
        &mut self,
        handle: YamlOpenHandle,
        start_pos: SourceOffset,
        first_child: YamlOptionalNode,
        last_child: YamlOptionalNode,
    ) -> Result<(), ParseError> {
        let span_start = match first_child {
            YamlOptionalNode::At(first) => self.builder.node_span(first)?.start.min(start_pos),
            YamlOptionalNode::Absent => start_pos,
        };
        let span_end = match last_child {
            YamlOptionalNode::At(last) => self.builder.node_span(last)?.end.max(start_pos),
            YamlOptionalNode::Absent => start_pos,
        };
        let closed = self
            .builder
            .close_node_with_span(handle, SourceSpan::range(span_start, span_end))?;
        debug_assert_eq!(closed, handle.index(), "closed container handle must match");
        Ok(())
    }
}
