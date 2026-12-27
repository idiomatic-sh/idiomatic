//! Plain data types for the pure-Rust flat preorder Go syntax-tree adapter.

use super::constants::{
    BINDING_KIND_CONST, BINDING_KIND_FUNCTION, BINDING_KIND_IMPORT, BINDING_KIND_PARAMETER,
    BINDING_KIND_RECEIVER, BINDING_KIND_RESULT, BINDING_KIND_TYPE, BINDING_KIND_VAR,
};
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use core::cell::RefCell;
use core::num::NonZeroU32;
use rustc_hash::FxHashMap;
use ryo_language::walk::concepts::syntax_stream::schema::{BindingAccess, RawComment};
use ryo_language::walk::concepts::syntax_tree::schema::{KindMask, SiblingEdges};
use ryo_language::{ByteSpan, Flag, Offset, PointName};
use std::borrow::Cow;

/// Disjoint measurement points owned by the pure-Rust Go adapter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TsGoPoint {
    /// Per-worker parser storage allocation.
    Storage,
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

/// Lexical token kind emitted by the pure-Rust Go 1.24 lexer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub(crate) enum LexKind {
    /// End of file sentinel.
    Eof,
    /// Synthetic semicolon produced by Go's automatic semicolon insertion (ASI).
    AsiSemi,
    /// Identifier (`foo`, `_`, `nil`, `true`, `false`, `iota`, etc.).
    Ident,
    /// Integer literal (`42`, `0xFF`, `0b1010`, `0o755`, `0755`).
    IntLit,
    /// Floating-point literal (`3.14`, `.5`, `1e-5`, `0x1p-2`).
    FloatLit,
    /// Imaginary literal (`1i`, `3.14i`, `0x1p2i`).
    ImagLit,
    /// Rune literal (`'a'`, `'\n'`, `'\u1234'`).
    RuneLit,
    /// Interpreted double-quoted string literal (`"..."`).
    StringLit,
    /// Raw backtick string literal (`` `...` ``).
    RawStringLit,
    /// `+`.
    Add,
    /// `-`.
    Sub,
    /// `*`.
    Mul,
    /// `/`.
    Quo,
    /// `%`.
    Rem,
    /// `&`.
    And,
    /// `|`.
    Or,
    /// `^`.
    Xor,
    /// `<<`.
    Shl,
    /// `>>`.
    Shr,
    /// `&^`.
    AndNot,
    /// `+=`.
    AddAssign,
    /// `-=`.
    SubAssign,
    /// `*=`.
    MulAssign,
    /// `/=`.
    QuoAssign,
    /// `%=`.
    RemAssign,
    /// `&=`.
    AndAssign,
    /// `|=`.
    OrAssign,
    /// `^=`.
    XorAssign,
    /// `<<=`.
    ShlAssign,
    /// `>>=`.
    ShrAssign,
    /// `&^=`.
    AndNotAssign,
    /// `&&`.
    Land,
    /// `||`.
    Lor,
    /// `<-`.
    Arrow,
    /// `++`.
    Inc,
    /// `--`.
    Dec,
    /// `==`.
    Eql,
    /// `<`.
    Lss,
    /// `>`.
    Gtr,
    /// `=`.
    Assign,
    /// `!`.
    Not,
    /// `!=`.
    Neq,
    /// `<=`.
    Leq,
    /// `>=`.
    Geq,
    /// `:=`.
    Define,
    /// `...`.
    Ellipsis,
    /// `(`.
    Lparen,
    /// `[`.
    Lbrack,
    /// `{`.
    Lbrace,
    /// `,`.
    Comma,
    /// `.`.
    Period,
    /// `)`.
    Rparen,
    /// `]`.
    Rbrack,
    /// `}`.
    Rbrace,
    /// Explicit `;`.
    Semi,
    /// `:`.
    Colon,
    /// `~`.
    Tilde,
    /// `break`.
    KwBreak,
    /// `case`.
    KwCase,
    /// `chan`.
    KwChan,
    /// `const`.
    KwConst,
    /// `continue`.
    KwContinue,
    /// `default`.
    KwDefault,
    /// `defer`.
    KwDefer,
    /// `else`.
    KwElse,
    /// `fallthrough`.
    KwFallthrough,
    /// `for`.
    KwFor,
    /// `func`.
    KwFunc,
    /// `go`.
    KwGo,
    /// `goto`.
    KwGoto,
    /// `if`.
    KwIf,
    /// `import`.
    KwImport,
    /// `interface`.
    KwInterface,
    /// `map`.
    KwMap,
    /// `package`.
    KwPackage,
    /// `range`.
    KwRange,
    /// `return`.
    KwReturn,
    /// `select`.
    KwSelect,
    /// `struct`.
    KwStruct,
    /// `switch`.
    KwSwitch,
    /// `type`.
    KwType,
    /// `var`.
    KwVar,
}

