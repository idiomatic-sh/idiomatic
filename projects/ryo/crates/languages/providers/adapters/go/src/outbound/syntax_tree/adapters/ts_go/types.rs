//! Plain data types for the zero-copy flat preorder Go syntax-tree adapter over `ryo_parser_go`.

use super::constants::{
    BINDING_KIND_CONST, BINDING_KIND_FUNCTION, BINDING_KIND_IMPORT, BINDING_KIND_PARAMETER,
    BINDING_KIND_RECEIVER, BINDING_KIND_RESULT, BINDING_KIND_TYPE, BINDING_KIND_VAR,
};
#[cfg(test)]
use core::cell::Cell;
use core::cell::RefCell;
use core::num::NonZeroU32;
use rustc_hash::FxHashMap;
use ryo_language::author::types::ByteSlice;
use ryo_language::walk::concepts::syntax_stream::schema::{BindingAccess, RawComment};
use ryo_language::walk::concepts::syntax_tree::schema::KindMask;
use ryo_language::{ByteSpan, Flag, Offset, PointName};
use ryo_parser::tree::schema::NodeIndex;
use ryo_parser::tree::types::FlatNode;
use ryo_parser_go::{Field, LexToken, NodeKind, Operator, Storage};
use std::borrow::Cow;

/// Disjoint measurement points owned by the pure-Rust Go adapter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TsGoPoint {
    /// Per-worker parser storage allocation.
    Storage,
    /// Immutable provider capability projection.
    Capabilities,
    /// Provider identity digest projection.
    Identity,
    /// Single-pass Go lexing and flat preorder parsing.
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
            TsGoPoint::Capabilities => {
                concat!(module_path!(), stringify!(.), stringify!(capabilities)).into()
            }
            TsGoPoint::Identity => {
                concat!(module_path!(), stringify!(.), stringify!(identity)).into()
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

/// Opaque 4-byte `SyntaxTreeServicePort::Node` handle indexing into `&[FlatNode<NodeKind, Field>]`.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct GoNode(pub(crate) u32);

/// Dense 0-based symbol ordinal inside [`GoBindingsBuf::symbols`].
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct GoSymbolId(pub(crate) u32);

/// Dense lexical scope identifier (`0` is reserved for file/package root scope).
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct GoScopeId(pub(crate) u32);

/// Lexical nesting depth (`0` for file/package root scope).
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct GoScopeDepth(pub(crate) u16);

/// Read or write access count accumulated for one lexical Go symbol.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct GoAccessCount(pub(crate) u32);

/// Undo-log watermark saved when entering a nested Go lexical scope.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct GoUndoMark(pub(crate) usize);

/// Monotonic cursor inside the pre-lexed Go token slice.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct GoTokenIndex(pub(super) usize);

/// Monotonic cursor inside the lazily materialized raw comments slice.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct GoCommentIndex(pub(super) usize);

/// Test-only counter of scanned scope declaration items proving linear indexing.
#[cfg(test)]
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct GoScanCount(pub(super) usize);

/// Sparse additional declaration span recorded for a redeclared Go symbol.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct GoExtraDecl {
    /// Symbol ordinal of the redeclared binding.
    pub(crate) sym: GoSymbolId,
    /// Byte span of the additional declaration site.
    pub(crate) span: ByteSpan,
}

/// Reusable worker-local Go parser storage, binding tables, and raw comment scratch retained across files.
pub(crate) struct TsGoStorage {
    /// Reusable standalone `ryo_parser_go` scratch storage (16-byte flat nodes, parents, operators, tokens).
    pub(crate) parser: Storage,
    /// Reusable bounded Go lexical binding tables populated lazily on demand.
    pub(crate) bindings: GoBindingsBuf,
    /// Reusable bounded raw comments buffer populated lazily on demand.
    pub(crate) comments: Vec<RawComment>,
}

/// Borrowed full UTF-8 Go source text aligned with flat node byte offsets.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct SourceText<'a>(pub &'a str);

/// Borrowed Go identifier or literal spelling slice.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct IdentSlice<'a>(pub &'a str);

/// Borrowed or owned Go local identifier or decoded string text.
#[repr(transparent)]
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct GoLocalName<'a>(pub Cow<'a, str>);

/// Borrowed or owned decoded Go import path text (for example `github.com/pkg/errors`).
#[repr(transparent)]
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct ImportPath<'a>(pub Cow<'a, str>);

/// Owned decoded Go string literal or expression shape text.
#[repr(transparent)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct DecodedString(pub String);

/// Zero-copy borrowed or owned fact bytes returned by node-local literal passes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum GoFactText<'a> {
    /// Zero-allocation slice borrowed directly from source text.
    Borrowed(IdentSlice<'a>),
    /// Owned string built only when decoding escapes or compound expressions.
    Owned(DecodedString),
}

impl<'a> From<&'a GoFactText<'a>> for ByteSlice<'a> {
    #[inline]
    fn from(value: &'a GoFactText<'a>) -> Self {
        match value {
            GoFactText::Borrowed(slice) => ByteSlice::from(slice.0.as_bytes()),
            GoFactText::Owned(owned) => ByteSlice::from(owned.0.as_bytes()),
        }
    }
}

