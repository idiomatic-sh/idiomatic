//! Passive reusable worker-local YAML 1.2 parser storage and auxiliary invariant checks.

use crate::constants::{
    RETAIN_BLOCK_SCALAR_CAP, RETAIN_COMMENT_CAP, RETAIN_NODE_CAP, RETAIN_NODE_FLAG_BITS_CAP,
    RETAIN_NODE_FLAG_CAP, RETAIN_PARSE_FRAME_CAP, RETAIN_SCAN_STACK_CAP, RETAIN_SCAN_TOKEN_CAP,
};
use crate::syntax::{
    self, YamlBlockScalarInfo, YamlCommentSpan, YamlField, YamlFlagBits, YamlNodeFlagEntry,
    YamlNodeFlagState, YamlNodeFlags, YamlNodeKind, YamlParseSummary, YamlParsedView,
    YamlTokenPresence,
};
use crate::types::{NodeFlagBitSlice, YamlArena, YamlOptionalNode, YamlSource};
use ryo_parser::{
    BufferCapacity, FlatNode, FlatTree, NodeCount, ParseError, ParsedTree, ParserSource,
    SourceSpan, TreeInvariantError,
};

/// Passive reusable worker-local scanner, iterative parser, and flat-preorder YAML AST storage.
#[derive(Debug)]
pub struct YamlStorage {
    /// Passive reusable arena owning scanner scratch, parse frames, builder, and metadata side-tables.
    pub(crate) state: YamlArena,
}

impl YamlStorage {
    /// Allocate empty reusable worker-local YAML parser storage with zero initial heap allocations.
    #[must_use = "returns fresh worker-local YAML parser storage"]
    #[inline]
    pub const fn empty() -> Self {
        Self {
            state: YamlArena::empty(),
        }
    }

