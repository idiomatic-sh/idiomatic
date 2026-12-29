//! Nominal types for the flat-preorder `ts_yaml` syntax-tree adapter backed by `ryo_parser_yaml`.

use ryo_language::walk::concepts::syntax_stream::schema::RawComment;
use ryo_language::{ByteSpan, PointName};
use ryo_parser::FlatNode;
use ryo_parser_yaml::{
    YamlBlockScalarInfo, YamlCommentSpan, YamlField, YamlNodeFlagEntry, YamlNodeKind, YamlStorage,
    YamlTokenPresence,
};

/// 16-byte flat preorder YAML AST node produced by `ryo_parser_yaml`.
pub(crate) type FlatYamlNode = FlatNode<YamlNodeKind, YamlField>;

/// Borrowed UTF-8 YAML source text.
#[derive(Clone, Copy, Debug)]
pub(super) struct SourceText<'a>(pub(super) &'a str);

/// Optional `u32` flat node index without bare `Option`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OptionalIdx {
    /// No node index present.
    Absent,
    /// Valid flat preorder node index.
    At(u32),
}

/// Checked failure when an internal flat node index or UTF-8 source byte span is invalid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct SpanError;

/// Opaque 4-byte `SyntaxTreeServicePort::Node` handle indexing into the flat preorder node array.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct YamlNode(pub(crate) u32);

/// Per-worker reusable `ryo_parser_yaml` storage plus bounded comment and diagnostic scratch for `ts_yaml`.
pub(crate) struct TsYamlStorage {
    /// Reusable standalone pure-Rust YAML 1.2 flat-preorder parser storage.
    pub(crate) parser: YamlStorage,
    /// Reusable bounded raw comments buffer populated lazily on first `comments()` query.
    pub(crate) comments: Vec<RawComment>,
    /// Reusable bounded syntax-error span buffer used during parse validation.
    pub(crate) diagnostics: Vec<ByteSpan>,
}

/// Borrowed worker-local mutable comments scratch slot consumed at most once per file.
pub(super) enum CommentScratch<'ast> {
    /// Reusable worker buffer available to populate on first `comments()` query.
    Available(&'ast mut Vec<RawComment>),
    /// Buffer has been populated and frozen into `TsYamlTreeService::comments`.
    Taken,
}

/// Input bundle constructing a borrowed `TsYamlTreeService` for one parsed file.
pub(super) struct TsYamlTreeInput<'ast, I> {
    /// Flat preorder AST nodes for this file.
    pub(super) nodes: &'ast [FlatYamlNode],
    /// Sparse sorted per-node scalar/document auxiliary flags (`Plain` omitted).
    pub(super) node_flags: &'ast [YamlNodeFlagEntry],
    /// Dense 1-bit-per-node auxiliary flag bitset for O(1) scalar decode gating.
    pub(super) node_flag_bits: &'ast [u64],
    /// Precomputed block-scalar metadata sorted by `node_index`.
    pub(super) block_scalars: &'ast [YamlBlockScalarInfo],
    /// Sorted `#` comment spans captured during scanning.
    pub(super) comment_spans: &'ast [YamlCommentSpan],
    /// Exact bitset of lexical tokens observed during parsing.
    pub(super) present_tokens: YamlTokenPresence,
    /// Validated UTF-8 source slice.
    pub(super) source: SourceText<'ast>,
    /// Worker instrumentation kit.
    pub(super) instruments: &'ast I,
    /// Borrowed worker-local comments buffer populated lazily on demand.
    pub(super) comments: &'ast mut Vec<RawComment>,
}

/// Exclusive measurement points owned by `ts_yaml`.
#[derive(Clone, Copy, Debug)]
pub(super) enum TsYamlPoint {
    /// Allocate worker-local parser storage.
    Storage,
    /// Parse one YAML file directly into the flat preorder node buffer.
    Parse,
    /// Lazily materialize `#` comments on demand.
    Comments,
    /// Lazily compute RFC 6901 JSON Pointer paths on demand.
    Pointer,
}

impl From<TsYamlPoint> for PointName {
    fn from(point: TsYamlPoint) -> Self {
        match point {
            TsYamlPoint::Storage => {
                concat!(module_path!(), stringify!(.), stringify!(storage)).into()
            }
            TsYamlPoint::Parse => concat!(module_path!(), stringify!(.), stringify!(parse)).into(),
            TsYamlPoint::Comments => {
                concat!(module_path!(), stringify!(.), stringify!(comments)).into()
            }
            TsYamlPoint::Pointer => {
                concat!(module_path!(), stringify!(.), stringify!(pointer)).into()
            }
        }
    }
}

/// Outcome of resolving a node-local YAML syntax property.
#[derive(Clone, Copy, Debug)]
pub(super) enum FactMiss {
    /// Property does not apply to this node or cannot be canonicalized.
    Inapplicable,
    /// Numeric value overflowed the target integer representation.
    Overflow,
    /// Internal structural span/index invariant failed.
    Invariant,
}

/// Outcome of searching for a single child node index.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ChildHit {
    /// Found child at `(node_idx, kind)`.
    Found(u32, YamlNodeKind),
    /// No matching child exists.
    Absent,
}

/// Borrowed or heap-decoded UTF-8 text of a YAML scalar.
#[derive(Clone, Debug)]
pub(super) enum ScalarText<'a> {
    /// Zero-copy slice directly into the source buffer.
    Borrowed(&'a str),
    /// Heap-allocated decoded text for escape sequences, folded flow scalars, or block scalars.
    Owned(String),
}

impl ScalarText<'_> {
    /// View the decoded scalar text as a UTF-8 string slice.
    #[inline]
    pub(super) fn as_str(&self) -> &str {
        match self {
            Self::Borrowed(text) => text,
            Self::Owned(text) => text.as_str(),
        }
    }

    /// Convert into a `SyntaxValue::Text` without an intermediate allocation for borrowed slices.
    #[inline]
    pub(super) fn into_syntax_value(
        self,
    ) -> ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue {
        match self {
            Self::Borrowed(text) => {
                ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue::Text(text.into())
            }
            Self::Owned(text) => {
                ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue::Text(text.into())
            }
        }
    }
}

/// Hex digit count for YAML double-quoted escape decoding.
#[derive(Clone, Copy, Debug)]
pub(super) struct HexDigits(pub(super) u8);

/// Decoded Unicode scalar value from a hex escape.
#[derive(Clone, Copy, Debug)]
pub(super) struct EscapedCodePoint(pub(super) u32);
