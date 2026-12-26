//! Domain-neutral typed wrappers for the `tree-sitter-haskell` adapter.

use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use core::fmt::{Debug, Formatter, Result as FmtResult};
use core::marker::PhantomData;
use ryo_language::walk::concepts::lexical_scope::schema::BuiltinStatus;
use ryo_language::walk::concepts::syntax_tree::schema::FlowDemand;
use ryo_language::{ByteSpan, FieldCode, Flag, KindBits, NameText, Offset, TokenDemand};
use std::collections::HashMap;
use tree_sitter::{Node as TsNode, Parser, Tree};

/// Zero-copy borrowed handle to one `tree-sitter-haskell` AST production.
#[derive(Clone, Copy, Debug)]
pub(crate) struct HsNode<'ast> {
    /// Live `tree-sitter` node handle inside the borrowed `Tree`.
    pub(crate) raw: TsNode<'ast>,
    /// Incoming grammar field role from parent, or `FieldCode::NO_FIELD` at root.
    pub(crate) field_code: FieldCode,
}

impl PartialEq for HsNode<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.raw.id() == other.raw.id()
    }
}

impl Eq for HsNode<'_> {}

/// Classification of one named `tree-sitter-haskell` symbol.
#[derive(Clone, Copy, Debug)]
pub(super) enum NamedMapping {
    /// Concrete AST production.
    Ast(Node),
    /// Named lexical trivia (`comment`, `haddock`, `cpp`).
    Trivia(Token),
    /// Hidden or unmapped symbol.
    Other,
}

/// Result of direct operator lookup on a Haskell production.
#[derive(Clone, Copy)]
pub(super) enum OperatorLookup<'ast> {
    /// Production has no direct operator child.
    Absent,
    /// Production owns this direct operator node with its field code.
    Found(TsNode<'ast>, FieldCode),
}

/// Precomputed O(1) lookup tables mapping `tree-sitter-haskell` IDs to Ryo vocabulary codes.
#[derive(Clone, Debug)]
pub(super) struct GrammarTables {
    /// `KindBits` indexed by `tree-sitter` `kind_id()`.
    pub(super) kinds: Box<[KindBits]>,
    /// `Flag::Raised` when `kind_id()` is a concrete AST `Node` (not a token or trivia).
    pub(super) is_ast_node: Box<[Flag]>,
    /// `Flag::Raised` when `kind_id()` is a pure leaf AST `Node` with zero child AST productions.
    pub(super) is_leaf_node: Box<[Flag]>,
    /// Lexical `Token` kind emitted by `tokens()` for leaf AST nodes, or `unknown_kind` when none.
    pub(super) leaf_token_kind: Box<[KindBits]>,
    /// `Flag::Raised` when `kind_id()` is comment, haddock, or cpp trivia.
    pub(super) is_trivia: Box<[Flag]>,
    /// `FieldCode` indexed by `tree-sitter` `field_id()` (`0` maps to `FieldCode::NO_FIELD`).
    pub(super) fields: Box<[FieldCode]>,
    /// Reverse lookup from `FieldCode` to `tree-sitter` `field_id` (`0` when unmapped).
    pub(super) ts_field_ids: Box<[u16]>,
    /// Fallback sentinel `KindBits` for out-of-range IDs.
    pub(super) unknown_kind: KindBits,
}

/// Whether a leaf AST node also emits a direct lexical token for its own span.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LeafToken {
    /// No synthetic leaf token.
    Absent,
    /// Emit a direct significant token with this vocabulary kind.
    Present(KindBits),
}

/// Worker-local reusable parser storage retained across Haskell files.
pub(crate) struct TsTreeStorage {
    /// Reusable `tree-sitter` parser configured for Haskell.
    pub(crate) parser: Parser,
    /// Whether `parser` successfully loaded `tree_sitter_haskell::LANGUAGE`.
    pub(crate) ready: Flag,
}

impl Debug for TsTreeStorage {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct("TsTreeStorage")
            .field("ready", &self.ready)
            .finish_non_exhaustive()
    }
}

/// Borrowed UTF-8 source text of the parsed Haskell file.
#[derive(Clone, Copy, Debug)]
pub(super) struct SourceText<'ast>(pub(super) &'ast str);

/// Category of a Haskell lexical binding declaration.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum BindingCategory {
    /// Top-level or local function definition.
    Function,
    /// Pattern or value binding (`let` / `where` / top-level `bind`).
    Variable,
    /// Function, lambda, or case-alternative parameter pattern.
    Parameter,
    /// Monadic `do` or comprehension generator binding (`x <- e`).
    Generator,
}