    /// Borrow a read-only view of the most recently parsed flat preorder tree and YAML metadata.
    #[must_use = "returns the borrowed flat tree and auxiliary YAML metadata"]
    #[inline]
    pub fn view(&self) -> YamlParsedView<'_> {
        YamlParsedView {
            tree: self.tree(),
            node_flags: self.node_flags(),
            node_flag_bits: self.node_flag_bits(),
            block_scalars: self.block_scalars(),
            comment_spans: self.comment_spans(),
            present_tokens: self.present_tokens(),
        }
    }

    /// Borrow the most recently parsed flat preorder tree slice.
    #[must_use = "returns the borrowed flat preorder YAML AST"]
    #[inline]
    pub fn tree(&self) -> FlatTree<'_, YamlNodeKind, YamlField> {
        self.state.builder.as_tree()
    }

    /// Borrow the sparse sorted per-node scalar/document auxiliary flags slice.
    #[must_use = "returns the sparse sorted YAML auxiliary flags slice"]
    #[inline]
    pub fn node_flags(&self) -> &[YamlNodeFlagEntry] {
        self.state.node_flags.as_slice()
    }

    /// Borrow the dense 1-bit-per-node auxiliary flag bitset.
    #[must_use = "returns the dense 1-bit-per-node YAML auxiliary flag bitset"]
    #[inline]
    pub fn node_flag_bits(&self) -> YamlFlagBits<'_> {
        YamlFlagBits(self.state.node_flag_bits.0.as_slice())
    }

    /// Return the exact bitset of YAML 1.2 lexical tokens observed during the most recent parse.
    #[must_use = "returns the exact bitset of lexical tokens observed during parsing"]
    #[inline]
    pub const fn present_tokens(&self) -> YamlTokenPresence {
        self.state.present_tokens
    }

    /// Borrow the sorted block-scalar metadata side-table.
    #[must_use = "returns the sorted YAML block-scalar metadata slice"]
    #[inline]
    pub fn block_scalars(&self) -> &[YamlBlockScalarInfo] {
        self.state.block_scalars.as_slice()
    }

    /// Borrow the sorted `#` comment spans captured during scanning.
    #[must_use = "returns the sorted YAML comment spans slice"]
    #[inline]
    pub fn comment_spans(&self) -> &[YamlCommentSpan] {
        self.state.scanner.comment_spans.as_slice()
    }

    /// Total retained element capacity across primary reusable AST/parser buffers.
    #[must_use = "returns total retained parser buffer element capacity"]
    #[inline]
    pub fn retained_capacity(&self) -> BufferCapacity {
        self.state.retained_capacity()
    }

    /// Clear all per-file state and shrink retained scratch capacities back to bounded caps.
    #[inline]
    pub fn reset_storage(&mut self) {
        self.state.reset_all();
    }

    /// Upper bound on total retained element capacity returned by [`Self::retained_capacity`] after `reset_storage`.
    #[must_use = "returns the upper bound on retained element capacity after reset"]
    pub fn retained_elements_cap() -> BufferCapacity {
        let raw = RETAIN_NODE_CAP
            .saturating_add(RETAIN_NODE_FLAG_CAP)
            .saturating_add(RETAIN_NODE_FLAG_BITS_CAP)
            .saturating_add(RETAIN_BLOCK_SCALAR_CAP)
            .saturating_add(RETAIN_BLOCK_SCALAR_CAP)
            .saturating_add(RETAIN_SCAN_TOKEN_CAP)
            .saturating_add(RETAIN_SCAN_STACK_CAP.saturating_mul(4_usize))
            .saturating_add(RETAIN_PARSE_FRAME_CAP)
            .saturating_add(RETAIN_PARSE_FRAME_CAP)
            .saturating_add(RETAIN_COMMENT_CAP);
        BufferCapacity::from(raw.saturating_mul(2_usize))
    }

    /// Parse `source` into this passive storage, validate flat-tree and YAML side-tables, and lend it.
    ///
    /// # Errors
    /// Returns [`ParseError`] when `source` violates YAML 1.2 syntax, exceeds 32-bit bounds, or
    /// fails structural validation.
    pub fn parse<'a>(
        &'a mut self,
        source: ParserSource<'a>,
    ) -> Result<ParsedTree<'a, YamlNodeKind, YamlField, YamlParseSummary>, ParseError> {
        self.reset_storage();
        if let Err(err) = self.state.parse_into(YamlSource(source.as_ref())) {
            self.reset_storage();
            return Err(err);
        }
        if let Err(err) = self.state.builder.finish_and_validate(source) {
            self.reset_storage();
            return Err(err);
        }
        if let Err(err) = self.validate_extra(source) {
            self.reset_storage();
            return Err(err);
        }
        let extra = YamlParseSummary {
            node_count: self.state.builder.node_count(),
            block_scalar_count: NodeCount::from(self.state.block_scalars.len()),
            comment_count: NodeCount::from(self.state.scanner.comment_spans.len()),
        };
        let tree = self.state.builder.finish()?;
        Ok(ParsedTree { tree, extra })
    }

    /// Validate YAML-specific auxiliary invariants (sorted sparse `node_flags`, sorted `block_scalars`, and sorted `comment_spans`).
    fn validate_extra(&self, source: ParserSource<'_>) -> Result<(), ParseError> {
        let raw = YamlSource(source.as_ref());
        let nodes = self.state.builder.nodes();
        validate_node_flags(
            nodes,
            self.state.node_flags.as_slice(),
            NodeFlagBitSlice(self.state.node_flag_bits.0.as_slice()),
        )?;
        validate_block_scalars(nodes, self.state.block_scalars.as_slice(), raw)?;
        ryo_parser::validate_monotonic_spans(
            self.state
                .scanner
                .comment_spans
                .iter()
                .map(|comment| SourceSpan::new(comment.start, comment.end)),
            source,
        )
        .map_err(ParseError::from)
    }
}

