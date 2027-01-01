//! Internal domain newtypes, scanner/parser state enums, and passive arena storage for `ryo_parser_yaml`.

use crate::constants::ERR_INVALID_YAML;
use crate::syntax::{
    BlockChomp, BlockScalarInfo, CommentSpan, Field, NodeFlagEntry, NodeKind, TokenPresence,
};
use ryo_parser::tree::errors::ParseError;
use ryo_parser::tree::schema::{NodeIndex, SourceOffset};
use ryo_parser::tree::types::{FlatNode, SiblingLink};
use std::collections::VecDeque;

/// Passive handle referencing an open branch node inside [`YamlTreeBuffer`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct YamlOpenHandle {
    /// Preorder index of the open branch node.
    pub(crate) index: NodeIndex,
}

/// Active open parent frame tracked inside [`YamlTreeBuffer`].
#[derive(Clone, Copy, Debug)]
pub(crate) struct YamlOpenFrame {
    /// Preorder index of the open branch node.
    pub(crate) index: NodeIndex,
    /// Most recently emitted direct child under this open branch.
    pub(crate) last_child: SiblingLink,
}

/// Passive reusable flat-preorder tree buffer populated directly during YAML parsing.
#[derive(Debug)]
pub(crate) struct YamlTreeBuffer {
    /// Contiguous 16-byte flat preorder YAML AST nodes.
    pub(crate) nodes: Vec<FlatNode<NodeKind, Field>>,
    /// Explicit stack of currently open branch frames.
    pub(crate) frames: Vec<YamlOpenFrame>,
    /// Most recent top-level node pushed outside any open frame.
    pub(crate) last_root: SiblingLink,
}

/// Borrowed UTF-8 YAML source text.
#[repr(transparent)]
#[derive(Clone, Copy, Debug)]
pub(crate) struct YamlSource<'a>(pub(crate) &'a str);

/// Borrowed raw UTF-8 YAML byte slice.
#[repr(transparent)]
#[derive(Clone, Copy, Debug)]
pub(crate) struct YamlByteSlice<'a>(pub(crate) &'a [u8]);

/// Single raw UTF-8 source byte (or [`crate::constants::EOF_BYTE`]).
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct YamlByte(pub(crate) u8);

/// Zero-based UTF-8 byte offset within the YAML source buffer.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct YamlScanPos(pub(crate) usize);

/// Non-negative UTF-8 byte or character count.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct ByteCount(pub(crate) usize);

/// Zero-based source line number.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct LineNum(pub(crate) usize);

/// Zero-based character column counter.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct ColNum(pub(crate) usize);

/// Global monotonic token sequence number across the scanner stream.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct TokenSeq(pub(crate) usize);

/// Relative index into the buffered scanner lookahead token deque.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct YamlTokenIndex(pub(crate) usize);

/// Flow collection nesting level (`0` = block context).
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct FlowDepth(pub(crate) usize);

/// Reserved slot index inside `node_flags` for a document's marker flags.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct FlagSlot(pub(crate) usize);

/// Compact 32-bit index into [`YamlScannerBuffers::block_headers`].
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct BlockHeaderIdx(pub(crate) u32);

/// Computed block-scalar content indentation column stored in header metadata.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ContentIndent(pub(crate) u32);

/// Explicit block-scalar header indentation digit (`0` = auto-detect, `1..=9` = explicit).
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct IndentIncrement(pub(crate) usize);

/// Owned dense 1-bit-per-node auxiliary flag bitset words.
#[repr(transparent)]
#[derive(Debug)]
pub(crate) struct NodeFlagBitWords(pub(crate) Vec<u64>);

/// Borrowed dense 1-bit-per-node auxiliary flag bitset slice.
#[repr(transparent)]
#[derive(Clone, Copy, Debug)]
pub(crate) struct NodeFlagBitSlice<'a>(pub(crate) &'a [u64]);

/// Optional preorder `NodeIndex` without bare `Option`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum YamlOptionalNode {
    /// No node index present.
    Absent,
    /// Valid flat preorder node index.
    At(NodeIndex),
}

