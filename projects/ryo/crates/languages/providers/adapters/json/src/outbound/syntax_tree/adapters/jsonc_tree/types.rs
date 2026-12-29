//! Nominal types for the flat zero-copy `jsonc_tree` syntax-tree adapter.

use ryo_language::walk::concepts::syntax_tree::schema::{KindMask, SyntaxToken};
use ryo_language::{Offset, PointName};
use ryo_parser::FlatNode;
use ryo_parser_json::{JsonField, JsonNodeKind, JsonParserStorage};

/// Borrowed UTF-8 JSON/JSONC source slice (after optional BOM).
#[derive(Clone, Copy, Debug)]
pub(super) struct SourceText<'a>(pub(super) &'a str);

/// Opaque 4-byte `SyntaxTreeServicePort::Node` handle indexing into the flat preorder node array.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct JsonNode(pub(crate) u32);

/// Reusable worker-local scratch storage for flat JSON walks.
#[derive(Debug)]
pub(crate) struct JsonTreeStorage {
    /// Reusable standalone `ryo_parser_json` scratch arena shrunk to a bounded cap between files.
    pub(crate) parser: JsonParserStorage,
}

/// Lazily materialized lexical tokens and exact `KindMask` for one JSON/JSONC file.
pub(super) struct LazyJsonTokens {
    /// All lexical tokens, comments, and contiguous whitespace trivia in source byte order.
    pub(super) tokens: Box<[SyntaxToken]>,
    /// Exact bitset of lexical token kinds (including whitespace) present in the file.
    pub(super) token_kinds: KindMask,
}

/// Input bundle constructing a borrowed `JsonTreeReader` for one parsed file.
pub(super) struct JsonTreeInput<'ast, I> {
    /// Flat preorder AST nodes for this file.
    pub(super) nodes: &'ast [FlatNode<JsonNodeKind, JsonField>],
    /// Validated UTF-8 source slice (after optional BOM).
    pub(super) source: SourceText<'ast>,
    /// Optional leading BOM byte shift.
    pub(super) bom: Offset,
    /// Total source length in bytes (including BOM).
    pub(super) source_len: Offset,
    /// Worker instrumentation kit.
    pub(super) instruments: &'ast I,
}

/// Exclusive measurement points owned by `jsonc_tree`.
#[derive(Clone, Copy, Debug)]
pub(super) enum JsonPoint {
    /// Allocate worker-local parser storage.
    Storage,
    /// Parse one JSON or JSONC file into the flat preorder node buffer.
    Parse,
    /// Lazily scan JSONC comments on demand.
    Comments,
}

impl From<JsonPoint> for PointName {
    fn from(point: JsonPoint) -> Self {
        match point {
            JsonPoint::Storage => {
                concat!(module_path!(), stringify!(.), stringify!(storage)).into()
            }
            JsonPoint::Parse => concat!(module_path!(), stringify!(.), stringify!(parse)).into(),
            JsonPoint::Comments => {
                concat!(module_path!(), stringify!(.), stringify!(comments)).into()
            }
        }
    }
}

/// Outcome of resolving a node-local JSON syntax property.
#[derive(Clone, Copy, Debug)]
pub(super) enum FactMiss {
    /// Property does not apply to this node kind.
    Inapplicable,
    /// Numeric value overflowed the target integer representation.
    Overflow,
}

/// Classification of a JSON number literal for numeric facts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum JsonNumberForm {
    /// Exact integer literal without decimal point or exponent.
    Integer,
    /// Floating-point literal containing `.` or `e`/`E`.
    Float,
}
