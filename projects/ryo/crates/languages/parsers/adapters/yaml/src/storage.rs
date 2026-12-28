//! Worker-local storage management, bounded retention caps, and auxiliary YAML invariant checks.

use crate::constants::{
    RETAIN_BLOCK_SCALAR_CAP, RETAIN_COMMENT_CAP, RETAIN_NODE_CAP, RETAIN_NODE_FLAG_BITS_CAP,
    RETAIN_NODE_FLAG_CAP, RETAIN_PARSE_FRAME_CAP, RETAIN_SCAN_STACK_CAP, RETAIN_SCAN_TOKEN_CAP,
};
use crate::types::{
    YamlBlockScalarHeader, YamlBlockScalarInfo, YamlCommentSpan, YamlField, YamlFlowState,
    YamlIndentEntry, YamlNodeFlagEntry, YamlNodeFlagState, YamlNodeFlags, YamlNodeKind,
    YamlOptionalNode, YamlParseFrame, YamlParseSummary, YamlParsedView, YamlParser, YamlScanToken,
    YamlScannerBuffers, YamlSession, YamlSimpleKey, YamlStorage, YamlTokenPresence,
};
use ryo_parser::{
    BufferCapacity, FlatNode, FlatTree, FlatTreeBuilder, NodeIndex, ParseError, ParsedTree,
    ParserServicePort, ParserSessionServicePort, ParserSource, ParserStorageServicePort,
    SiblingLink, SourceSpan, TreeInvariantError, node_index_to_usize, offset_to_usize,
    validate_monotonic_spans,
};
use std::collections::VecDeque;

/// O(1) check whether `index` has any non-`Plain` auxiliary flag bit raised in `bits`.
#[must_use = "returns whether this preorder index carries a non-Plain YAML node flag"]
#[inline]
pub fn has_node_flag(bits: &[u64], index: NodeIndex) -> YamlNodeFlagState {
    let Ok(idx) = node_index_to_usize(index) else {
        return YamlNodeFlagState::Plain;
    };
    match bits.get(idx >> 6_u32) {
        Some(&word) if (word & (1_u64 << (idx & 63_usize))) != 0_u64 => YamlNodeFlagState::Flagged,
        Some(_) | None => YamlNodeFlagState::Plain,
    }
}

/// Raise the dense auxiliary flag bit for `index` inside `bits`, extending on demand.
#[inline]
pub(crate) fn set_node_flag_bit(bits: &mut Vec<u64>, index: NodeIndex) -> Result<(), ParseError> {
    let idx = node_index_to_usize(index)?;
    let word_idx = idx >> 6_u32;
    let needed = word_idx.saturating_add(1_usize);
    if bits.len() < needed {
        bits.resize(needed, 0_u64);
    }
    if let Some(word) = bits.get_mut(word_idx) {
        *word |= 1_u64 << (idx & 63_usize);
    }
    Ok(())
}

/// Look up auxiliary [`YamlNodeFlags`] for `index` in a sorted sparse `entries` slice (`Plain` when omitted).
#[must_use = "returns the auxiliary YAML node flags for this preorder index"]
#[inline]
pub fn lookup_node_flag(entries: &[YamlNodeFlagEntry], index: NodeIndex) -> YamlNodeFlags {
    if entries.is_empty() {
        return YamlNodeFlags::Plain;
    }
    match entries.binary_search_by_key(&index, |entry| entry.node_index) {
        Ok(pos) => match entries.get(pos) {
            Some(entry) => entry.flags,
            None => YamlNodeFlags::Plain,
        },
        Err(_) => YamlNodeFlags::Plain,
    }
}

impl YamlStorage {
    /// Allocate empty reusable worker-local YAML parser storage with zero initial heap allocations.
    #[must_use = "returns fresh worker-local YAML parser storage"]
    #[inline]
    pub const fn empty() -> Self {
        Self {
            scanner: YamlScannerBuffers {
                tokens: VecDeque::new(),
                block_headers: Vec::new(),
                simple_keys: Vec::new(),
                active_simple_keys: Vec::new(),
                indents: Vec::new(),
                flow_states: Vec::new(),
                comment_spans: Vec::new(),
            },
            parse_frames: Vec::new(),
            builder: FlatTreeBuilder::empty(),
            node_flags: Vec::new(),
            node_flag_bits: Vec::new(),
            block_scalars: Vec::new(),
            present_tokens: YamlTokenPresence::EMPTY,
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
            present_tokens: self.present_tokens,
        }
    }

