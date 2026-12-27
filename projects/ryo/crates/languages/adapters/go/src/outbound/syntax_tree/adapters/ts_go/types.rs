//! Plain data types for the zero-copy `tree-sitter-go` syntax-tree adapter.

use super::constants::{
    BINDING_KIND_CONST, BINDING_KIND_FUNCTION, BINDING_KIND_IMPORT, BINDING_KIND_PARAMETER,
    BINDING_KIND_RECEIVER, BINDING_KIND_RESULT, BINDING_KIND_TYPE, BINDING_KIND_VAR,
};
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use core::cell::RefCell;
use core::num::{NonZeroU16, NonZeroU32};
use rustc_hash::FxHashMap;
use ryo_language::walk::concepts::syntax_stream::schema::{BindingAccess, RawComment};
use ryo_language::walk::concepts::syntax_tree::schema::SiblingEdges;
use ryo_language::{ByteSpan, FieldCode, Flag, Offset, PointName};
use std::borrow::Cow;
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
            TsGoPoint::Storage => {
                concat!(module_path!(), stringify!(.), stringify!(storage)).into()
            }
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

/// Reusable worker-local parser and bounded analysis scratch retained across Go files.
pub(crate) struct TsGoStorage {
    /// Reusable `tree_sitter::Parser` reset (or dropped above threshold) after each file.
    pub(crate) parser: ParserSlot,
    /// Reusable bounded Go lexical binding tables populated lazily on demand.
    pub(crate) bindings: GoBindingsBuf,
    /// Reusable bounded raw comments buffer populated lazily on demand.
    pub(crate) comments: Vec<RawComment>,
}

/// Borrowed UTF-8 Go source text aligned with `tree-sitter` byte offsets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct SourceText<'a>(pub &'a str);

/// Borrowed Go identifier or literal spelling slice.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct IdentSlice<'a>(pub &'a str);

/// Borrowed or owned decoded Go import path text (for example `github.com/pkg/errors`).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct ImportPath<'a>(pub Cow<'a, str>);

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
    /// O(1) sibling boundary edges resolved at traversal or child-enumeration time.
    pub edges: SiblingEdges,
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

/// Outcome of looking up one direct child node by precomputed `tree-sitter` field id.
#[derive(Clone, Copy, Debug)]
pub(super) enum TsChild<'tree> {
    /// Matching direct child node found.
    Present(TsNode<'tree>),
    /// No child occupies the requested field.
    Absent,
}

/// Precomputed numeric `tree-sitter-go` field ids used across binding, qualified, and literal passes.
#[derive(Clone, Copy, Debug)]
pub(super) struct GoFieldIds {
    /// Field `alias`.
    pub alias: MappedTsField,
    /// Field `body`.
    pub body: MappedTsField,
    /// Field `communication`.
    pub communication: MappedTsField,
    /// Field `field`.
    pub field: MappedTsField,
    /// Field `initializer`.
    pub initializer: MappedTsField,
    /// Field `key`.
    pub key: MappedTsField,
    /// Field `left`.
    pub left: MappedTsField,
    /// Field `name`.
    pub name: MappedTsField,
    /// Field `operand`.
    pub operand: MappedTsField,
    /// Field `operator`.
    pub operator: MappedTsField,
    /// Field `package`.
    pub package: MappedTsField,
    /// Field `parameters`.
    pub parameters: MappedTsField,
    /// Field `path`.
    pub path: MappedTsField,
    /// Field `receiver`.
    pub receiver: MappedTsField,
    /// Field `result`.
    pub result: MappedTsField,
    /// Field `right`.
    pub right: MappedTsField,
    /// Field `type`.
    pub ty: MappedTsField,
    /// Field `type_parameters`.
    pub type_parameters: MappedTsField,
    /// Field `value`.
    pub value: MappedTsField,
}

