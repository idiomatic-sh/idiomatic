//! Pure language-neutral lexical scope schema types.

use crate::Flag;
use crate::walk::concepts::syntax_stream::schema::{BindingAccess, BindingState};
use crate::walk::concepts::syntax_tree::schema::SemanticEdge;
use core::borrow::Borrow;
use ryo_relations::table::types::{ByteSpan, NameText};

/// Dense lexical scope ordinal (`0` is always the file/module root scope).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ScopeId(pub usize);

/// Dense lexical symbol ordinal inside one file's scope table.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LexicalSymbolId(pub usize);

/// Disjoint lexical namespace tag within a scope (e.g., `0` = value/variable, `1` = function/type).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct NamespaceId(pub u8);

/// Owned lexical identifier spelling stored inside scope lookup maps.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct LexicalSymbolName(pub Box<str>);

impl Borrow<str> for LexicalSymbolName {
    #[inline]
    fn borrow(&self) -> &str {
        &self.0
    }
}

/// Lexical nesting depth (`0` for file/module root).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LexScopeDepth(pub i64);

/// Access counter for symbol reads or writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LexicalAccessCount(pub i64);

/// Total number of declared lexical symbols in one file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LexicalSymbolCount(pub usize);

/// Total number of lexical scopes in one file (always `>= 1`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ScopeCount(pub usize);

/// Closed optional AST span anchor returned by O(1) semantic edge resolution.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AnchorSpan {
    /// No target AST node exists for this semantic link.
    Absent,
    /// Target AST node byte span in the current file.
    Found(ByteSpan),
}

/// Enclosing parent link of a lexical scope frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ParentScope {
    /// File/module root scope (no enclosing scope).
    Root,
    /// Nested directly inside [`ScopeId`].
    Parent(ScopeId),
}

/// Where a new declaration binds when the name is not yet declared in the active scope.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DeclPlacement {
    /// Always declare in the current active lexical scope (lexical block scoping).
    CurrentScope,
    /// Bind in an enclosing scope if already declared there, otherwise declare in root scope `0`
    /// (e.g., shell global-by-default assignment unless shadowed by `local`).
    RootOrEnclosing,
}

/// Whether an unresolved reference matches a language's built-in / predeclared vocabulary.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BuiltinStatus {
    /// Not a language built-in (unresolved references are `BindingState::Unbound`).
    User,
    /// Matches a language built-in / predeclared symbol (`BindingState::Builtin`).
    Builtin,
}

/// Declaration specification passed to [`super::interface::ScopeSessionServicePort::declare`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DeclSpec<'a> {
    /// Namespace in which this binding lives.
    pub namespace: NamespaceId,
    /// Identifier text spelling.
    pub name: NameText<'a>,
    /// Static language-neutral binding category label (e.g. `"variable"`, `"function"`, `"parameter"`).
    pub kind: NameText<'static>,
    /// Identifier byte span (used as `BindingId` and `BindingDeclaration` span).
    pub decl_span: ByteSpan,
    /// Enclosing AST production span returned by `SemanticEdge::Declaration` / `Shadowed`.
    pub node_span: ByteSpan,
    /// Scope placement rule for this declaration.
    pub placement: DeclPlacement,
}

/// Reference specification passed to [`super::interface::ScopeSessionServicePort::record_ref`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RefSpec<'a> {
    /// Namespace in which to resolve this reference.
    pub namespace: NamespaceId,
    /// Identifier text spelling.
    pub name: NameText<'a>,
    /// Occurrence byte span.
    pub span: ByteSpan,
    /// Access mode at this occurrence (`Read`, `Write`, `ReadWrite`).
    pub access: BindingAccess,
    /// Whether this name belongs to the language's built-in / predeclared universe.
    pub builtin: BuiltinStatus,
}

/// Outcome of resolving a lexical lookup across active scopes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SymbolResolution {
    /// Resolved to concrete declared symbol [`LexicalSymbolId`].
    Symbol(LexicalSymbolId),
    /// Resolved to a language built-in / predeclared identifier.
    Builtin,
    /// No local declaration or built-in found.
    Unbound,
}

/// Outcome of declaring a symbol in a lexical scope.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeclOutcome {
    /// Recorded as the primary declaration of [`LexicalSymbolId`].
    Primary(LexicalSymbolId),
    /// Recorded as an additional declaration / rebinding of existing [`LexicalSymbolId`].
    Redeclared(LexicalSymbolId),
}

/// Request for resolving an O(1) semantic edge anchor on a lexical scope service.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SemanticAnchorQuery {
    /// Occurrence byte span.
    pub span: ByteSpan,
    /// Requested semantic navigation edge (`Declaration` or `Shadowed`).
    pub edge: SemanticEdge,
}

/// Outcome of inspecting a declared symbol by [`LexicalSymbolId`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LexicalSymbolLookup {
    /// No symbol exists at that ordinal.
    Absent,
    /// Declared symbol metadata.
    Found(SymbolView),
}

/// Pure summary of one resolved symbol for inspection and testing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SymbolView {
    /// Owning lexical scope.
    pub scope: ScopeId,
    /// Binding category spelling.
    pub kind: NameText<'static>,
    /// Primary declaration span.
    pub primary: ByteSpan,
    /// Primary AST node span.
    pub primary_node: ByteSpan,
    /// Shadowed outer AST node span, if any.
    pub shadowed_node: AnchorSpan,
    /// Declaration uniqueness state.
    pub state: BindingState,
    /// Total read count.
    pub reads: LexicalAccessCount,
    /// Total write count.
    pub writes: LexicalAccessCount,
    /// Whether this symbol shadows an enclosing binding.
    pub shadows_outer: Flag,
}
