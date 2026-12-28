//! Pure data definitions for the standalone iterative O(1)-stack YAML 1.2 flat preorder parser.

use ryo_parser::{
    FlatTree, FlatTreeBuilder, LeafClass, NodeCount, NodeIndex, OpenNodeHandle, SourceOffset,
};
use std::collections::VecDeque;

/// Compact 1-byte YAML 1.2 AST production kind stored inside `FlatNode<YamlNodeKind, YamlField>`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum YamlNodeKind {
    /// Root YAML stream (`stream`).
    Stream,
    /// Single YAML document (`document`).
    Document,
    /// Block-style node wrapper carrying optional anchor/tag (`block-node`).
    BlockValue,
    /// Flow-style node wrapper carrying optional anchor/tag (`flow-node`).
    FlowValue,
    /// Block mapping (`block-mapping`).
    BlockMapping,
    /// Block mapping entry with `key` and `value` fields (`block-mapping-pair`).
    BlockMappingPair,
    /// Block sequence (`block-sequence`).
    BlockSequence,
    /// Block sequence entry (`block-sequence-item`).
    BlockSequenceItem,
    /// Literal (`|`) or folded (`>`) block scalar (`block-scalar`).
    BlockScalar,
    /// Flow mapping `{ ... }` (`flow-mapping`).
    FlowMapping,
    /// Flow mapping entry with `key` and `value` fields (`flow-pair`).
    FlowPair,
    /// Flow sequence `[ ... ]` (`flow-sequence`).
    FlowSequence,
    /// Unquoted plain scalar wrapper (`plain-scalar`).
    PlainScalar,
    /// Single-quoted scalar `'...'` (`single-quote-scalar`).
    SingleQuoteScalar,
    /// Double-quoted scalar `"..."` (`double-quote-scalar`).
    DoubleQuoteScalar,
    /// Boolean plain scalar (`boolean-scalar`).
    BooleanScalar,
    /// Floating-point plain scalar (`float-scalar`).
    FloatScalar,
    /// Integer plain scalar (`integer-scalar`).
    IntegerScalar,
    /// Null plain scalar (`null-scalar`).
    NullScalar,
    /// String plain scalar (`string-scalar`).
    StringScalar,
    /// Escape sequence inside a quoted scalar (`escape-sequence`).
    EscapeSequence,
    /// Alias reference `*name` (`alias`).
    Alias,
    /// Alias identifier (`alias-name`).
    AliasName,
    /// Anchor definition `&name` (`anchor`).
    Anchor,
    /// Anchor identifier (`anchor-name`).
    AnchorName,
    /// Explicit YAML tag `!tag` (`tag`).
    Tag,
    /// `%YAML` directive (`yaml-directive`).
    YamlDirective,
    /// Version argument of `%YAML` (`yaml-version`).
    YamlVersion,
    /// `%TAG` directive (`tag-directive`).
    TagDirective,
    /// Handle argument of `%TAG` (`tag-handle`).
    TagHandle,
    /// Prefix argument of `%TAG` (`tag-prefix`).
    TagPrefix,
    /// Reserved directive (`reserved-directive`).
    ReservedDirective,
    /// Reserved directive name (`directive-name`).
    DirectiveName,
    /// Reserved directive parameter (`directive-parameter`).
    DirectiveParameter,
}

impl YamlNodeKind {
    /// Classify whether `self` is guaranteed to have zero direct child AST productions.
    #[must_use = "returns whether this YAML AST node kind is always a leaf"]
    #[inline]
    pub const fn leaf_class(self) -> LeafClass {
        if matches!(
            self,
            Self::BlockScalar
                | Self::BooleanScalar
                | Self::FloatScalar
                | Self::IntegerScalar
                | Self::NullScalar
                | Self::StringScalar
                | Self::EscapeSequence
                | Self::AliasName
                | Self::AnchorName
                | Self::Tag
                | Self::YamlVersion
                | Self::TagHandle
                | Self::TagPrefix
                | Self::DirectiveName
                | Self::DirectiveParameter
        ) {
            LeafClass::Leaf
        } else {
            LeafClass::Branch
        }
    }
}

/// Compact 1-byte structural field role stored inside `FlatNode<YamlNodeKind, YamlField>`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum YamlField {
    /// Unnamed positional child.
    None,
    /// Mapping pair key child (`block-mapping-pair.key`, `flow-pair.key`).
    Key,
    /// Mapping pair value child (`block-mapping-pair.value`, `flow-pair.value`).
    Value,
}