    /// Borrow the most recently parsed flat preorder tree slice.
    #[must_use = "returns the borrowed flat preorder YAML AST"]
    #[inline]
    pub fn tree(&self) -> FlatTree<'_, YamlNodeKind, YamlField> {
        self.builder.as_tree()
    }

    /// Borrow the sparse sorted per-node scalar/document auxiliary flags slice.
    #[must_use = "returns the sparse sorted YAML auxiliary flags slice"]
    #[inline]
    pub fn node_flags(&self) -> &[YamlNodeFlagEntry] {
        self.node_flags.as_slice()
    }

    /// Borrow the dense 1-bit-per-node auxiliary flag bitset slice.
    #[must_use = "returns the dense 1-bit-per-node YAML auxiliary flag bitset"]
    #[inline]
    pub fn node_flag_bits(&self) -> &[u64] {
        self.node_flag_bits.as_slice()
    }

    /// Return the exact bitset of YAML 1.2 lexical tokens observed during the most recent parse.
    #[must_use = "returns the exact bitset of lexical tokens observed during parsing"]
    #[inline]
    pub const fn present_tokens(&self) -> YamlTokenPresence {
        self.present_tokens
    }

    /// Borrow the sorted block-scalar metadata side-table.
    #[must_use = "returns the sorted YAML block-scalar metadata slice"]
    #[inline]
    pub fn block_scalars(&self) -> &[YamlBlockScalarInfo] {
        self.block_scalars.as_slice()
    }

    /// Borrow the sorted `#` comment spans captured during scanning.
    #[must_use = "returns the sorted YAML comment spans slice"]
    #[inline]
    pub fn comment_spans(&self) -> &[YamlCommentSpan] {
        self.scanner.comment_spans.as_slice()
    }

    /// Clear and cap all parse-only scratch buffers (scanner buffers and `parse_frames`) before lending `ParsedTree`.
    pub(crate) fn reset_parse_scratch(&mut self) {
        self.scanner.tokens.clear();
        if self.scanner.tokens.capacity() > RETAIN_SCAN_TOKEN_CAP {
            self.scanner.tokens.shrink_to(RETAIN_SCAN_TOKEN_CAP);
        }
        self.scanner.block_headers.clear();
        if self.scanner.block_headers.capacity() > RETAIN_BLOCK_SCALAR_CAP {
            self.scanner
                .block_headers
                .shrink_to(RETAIN_BLOCK_SCALAR_CAP);
        }
        self.scanner.simple_keys.clear();
        if self.scanner.simple_keys.capacity() > RETAIN_SCAN_STACK_CAP {
            self.scanner.simple_keys.shrink_to(RETAIN_SCAN_STACK_CAP);
        }
        self.scanner.active_simple_keys.clear();
        if self.scanner.active_simple_keys.capacity() > RETAIN_SCAN_STACK_CAP {
            self.scanner
                .active_simple_keys
                .shrink_to(RETAIN_SCAN_STACK_CAP);
        }
        self.scanner.indents.clear();
        if self.scanner.indents.capacity() > RETAIN_SCAN_STACK_CAP {
            self.scanner.indents.shrink_to(RETAIN_SCAN_STACK_CAP);
        }
        self.scanner.flow_states.clear();
        if self.scanner.flow_states.capacity() > RETAIN_SCAN_STACK_CAP {
            self.scanner.flow_states.shrink_to(RETAIN_SCAN_STACK_CAP);
        }
        self.parse_frames.clear();
        if self.parse_frames.capacity() > RETAIN_PARSE_FRAME_CAP {
            self.parse_frames.shrink_to(RETAIN_PARSE_FRAME_CAP);
        }
    }

    /// Total heap byte capacity currently retained across all buffers inside this storage.
    #[must_use = "returns total retained heap capacity in bytes"]
    pub fn retained_bytes(&self) -> usize {
        self.scanner
            .tokens
            .capacity()
            .saturating_mul(size_of::<YamlScanToken>())
            .saturating_add(
                self.scanner
                    .block_headers
                    .capacity()
                    .saturating_mul(size_of::<YamlBlockScalarHeader>()),
            )
            .saturating_add(
                self.scanner
                    .simple_keys
                    .capacity()
                    .saturating_mul(size_of::<YamlSimpleKey>()),
            )
            .saturating_add(
                self.scanner
                    .active_simple_keys
                    .capacity()
                    .saturating_mul(size_of::<usize>()),
            )
            .saturating_add(
                self.scanner
                    .indents
                    .capacity()
                    .saturating_mul(size_of::<YamlIndentEntry>()),
            )
            .saturating_add(
                self.scanner
                    .flow_states
                    .capacity()
                    .saturating_mul(size_of::<YamlFlowState>()),
            )
            .saturating_add(
                self.scanner
                    .comment_spans
                    .capacity()
                    .saturating_mul(size_of::<YamlCommentSpan>()),
            )
            .saturating_add(
                self.parse_frames
                    .capacity()
                    .saturating_mul(size_of::<YamlParseFrame>()),
            )
            .saturating_add(
                usize::from(self.builder.retained_node_capacity())
                    .saturating_mul(size_of::<FlatNode<YamlNodeKind, YamlField>>()),
            )
            .saturating_add(
                usize::from(self.builder.retained_frame_capacity()).saturating_mul(size_of::<(
                    NodeIndex,
                    SiblingLink,
                )>(
                )),
            )
            .saturating_add(
                self.node_flags
                    .capacity()
                    .saturating_mul(size_of::<YamlNodeFlagEntry>()),
            )
            .saturating_add(
                self.node_flag_bits
                    .capacity()
                    .saturating_mul(size_of::<u64>()),
            )
            .saturating_add(
                self.block_scalars
                    .capacity()
                    .saturating_mul(size_of::<YamlBlockScalarInfo>()),
            )
    }

    /// Upper bound on retained storage bytes after `reset_storage` (including 2x allocator rounding margin).
    #[must_use = "returns the upper bound on retained storage bytes after reset"]
    pub const fn retained_bytes_cap() -> usize {
        let raw = RETAIN_SCAN_TOKEN_CAP
            .saturating_mul(size_of::<YamlScanToken>())
            .saturating_add(
                RETAIN_BLOCK_SCALAR_CAP.saturating_mul(size_of::<YamlBlockScalarHeader>()),
            )
            .saturating_add(RETAIN_SCAN_STACK_CAP.saturating_mul(size_of::<YamlSimpleKey>()))
            .saturating_add(RETAIN_SCAN_STACK_CAP.saturating_mul(size_of::<usize>()))
            .saturating_add(RETAIN_SCAN_STACK_CAP.saturating_mul(size_of::<YamlIndentEntry>()))
            .saturating_add(RETAIN_SCAN_STACK_CAP.saturating_mul(size_of::<YamlFlowState>()))
            .saturating_add(RETAIN_COMMENT_CAP.saturating_mul(size_of::<YamlCommentSpan>()))
            .saturating_add(RETAIN_PARSE_FRAME_CAP.saturating_mul(size_of::<YamlParseFrame>()))
            .saturating_add(
                RETAIN_NODE_CAP.saturating_mul(size_of::<FlatNode<YamlNodeKind, YamlField>>()),
            )
            .saturating_add(
                RETAIN_PARSE_FRAME_CAP.saturating_mul(size_of::<(NodeIndex, SiblingLink)>()),
            )
            .saturating_add(RETAIN_NODE_FLAG_CAP.saturating_mul(size_of::<YamlNodeFlagEntry>()))
            .saturating_add(RETAIN_NODE_FLAG_BITS_CAP.saturating_mul(size_of::<u64>()))
            .saturating_add(
                RETAIN_BLOCK_SCALAR_CAP.saturating_mul(size_of::<YamlBlockScalarInfo>()),
            );
        raw.saturating_mul(2_usize)
    }

    /// Upper bound on total retained element capacity returned by [`ParserStorageServicePort::retained_capacity`] after `reset_storage`.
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
}