/// Scalar representation style produced by the YAML 1.2 scanner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum YamlScalarStyle {
    /// Unquoted plain scalar.
    Plain,
    /// Single-quoted scalar `'...'`.
    SingleQuoted,
    /// Double-quoted scalar `"..."`.
    DoubleQuoted,
    /// Literal block scalar `|`.
    Literal,
    /// Folded block scalar `>`.
    Folded,
}

/// Whether a scanner token came from literal source bytes or was synthesized by indentation/simple-key rules.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum YamlTokenOrigin {
    /// Token corresponds directly to bytes in the YAML source.
    Source,
    /// Zero-width structural marker synthesized by the scanner.
    Synthesized,
}

/// Whether a flow scalar spans multiple source lines.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum YamlLineSpanKind {
    /// Token begins and ends on the same source line.
    SingleLine,
    /// Token crosses at least one line break.
    MultiLine,
}

/// Optional index into [`YamlScannerBuffers::block_headers`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum YamlBlockHeaderRef {
    /// Non-block token.
    Absent,
    /// Index into `YamlScannerBuffers::block_headers`.
    At(BlockHeaderIdx),
}

/// Block scalar metadata captured during scanning before emission into [`BlockScalarInfo`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct YamlBlockScalarHeader {
    /// Block scalar chomping indicator (`-`, clip, `+`).
    pub(crate) chomp: BlockChomp,
    /// Computed content indentation column.
    pub(crate) content_indent: ContentIndent,
    /// UTF-8 byte offset immediately after the header line break.
    pub(crate) content_start: SourceOffset,
    /// UTF-8 byte offset right after the last content character.
    pub(crate) content_end: SourceOffset,
}

/// Token kind emitted by the pure-Rust iterative YAML 1.2 scanner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum YamlScanTokenKind {
    /// Start of YAML stream.
    StreamStart,
    /// End of YAML stream.
    StreamEnd,
    /// `%NAME ...` directive line (excluding trailing comment).
    Directive,
    /// Document start marker `---`.
    DocumentStart,
    /// Document end marker `...`.
    DocumentEnd,
    /// Synthesized start of a block sequence.
    BlockSequenceStart,
    /// Synthesized start of a block mapping.
    BlockMappingStart,
    /// Synthesized end of a block collection.
    BlockEnd,
    /// Opening flow sequence `[`.
    FlowSequenceStart,
    /// Closing flow sequence `]`.
    FlowSequenceEnd,
    /// Opening flow mapping `{` (or synthesized implicit flow pair start).
    FlowMappingStart,
    /// Closing flow mapping `}` (or synthesized implicit flow pair end).
    FlowMappingEnd,
    /// Block sequence item indicator `-`.
    BlockEntry,
    /// Flow collection separator `,`.
    FlowEntry,
    /// Explicit `?` or retroactively synthesized simple-key marker.
    Key,
    /// Mapping value indicator `:`.
    Value,
    /// Alias reference `*name`.
    Alias,
    /// Anchor definition `&name`.
    Anchor,
    /// Explicit tag `!tag` / `!<uri>`.
    Tag,
    /// Plain, quoted, or block scalar token.
    Scalar(YamlScalarStyle, YamlBlockHeaderRef),
}

/// One scanned YAML 1.2 token carrying UTF-8 byte span and metadata.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct YamlScanToken {
    /// Token kind and scalar payload.
    pub(crate) kind: YamlScanTokenKind,
    /// Inclusive UTF-8 start byte offset.
    pub(crate) start: SourceOffset,
    /// Exclusive UTF-8 end byte offset.
    pub(crate) end: SourceOffset,
    /// Whether the token was read from source or synthesized.
    pub(crate) origin: YamlTokenOrigin,
    /// Whether a flow scalar crossed a line break.
    pub(crate) lines: YamlLineSpanKind,
}

/// Failure raised while scanning YAML 1.2 input.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum YamlScanFailure {
    /// Syntax error at UTF-8 byte span `(start, end)`.
    Syntax {
        /// Valid UTF-8 inclusive start byte offset.
        start: SourceOffset,
        /// Valid UTF-8 exclusive end byte offset.
        end: SourceOffset,
    },
    /// Internal arena/coordinate limit exceeded (`u32::MAX`).
    Overflow {
        /// Byte offset or index that overflowed compact 32-bit coordinates.
        byte_len: YamlScanPos,
    },
}

