//! Plain data types for the `sqlparser` syntax-tree adapter.

use super::constants::{BINDING_KIND_CTE, BINDING_KIND_TABLE, BINDING_KIND_TABLE_ALIAS};
use crate::domain::nodes::types::Node;
use rustc_hash::FxHashMap;
use ryo_language::walk::concepts::lexical_scope::schema::NamespaceId;
use ryo_language::walk::concepts::syntax_tree::schema::{
    KindMask, NodeOperator, SyntaxToken, TokenSignificance,
};
use ryo_language::{ByteSpan, FieldCode, KindBits, Offset, PointName};
use sqlparser::ast::{AlterColumnOperation, Expr, Query, SchemaName, SqlOption};
use std::borrow::Borrow;
use std::sync::Arc;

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
    /// Provider capability metadata retrieval.
    Capabilities,
    /// Provider identity digest retrieval.
    Identity,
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
            SqlPoint::Capabilities => {
                concat!(module_path!(), stringify!(.), stringify!(capabilities)).into()
            }
            SqlPoint::Identity => {
                concat!(module_path!(), stringify!(.), stringify!(identity)).into()
            }
        }
    }
}

/// Borrowed UTF-8 SQL script text after any leading BOM.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct SqlSource<'a>(pub &'a str);

/// Borrowed SQL identifier, keyword, or literal slice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct SqlSlice<'a>(pub &'a str);

/// Static SQL keyword or canonical operator label.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct SqlLabel(pub &'static str);

/// Maximum number of preceding significant tokens to inspect when anchoring a clause keyword.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct TokenLookback(pub usize);

/// Reusable contiguous decoded-name string buffer owned by worker storage.
#[derive(Debug)]
#[repr(transparent)]
pub(crate) struct SqlTextBuffer(pub String);

/// Reusable canonical expression-key buffer.
#[derive(Debug)]
#[repr(transparent)]
pub(super) struct ShapeBuffer(pub String);

/// Owned decoded string text stripped of SQL quote delimiters.
#[derive(Clone, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct SqlDecodedText(pub String);

/// Byte offset inside `SqlStorage::decoded_text`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(crate) struct TextBytePos(pub u32);

/// Zero-copy opaque handle identifying one node in `SqlStorage::nodes`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(transparent)]
pub(crate) struct SqlNode(pub u32);

/// Count of lowered child nodes or stack items tracked by the iterative lowering driver.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct StackCount(pub usize);

/// Base index into `LowerDriver::results` for a group of lowered child nodes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct StackBase(pub usize);

/// Dense cursor index into a sorted lexeme slice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct LexemeCursor(pub usize);

/// Preorder structural-only traversal nesting depth.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct StructuralDepth(pub usize);

/// Owned ASCII-lowercased SQL CTE identifier key.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
#[repr(transparent)]
pub(super) struct CteKey(pub Arc<str>);

impl Borrow<str> for CteKey {
    #[inline]
    fn borrow(&self) -> &str {
        self.0.as_ref()
    }
}

/// Saved stack mark for an active `WITH` clause CTE frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct CteMark(pub usize);

/// Active reference count for one visible SQL CTE name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct CteRefCount(pub usize);

/// Reusable ASCII-lowercasing scratch buffer for lexical scope folding.
#[derive(Debug)]
#[repr(transparent)]
pub(super) struct FoldBuffer(pub String);

/// Unsigned decimal array size or length in formatted SQL `DataType`s.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct TypeSize(pub u64);

/// Unsigned bit width on sized SQL `ENUM` data types.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct EnumWidth(pub u8);

/// Parent-owner child span entry used during O(N log N) direct token bucketing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct ChildSpanEntry {
    /// Owning parent AST node handle.
    pub owner: SqlNode,
    /// Non-empty byte span covered by the direct child.
    pub span: ByteSpan,
}

/// Optional dense node handle into `SqlStorage::nodes`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum NodeLink {
    /// No linked node (root parent, leaf child, or boundary sibling).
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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DecodedRange {
    /// Node has no decoded text for this slot.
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

/// Arithmetic overflow when converting a byte offset into a BOM-shifted `Offset`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct OffsetOverflow(pub usize);

/// Internal invariant failure raised by the iterative SQL AST lowering driver.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LowerError {
    /// Expected a lowered child node on the value stack, but the stack was empty.
    EmptyValueStack,
    /// Value stack contained leftover nodes after lowering completed.
    StackBalanceMismatch,
    /// Internal variant-dispatch table routed an unexpected AST node variant.
    UnexpectedVariant,
}

/// Failure outcome from parsing or lowering one SQL file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ParseFailure {
    /// Lexical or syntactic error reported by `sqlparser`.
    SyntaxError,
    /// Internal AST lowering stack invariant failure.
    LowerInvariant(LowerError),
}

/// Whether `Expr::Cast` carries a `FORMAT` clause after the target data type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CastFormatPresence {
    /// Standard `CAST(expr AS type)` without `FORMAT`.
    Absent,
    /// `CAST(expr AS type FORMAT ...)`.
    Present,
}

