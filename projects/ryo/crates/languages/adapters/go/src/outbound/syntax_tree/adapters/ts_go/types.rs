//! Plain data types for the zero-copy `tree-sitter-go` syntax-tree adapter.

use super::constants::{
    BINDING_KIND_CONST, BINDING_KIND_FUNCTION, BINDING_KIND_IMPORT, BINDING_KIND_PARAMETER,
    BINDING_KIND_RECEIVER, BINDING_KIND_RESULT, BINDING_KIND_TYPE, BINDING_KIND_VAR,
};
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use core::num::NonZeroU16;
use ryo_language::walk::concepts::lexical_scope::schema::BuiltinStatus;
use ryo_language::walk::concepts::syntax_stream::schema::BindingAccess;
use ryo_language::walk::concepts::syntax_tree::schema::KindMask;
use ryo_language::{ByteSpan, FieldCode, Flag, Offset, PointName, TokenDemand};
use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::Arc;
use tree_sitter::{Node as TsNode, Parser};

/// Disjoint measurement points owned by the `tree-sitter-go` adapter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TsGoPoint {
    /// Per-worker parser storage allocation.
    Storage,
    /// Source parsing with reusable `tree_sitter::Parser`.
    Parse,
    /// Lazy raw comment table projection.
    Comments,
    /// Lazy scope-aware import-qualified name resolution.
    Qualified,
    /// Lazy lexical scope and binding resolution.
    Bindings,
}

impl From<TsGoPoint> for PointName {
    fn from(point: TsGoPoint) -> Self {
        match point {
            TsGoPoint::Storage => concat!(module_path!(), stringify!(.), stringify!(storage)).into(),
            TsGoPoint::Parse => concat!(module_path!(), stringify!(.), stringify!(parse)).into(),
            TsGoPoint::Comments => {
                concat!(module_path!(), stringify!(.), stringify!(comments)).into()
            }
            TsGoPoint::Qualified => {
                concat!(module_path!(), stringify!(.), stringify!(qualified)).into()
            }
            TsGoPoint::Bindings => {
                concat!(module_path!(), stringify!(.), stringify!(bindings)).into()
            }
        }
    }
}

/// Initialization state of the reusable worker-local `tree_sitter::Parser`.
pub(crate) enum ParserSlot {
    /// Parser has not been initialized yet.
    Uninitialized,
    /// Ready parser configured with `tree_sitter_go::LANGUAGE`.
    Ready(Parser),
}

/// Reusable worker-local parser storage retained across Go files.
pub(crate) struct TsGoStorage {
    /// Reusable `tree_sitter::Parser` reset after each file.
    pub(crate) parser: ParserSlot,
}

impl Default for TsGoStorage {
    fn default() -> Self {
        Self {
            parser: ParserSlot::Uninitialized,
        }
    }
}

/// Borrowed UTF-8 Go source text aligned with `tree-sitter` byte offsets.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct SourceText<'a>(pub &'a str);

/// Borrowed Go identifier or literal spelling slice.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct IdentSlice<'a>(pub &'a str);

/// Owned Go identifier spelling key stored in lexical scope maps.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct IdentName(pub Box<str>);

/// Owned decoded Go import path text (for example `github.com/pkg/errors`).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct ImportPath(pub Box<str>);

/// Owned decoded Go string literal text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct DecodedString(pub String);

/// Numeric `tree-sitter` kind id.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct TsKindId(pub u16);

/// Byte offset index into a UTF-8 Go source buffer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct BytePos(pub usize);

/// Number of hexadecimal digits to read in a Go escape sequence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct HexDigits(pub usize);

/// Three octal digits of a Go `\NNN` escape sequence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct OctalEscape(pub [char; 3]);

/// Decoded single byte from a Go octal escape sequence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct DecodedByte(pub u8);

/// Decoded Unicode scalar code point from a Go hex/unicode escape sequence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct EscapedCodePoint(pub u32);

/// Unsigned integer magnitude decoded from a Go integer literal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct GoIntMagnitude(pub u128);

/// Numeric literal base (`2`, `8`, `10`, or `16`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct NumericBase(pub i64);

/// Zero-copy handle into a live `tree_sitter::Tree`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct GoNode<'tree> {
    /// Underlying live `tree-sitter` node handle.
    pub inner: TsNode<'tree>,
    /// Incoming grammar field code resolved at traversal or lookup time.
    pub field: FieldCode,
}