impl From<YamlScanFailure> for ParseError {
    #[inline]
    fn from(failure: YamlScanFailure) -> Self {
        match failure {
            YamlScanFailure::Syntax { start, end } => Self::Syntax {
                start: u32::from(start),
                end: u32::from(end),
                message: ERR_INVALID_YAML,
            },
            YamlScanFailure::Overflow { byte_len } => Self::SourceTooLarge {
                byte_len: byte_len.0,
            },
        }
    }
}

/// Optional token sequence position for retroactive indentation token insertion.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum YamlInsertAtToken {
    /// Append at the back of the token queue.
    Back,
    /// Insert retroactively at global token index `token_number`.
    At(TokenSeq),
}

/// Whether the scanner is inside a flow collection (`flow_level > 0`) or block context.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum YamlFlowContext {
    /// Top-level or block context (`flow_level == 0`).
    Block,
    /// Inside one or more `[...]` or `{...}` collections (`flow_level > 0`).
    Flow,
}

/// Stream lifecycle phase of the YAML scanner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum YamlStreamPhase {
    /// `StreamStart` has not yet been emitted.
    Pending,
    /// `StreamStart` has been emitted and scanning is in progress.
    Running,
    /// `StreamEnd` has been delivered to the parser.
    Finished,
}

/// Whether the next token may begin an implicit simple mapping key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum YamlSimpleKeyAllowance {
    /// Simple key start is forbidden at the current cursor position.
    Forbidden,
    /// Next token may start a simple key candidate.
    Allowed,
}

/// Whether every byte consumed since the last line break was whitespace.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum YamlLineLead {
    /// Only indentation/blank whitespace has been seen on the current line.
    WhitespaceOnly,
    /// At least one non-whitespace token byte has been seen on the current line.
    HasContent,
}

/// Whether the scanner is currently inside a YAML document body (`---` / content before `...`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum YamlDocumentRegion {
    /// Between documents (leading BOM is permitted).
    Outside,
    /// Inside an active YAML document.
    Inside,
}

/// YAML 1.2 indentation level avoiding signed integers (`Root` replaces `-1`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum YamlIndentLevel {
    /// Top-level root (strictly less than column 0).
    Root,
    /// Concrete zero-based character column.
    Col(ColNum),
}

/// Whether popping an indent entry emits a `YamlScanTokenKind::BlockEnd`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum YamlBlockEndPolicy {
    /// Block collection indent; emits `BlockEnd` on unroll.
    EmitBlockEnd,
    /// Non-block one-column continuation indent; emits no token on unroll.
    NoBlockEnd,
}

/// One saved indentation level on the scanner's indent stack.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct YamlIndentEntry {
    /// Previous indentation level before this push.
    pub(crate) prev: YamlIndentLevel,
    /// Whether popping this entry emits `BlockEnd`.
    pub(crate) policy: YamlBlockEndPolicy,
}

/// Active state for each open flow collection nesting level.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum YamlFlowState {
    /// Inside `{ ... }`.
    Mapping,
    /// Inside `[ ... ]` outside a pair.
    Sequence,
    /// Inside `[ k: v ]` after `:`.
    ImplicitPair,
    /// Inside `[ ? k : v ]` after `?`.
    ExplicitPair,
}

/// Candidate simple-key eligibility and requirement state at one flow level.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum YamlSimpleKeyState {
    /// No simple key candidate is active at this flow level.
    Inactive,
    /// Candidate may be followed by `:`, or safely discarded.
    Optional,
    /// Candidate is at block collection column and must be followed by `:`.
    Required,
}

/// Candidate implicit mapping key tracked per flow level.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct YamlSimpleKey {
    /// Eligibility and requirement state for this candidate.
    pub(crate) state: YamlSimpleKeyState,
    /// Global token sequence index where `Key` would be inserted.
    pub(crate) token_number: TokenSeq,
    /// UTF-8 byte offset of the candidate key start.
    pub(crate) pos: YamlScanPos,
    /// Zero-based line number of the candidate key start.
    pub(crate) line: LineNum,
    /// Zero-based character column of the candidate key start.
    pub(crate) col: ColNum,
}