/// Compact 12-byte Go lexical token stored in the reusable worker token buffer.
#[derive(Clone, Copy, Debug)]
pub(crate) struct LexToken {
    /// Post-BOM inclusive start byte offset.
    pub(super) start: u32,
    /// Post-BOM exclusive end byte offset.
    pub(super) end: u32,
    /// Lexical token kind.
    pub(super) kind: LexKind,
    /// Compact metadata bits (bit 0: interpreted string contains backslash escape).
    pub(super) flags: u8,
}

/// Compact 20-byte draft AST node linked in O(1) during parsing before flattening to preorder.
#[derive(Clone, Copy, Debug)]
pub(crate) struct DraftNode {
    /// Post-BOM inclusive start byte offset.
    pub(super) start: u32,
    /// Post-BOM exclusive end byte offset.
    pub(super) end: u32,
    /// Index of first child in `draft`, or `NONE_NODE`.
    pub(super) first_child: u32,
    /// Index of next sibling in `draft`, or `NONE_NODE`.
    pub(super) next_sibling: u32,
    /// Encoded `Node` discriminant (`0..Node::COUNT`).
    pub(super) kind_raw: u8,
    /// Encoded `Role` discriminant (`0..Role::COUNT`).
    pub(super) field_raw: u8,
    /// Encoded operator token (`0` = absent, `1 + token_repr` = `Token`).
    pub(super) op_raw: u8,
}

/// Compact 20-byte flat preorder Go AST node stored contiguously in worker storage.
#[derive(Clone, Copy, Debug)]
pub(crate) struct FlatGoNode {
    /// Post-BOM inclusive start byte offset in source text.
    pub(super) start: u32,
    /// Post-BOM exclusive end byte offset in source text.
    pub(super) end: u32,
    /// Exclusive preorder node index marking the end of this node's subtree.
    pub(super) subtree_end: u32,
    /// Preorder index of the parent node (`0` for root).
    pub(super) parent: u32,
    /// Encoded `Node` discriminant (`0..Node::COUNT`).
    pub(super) kind_raw: u8,
    /// Encoded `Role` discriminant (`0..Role::COUNT`).
    pub(super) field_raw: u8,
    /// Precomputed O(1) sibling boundary edges within the parent container.
    pub(super) edges: SiblingEdges,
    /// Encoded operator token (`0` = absent, `1 + token_repr` = `Token`).
    pub(super) op_raw: u8,
}

/// Opaque 4-byte `SyntaxTreeServicePort::Node` handle indexing into `&[FlatGoNode]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct GoNode(pub(crate) u32);

/// Reusable worker-local flat AST, token, draft, binding, and comment scratch retained across files.
pub(crate) struct TsGoStorage {
    /// Reusable flat preorder AST node arena shrunk to a bounded cap between files.
    pub(crate) nodes: Vec<FlatGoNode>,
    /// Reusable pre-lexed Go token buffer shrunk to a bounded cap between files.
    pub(crate) tokens: Vec<LexToken>,
    /// Reusable draft AST arena cleared and capped immediately after preorder flattening.
    pub(crate) draft: Vec<DraftNode>,
    /// Reusable bounded Go lexical binding tables populated lazily on demand.
    pub(crate) bindings: GoBindingsBuf,
    /// Reusable bounded raw comments buffer populated lazily on demand.
    pub(crate) comments: Vec<RawComment>,
}