impl From<BindingCategory> for NameText<'static> {
    fn from(category: BindingCategory) -> Self {
        NameText::from(match category {
            BindingCategory::Function => "function",
            BindingCategory::Variable => "variable",
            BindingCategory::Parameter => "parameter",
            BindingCategory::Generator => "generator",
        })
    }
}

/// Pure binding action emitted by the Haskell AST collector and replayed into `LexicalScopeServicePort`.
pub(super) enum ScopeAction<'ast> {
    /// Enter a new nested lexical scope with this span.
    PushScope(ByteSpan),
    /// Leave the active lexical scope.
    PopScope,
    /// Record an AST node's owning lexical scope.
    RecordNodeScope(ByteSpan),
    /// Declare a binding in the active scope and bind its declaration anchor node.
    Declare {
        /// Identifier text.
        name: &'ast str,
        /// Haskell declaration category.
        category: BindingCategory,
        /// Span of the identifier token.
        decl_span: ByteSpan,
        /// Span of the declaration anchor node.
        node_span: ByteSpan,
        /// Canonical AST anchor node for O(1) `semantic_edge`.
        anchor: HsNode<'ast>,
    },
    /// Record a variable read when the span is not already a declaration anchor.
    ReadIfUndeclared {
        /// Identifier text.
        name: &'ast str,
        /// Occurrence span.
        span: ByteSpan,
        /// Whether the name is exported by `Prelude`.
        builtin: BuiltinStatus,
    },
}

/// Lazily constructed Haskell lexical scope service paired with O(1) declaration anchors.
pub(super) struct HsBindings<'ast, S> {
    /// Shared arena-indexed lexical scope service answering `Binding*`, `ScopeId`, and `semantic_anchor`.
    pub(super) scope: S,
    /// O(1) lookup from declaration anchor `ByteSpan` to its canonical `HsNode`.
    pub(super) anchors: HashMap<ByteSpan, HsNode<'ast>>,
}

/// Per-file parse outputs passed into `SyntaxTreeViewServicePort::view`.
pub(super) struct TsParseView<'ast> {
    /// Parsed `tree-sitter` syntax tree.
    pub(super) tree: &'ast Tree,
    /// Validated UTF-8 source text.
    pub(super) source: SourceText<'ast>,
    /// Source byte length.
    pub(super) source_len: Offset,
    /// Active lexical token demand.
    pub(super) demand: TokenDemand,
    /// Active CFG flow demand.
    pub(super) flow: FlowDemand,
}

/// Input bundle for constructing a `TsTreeReader` via `From`.
pub(super) struct TsTreeInput<'ast, I, G, F, S> {
    /// Parsed `tree-sitter` syntax tree.
    pub(super) tree: &'ast Tree,
    /// Validated UTF-8 source text.
    pub(super) source: SourceText<'ast>,
    /// Source byte length.
    pub(super) source_len: Offset,
    /// Active lexical token demand.
    pub(super) demand: TokenDemand,
    /// Active CFG flow demand.
    pub(super) flow: FlowDemand,
    /// Precomputed O(1) grammar lookup tables.
    pub(super) tables: &'ast GrammarTables,
    /// Field-code service.
    pub(super) nodes: &'ast G,
    /// Exclusive measurement instruments.
    pub(super) instruments: &'ast I,
    /// Shared lexical scope service factory closure.
    pub(super) scope_factory: &'ast F,
    /// Marker tying the concrete `LexicalScopeServicePort` type.
    pub(super) scope_marker: PhantomData<fn() -> S>,
}

/// Internal reason a node-local language fact does not apply to a given node.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum FactMiss {
    /// This node kind does not carry the requested property.
    Inapplicable,
    /// Numeric value exceeds the signed 64-bit integer range.
    Overflow,
}

/// Compact byte-span key indexing lazily computed per-file semantic tables.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(super) struct SpanKey {
    /// Inclusive UTF-8 start byte offset.
    pub(super) start: u32,
    /// Exclusive UTF-8 end byte offset.
    pub(super) end: u32,
}

impl From<ByteSpan> for SpanKey {
    fn from(span: ByteSpan) -> Self {
        Self {
            start: u32::from(span.start),
            end: u32::from(span.end),
        }
    }
}

/// Buffer wrapper for constructing canonical `ExpressionKey` strings.
#[derive(Default)]
pub(super) struct KeyBuffer(pub(super) String);

/// Resolved qualified name text stored in the lazy per-file table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct QualifiedText(pub(super) Box<str>);
