//! Nominal types for the zero-copy `jsonc_tree` syntax-tree adapter.

use crate::domain::nodes::types::Node;
use jsonc_parser::ParseResult;
use jsonc_parser::ast::{ObjectProp, ObjectPropName, Value};
use jsonc_parser::common::Ranged as _;
use ryo_language::walk::concepts::syntax_tree::schema::{KindMask, SiblingEdges};
use ryo_language::{ByteSpan, FieldCode, Offset, PointName, TokenDemand};
use std::collections::HashMap;

/// Borrowed UTF-8 JSON/JSONC source slice (after optional BOM).
#[derive(Clone, Copy, Debug)]
pub(super) struct SourceText<'a>(pub(super) &'a str);

/// Zero-copy borrowed handle into a live `jsonc_parser` AST node.
#[derive(Clone, Copy)]
pub(crate) enum JsonInner<'ast> {
    /// Document root (`json-text`).
    Root,
    /// Any JSON value (`object`, `array`, `string`, `number`, `boolean`, `null`).
    Value(&'ast Value<'ast>),
    /// Object member (`"key": value`).
    Member(&'ast ObjectProp<'ast>),
    /// Object member key (`string`).
    PropName(&'ast ObjectPropName<'ast>),
}

impl PartialEq for JsonInner<'_> {
    fn eq(&self, other: &Self) -> bool {
        match (*self, *other) {
            (Self::Root, Self::Root) => true,
            (Self::Value(lhs), Self::Value(rhs)) => {
                core::mem::discriminant(lhs) == core::mem::discriminant(rhs)
                    && lhs.range() == rhs.range()
            }
            (Self::Member(lhs), Self::Member(rhs)) => lhs.range() == rhs.range(),
            (Self::PropName(lhs), Self::PropName(rhs)) => lhs.range() == rhs.range(),
            (Self::Root, Self::Value(_) | Self::Member(_) | Self::PropName(_))
            | (Self::Value(_), Self::Root | Self::Member(_) | Self::PropName(_))
            | (Self::Member(_), Self::Root | Self::Value(_) | Self::PropName(_))
            | (Self::PropName(_), Self::Root | Self::Value(_) | Self::Member(_)) => false,
        }
    }
}

impl Eq for JsonInner<'_> {}

/// Opaque zero-copy `SyntaxTreeServicePort::Node` handle for JSON/JSONC trees.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct JsonNode<'ast> {
    /// Borrowed reference into the live `jsonc_parser` AST.
    pub(crate) inner: JsonInner<'ast>,
    /// Incoming structural field code from the parent production.
    pub(crate) field: FieldCode,
    /// Precomputed O(1) sibling boundary edges within the parent container.
    pub(crate) edges: SiblingEdges,
}

/// Reusable worker-local scratch storage for JSON walks.
#[derive(Debug, Default)]
pub(crate) struct JsonTreeStorage {
    /// Reusable buffer of syntax-error spans across files.
    pub(crate) errors: Vec<ByteSpan>,
}

/// Composite map key uniquely identifying a JSON AST node for lazy property tables.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct PointerKey {
    /// Source byte span of the node.
    pub(super) span: ByteSpan,
    /// AST production kind of the node.
    pub(super) kind: Node,
}

/// Lazily constructed RFC 6901 JSON Pointer table for a parsed JSON document.
#[derive(Debug, Default)]
pub(super) struct PointerTable {
    /// Map from `(span, node-kind)` to its RFC 6901 JSON Pointer string.
    pub(super) by_node: HashMap<PointerKey, Box<str>>,
}

/// Input bundle constructing a borrowed `JsonTreeReader` for one parsed file.
pub(super) struct JsonTreeInput<'ast, I> {
    /// Parsed `jsonc_parser` AST for this file.
    pub(super) parsed: &'ast ParseResult<'ast>,
    /// Validated UTF-8 source slice (after optional BOM).
    pub(super) source: SourceText<'ast>,
    /// Optional leading BOM byte shift.
    pub(super) bom: Offset,
    /// Total source length in bytes (including BOM).
    pub(super) source_len: Offset,
    /// Caller's lexical token demand.
    pub(super) demand: TokenDemand,
    /// Exact bitset of lexical token kinds present when `demand == WithTokens`.
    pub(super) token_kinds: KindMask,
    /// Worker instrumentation kit.
    pub(super) instruments: &'ast I,
}

/// Exclusive measurement points owned by `jsonc_tree`.
#[derive(Clone, Copy, Debug)]
pub(super) enum JsonPoint {
    /// Allocate worker-local parser storage.
    Storage,
    /// Parse one JSON or JSONC file via `jsonc_parser`.
    Parse,
    /// Lazily scan JSONC comments on demand.
    Comments,
    /// Lazily compute RFC 6901 JSON Pointer paths on demand.
    Pointer,
}

impl From<JsonPoint> for PointName {
    fn from(point: JsonPoint) -> Self {
        match point {
            JsonPoint::Storage => concat!(module_path!(), stringify!(.), stringify!(storage)).into(),
            JsonPoint::Parse => concat!(module_path!(), stringify!(.), stringify!(parse)).into(),
            JsonPoint::Comments => {
                concat!(module_path!(), stringify!(.), stringify!(comments)).into()
            }
            JsonPoint::Pointer => concat!(module_path!(), stringify!(.), stringify!(pointer)).into(),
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