/// Borrowed UTF-8 Go source text aligned with post-BOM byte offsets.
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

/// Outcome of looking up one direct child node inside `&[FlatGoNode]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum NodeSlot {
    /// Matching child node found at preorder index.
    Present(GoNode),
    /// No child occupies the requested position or field.
    Absent,
}

/// Outcome of decoding a packed operator token byte on [`FlatGoNode`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum OpLookup {
    /// Node carries the decoded operator token.
    Present(Token),
    /// Node carries no operator token.
    Absent,
}

/// Precomputed dispatch action for one Go `Node` kind during the binding walk.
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
    /// Borrowed flat preorder AST nodes for this file.
    pub nodes: &'ast [FlatGoNode],
    /// Borrowed pre-lexed Go tokens for this file.
    pub tokens: &'ast [LexToken],
    /// Exact lexical token-kind bitset accumulated during lexing.
    pub token_kinds: KindMask,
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
    /// Borrowed flat preorder AST nodes for this file.
    pub nodes: &'ast [FlatGoNode],
    /// Borrowed pre-lexed Go tokens for this file.
    pub tokens: &'ast [LexToken],
    /// Exact lexical token-kind bitset accumulated during lexing.
    pub token_kinds: KindMask,
    /// Borrowed UTF-8 Go source text after optional BOM.
    pub source: SourceText<'ast>,
    /// Optional leading BOM byte shift.
    pub bom: Offset,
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
    /// Flat preorder AST nodes for the file.
    pub nodes: &'a [FlatGoNode],
    /// Queried `selector_expression` or `qualified_type` node handle.
    pub node: GoNode,
    /// Local package identifier slice.
    pub pkg: IdentSlice<'a>,
    /// Member or type identifier slice.
    pub member: IdentSlice<'a>,
    /// Borrowed Go source text.
    pub source: SourceText<'a>,
}

/// Cached earliest visibility byte offset per import-shadowing identifier inside one lexical scope node.
#[derive(Debug)]
pub(super) enum ScopeShadows<'a> {
    /// No declaration in this scope shadows any imported package name.
    Clean,
    /// Map from shadowed local identifier -> earliest byte offset at which the binding becomes visible.
    EarliestByName(FxHashMap<&'a str, u32>),
}

/// Lazily computed file-level imports paired with per-scope O(1) declaration visibility caches.
#[derive(Debug)]
pub(super) struct QualifiedState<'a> {
    /// File-level imported package local name -> canonical import path (excluding shadowed file decls).
    pub imports: FxHashMap<Cow<'a, str>, ImportPath<'a>>,
    /// Per-scope visibility cache keyed by preorder node index (`u32`).
    pub scope_shadows: RefCell<FxHashMap<u32, ScopeShadows<'a>>>,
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

/// Compact 28-byte `'static` symbol record stored in [`GoBindingsBuf::symbols`].
#[derive(Clone, Copy, Debug)]
pub(crate) struct GoSymbol {
    /// Exact preorder index of the enclosing declaration anchor node.
    pub anchor: GoNode,
    /// Primary declaration identifier span (BOM-shifted).
    pub primary: ByteSpan,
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
    /// O(1) lookup from scope-creating preorder node index (`u32`) to its dense lexical scope id.
    pub(crate) scope_by_node: FxHashMap<u32, u32>,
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

/// Outcome of resolving a `Node` kind from a flat node.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DecodedNodeKind {
    /// Valid concrete Go AST production.
    Known(Node),
    /// Out-of-bounds or invalid raw tag.
    Unknown,
}

/// Outcome of scanning a single-child field lookup.
#[derive(Clone, Copy, Debug)]
pub(super) enum SingleMatch {
    /// No child matching the field has been seen yet.
    Absent,
    /// Exactly one child matching the field has been seen so far.
    Single(GoNode),
}