/// Number of hexadecimal digits to read in a Go escape sequence.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct HexDigits(pub usize);

/// Three octal digits of a Go `\NNN` escape sequence.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct OctalEscape(pub [char; 3]);

/// Decoded single byte from a Go octal escape sequence.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct DecodedByte(pub u8);

/// Decoded Unicode scalar code point from a Go hex/unicode escape sequence.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct EscapedCodePoint(pub u32);

/// Unsigned integer magnitude decoded from a Go integer literal.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct GoIntMagnitude(pub u128);

/// Numeric literal base (`2`, `8`, `10`, or `16`).
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct NumericBase(pub i64);

/// Outcome of looking up one direct child node inside `&[FlatNode<NodeKind, Field>]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum NodeSlot {
    /// Matching child node found at preorder index.
    Present(GoNode),
    /// No child occupies the requested position or field.
    Absent,
}

/// Precomputed dispatch action for one Go `NodeKind` during the binding walk.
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

/// Per-file parse outputs passed to `SyntaxTreeViewServicePort::view`.
pub(super) struct TsGoViewSpec<'ast> {
    /// Borrowed 16-byte flat preorder AST nodes for this file (guaranteed non-empty and validated).
    pub nodes: &'ast [FlatNode<NodeKind, Field>],
    /// Validated root `SourceFile` node at index `0`.
    pub root_node: FlatNode<NodeKind, Field>,
    /// Borrowed 1-to-1 preorder parent indices aligned with `nodes`.
    pub parents: &'ast [NodeIndex],
    /// Borrowed 1-to-1 preorder operator tags aligned with `nodes`.
    pub operators: &'ast [Operator],
    /// Borrowed pre-lexed Go tokens for this file.
    pub tokens: &'ast [LexToken],
    /// Exact lexical token-kind bitset accumulated during lexing.
    pub token_kinds: KindMask,
    /// Borrowed full UTF-8 Go source text.
    pub source: SourceText<'ast>,
    /// Borrowed worker-local bindings scratch populated lazily on demand.
    pub bindings: &'ast mut GoBindingsBuf,
    /// Borrowed worker-local comments buffer populated lazily on demand.
    pub comments: &'ast mut Vec<RawComment>,
}

/// Inputs bundled to construct a borrowed `TsGoTreeService`.
pub(super) struct TsGoTreeInput<'ast, I> {
    /// Borrowed 16-byte flat preorder AST nodes for this file (guaranteed non-empty and validated).
    pub nodes: &'ast [FlatNode<NodeKind, Field>],
    /// Validated root `SourceFile` node at index `0`.
    pub root_node: FlatNode<NodeKind, Field>,
    /// Borrowed 1-to-1 preorder parent indices aligned with `nodes`.
    pub parents: &'ast [NodeIndex],
    /// Borrowed 1-to-1 preorder operator tags aligned with `nodes`.
    pub operators: &'ast [Operator],
    /// Borrowed pre-lexed Go tokens for this file.
    pub tokens: &'ast [LexToken],
    /// Exact lexical token-kind bitset accumulated during lexing.
    pub token_kinds: KindMask,
    /// Borrowed full UTF-8 Go source text.
    pub source: SourceText<'ast>,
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

/// Resolved import path and member pair returned without allocation by `qualified::resolve_qualified`.
#[derive(Clone, Copy, Debug)]
pub(super) enum QualifiedTarget<'s, 'a> {
    /// Qualified import member resolved cleanly without shadowing.
    Found {
        /// Borrowed canonical Go import path.
        import_path: &'s ImportPath<'a>,
        /// Member or type identifier slice.
        member: IdentSlice<'a>,
    },
    /// Identifier is not an unshadowed import.
    Absent,
}

/// Bundled node and file context for resolving one `SyntaxProperty::QualifiedName` query.
#[derive(Clone, Copy)]
pub(super) struct QualifiedQuery<'a> {
    /// Flat preorder AST nodes for the file.
    pub nodes: &'a [FlatNode<NodeKind, Field>],
    /// 1-to-1 preorder parent indices aligned with `nodes`.
    pub parents: &'a [NodeIndex],
    /// 1-to-1 preorder operator tags aligned with `nodes`.
    pub operators: &'a [Operator],
    /// Queried `selector_expression` or `qualified_type` node handle.
    pub node: GoNode,
    /// Local package identifier slice.
    pub pkg: IdentSlice<'a>,
    /// Member or type identifier slice.
    pub member: IdentSlice<'a>,
    /// Borrowed Go source text.
    pub source: SourceText<'a>,
}

/// Whether an indexed Go lexical scope declares any local binding shadowing a file import.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ScopeShadowKind {
    /// No declaration in this scope shadows any imported package name.
    Clean,
    /// At least one earliest-visibility offset is recorded in [`QualifiedState::shadow_offsets`].
    HasShadows,
}

