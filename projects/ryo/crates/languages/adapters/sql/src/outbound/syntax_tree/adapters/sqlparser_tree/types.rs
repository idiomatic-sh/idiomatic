//! Plain data types for the `sqlparser` syntax-tree adapter.

use super::constants::{BINDING_KIND_CTE, BINDING_KIND_TABLE, BINDING_KIND_TABLE_ALIAS};
use crate::domain::nodes::types::Node;
use ryo_language::walk::concepts::syntax_tree::schema::{
    KindMask, NodeOperator, TokenSignificance,
};
use ryo_language::{ByteSpan, FieldCode, KindBits, Offset, PointName, TokenDemand};
use std::collections::HashMap;

/// Disjoint measurement points owned by the `sqlparser` adapter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SqlPoint {
    /// Per-worker parser storage allocation.
    Storage,
    /// SQL tokenization and AST parsing with `sqlparser`.
    Parse,
    /// Lazy raw comment table extraction.
    Comments,
    /// Lazy pure SQL CTE and FROM/JOIN lexical scope resolution.
    Scope,
}

impl From<SqlPoint> for PointName {
    fn from(point: SqlPoint) -> Self {
        match point {
            SqlPoint::Storage => concat!(module_path!(), stringify!(.), stringify!(storage)).into(),
            SqlPoint::Parse => concat!(module_path!(), stringify!(.), stringify!(parse)).into(),
            SqlPoint::Comments => {
                concat!(module_path!(), stringify!(.), stringify!(comments)).into()
            }
            SqlPoint::Scope => concat!(module_path!(), stringify!(.), stringify!(scope)).into(),
        }
    }
}

/// Borrowed UTF-8 SQL script text after any leading BOM.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct SqlSource<'a>(pub &'a str);

/// Borrowed SQL identifier, keyword, or literal slice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct SqlSlice<'a>(pub &'a str);

/// Static SQL keyword or canonical operator label.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct SqlLabel(pub &'static str);

/// Maximum number of preceding significant tokens to inspect when anchoring a clause keyword.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct TokenLookback(pub usize);

/// Reusable contiguous decoded-name string buffer owned by worker storage.
#[derive(Debug, Default)]
pub(crate) struct SqlTextBuffer(pub String);

/// Reusable canonical expression-key buffer.
#[derive(Debug, Default)]
pub(super) struct ShapeBuffer(pub String);

/// Owned decoded string text stripped of SQL quote delimiters.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct SqlDecodedText(pub String);

/// Byte offset inside `SqlStorage::decoded_text`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct TextBytePos(pub u32);

/// Zero-copy opaque handle identifying one node in `SqlStorage::nodes`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct SqlNode(pub u32);

/// Optional dense node handle into `SqlStorage::nodes`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) enum NodeLink {
    /// No linked node (root parent, leaf child, or boundary sibling).
    #[default]
    None,
    /// Dense handle into `SqlStorage::nodes`.
    Node(SqlNode),
}

/// Optional borrowed node record lookup result.
#[derive(Clone, Copy, Debug)]
pub(super) enum RecordLookup<'a> {
    /// Node index was outside the current arena.
    Absent,
    /// Borrowed node record inside the current arena.
    Found(&'a SqlNodeRecord),
}

/// Optional byte span lookup result when scanning adjacent lexemes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SpanLookup {
    /// No matching lexeme was found at the requested boundary.
    Absent,
    /// Source byte span of the matching lexeme.
    Found(ByteSpan),
}

/// Optional lexeme lookup result between two spans.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LexemeLookup {
    /// No matching lexeme was found in the interval.
    Absent,
    /// Matching lexeme record.
    Found(SqlLexeme),
}

/// Optional decoded slice extracted from `SqlStorage::decoded_text`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DecodedLookup<'a> {
    /// No decoded text was stored for this range.
    Absent,
    /// Borrowed decoded text slice.
    Found(SqlSlice<'a>),
}

/// Interned simple and optional qualified names of a SQL object name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct ObjectNames {
    /// Tail identifier name (`table` in `schema.table`).
    pub simple: DecodedRange,
    /// Full dotted qualified name (`schema.table`), or `Absent` when unqualified.
    pub qualified: DecodedRange,
}

/// Optional byte range inside `SqlStorage::decoded_text`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum DecodedRange {
    /// Node has no decoded text for this slot.
    #[default]
    Absent,
    /// Half-open UTF-8 byte range inside `SqlStorage::decoded_text`.
    Present {
        /// Inclusive byte start.
        start: TextBytePos,
        /// Exclusive byte end.
        end: TextBytePos,
    },
}

/// Compact lexical token materialized from `sqlparser::tokenizer::TokenWithSpan`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SqlLexeme {
    /// Vocabulary kind bits for this lexical token or trivia extra.
    pub kind: KindBits,
    /// Half-open UTF-8 byte span in original file bytes (including BOM shift).
    pub span: ByteSpan,
    /// Whether this lexeme is significant syntax or trivia.
    pub significance: TokenSignificance,
}

/// Byte offset of a line start inside the BOM-stripped source.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct LineStart(pub u32);