/// Byte offset of a line start inside the BOM-stripped SQL source.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(crate) struct LineBytePos(pub u32);

/// Index into `LineIndex::utf8_col_bytes`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(crate) struct Utf8ColIdx(pub u32);

/// Line-relative UTF-8 byte offset stored in `LineIndex::utf8_col_bytes`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(crate) struct Utf8ColByte(pub u32);

/// Test-only counter of character steps scanned while indexing non-ASCII lines.
#[cfg(test)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(crate) struct Utf8IndexSteps(pub usize);

/// Character-column-to-byte lookup strategy for one SQL source line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LineCharMap {
    /// Line is pure ASCII: 0-based char column equals byte offset within the line in O(1).
    Ascii,
    /// Line contains multibyte UTF-8 characters; slice `start..end` in `LineIndex::utf8_col_bytes`
    /// maps each 0-based char column to its exact line-relative byte offset in O(1).
    Utf8 {
        /// Inclusive start index in `LineIndex::utf8_col_bytes`.
        start: Utf8ColIdx,
        /// Exclusive end index in `LineIndex::utf8_col_bytes`.
        end: Utf8ColIdx,
    },
}

/// Byte offset and O(1) column-mapping metadata for one 1-based SQL source line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct LineStart {
    /// Inclusive byte offset of this line inside the BOM-stripped source.
    pub start: LineBytePos,
    /// Precomputed O(1) char-column-to-byte mapping for this line.
    pub chars: LineCharMap,
}

/// Reusable O(1) `(line, col) -> byte` lookup table for one SQL source file.
#[derive(Debug)]
pub(crate) struct LineIndex {
    /// Per-line start offsets and UTF-8 column-table slices.
    pub(crate) lines: Vec<LineStart>,
    /// Flat line-relative byte offsets for non-ASCII lines only (empty for ASCII files).
    pub(crate) utf8_col_bytes: Vec<Utf8ColByte>,
    /// Test-only count of character steps scanned while indexing non-ASCII lines.
    #[cfg(test)]
    pub(crate) utf8_index_steps: Utf8IndexSteps,
}

/// Dense index into `SqlStorage::direct_tokens`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(crate) struct SqlTokenIndex(pub u32);

/// Dense range of direct lexical tokens in `SqlStorage::direct_tokens`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct TokenRange {
    /// Inclusive start index in `SqlStorage::direct_tokens`.
    pub start: SqlTokenIndex,
    /// Exclusive end index in `SqlStorage::direct_tokens`.
    pub end: SqlTokenIndex,
}

/// Preceding significant lexical token kind observed during consecutive-token screening.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PrevSigKind {
    /// No significant lexical token has been seen yet.
    Absent,
    /// Vocabulary kind bits of the immediately preceding significant lexical token.
    Kind(KindBits),
}

/// Exact per-file AST and lexical screening masks computed during parsing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct ParseMasks {
    /// Exact bitset of lexical token kinds present in the file.
    pub present_tokens: KindMask,
    /// Sound bitset of lexical token kinds appearing consecutively (ignoring trivia).
    pub adjacent_tokens: KindMask,
    /// Exact bitset of AST production kinds absent from the file.
    pub absent_nodes: KindMask,
}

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

/// Lazily bucketed direct lexical tokens grouped contiguously per `SqlNode`.
pub(super) struct LazySqlDirectTokens {
    /// Contiguous direct tokens grouped by owning `SqlNode`.
    pub tokens: Box<[SyntaxToken]>,
    /// Per-node slice range into `tokens`, indexed by `SqlNode::0`.
    pub ranges: Box<[TokenRange]>,
}

/// Reusable worker-local parse arena retained across SQL files.
#[derive(Debug)]
pub(crate) struct SqlStorage {
    /// Flat preorder node records for the current file.
    pub(crate) nodes: Vec<SqlNodeRecord>,
    /// Sorted lexical tokens and trivia produced by `sqlparser::Tokenizer`.
    pub(crate) lexemes: Vec<SqlLexeme>,
    /// Decoded names and qualified names for the current file.
    pub(crate) decoded_text: SqlTextBuffer,
    /// Precomputed O(1) `(line, col) -> byte` line and UTF-8 column index.
    pub(crate) line_index: LineIndex,
    /// Syntax diagnostic spans collected when parsing fails.
    pub(crate) diagnostics: Vec<ByteSpan>,
}

/// Inputs bundled to construct a borrowed `SqlTreeService` through `TreeSession`.
pub(super) struct SqlTreeInput<'a, I, B> {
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
    /// Exact lexical token-kind bitset observed during tokenization.
    pub token_kinds: KindMask,
    /// Sound consecutive-token bitset observed during tokenization.
    pub adjacent_tokens: KindMask,
    /// Exact absent AST production-kind bitset for this file.
    pub absent_nodes: KindMask,
    /// Exclusive worker instrumentation kit.
    pub instruments: &'a I,
    /// Shared lexical scope service opening per-file sessions.
    pub scopes: &'a B,
}