/// Whether any directive preceded a document's `---` marker.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum YamlDirectivePresence {
    /// No directive lines preceded the document body.
    Empty,
    /// At least one directive line preceded `---`.
    HasDirectives,
}

/// Whether an explicit `---` start marker introduced the document.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum YamlDocStartMark {
    /// Bare document without `---`.
    Implicit,
    /// Document introduced by explicit `---`.
    Explicit,
}

/// Whether any `&anchor` or `!tag` property preceded a wrapped node's content.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum YamlPropPresence {
    /// No anchor or tag preceded the content.
    Bare,
    /// At least one anchor or tag preceded the content.
    WithProps,
}

/// Flow collection separator state before the next entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum YamlFlowSep {
    /// Before the first entry (or right after a comma).
    EntryStart,
    /// After an entry (comma or closing bracket/brace required).
    NeedCommaOrEnd,
}

/// Whether a mapping key came from an explicit `?` indicator or an implicit `key:` form.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum YamlKeyOrigin {
    /// Implicit simple key without `?`.
    Implicit,
    /// Explicit `?` key indicator.
    Explicit,
}

/// One iterative continuation frame for the O(1)-stack YAML 1.2 parser.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum YamlParseFrame {
    /// Top-level stream parsing documents until `StreamEnd`.
    Stream {
        /// Open handle of the root `Stream` node inside `YamlTreeBuffer`.
        stream_handle: YamlOpenHandle,
    },
    /// Parsing directives of a `Document` before its `---` and optional body.
    DocumentHead {
        /// Open handle of the `Document` node.
        doc_handle: YamlOpenHandle,
        /// Reserved slot inside `node_flags` for this document's marker flags.
        flag_slot: FlagSlot,
        /// Start byte offset of the document head.
        head_start: SourceOffset,
        /// Running end byte offset of the document head.
        head_end: SourceOffset,
        /// Whether at least one directive was emitted.
        directives: YamlDirectivePresence,
    },
    /// Finishing a `Document` after its optional root body node completes.
    DocumentAfterBody {
        /// Open handle of the `Document` node.
        doc_handle: YamlOpenHandle,
        /// Reserved slot inside `node_flags` for this document's marker flags.
        flag_slot: FlagSlot,
        /// Preorder index of the body node just parsed.
        body_idx: NodeIndex,
        /// Running exclusive end byte offset prior to body completion.
        doc_end: SourceOffset,
        /// Whether an explicit `---` start marker was seen.
        start_mark: YamlDocStartMark,
    },
    /// Closing a `BlockValue`/`FlowValue` wrapper after its collection content completes.
    CloseValue {
        /// Open handle of the wrapper node.
        wrap_handle: YamlOpenHandle,
        /// Preorder index of the collection content child.
        content_idx: NodeIndex,
        /// Whether any `Anchor` or `Tag` preceded the content child.
        props: YamlPropPresence,
        /// End byte offset of the last property child (or wrapper start if bare).
        prop_end: SourceOffset,
    },
    /// Closing a `BlockSequenceItem` after its child node completes.
    CloseSeqItem {
        /// Open handle of the `BlockSequenceItem`.
        item_handle: YamlOpenHandle,
        /// Preorder index of the child node.
        child_idx: NodeIndex,
    },
    /// Parsing entries of a `BlockSequence` until `BlockEnd`.
    BlockSequence {
        /// Open handle of the `BlockSequence`.
        seq_handle: YamlOpenHandle,
        /// Start byte of the `BlockSequenceStart` token.
        start_pos: SourceOffset,
        /// Index of the first emitted item.
        first_child: YamlOptionalNode,
        /// Index of the most recently emitted item.
        last_child: YamlOptionalNode,
    },
    /// Parsing entries of an indentless block sequence until a non-`BlockEntry` token.
    IndentlessSequence {
        /// Open handle of the `BlockSequence`.
        seq_handle: YamlOpenHandle,
        /// Start byte of the first `BlockEntry`.
        start_pos: SourceOffset,
        /// Index of the first emitted item.
        first_child: YamlOptionalNode,
        /// Index of the most recently emitted item.
        last_child: YamlOptionalNode,
    },
    /// Parsing pairs of a `BlockMapping` until `BlockEnd`.
    BlockMapping {
        /// Open handle of the `BlockMapping`.
        map_handle: YamlOpenHandle,
        /// Start byte of the `BlockMappingStart` token.
        start_pos: SourceOffset,
        /// Index of the first emitted pair.
        first_child: YamlOptionalNode,
        /// Index of the most recently emitted pair.
        last_child: YamlOptionalNode,
    },
    /// Parsing entries of a `FlowSequence` until `FlowSequenceEnd`.
    FlowSequence {
        /// Open handle of the `FlowSequence`.
        seq_handle: YamlOpenHandle,
        /// Whether a `,` or `]` is required before the next entry.
        sep: YamlFlowSep,
    },
    /// Parsing entries of a `FlowMapping` until `FlowMappingEnd`.
    FlowMapping {
        /// Open handle of the `FlowMapping`.
        map_handle: YamlOpenHandle,
        /// Start byte of the `FlowMappingStart` token.
        start_pos: SourceOffset,
        /// Index of the first emitted child.
        first_child: YamlOptionalNode,
        /// Index of the most recently emitted child.
        last_child: YamlOptionalNode,
        /// Whether a `,` or `}` is required before the next entry.
        sep: YamlFlowSep,
    },
    /// Expecting a synthesized `FlowMappingEnd` after an implicit `[k: v]` pair in a flow sequence.
    ExpectFlowMappingEnd,
    /// Resuming a `BlockMappingPair` or `FlowPair` after its key node finishes.
    PairAfterKey {
        /// Open handle of the pair node.
        pair_handle: YamlOpenHandle,
        /// Preorder index of the key child node.
        key_node_idx: NodeIndex,
        /// Start byte of the `?` token when explicit.
        key_tok_start: SourceOffset,
        /// Whether the key was introduced by an explicit `?`.
        origin: YamlKeyOrigin,
    },
    /// Resuming a `BlockMappingPair` or `FlowPair` after its value node finishes.
    PairAfterValue {
        /// Open handle of the pair node.
        pair_handle: YamlOpenHandle,
        /// Preorder index of the value child node.
        val_node_idx: NodeIndex,
    },
}