/// Flat arena record for one SQL structural production.
#[derive(Clone, Copy, Debug)]
pub(crate) struct SqlNodeRecord {
    /// SQL AST production kind.
    pub kind: Node,
    /// Incoming grammar role from parent (`FieldCode::NO_FIELD` at root).
    pub field: FieldCode,
    /// Half-open UTF-8 byte span in original file bytes (including BOM shift).
    pub span: ByteSpan,
    /// Direct operator token when present (`=`, `!=`, `<>`, `::`, etc.).
    pub operator: NodeOperator,
    /// Primary static name (`col`, `tbl`, `fn_name`, `alias`, `cte_name`, `data_type`, etc.).
    pub name: DecodedRange,
    /// Qualified name when present (`t.col`, `schema.tbl`, `t.*`, etc.).
    pub qualified: DecodedRange,
    /// Enclosing parent production (`NodeLink::None` at root).
    pub parent: NodeLink,
    /// First direct child production.
    pub first_child: NodeLink,
    /// Last direct child production.
    pub last_child: NodeLink,
    /// Preceding sibling production in parent's child list.
    pub prev_sibling: NodeLink,
    /// Following sibling production in parent's child list.
    pub next_sibling: NodeLink,
}

/// Reusable worker-local parse arena retained across SQL files.
#[derive(Debug, Default)]
pub(crate) struct SqlStorage {
    /// Flat preorder node records for the current file.
    pub(crate) nodes: Vec<SqlNodeRecord>,
    /// Sorted lexical tokens and trivia produced by `sqlparser::Tokenizer`.
    pub(crate) lexemes: Vec<SqlLexeme>,
    /// Decoded names and qualified names for the current file.
    pub(crate) decoded_text: SqlTextBuffer,
    /// Line-start byte offsets for O(1) `(line, col) -> byte` mapping.
    pub(crate) line_starts: Vec<LineStart>,
    /// Syntax diagnostic spans collected when parsing fails.
    pub(crate) diagnostics: Vec<ByteSpan>,
}

/// Inputs bundled to construct a borrowed `SqlTreeService` through `TreeSession`.
pub(super) struct SqlTreeInput<'a, I, F> {
    /// Borrowed flat node records.
    pub nodes: &'a [SqlNodeRecord],
    /// Borrowed sorted lexeme table.
    pub lexemes: &'a [SqlLexeme],
    /// Borrowed decoded text buffer.
    pub decoded_text: SqlSlice<'a>,
    /// Borrowed syntax diagnostic spans.
    pub diagnostics: &'a [ByteSpan],
    /// Borrowed UTF-8 SQL text after optional BOM.
    pub source: SqlSource<'a>,
    /// Optional leading BOM byte shift.
    pub bom: Offset,
    /// Caller's lexical token demand.
    pub demand: TokenDemand,
    /// Exact lexical token-kind bitset when `demand == WithTokens`.
    pub token_kinds: KindMask,
    /// Exclusive worker instrumentation kit.
    pub instruments: &'a I,
    /// Shared lexical scope service factory.
    pub scope_factory: &'a F,
}

/// Balanced leave action tracked on the preorder traversal stack.
#[derive(Clone, Copy, Debug)]
pub(super) enum FrameLeave {
    /// No `enter` callback was emitted for this ancestor.
    None,
    /// Call `visitor.leave(node)` when leaving this ancestor.
    Leave(SqlNode),
}

/// Explicit traversal stack frame for zero-allocation preorder walk over `SqlNodeRecord`s.
#[derive(Clone, Copy, Debug)]
pub(super) struct WalkFrame {
    /// Next sibling node to visit after returning from this parent.
    pub next: NodeLink,
    /// Leave notification to emit when closing this parent.
    pub leave: FrameLeave,
}

/// Outcome of scanning a single-child field lookup.
#[derive(Clone, Copy, Debug)]
pub(super) enum SingleFieldMatch {
    /// No direct child matched the requested field.
    Absent,
    /// Exactly one direct child matched so far.
    Single(SqlNode),
}

/// Local outcome when resolving an optional syntax property.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum FactMiss {
    /// Property does not apply to this node or token.
    Inapplicable,
    /// Numeric value overflowed the target integer representation.
    Overflow,
}

/// Classification of a SQL numeric literal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SqlNumberForm {
    /// Exact integer literal without decimal point or exponent.
    Integer,
    /// Floating-point literal containing `.` or `e`/`E`.
    Float,
}

/// Declaration category of a SQL lexical binding.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SqlBindingKind {
    /// Common Table Expression (`WITH cte AS (...)`).
    Cte,
    /// Explicit or implicit `FROM`/`JOIN` table alias (`AS a`).
    TableAlias,
    /// Unaliased `FROM`/`JOIN` table source (`FROM users`).
    Table,
}

impl From<SqlBindingKind> for &'static str {
    fn from(kind: SqlBindingKind) -> Self {
        match kind {
            SqlBindingKind::Cte => BINDING_KIND_CTE,
            SqlBindingKind::TableAlias => BINDING_KIND_TABLE_ALIAS,
            SqlBindingKind::Table => BINDING_KIND_TABLE,
        }
    }
}

/// Lazily computed per-file SQL lexical scope service paired with O(1) declaration anchors.
pub(super) struct SqlBindings<S> {
    /// Shared arena-indexed lexical scope service answering `Binding*`, `ScopeId`, and `semantic_anchor`.
    pub scope: S,
    /// O(1) lookup from declaration anchor `ByteSpan` to its canonical `SqlNode`.
    pub anchors: HashMap<ByteSpan, SqlNode>,
}

/// Lookup result for a folded lowercase identifier on a node.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum NameLookup {
    /// Node carries no non-empty name in this slot.
    Absent,
    /// Folded lowercase name.
    Found(FoldedName),
}

/// Normalized lowercase SQL identifier key for case-insensitive lexical lookup.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct FoldedName(pub String);

/// Monotonic synthetic scope-span sequence counter preventing same-span collisions.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct SynthScopeSeq(pub u32);

/// Nesting depth of active `SELECT` `FROM`/`JOIN` scopes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct FromScopeDepth(pub usize);