impl ParserStorageServicePort for YamlStorage {
    fn retained_capacity(&self) -> BufferCapacity {
        let total = usize::from(self.builder.retained_capacity())
            .saturating_add(self.node_flags.capacity())
            .saturating_add(self.node_flag_bits.capacity())
            .saturating_add(self.block_scalars.capacity())
            .saturating_add(self.parse_frames.capacity())
            .saturating_add(self.scanner.tokens.capacity())
            .saturating_add(self.scanner.block_headers.capacity())
            .saturating_add(self.scanner.simple_keys.capacity())
            .saturating_add(self.scanner.active_simple_keys.capacity())
            .saturating_add(self.scanner.indents.capacity())
            .saturating_add(self.scanner.flow_states.capacity())
            .saturating_add(self.scanner.comment_spans.capacity());
        BufferCapacity::from(total)
    }

    fn reset_storage(&mut self) {
        self.reset_parse_scratch();
        self.builder.reset(
            BufferCapacity::from(RETAIN_NODE_CAP),
            BufferCapacity::from(RETAIN_PARSE_FRAME_CAP),
        );
        self.node_flags.clear();
        if self.node_flags.capacity() > RETAIN_NODE_FLAG_CAP {
            self.node_flags.shrink_to(RETAIN_NODE_FLAG_CAP);
        }
        self.node_flag_bits.clear();
        if self.node_flag_bits.capacity() > RETAIN_NODE_FLAG_BITS_CAP {
            self.node_flag_bits.shrink_to(RETAIN_NODE_FLAG_BITS_CAP);
        }
        self.block_scalars.clear();
        if self.block_scalars.capacity() > RETAIN_BLOCK_SCALAR_CAP {
            self.block_scalars.shrink_to(RETAIN_BLOCK_SCALAR_CAP);
        }
        self.scanner.comment_spans.clear();
        if self.scanner.comment_spans.capacity() > RETAIN_COMMENT_CAP {
            self.scanner.comment_spans.shrink_to(RETAIN_COMMENT_CAP);
        }
        self.present_tokens = YamlTokenPresence::EMPTY;
    }
}

