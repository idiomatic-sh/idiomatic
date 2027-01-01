//! Public boundary data schemas and pure metadata lookup helpers for `ryo_parser_yaml`.

use ryo_parser::tree::schema::{NodeIndex, SourceOffset};
use ryo_parser::tree::types::{FlatTree, LeafClass, NodeCount};

/// Compact 1-byte YAML 1.2 AST production kind stored inside `FlatNode<NodeKind, Field>`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum NodeKind {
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

impl NodeKind {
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

/// Compact 1-byte structural field role stored inside `FlatNode<NodeKind, Field>`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Field {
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
pub enum NodeFlags {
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

/// Sparse sorted auxiliary flag entry for a YAML AST node whose flag differs from `NodeFlags::Plain`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct NodeFlagEntry {
    /// Preorder index of the flagged YAML AST node.
    pub node_index: NodeIndex,
    /// Auxiliary scalar or document marker flags.
    pub flags: NodeFlags,
}

/// Closed O(1) presence outcome for dense per-node auxiliary flags (zero bare `bool`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NodeFlagState {
    /// Node carries `NodeFlags::Plain` (single-line unescaped scalar or unmarked document).
    Plain,
    /// Node carries a non-`Plain` auxiliary flag (multiline/escaped scalar or marked document).
    Flagged,
}

/// Pure YAML 1.2 lexical token kinds tracked in [`TokenPresence`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum LexToken {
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

/// Closed presence outcome for a lexical token in [`TokenPresence`] (zero bare `bool`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TokenState {
    /// Token did not appear in the parsed YAML stream.
    Absent,
    /// Token appeared at least once in the parsed YAML stream.
    Present,
}

/// Private single-bit token mask inside [`TokenPresence`].
#[derive(Clone, Copy)]
#[repr(transparent)]
struct YamlTokenBit(u32);

/// Compact 4-byte bitset recording which YAML 1.2 lexical tokens appeared during parsing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(transparent)]
pub struct TokenPresence(u32);

impl TokenPresence {
    /// Empty token presence bitset with no tokens recorded.
    pub const EMPTY: Self = Self(0_u32);

    /// Map each [`LexToken`] variant to its unique single-bit mask without `as` casts.
    #[inline]
    const fn bit(token: LexToken) -> YamlTokenBit {
        match token {
            LexToken::DocStart => YamlTokenBit(1_u32 << 0_u32),
            LexToken::DocEnd => YamlTokenBit(1_u32 << 1_u32),
            LexToken::LBrace => YamlTokenBit(1_u32 << 2_u32),
            LexToken::RBrace => YamlTokenBit(1_u32 << 3_u32),
            LexToken::LBracket => YamlTokenBit(1_u32 << 4_u32),
            LexToken::RBracket => YamlTokenBit(1_u32 << 5_u32),
            LexToken::Colon => YamlTokenBit(1_u32 << 6_u32),
            LexToken::Comma => YamlTokenBit(1_u32 << 7_u32),
            LexToken::Dash => YamlTokenBit(1_u32 << 8_u32),
            LexToken::Question => YamlTokenBit(1_u32 << 9_u32),
            LexToken::Ampersand => YamlTokenBit(1_u32 << 10_u32),
            LexToken::Star => YamlTokenBit(1_u32 << 11_u32),
            LexToken::Pipe => YamlTokenBit(1_u32 << 12_u32),
            LexToken::Greater => YamlTokenBit(1_u32 << 13_u32),
            LexToken::SingleQuote => YamlTokenBit(1_u32 << 14_u32),
            LexToken::DoubleQuote => YamlTokenBit(1_u32 << 15_u32),
            LexToken::Comment => YamlTokenBit(1_u32 << 16_u32),
            LexToken::Whitespace => YamlTokenBit(1_u32 << 17_u32),
        }
    }

    /// Record that `token` appeared in the parsed YAML stream.
    #[inline]
    pub(crate) fn mark(&mut self, token: LexToken) {
        self.0 |= Self::bit(token).0;
    }

    /// Query whether `token` appeared at least once in the parsed YAML stream.
    #[must_use = "returns whether this YAML lexical token was observed during parsing"]
    #[inline]
    pub const fn contains(self, token: LexToken) -> TokenState {
        if (self.0 & Self::bit(token).0) != 0_u32 {
            TokenState::Present
        } else {
            TokenState::Absent
        }
    }
}

/// YAML 1.2 block scalar folding style (`|` literal vs `>` folded).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum BlockStyle {
    /// Literal block scalar `|`.
    Literal,
    /// Folded block scalar `>`.
    Folded,
}