/// Reusable worker-local scanner scratch buffers shrunk to bounded caps between files.
#[derive(Debug)]
pub(crate) struct YamlScannerBuffers {
    /// Buffered lookahead tokens awaiting consumption by the parser.
    pub(crate) tokens: VecDeque<YamlScanToken>,
    /// Block scalar headers indexed by `YamlBlockHeaderRef::At`.
    pub(crate) block_headers: Vec<YamlBlockScalarHeader>,
    /// Per-flow-level simple-key candidates.
    pub(crate) simple_keys: Vec<YamlSimpleKey>,
    /// Strictly increasing stack of flow levels whose simple key is active (O(1) min-key check).
    pub(crate) active_simple_keys: Vec<FlowDepth>,
    /// Block indentation stack.
    pub(crate) indents: Vec<YamlIndentEntry>,
    /// Open flow collection state stack.
    pub(crate) flow_states: Vec<YamlFlowState>,
    /// UTF-8 `#` comment spans captured during scanning in source order.
    pub(crate) comment_spans: Vec<CommentSpan>,
}

/// Passive reusable scanner, parser, and flat-preorder AST arena owned by [`crate::Storage`].
#[derive(Debug)]
pub(crate) struct YamlArena {
    /// Reusable pure-Rust YAML 1.2 scanner buffers.
    pub(crate) scanner: YamlScannerBuffers,
    /// Reusable explicit iterative parser continuation stack.
    pub(crate) parse_frames: Vec<YamlParseFrame>,
    /// Reusable flat preorder YAML AST buffer.
    pub(crate) builder: YamlTreeBuffer,
    /// Sparse sorted per-node scalar/document auxiliary flags (`Plain` omitted).
    pub(crate) node_flags: Vec<NodeFlagEntry>,
    /// Dense 1-bit-per-node bitset marking every node whose flag differs from `NodeFlags::Plain`.
    pub(crate) node_flag_bits: NodeFlagBitWords,
    /// Sorted side-table of block-scalar metadata.
    pub(crate) block_scalars: Vec<BlockScalarInfo>,
    /// Exact bitset of YAML 1.2 lexical tokens observed during the most recent parse.
    pub(crate) present_tokens: TokenPresence,
}