/// Precomputed dispatch action for one `tree-sitter-go` kind id during the binding walk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum BindingNodeAction {
    /// Node carries no lexical bindings or references and can be skipped completely.
    Skip,
    /// Generic container node whose binding-relevant children are enqueued in source order.
    Children,
    /// Value identifier reference (`Read`).
    Ident,
    /// Type identifier reference (`Type`).
    TypeIdent,
    /// Selector expression (`operand.field` — visit `operand` only).
    Selector,
    /// Parenthesized expression (unwrap single inner expression).
    Paren,
    /// Qualified type (`pkg.Type` — record `Read` on `pkg`).
    QualifiedType,
    /// Function, method, or func literal sharing parameter+body scope.
    Callable,
    /// Lexical block or control-flow scope container.
    BlockScope,
    /// Type switch statement with optional `alias` variable binding.
    TypeSwitch,
    /// Short variable declaration (`lhs := rhs`).
    ShortVar,
    /// `range_clause` or `receive_statement` (`:=` or `=`).
    RangeOrReceive,
    /// Simple or compound assignment statement.
    Assign,
    /// Increment or decrement statement (`x++` / `x--`).
    IncDec,
    /// `var_spec` declaration.
    VarSpec,
    /// `const_spec` declaration.
    ConstSpec,
    /// `type_spec` or `type_alias` declaration.
    TypeSpec,
    /// Composite literal (struct field labels vs map/slice/array expression keys).
    CompositeLiteral,
    /// Struct field declaration (visit `type` only).
    FieldDecl,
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
    /// `ts_kind_id -> BindingNodeAction` for O(1) jump-table dispatch in the binding pass.
    pub binding_action_by_id: Box<[BindingNodeAction]>,
    /// `ts_field_id -> FieldCode`.
    pub field_by_ts_id: Box<[FieldCode]>,
    /// `FieldCode.0 -> MappedTsField`.
    pub ts_field_by_code: Box<[MappedTsField]>,
    /// `FieldCode.0 -> Flag::Raised` when `tree-sitter-go` guarantees at most one child for this field.
    pub single_field_by_code: Box<[Flag]>,
    /// Numeric `tree-sitter` symbol id of `comment`.
    pub comment_kind_id: TsKindId,
    /// Numeric `tree-sitter` symbol id of `type_case`.
    pub type_case_kind_id: TsKindId,
    /// Numeric `tree-sitter` symbol id of `:=`.
    pub define_kind_id: TsKindId,
    /// Numeric `tree-sitter` symbol id of `=`.
    pub assign_kind_id: TsKindId,
    /// Numeric `tree-sitter` symbol id of `<-`.
    pub arrow_kind_id: TsKindId,
    /// Precomputed `tree-sitter` field ids for fast O(1) child lookups.
    pub fields: GoFieldIds,
}

/// Per-file parse outputs passed to `SyntaxTreeViewServicePort::view`.
pub(super) struct TsGoViewSpec<'ast> {
    /// Root `source_file` node handle.
    pub root: TsNode<'ast>,
    /// Borrowed UTF-8 Go source text after optional BOM.
    pub source: SourceText<'ast>,
    /// Optional leading BOM byte shift.
    pub bom: Offset,
    /// Borrowed worker-local bindings scratch populated lazily on demand.
    pub bindings: &'ast mut GoBindingsBuf,
    /// Borrowed worker-local comments buffer populated lazily on demand.
    pub comments: &'ast mut Vec<RawComment>,
}

/// Inputs bundled to construct a borrowed `TsGoTreeService`.
pub(super) struct TsGoTreeInput<'ast, I> {
    /// Root `source_file` node handle.
    pub root: TsNode<'ast>,
    /// Borrowed UTF-8 Go source text after optional BOM.
    pub source: SourceText<'ast>,
    /// Optional leading BOM byte shift.
    pub bom: Offset,
    /// Shared O(1) grammar lookup tables.
    pub tables: &'ast Arc<GoGrammarTables>,
    /// Exclusive worker instrumentation kit.
    pub instruments: &'ast I,
    /// Borrowed worker-local bindings scratch populated lazily on demand.
    pub bindings: &'ast mut GoBindingsBuf,
    /// Borrowed worker-local comments buffer populated lazily on demand.
    pub comments: &'ast mut Vec<RawComment>,
}