/// Composite lookup key indexing earliest visibility byte offsets per `(scope, identifier)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct ScopeShadowKey<'a> {
    /// Enclosing lexical scope AST node handle.
    pub scope: GoNode,
    /// Shadowed imported package identifier spelling.
    pub name: IdentSlice<'a>,
}

/// Lazily computed file-level imports paired with per-scope O(1) declaration visibility caches.
#[derive(Debug)]
pub(super) struct QualifiedState<'a> {
    /// File-level imported package local name -> canonical import path (excluding shadowed file decls).
    pub imports: FxHashMap<GoLocalName<'a>, ImportPath<'a>>,
    /// Per-scope indexing status cache keyed by scope AST node handle.
    pub scope_shadows: RefCell<FxHashMap<GoNode, ScopeShadowKind>>,
    /// Flat per-`(scope, identifier)` earliest visibility byte offset table (zero per-scope maps).
    pub shadow_offsets: RefCell<FxHashMap<ScopeShadowKey<'a>, Offset>>,
    /// Test-only counter of scanned scope declaration items proving O(N) single-pass indexing.
    #[cfg(test)]
    pub scanned_items: Cell<GoScanCount>,
}

/// Compact 4-byte optional index of a shadowed outer symbol (`sym_id + 1`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ShadowedSymbol {
    /// Declaration does not shadow any enclosing binding.
    None,
    /// One-based ordinal (`sym_id + 1`) of the nearest shadowed enclosing symbol.
    Symbol(NonZeroU32),
}

/// Compact 8-byte resolved occurrence record keyed by identifier node handle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GoOccurrence {
    /// Occurrence resolved to declared symbol `id` with `access`.
    Symbol {
        /// Dense symbol ordinal inside [`GoBindingsBuf::symbols`].
        id: GoSymbolId,
        /// Access mode (`Declaration`, `Read`, `Write`, `ReadWrite`, or `Type`).
        access: BindingAccess,
    },
    /// Unbound occurrence matching a Go universe-block predeclared identifier.
    Builtin(BindingAccess),
    /// Unbound user identifier with no local declaration.
    Unbound(BindingAccess),
}

/// Compact 28-byte `'static` symbol record stored in [`GoBindingsBuf::symbols`].
#[derive(Clone, Copy, Debug)]
pub(crate) struct GoSymbol {
    /// Exact preorder index of the enclosing declaration anchor node.
    pub anchor: GoNode,
    /// Primary declaration identifier span.
    pub primary: ByteSpan,
    /// Total read and type references resolved to this symbol.
    pub reads: GoAccessCount,
    /// Total write and redeclaration references resolved to this symbol.
    pub writes: GoAccessCount,
    /// Nearest enclosing shadowed outer symbol, if any.
    pub shadowed: ShadowedSymbol,
    /// Lexical nesting depth (`0` for file/package root scope).
    pub depth: GoScopeDepth,
    /// Go declaration category (`import`, `const`, `var`, `type`, `function`, `parameter`, `receiver`, `result`).
    pub kind: GoBindingKind,
    /// Raised when additional redeclaration spans exist in [`GoBindingsBuf::extra_decls`].
    pub has_additional: Flag,
}

/// Reusable `'static` worker-local Go lexical binding tables populated lazily per file.
pub(crate) struct GoBindingsBuf {
    /// Flat symbol arena indexed by `GoSymbolId` ordinal.
    pub(crate) symbols: Vec<GoSymbol>,
    /// O(1) lookup from AST node handle (`GoNode`) to its compact 8-byte resolution and access.
    pub(crate) occurrences: FxHashMap<GoNode, GoOccurrence>,
    /// O(1) lookup from scope-creating preorder node handle to its dense lexical scope id.
    pub(crate) scope_by_node: FxHashMap<GoNode, GoScopeId>,
    /// Sparse additional declaration spans for redeclared symbols.
    pub(crate) extra_decls: Vec<GoExtraDecl>,
    /// Reusable stack of active lexical scope ids during traversal.
    pub(crate) scope_stack: Vec<GoScopeId>,
    /// Reusable undo-log watermarks per nested lexical scope during traversal.
    pub(crate) undo_marks: Vec<GoUndoMark>,
    /// Raised if any unbound user identifier reference was recorded during traversal.
    pub(crate) has_unbound: Flag,
}

/// Borrowed worker-local mutable bindings scratch slot consumed at most once per file.
pub(super) enum BindingsScratch<'ast> {
    /// Reusable worker buffer available to populate on first binding query.
    Available(&'ast mut GoBindingsBuf),
    /// Buffer has been populated and frozen into `GoTreeReader::bindings`.
    Taken,
}

/// Borrowed worker-local mutable comments scratch slot consumed at most once per file.
pub(super) enum CommentScratch<'ast> {
    /// Reusable worker buffer available to populate on first comment query.
    Available(&'ast mut Vec<RawComment>),
    /// Buffer has been populated and frozen into `GoTreeReader::comments`.
    Taken,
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

/// Outcome of scanning a single-child field lookup.
#[derive(Clone, Copy, Debug)]
pub(super) enum SingleMatch {
    /// No child matching the field has been seen yet.
    Absent,
    /// Exactly one child matching the field has been seen so far.
    Single(GoNode),
}