impl PartialEq for GoNode<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.inner.id() == other.inner.id()
    }
}

impl Eq for GoNode<'_> {}

/// Outcome of mapping a `tree-sitter` symbol id to a Go AST `Node`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum MappedNode {
    /// Known concrete Go AST production.
    Known(Node),
    /// Not a concrete Go AST production (token, comment, or error).
    NotNode,
}

/// Outcome of mapping a `tree-sitter` symbol id to a Go lexical `Token`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum MappedToken {
    /// Known Go lexical token or comment.
    Known(Token),
    /// Not a Go lexical token.
    NotToken,
}

/// Outcome of mapping a Ryo `FieldCode` back to a `tree-sitter` field id.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum MappedTsField {
    /// Present in `tree-sitter-go`.
    Present(NonZeroU16),
    /// Absent (`FieldCode::NO_FIELD` or unknown code).
    Absent,
}

/// Precomputed O(1) lookup tables bridging `tree-sitter-go` numeric ids and Ryo vocabulary codes.
#[derive(Debug)]
pub(super) struct GoGrammarTables {
    /// `ts_kind_id -> MappedNode`.
    pub node_by_id: Box<[MappedNode]>,
    /// `ts_kind_id -> MappedToken`.
    pub token_by_id: Box<[MappedToken]>,
    /// `ts_kind_id -> Flag::Raised` when the production is guaranteed leaf.
    pub leaf_by_id: Box<[Flag]>,
    /// `ts_field_id -> FieldCode`.
    pub field_by_ts_id: Box<[FieldCode]>,
    /// `FieldCode.0 -> MappedTsField`.
    pub ts_field_by_code: Box<[MappedTsField]>,
    /// Numeric `tree-sitter` symbol id of `comment`.
    pub comment_kind_id: TsKindId,
    /// Numeric `tree-sitter` field id of `operator`.
    pub operator_field_id: MappedTsField,
}

/// Per-file parse outputs passed to `SyntaxTreeViewServicePort::view`.
pub(super) struct TsGoViewSpec<'ast> {
    /// Root `source_file` node handle.
    pub root: TsNode<'ast>,
    /// Borrowed UTF-8 Go source text after optional BOM.
    pub source: SourceText<'ast>,
    /// Optional leading BOM byte shift.
    pub bom: Offset,
    /// Caller's lexical token demand.
    pub demand: TokenDemand,
    /// Exact lexical token-kind bitset when `demand == WithTokens`.
    pub token_kinds: KindMask,
}

/// Inputs bundled to construct a borrowed `TsGoTreeService`.
pub(super) struct TsGoTreeInput<'ast, I, F> {
    /// Root `source_file` node handle.
    pub root: TsNode<'ast>,
    /// Borrowed UTF-8 Go source text after optional BOM.
    pub source: SourceText<'ast>,
    /// Optional leading BOM byte shift.
    pub bom: Offset,
    /// Caller's lexical token demand.
    pub demand: TokenDemand,
    /// Shared O(1) grammar lookup tables.
    pub tables: &'ast Arc<GoGrammarTables>,
    /// Exclusive worker instrumentation kit.
    pub instruments: &'ast I,
    /// Shared lexical scope factory callback.
    pub make_scope: &'ast F,
    /// Exact lexical token-kind bitset when `demand == WithTokens`.
    pub token_kinds: KindMask,
}

/// Pure lexical-scope event produced by `bindings::collect_binding_plan`.
pub(super) enum ScopeEvent<'a> {
    /// Enter a child lexical scope rooted at this byte span.
    PushScope(ByteSpan),
    /// Leave the active lexical scope.
    PopScope,
    /// Associate a syntax node span with the active lexical scope.
    RecordNodeScope(ByteSpan),
    /// Declare a Go symbol in the active lexical scope.
    Declare {
        /// Identifier text (borrowed from source, or owned for decoded import paths).
        name: Cow<'a, str>,
        /// Go declaration classification.
        kind: GoBindingKind,
        /// Span of the identifier token.
        decl_span: ByteSpan,
        /// Span of the enclosing declaration anchor node.
        node_span: ByteSpan,
    },
    /// Record an identifier reference in the active lexical scope.
    RecordRef {
        /// Identifier text.
        name: IdentSlice<'a>,
        /// Span of the identifier occurrence.
        span: ByteSpan,
        /// Access kind (`Read`, `Write`, `ReadWrite`, or `Type`).
        access: BindingAccess,
        /// Whether `name` is a universe-block predeclared identifier.
        builtin: BuiltinStatus,
    },
}