/// YAML 1.2 block scalar chomping indicator (`-` strip, default clip, `+` keep).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum BlockChomp {
    /// Strip all trailing line breaks (`-`).
    Strip,
    /// Retain a single trailing line break (default).
    Clip,
    /// Keep all trailing line breaks (`+`).
    Keep,
}

/// Stripped block-scalar content indentation column (0-based spaces).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(transparent)]
pub struct IndentColumn(u32);

impl From<u32> for IndentColumn {
    #[inline]
    fn from(column: u32) -> Self {
        Self(column)
    }
}

impl From<IndentColumn> for u32 {
    #[inline]
    fn from(column: IndentColumn) -> Self {
        column.0
    }
}

/// Precomputed YAML 1.2 block-scalar header and content geometry sorted by `node_index`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct BlockScalarInfo {
    /// Preorder index of the `NodeKind::BlockScalar` node.
    pub node_index: NodeIndex,
    /// Block scalar folding style (`|` literal vs `>` folded).
    pub style: BlockStyle,
    /// Block scalar chomping indicator (`-` strip, default clip, `+` keep).
    pub chomp: BlockChomp,
    /// Column the content lines are indented to (including any explicit `1..=9` indicator).
    pub content_indent: IndentColumn,
    /// UTF-8 byte offset immediately after the header line break.
    pub content_start: SourceOffset,
    /// UTF-8 byte offset immediately after the last non-empty content character.
    pub content_end: SourceOffset,
}

/// UTF-8 byte range of a `#` comment preserved during scanning in source order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CommentSpan {
    /// Inclusive UTF-8 start byte offset (at `#`).
    pub start: SourceOffset,
    /// Exclusive UTF-8 end byte offset.
    pub end: SourceOffset,
}

/// Compact owned parse summary returned as `ParsedTree::extra` from [`crate::Storage::parse`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ParseSummary {
    /// Total flat preorder nodes emitted for this YAML stream.
    pub node_count: NodeCount,
    /// Number of block-scalar metadata entries captured in `Storage::block_scalars`.
    pub block_scalar_count: NodeCount,
    /// Number of `#` comment spans captured in `Storage::comment_spans`.
    pub comment_count: NodeCount,
}

/// Dense 1-bit-per-node auxiliary flag bitset slice (`bit i` raised iff node `i` has non-`Plain` flags).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub struct FlagBits<'a>(pub(crate) &'a [u64]);

/// Read-only borrowed view over the validated flat preorder AST and auxiliary YAML metadata in [`crate::Storage`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ParsedView<'a> {
    /// Validated 16-byte flat preorder YAML AST.
    pub tree: FlatTree<'a, NodeKind, Field>,
    /// Sparse sorted auxiliary flags side-table (`Plain` omitted).
    pub node_flags: &'a [NodeFlagEntry],
    /// Dense 1-bit-per-node auxiliary flag bitset (bit `i` raised iff `node_flags[i] != Plain`).
    pub node_flag_bits: FlagBits<'a>,
    /// Sorted block-scalar header and content geometry side-table.
    pub block_scalars: &'a [BlockScalarInfo],
    /// Sorted `#` comment spans captured during scanning.
    pub comment_spans: &'a [CommentSpan],
    /// Exact bitset of YAML 1.2 lexical tokens observed during parsing.
    pub present_tokens: TokenPresence,
}

/// O(1) check whether `index` has any non-`Plain` auxiliary flag bit raised in `bits`.
#[must_use = "returns whether this preorder index carries a non-Plain YAML node flag"]
#[inline]
pub fn has_node_flag(bits: FlagBits<'_>, index: NodeIndex) -> NodeFlagState {
    let Ok(idx) = index.to_count().map(usize::from) else {
        return NodeFlagState::Plain;
    };
    match bits.0.get(idx >> 6_u32) {
        Some(&word) if (word & (1_u64 << (idx & 63_usize))) != 0_u64 => NodeFlagState::Flagged,
        Some(_) | None => NodeFlagState::Plain,
    }
}

/// Look up auxiliary [`NodeFlags`] for `index` in a sorted sparse `entries` slice (`Plain` when omitted).
#[must_use = "returns the auxiliary YAML node flags for this preorder index"]
#[inline]
pub fn lookup_node_flag(entries: &[NodeFlagEntry], index: NodeIndex) -> NodeFlags {
    if entries.is_empty() {
        return NodeFlags::Plain;
    }
    match entries.binary_search_by_key(&index, |entry| entry.node_index) {
        Ok(pos) => match entries.get(pos) {
            Some(entry) => entry.flags,
            None => NodeFlags::Plain,
        },
        Err(_) => NodeFlags::Plain,
    }
}