/// Validate strictly sorted sparse auxiliary `node_flags` entries and exact parity with `node_flag_bits`.
fn validate_node_flags(
    nodes: &[FlatNode<YamlNodeKind, YamlField>],
    node_flags: &[YamlNodeFlagEntry],
    node_flag_bits: NodeFlagBitSlice<'_>,
) -> Result<(), ParseError> {
    let mut prev_node = YamlOptionalNode::Absent;
    let mut non_plain_count = 0_usize;
    for &entry in node_flags {
        if let YamlOptionalNode::At(prev) = prev_node
            && entry.node_index <= prev
        {
            return Err(ParseError::InvalidTree(
                TreeInvariantError::NodeOutOfBounds {
                    index: u32::from(entry.node_index),
                    len: nodes.len(),
                },
            ));
        }
        let pos = ryo_parser::node_index_to_usize(entry.node_index)?;
        if nodes.get(pos).is_none() {
            return Err(ParseError::InvalidTree(
                TreeInvariantError::NodeOutOfBounds {
                    index: u32::from(entry.node_index),
                    len: nodes.len(),
                },
            ));
        }
        let expected_bit = if entry.flags == YamlNodeFlags::Plain {
            YamlNodeFlagState::Plain
        } else {
            non_plain_count = non_plain_count.saturating_add(1_usize);
            YamlNodeFlagState::Flagged
        };
        if syntax::has_node_flag(YamlFlagBits(node_flag_bits.0), entry.node_index) != expected_bit {
            return Err(ParseError::InvalidTree(
                TreeInvariantError::NodeOutOfBounds {
                    index: u32::from(entry.node_index),
                    len: nodes.len(),
                },
            ));
        }
        prev_node = YamlOptionalNode::At(entry.node_index);
    }
    let mut set_bits = 0_usize;
    for &word in node_flag_bits.0 {
        let Ok(ones) = usize::try_from(word.count_ones()) else {
            return Err(ParseError::NodeIndexOverflow { index: usize::MAX });
        };
        set_bits = set_bits.saturating_add(ones);
    }
    if set_bits != non_plain_count {
        let Ok(index) = u32::try_from(set_bits) else {
            return Err(ParseError::NodeIndexOverflow { index: set_bits });
        };
        return Err(ParseError::InvalidTree(
            TreeInvariantError::NodeOutOfBounds {
                index,
                len: nodes.len(),
            },
        ));
    }
    Ok(())
}

/// Validate sorted block-scalar side-table entries against `nodes` and UTF-8 `source` boundaries.
fn validate_block_scalars(
    nodes: &[FlatNode<YamlNodeKind, YamlField>],
    block_scalars: &[YamlBlockScalarInfo],
    raw: YamlSource<'_>,
) -> Result<(), ParseError> {
    let mut prev_node = YamlOptionalNode::Absent;
    for &info in block_scalars {
        if let YamlOptionalNode::At(prev) = prev_node
            && info.node_index <= prev
        {
            return Err(ParseError::InvalidTree(
                TreeInvariantError::NodeOutOfBounds {
                    index: u32::from(info.node_index),
                    len: nodes.len(),
                },
            ));
        }
        let pos = ryo_parser::node_index_to_usize(info.node_index)?;
        let Some(&flat) = nodes.get(pos) else {
            return Err(ParseError::InvalidTree(
                TreeInvariantError::NodeOutOfBounds {
                    index: u32::from(info.node_index),
                    len: nodes.len(),
                },
            ));
        };
        if flat.kind() != YamlNodeKind::BlockScalar {
            return Err(ParseError::InvalidTree(
                TreeInvariantError::NodeOutOfBounds {
                    index: u32::from(info.node_index),
                    len: nodes.len(),
                },
            ));
        }
        if info.content_start > info.content_end || info.content_end > flat.end() {
            return Err(ParseError::InvalidTree(TreeInvariantError::InvertedSpan {
                index: u32::from(info.node_index),
                start: u32::from(info.content_start),
                end: u32::from(info.content_end),
            }));
        }
        let start_usize = ryo_parser::offset_to_usize(info.content_start)?;
        let end_usize = ryo_parser::offset_to_usize(info.content_end)?;
        if !raw.0.is_char_boundary(start_usize) {
            return Err(ParseError::InvalidTree(
                TreeInvariantError::NonUtf8Boundary {
                    index: u32::from(info.node_index),
                    offset: u32::from(info.content_start),
                },
            ));
        }
        if !raw.0.is_char_boundary(end_usize) {
            return Err(ParseError::InvalidTree(
                TreeInvariantError::NonUtf8Boundary {
                    index: u32::from(info.node_index),
                    offset: u32::from(info.content_end),
                },
            ));
        }
        prev_node = YamlOptionalNode::At(info.node_index);
    }
    Ok(())
}