/// Direct package and member identifier slices extracted from a `selector_expression` or `qualified_type`.
#[derive(Clone, Copy, Debug)]
pub(super) enum QualifiedParts<'a> {
    /// Node is a direct `pkg.Member` selector or qualified type.
    Parts {
        /// Local package identifier slice.
        pkg: IdentSlice<'a>,
        /// Member or type identifier slice.
        member: IdentSlice<'a>,
    },
    /// Node cannot refer to an imported package member.
    Inapplicable,
}

/// Bundled node and file context for resolving one `SyntaxProperty::QualifiedName` query.
#[derive(Clone, Copy)]
pub(super) struct QualifiedQuery<'a> {
    /// File root `source_file` node handle.
    pub root: TsNode<'a>,
    /// Queried `selector_expression` or `qualified_type` node handle.
    pub node: TsNode<'a>,
    /// Local package identifier slice.
    pub pkg: IdentSlice<'a>,
    /// Member or type identifier slice.
    pub member: IdentSlice<'a>,
    /// Borrowed Go source text.
    pub source: SourceText<'a>,
    /// Precomputed grammar lookup tables.
    pub tables: &'a GoGrammarTables,
}

/// Cached earliest visibility byte offset per import-shadowing identifier inside one lexical scope node.
#[derive(Debug)]
pub(super) enum ScopeShadows<'a> {
    /// No declaration in this scope shadows any imported package name.
    Clean,
    /// Map from shadowed local identifier -> earliest byte offset at which the binding becomes visible.
    EarliestByName(FxHashMap<&'a str, usize>),
}

/// Lazily computed file-level imports paired with per-scope O(1) declaration visibility caches.
#[derive(Debug)]
pub(super) struct QualifiedState<'a> {
    /// File-level imported package local name -> canonical import path (excluding shadowed file decls).
    pub imports: FxHashMap<Cow<'a, str>, ImportPath<'a>>,
    /// Per-scope visibility cache keyed by `TsNode::id()` (blocks, callables, grouped declarations).
    pub scope_shadows: RefCell<FxHashMap<usize, ScopeShadows<'a>>>,
    /// Reusable bounded ancestor-path scratch buffer for O(depth) top-down shadow checks.
    pub ancestors_scratch: RefCell<Vec<TsNode<'a>>>,
    /// Test-only counter of scanned scope declaration items proving O(N) single-pass indexing.
    #[cfg(test)]
    pub scanned_items: core::cell::Cell<usize>,
}

/// Compact 4-byte optional index of a shadowed outer symbol (`sym_id + 1`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ShadowedSymbol {
    /// Declaration does not shadow any enclosing binding.
    None,
    /// One-based ordinal (`sym_id + 1`) of the nearest shadowed enclosing symbol.
    Symbol(NonZeroU32),
}

/// Compact 8-byte resolved occurrence record keyed by identifier `ByteSpan`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GoOccurrence {
    /// Occurrence resolved to declared symbol `id` with `access`.
    Symbol {
        /// Dense symbol ordinal inside [`GoBindingsBuf::symbols`].
        id: u32,
        /// Access mode (`Declaration`, `Read`, `Write`, `ReadWrite`, or `Type`).
        access: BindingAccess,
    },
    /// Unbound occurrence matching a Go universe-block predeclared identifier.
    Builtin(BindingAccess),
    /// Unbound user identifier with no local declaration.
    Unbound(BindingAccess),
}