/// Balanced leave action tracked on the preorder traversal stack.
#[derive(Clone, Copy, Debug)]
pub(super) enum FrameLeave {
    /// No `enter` callback was emitted for this ancestor.
    None,
    /// Call `visitor.leave(node)` when leaving this ancestor.
    Leave(SqlNode),
    /// Restore `DescendStructuralOnly` depth and call `visitor.leave(node)` when leaving this ancestor.
    LeaveStructural(SqlNode),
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

/// Pure recorded SQL lexical-scope operation replayed into `LexicalScopeServicePort`.
pub(super) enum SqlScopeAction {
    /// Push a new lexical scope frame with a unique span.
    PushScope(ByteSpan),
    /// Pop the innermost lexical scope frame.
    PopScope,
    /// Declare a CTE, table alias, or table source in the current lexical scope.
    Declare {
        /// Lexical namespace (`CTE` or `TABLE`).
        namespace: NamespaceId,
        /// Lowercased identifier name.
        name: CteKey,
        /// SQL binding category.
        kind: SqlBindingKind,
        /// Source span of the declaration.
        span: ByteSpan,
        /// Canonical AST node anchored by this declaration.
        anchor: SqlNode,
    },
    /// Record a read reference to a CTE or table qualifier.
    RecordRef {
        /// Lexical namespace (`CTE` or `TABLE`).
        namespace: NamespaceId,
        /// Lowercased referenced name.
        name: CteKey,
        /// Source span of the reference.
        span: ByteSpan,
    },
}

/// Lazily computed per-file SQL lexical scope service paired with O(1) declaration anchors.
pub(super) struct SqlBindings<S> {
    /// Shared arena-indexed lexical scope service answering `Binding*`, `ScopeId`, and `semantic_anchor`.
    pub scope: S,
    /// O(1) lookup from declaration anchor `ByteSpan` to its canonical `SqlNode`.
    pub anchors: FxHashMap<ByteSpan, SqlNode>,
}

/// Monotonic synthetic scope-span sequence counter preventing same-span collisions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct SynthScopeSeq(pub u32);

/// Nesting depth of active `SELECT` `FROM`/`JOIN` scopes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct FromScopeDepth(pub usize);

/// Borrowed classification of an `AlterViewOperation` confined inside `schemas.rs`.
pub(super) enum AlterViewOpRef<'a> {
    /// `ALTER VIEW v AS <query> [WITH (...)]`.
    As {
        /// Replacement view query.
        query: &'a Query,
        /// Optional `WITH` options.
        with_options: &'a [SqlOption],
    },
    /// `ALTER VIEW v ALTER COLUMN ...`.
    AlterColumn(&'a AlterColumnOperation),
    /// `ALTER VIEW v SET OPTIONS (...)`.
    SetOptions(&'a [SqlOption]),
    /// Metadata-only `ALTER VIEW` operation with no child ASTs.
    Noop,
}

/// Owned classification of an `AlterViewOperation` confined inside `schemas.rs`.
pub(super) enum OwnedAlterViewOp {
    /// `ALTER VIEW v AS <query> [WITH (...)]`.
    As {
        /// Owned replacement view query.
        query: Box<Query>,
        /// Owned `WITH` options.
        with_options: Vec<SqlOption>,
    },
    /// `ALTER VIEW v ALTER COLUMN ...`.
    AlterColumn(Box<AlterColumnOperation>),
    /// `ALTER VIEW v SET OPTIONS (...)`.
    SetOptions(Vec<SqlOption>),
    /// Metadata-only `ALTER VIEW` operation with no child ASTs.
    Noop,
}

/// Optional borrowed collation expression on a `CREATE SCHEMA` statement.
#[derive(Clone, Copy)]
pub(super) enum OptionalCollateExpr<'a> {
    /// No `DEFAULT COLLATE` expression was specified.
    Absent,
    /// Borrowed `DEFAULT COLLATE` expression.
    Present(&'a Expr),
}

/// Borrowed classification of schema-DDL statements confined inside `schemas.rs`.
pub(super) enum SchemaStmtRef<'a> {
    /// `ALTER SCHEMA ...` leaf statement.
    AlterLeaf,
    /// `CREATE SCHEMA ...` statement.
    Create {
        /// Target schema name.
        name: &'a SchemaName,
        /// Optional `DEFAULT COLLATE` expression.
        default_collate_spec: OptionalCollateExpr<'a>,
    },
    /// Not a schema-DDL statement.
    Other,
}

/// Optional owned collation expression extracted when dismantling `CREATE SCHEMA`.
pub(super) enum OwnedCollateExpr {
    /// No `DEFAULT COLLATE` expression was specified.
    Absent,
    /// Owned `DEFAULT COLLATE` expression.
    Present(Box<Expr>),
}

/// Owned dismantling children extracted from schema-DDL statements confined inside `schemas.rs`.
pub(super) enum OwnedSchemaStmt {
    /// `CREATE SCHEMA ...` children to dismantle.
    Create {
        /// `WITH` and `OPTIONS` entries.
        options: Vec<SqlOption>,
        /// Optional `DEFAULT COLLATE` expression.
        default_collate_spec: OwnedCollateExpr,
    },
    /// Leaf or non-schema statement with no extracted children.
    Leaf,
}