/// Validate YAML-specific auxiliary invariants (sorted sparse `node_flags`, sorted `block_scalars`, and sorted `comment_spans`).
pub(crate) fn validate_yaml_extra(
    storage: &YamlStorage,
    source: ParserSource<'_>,
) -> Result<(), ParseError> {
    let raw = source.as_ref();
    let nodes = storage.builder.nodes();
    validate_node_flags(
        nodes,
        storage.node_flags.as_slice(),
        storage.node_flag_bits.as_slice(),
    )?;
    validate_block_scalars(nodes, storage.block_scalars.as_slice(), raw)?;
    validate_monotonic_spans(
        storage
            .scanner
            .comment_spans
            .iter()
            .map(|comment| SourceSpan::new(comment.start, comment.end)),
        source,
    )
    .map_err(ParseError::from)
}

/// Validate strictly sorted sparse auxiliary `node_flags` entries and exact parity with `node_flag_bits`.
fn validate_node_flags(
    nodes: &[FlatNode<YamlNodeKind, YamlField>],
    node_flags: &[YamlNodeFlagEntry],
    node_flag_bits: &[u64],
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
        let pos = node_index_to_usize(entry.node_index)?;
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
        if has_node_flag(node_flag_bits, entry.node_index) != expected_bit {
            return Err(ParseError::InvalidTree(
                TreeInvariantError::NodeOutOfBounds {
                    index: u32::from(entry.node_index),
                    len: nodes.len(),
                },
            ));
        }
        prev_node = YamlOptionalNode::At(entry.node_index);
    }
    let set_bits = node_flag_bits.iter().fold(0_usize, |acc, &word| {
        acc.saturating_add(usize::try_from(word.count_ones()).unwrap_or(usize::MAX))
    });
    if set_bits != non_plain_count {
        return Err(ParseError::InvalidTree(
            TreeInvariantError::NodeOutOfBounds {
                index: u32::try_from(set_bits).unwrap_or(u32::MAX),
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
    raw: &str,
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
        let pos = node_index_to_usize(info.node_index)?;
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
        let start_usize = offset_to_usize(info.content_start)?;
        let end_usize = offset_to_usize(info.content_end)?;
        if !raw.is_char_boundary(start_usize) {
            return Err(ParseError::InvalidTree(
                TreeInvariantError::NonUtf8Boundary {
                    index: u32::from(info.node_index),
                    offset: u32::from(info.content_start),
                },
            ));
        }
        if !raw.is_char_boundary(end_usize) {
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

impl ParserServicePort for YamlParser {
    type Kind = YamlNodeKind;
    type Field = YamlField;
    type Storage = YamlStorage;
    type Extra = YamlParseSummary;
    type Session<'a> = YamlSession<'a>;

    #[inline]
    fn storage(&self) -> Self::Storage {
        YamlStorage::empty()
    }
}

impl ParserSessionServicePort<YamlNodeKind, YamlField, YamlParseSummary> for YamlSession<'_> {
    fn parse<'a>(
        &'a mut self,
        source: ParserSource<'a>,
    ) -> Result<ParsedTree<'a, YamlNodeKind, YamlField, YamlParseSummary>, ParseError> {
        let YamlParser = *self.parser;
        self.storage.reset_storage();
        if let Err(err) = crate::parser::parse_yaml_into(source.as_ref(), self.storage) {
            self.storage.reset_storage();
            return Err(err);
        }
        if let Err(err) = self.storage.builder.finish_and_validate(source) {
            self.storage.reset_storage();
            return Err(err);
        }
        if let Err(err) = validate_yaml_extra(self.storage, source) {
            self.storage.reset_storage();
            return Err(err);
        }
        let extra = YamlParseSummary {
            node_count: self.storage.builder.node_count(),
            block_scalar_count: self.storage.block_scalars.len(),
            comment_count: self.storage.scanner.comment_spans.len(),
        };
        let tree = self.storage.builder.finish()?;
        Ok(ParsedTree { tree, extra })
    }
}