/// Compact 1-byte auxiliary scalar/document metadata indexed parallel to flat nodes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum YamlNodeFlags {
    /// Single-line unescaped scalar or plain document without explicit markers.
    Plain,
    /// Single-line quoted scalar containing escape sequences (`\` or `''`).
    Escaped,
    /// Multiline plain or quoted scalar requiring YAML 1.2 flow line folding (no escapes).
    Multiline,
    /// Multiline quoted scalar containing both line breaks and escape sequences.
    EscapedAndMultiline,
    /// Document contains an explicit `---` start marker.
    DocHasStart,
    /// Document contains an explicit `...` end marker.
    DocHasEnd,
    /// Document contains both `---` and `...` markers.
    DocHasBoth,
}

/// Sparse sorted auxiliary flag entry for a YAML AST node whose flag differs from `YamlNodeFlags::Plain`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct YamlNodeFlagEntry {
    /// Preorder index of the flagged YAML AST node.
    pub node_index: NodeIndex,
    /// Auxiliary scalar or document marker flags.
    pub flags: YamlNodeFlags,
}

/// Closed O(1) presence outcome for dense per-node auxiliary flags (zero bare `bool`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum YamlNodeFlagState {
    /// Node carries `YamlNodeFlags::Plain` (single-line unescaped scalar or unmarked document).
    Plain,
    /// Node carries a non-`Plain` auxiliary flag (multiline/escaped scalar or marked document).
    Flagged,
}

/// Pure YAML 1.2 lexical token kinds tracked in [`YamlTokenPresence`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum YamlLexToken {
    /// Document start marker `---`.
    DocStart,
    /// Document end marker `...`.
    DocEnd,
    /// Opening flow mapping brace `{`.
    LBrace,
    /// Closing flow mapping brace `}`.
    RBrace,
    /// Opening flow sequence bracket `[`.
    LBracket,
    /// Closing flow sequence bracket `]`.
    RBracket,
    /// Mapping value indicator `:`.
    Colon,
    /// Flow collection separator `,`.
    Comma,
    /// Block sequence entry indicator `-`.
    Dash,
    /// Explicit mapping key indicator `?`.
    Question,
    /// Anchor definition indicator `&`.
    Ampersand,
    /// Alias reference indicator `*`.
    Star,
    /// Literal block scalar indicator `|`.
    Pipe,
    /// Folded block scalar indicator `>`.
    Greater,
    /// Single-quoted scalar delimiter `'`.
    SingleQuote,
    /// Double-quoted scalar delimiter `"`.
    DoubleQuote,
    /// Line comment `# ...`.
    Comment,
    /// ASCII whitespace byte (` `, `\t`, `\n`, `\r`, `\x0C`).
    Whitespace,
}

/// Closed presence outcome for a lexical token in [`YamlTokenPresence`] (zero bare `bool`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum YamlTokenState {
    /// Token did not appear in the parsed YAML stream.
    Absent,
    /// Token appeared at least once in the parsed YAML stream.
    Present,
}

/// Compact 4-byte bitset recording which YAML 1.2 lexical tokens appeared during parsing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct YamlTokenPresence(u32);

impl YamlTokenPresence {
    /// Empty token presence bitset with no tokens recorded.
    pub const EMPTY: Self = Self(0_u32);

    /// Map each [`YamlLexToken`] variant to its unique single-bit mask without `as` casts.
    #[inline]
    const fn bit(token: YamlLexToken) -> u32 {
        match token {
            YamlLexToken::DocStart => 1_u32 << 0_u32,
            YamlLexToken::DocEnd => 1_u32 << 1_u32,
            YamlLexToken::LBrace => 1_u32 << 2_u32,
            YamlLexToken::RBrace => 1_u32 << 3_u32,
            YamlLexToken::LBracket => 1_u32 << 4_u32,
            YamlLexToken::RBracket => 1_u32 << 5_u32,
            YamlLexToken::Colon => 1_u32 << 6_u32,
            YamlLexToken::Comma => 1_u32 << 7_u32,
            YamlLexToken::Dash => 1_u32 << 8_u32,
            YamlLexToken::Question => 1_u32 << 9_u32,
            YamlLexToken::Ampersand => 1_u32 << 10_u32,
            YamlLexToken::Star => 1_u32 << 11_u32,
            YamlLexToken::Pipe => 1_u32 << 12_u32,
            YamlLexToken::Greater => 1_u32 << 13_u32,
            YamlLexToken::SingleQuote => 1_u32 << 14_u32,
            YamlLexToken::DoubleQuote => 1_u32 << 15_u32,
            YamlLexToken::Comment => 1_u32 << 16_u32,
            YamlLexToken::Whitespace => 1_u32 << 17_u32,
        }
    }