/// Compact 40-byte `'static` symbol record stored in [`GoBindingsBuf::symbols`].
#[derive(Clone, Copy, Debug)]
pub(crate) struct GoSymbol {
    /// Exact `TsNode::id()` of the enclosing declaration anchor node.
    pub anchor_id: usize,
    /// Primary declaration identifier span (BOM-shifted).
    pub primary: ByteSpan,
    /// Raw post-BOM start byte of the enclosing declaration anchor node.
    pub anchor_start: u32,
    /// Raw post-BOM end byte of the enclosing declaration anchor node.
    pub anchor_end: u32,
    /// Total read and type references resolved to this symbol.
    pub reads: u32,
    /// Total write and redeclaration references resolved to this symbol.
    pub writes: u32,
    /// Nearest enclosing shadowed outer symbol, if any.
    pub shadowed: ShadowedSymbol,
    /// Lexical nesting depth (`0` for file/package root scope).
    pub depth: u16,
    /// Go declaration category (`import`, `const`, `var`, `type`, `function`, `parameter`, `receiver`, `result`).
    pub kind: GoBindingKind,
    /// Raised when additional redeclaration spans exist in [`GoBindingsBuf::extra_decls`].
    pub has_additional: Flag,
}

/// Reusable `'static` worker-local Go lexical binding tables populated lazily per file.
pub(crate) struct GoBindingsBuf {
    /// Flat symbol arena indexed by `u32` symbol ordinal.
    pub(crate) symbols: Vec<GoSymbol>,
    /// O(1) lookup from identifier `ByteSpan` to its compact 8-byte resolution and access.
    pub(crate) occurrences: FxHashMap<ByteSpan, GoOccurrence>,
    /// O(1) lookup from scope-creating `TsNode::id()` to its dense lexical scope id.
    pub(crate) scope_by_node: FxHashMap<usize, u32>,
    /// Sparse additional declaration spans `(sym_id, decl_span)` for redeclared symbols.
    pub(crate) extra_decls: Vec<(u32, ByteSpan)>,
    /// Reusable stack of active lexical scope ids during traversal.
    pub(crate) scope_stack: Vec<u32>,
    /// Reusable undo-log watermarks per nested lexical scope during traversal.
    pub(crate) undo_marks: Vec<usize>,
}

/// Borrowed worker-local mutable bindings scratch slot consumed at most once per file.
pub(super) enum BindingsScratch<'ast> {
    /// Reusable worker buffer available to populate on first binding query.
    Available(&'ast mut GoBindingsBuf),
    /// Buffer has been populated and frozen into `TsGoTreeService::bindings`.
    Taken,
}

/// Borrowed worker-local mutable comments scratch slot consumed at most once per file.
pub(super) enum CommentScratch<'ast> {
    /// Reusable worker buffer available to populate on first comment query.
    Available(&'ast mut Vec<RawComment>),
    /// Buffer has been populated and frozen into `TsGoTreeService::comments`.
    Taken,
}

/// Frozen read-only view over the per-file Go lexical binding table.
#[derive(Clone, Copy)]
pub(super) enum GoBindingsView<'ast> {
    /// Populated lexical binding tables borrowed from worker storage.
    Ready(&'ast GoBindingsBuf),
    /// Empty view when scratch was already consumed.
    Empty,
}

/// Declaration category of a Go lexical binding.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GoBindingKind {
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

/// Local outcome when resolving an optional syntax property.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum FactMiss {
    /// Property does not apply to this node kind or literal shape.
    Inapplicable,
    /// Integer value exceeded 64-bit signed representation.
    Overflow,
}

/// Whether an AST child production has already been seen under the active parent frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SiblingSeen {
    /// No AST child production has been visited under this parent yet.
    None,
    /// At least one AST child production has already been visited under this parent.
    Seen,
}

/// Balanced leave action tracked on the preorder traversal stack.
#[derive(Clone, Copy, Debug)]
pub(super) enum FrameLeave<'tree> {
    /// No `enter` callback was emitted for this ancestor.
    None,
    /// Call `visitor.leave(node)` when leaving this ancestor.
    Leave(GoNode<'tree>),
}

/// Parent traversal frame pairing balanced leave handling with preceding-sibling state.
#[derive(Clone, Copy, Debug)]
pub(super) struct WalkFrame<'tree> {
    /// Balanced leave action fired when exiting this parent.
    pub leave: FrameLeave<'tree>,
    /// Whether an AST child has already been visited under this parent.
    pub seen_child: SiblingSeen,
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