/// Pure Go lexical scope event stream and O(1) declaration anchor map.
pub(super) struct GoBindingPlan<'ast> {
    /// Ordered scope/declaration/reference operations to replay into `LexicalScopeServicePort`.
    pub events: Vec<ScopeEvent<'ast>>,
    /// O(1) lookup from declaration anchor `ByteSpan` to its canonical `GoNode`.
    pub anchors: HashMap<ByteSpan, GoNode<'ast>>,
}

/// Byte span key identifying a syntax node in lazy side tables.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct SpanKey {
    /// Inclusive start byte offset.
    pub start: Offset,
    /// Exclusive end byte offset.
    pub end: Offset,
}

impl From<ByteSpan> for SpanKey {
    fn from(span: ByteSpan) -> Self {
        Self {
            start: span.start,
            end: span.end,
        }
    }
}

/// Resolved import-qualified symbol name text (for example `fmt.Sprintf`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct QualifiedText(pub Box<str>);

/// Lazily computed per-file import-qualified name map.
#[derive(Debug, Default)]
pub(super) struct QualifiedTable {
    /// Resolved qualified names keyed by node byte span.
    pub by_span: HashMap<SpanKey, QualifiedText>,
}

/// Declaration category of a Go lexical binding.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum GoBindingKind {
    /// Package import binding.
    Import,
    /// Constant declaration (`const`).
    Const,
    /// Variable declaration (`var` or `:=`).
    Var,
    /// Type declaration (`type`).
    Type,
    /// Function declaration (`func`).
    Function,
    /// Function or method parameter.
    Parameter,
    /// Method receiver parameter.
    Receiver,
    /// Named result parameter.
    Result,
}

impl From<GoBindingKind> for &'static str {
    fn from(kind: GoBindingKind) -> Self {
        match kind {
            GoBindingKind::Import => BINDING_KIND_IMPORT,
            GoBindingKind::Const => BINDING_KIND_CONST,
            GoBindingKind::Var => BINDING_KIND_VAR,
            GoBindingKind::Type => BINDING_KIND_TYPE,
            GoBindingKind::Function => BINDING_KIND_FUNCTION,
            GoBindingKind::Parameter => BINDING_KIND_PARAMETER,
            GoBindingKind::Receiver => BINDING_KIND_RECEIVER,
            GoBindingKind::Result => BINDING_KIND_RESULT,
        }
    }
}

/// Lazily computed per-file Go lexical scope service paired with O(1) declaration anchors.
pub(super) struct GoBindings<'tree, S> {
    /// Shared arena-indexed lexical scope service answering `Binding*`, `ScopeId`, and `semantic_anchor`.
    pub scope: S,
    /// O(1) lookup from declaration anchor `ByteSpan` to its canonical `GoNode`.
    pub anchors: HashMap<ByteSpan, GoNode<'tree>>,
}

/// Local outcome when resolving an optional syntax property.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum FactMiss {
    /// Property does not apply to this node kind or literal shape.
    Inapplicable,
    /// Integer value exceeded 64-bit signed representation.
    Overflow,
}

/// Balanced leave action tracked on the preorder traversal stack.
#[derive(Clone, Copy, Debug)]
pub(super) enum FrameLeave<'tree> {
    /// No `enter` callback was emitted for this ancestor.
    None,
    /// Call `visitor.leave(node)` when leaving this ancestor.
    Leave(GoNode<'tree>),
}

/// Cursor motion step for zero-allocation preorder traversal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum WalkStep {
    /// Current node was just pushed; descend into its first child.
    Descend,
    /// Current node is complete; advance to its next sibling or unwind to parent.
    Advance,
}

/// Outcome of one raw `TreeCursor` step during preorder traversal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CursorStep {
    /// Cursor moved to the next candidate node.
    AtNode,
    /// Cursor finished the current parent and must pop one ancestor frame.
    LeaveParent,
    /// Traversal reached the root end.
    Done,
}

/// Outcome of scanning a single-child field lookup.
#[derive(Clone, Copy, Debug)]
pub(super) enum SingleMatch<'tree> {
    /// No child matching the field has been seen yet.
    Absent,
    /// Exactly one child matching the field has been seen so far.
    Single(GoNode<'tree>),
}