    /// Record that `token` appeared in the parsed YAML stream.
    #[inline]
    pub(crate) fn mark(&mut self, token: YamlLexToken) {
        self.0 |= Self::bit(token);
    }

    /// Query whether `token` appeared at least once in the parsed YAML stream.
    #[must_use = "returns whether this YAML lexical token was observed during parsing"]
    #[inline]
    pub const fn contains(self, token: YamlLexToken) -> YamlTokenState {
        if (self.0 & Self::bit(token)) != 0_u32 {
            YamlTokenState::Present
        } else {
            YamlTokenState::Absent
        }
    }
}

/// YAML 1.2 block scalar folding style (`|` literal vs `>` folded).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum YamlBlockStyle {
    /// Literal block scalar `|`.
    Literal,
    /// Folded block scalar `>`.
    Folded,
}

/// YAML 1.2 block scalar chomping indicator (`-` strip, default clip, `+` keep).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum YamlBlockChomp {
    /// Strip all trailing line breaks (`-`).
    Strip,
    /// Retain a single trailing line break (default).
    Clip,
    /// Keep all trailing line breaks (`+`).
    Keep,
}

/// Precomputed YAML 1.2 block-scalar header and content geometry sorted by `node_index`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct YamlBlockScalarInfo {
    /// Preorder index of the `YamlNodeKind::BlockScalar` node.
    pub node_index: NodeIndex,
    /// Block scalar folding style (`|` literal vs `>` folded).
    pub style: YamlBlockStyle,
    /// Block scalar chomping indicator (`-` strip, default clip, `+` keep).
    pub chomp: YamlBlockChomp,
    /// Column the content lines are indented to (including any explicit `1..=9` indicator).
    pub content_indent: u32,
    /// UTF-8 byte offset immediately after the header line break.
    pub content_start: SourceOffset,
    /// UTF-8 byte offset immediately after the last non-empty content character.
    pub content_end: SourceOffset,
}

/// UTF-8 byte range of a `#` comment preserved during scanning in source order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct YamlCommentSpan {
    /// Inclusive UTF-8 start byte offset (at `#`).
    pub start: SourceOffset,
    /// Exclusive UTF-8 end byte offset.
    pub end: SourceOffset,
}

/// Compact owned parse summary returned as `ParsedTree::extra` from `ParserSessionServicePort::parse`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct YamlParseSummary {
    /// Total flat preorder nodes emitted for this YAML stream.
    pub node_count: NodeCount,
    /// Number of block-scalar metadata entries captured in `YamlStorage::block_scalars`.
    pub block_scalar_count: usize,
    /// Number of `#` comment spans captured in `YamlStorage::comment_spans`.
    pub comment_count: usize,
}

/// Read-only borrowed view over the validated flat preorder AST and auxiliary YAML metadata in [`YamlStorage`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct YamlParsedView<'a> {
    /// Validated 16-byte flat preorder YAML AST.
    pub tree: FlatTree<'a, YamlNodeKind, YamlField>,
    /// Sparse sorted auxiliary flags side-table (`Plain` omitted).
    pub node_flags: &'a [YamlNodeFlagEntry],
    /// Dense 1-bit-per-node auxiliary flag bitset (bit `i` raised iff `node_flags[i] != Plain`).
    pub node_flag_bits: &'a [u64],
    /// Sorted block-scalar header and content geometry side-table.
    pub block_scalars: &'a [YamlBlockScalarInfo],
    /// Sorted `#` comment spans captured during scanning.
    pub comment_spans: &'a [YamlCommentSpan],
    /// Exact bitset of YAML 1.2 lexical tokens observed during parsing.
    pub present_tokens: YamlTokenPresence,
}

/// Stateless pure-Rust strictly iterative O(1)-stack YAML 1.2 flat preorder parser.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct YamlParser;

/// Borrowed parse session pairing an immutable [`YamlParser`] with caller-owned reusable [`YamlStorage`].
#[derive(Debug)]
pub struct YamlSession<'a> {
    /// Borrowed immutable stateless YAML parser.
    pub(crate) parser: &'a YamlParser,
    /// Borrowed reusable worker-local scratch and flat-AST storage.
    pub(crate) storage: &'a mut YamlStorage,
}

impl<'a> From<(&'a YamlParser, &'a mut YamlStorage)> for YamlSession<'a> {
    #[inline]
    fn from((parser, storage): (&'a YamlParser, &'a mut YamlStorage)) -> Self {
        Self { parser, storage }
    }
}

/// Reusable worker-local scanner, iterative parser, and flat-preorder YAML AST storage.
#[derive(Debug)]
pub struct YamlStorage {
    /// Reusable pure-Rust YAML 1.2 scanner buffers.
    pub(crate) scanner: YamlScannerBuffers,
    /// Reusable explicit iterative parser continuation stack.
    pub(crate) parse_frames: Vec<YamlParseFrame>,
    /// Reusable flat preorder YAML AST builder.
    pub(crate) builder: FlatTreeBuilder<YamlNodeKind, YamlField>,
    /// Sparse sorted per-node scalar/document auxiliary flags (`Plain` omitted).
    pub(crate) node_flags: Vec<YamlNodeFlagEntry>,
    /// Dense 1-bit-per-node bitset marking every node whose flag differs from `YamlNodeFlags::Plain`.
    pub(crate) node_flag_bits: Vec<u64>,
    /// Sorted side-table of block-scalar metadata.
    pub(crate) block_scalars: Vec<YamlBlockScalarInfo>,
    /// Exact bitset of YAML 1.2 lexical tokens observed during the most recent parse.
    pub(crate) present_tokens: YamlTokenPresence,
}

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
    At(u32),
}

/// Block scalar metadata captured during scanning before emission into [`YamlBlockScalarInfo`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct YamlBlockScalarHeader {
    /// Block scalar chomping indicator (`-`, clip, `+`).
    pub(crate) chomp: YamlBlockChomp,
    /// Computed content indentation column.
    pub(crate) content_indent: u32,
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

/// YAML 1.2 indentation level avoiding signed integers (`Root` replaces `-1`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum YamlIndentLevel {
    /// Top-level root (strictly less than column 0).
    Root,
    /// Concrete zero-based character column.
    Col(usize),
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
    pub(crate) token_number: usize,
    /// UTF-8 byte offset of the candidate key start.
    pub(crate) pos: usize,
    /// Zero-based line number of the candidate key start.
    pub(crate) line: usize,
    /// Zero-based character column of the candidate key start.
    pub(crate) col: usize,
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
        /// Open handle of the root `Stream` node inside `FlatTreeBuilder`.
        stream_handle: OpenNodeHandle,
    },
    /// Parsing directives of a `Document` before its `---` and optional body.
    DocumentHead {
        /// Open handle of the `Document` node.
        doc_handle: OpenNodeHandle,
        /// Reserved slot inside `node_flags` for this document's marker flags.
        flag_slot: usize,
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
        doc_handle: OpenNodeHandle,
        /// Reserved slot inside `node_flags` for this document's marker flags.
        flag_slot: usize,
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
        wrap_handle: OpenNodeHandle,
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
        item_handle: OpenNodeHandle,
        /// Preorder index of the child node.
        child_idx: NodeIndex,
    },
    /// Parsing entries of a `BlockSequence` until `BlockEnd`.
    BlockSequence {
        /// Open handle of the `BlockSequence`.
        seq_handle: OpenNodeHandle,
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
        seq_handle: OpenNodeHandle,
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
        map_handle: OpenNodeHandle,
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
        seq_handle: OpenNodeHandle,
        /// Whether a `,` or `]` is required before the next entry.
        sep: YamlFlowSep,
    },
    /// Parsing entries of a `FlowMapping` until `FlowMappingEnd`.
    FlowMapping {
        /// Open handle of the `FlowMapping`.
        map_handle: OpenNodeHandle,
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
        pair_handle: OpenNodeHandle,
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
        pair_handle: OpenNodeHandle,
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
    pub(crate) active_simple_keys: Vec<usize>,
    /// Block indentation stack.
    pub(crate) indents: Vec<YamlIndentEntry>,
    /// Open flow collection state stack.
    pub(crate) flow_states: Vec<YamlFlowState>,
    /// UTF-8 `#` comment spans captured during scanning in source order.
    pub(crate) comment_spans: Vec<YamlCommentSpan>,
}
