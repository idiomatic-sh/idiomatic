//! Domain-neutral typed wrappers for the `tree-sitter-bash` adapter.

use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use core::fmt::{Debug, Formatter, Result as FmtResult};
use core::marker::PhantomData;
use ryo_language::walk::concepts::lexical_scope::schema::{
    BuiltinStatus, DeclPlacement, NamespaceId,
};
use ryo_language::walk::concepts::syntax_stream::schema::BindingAccess;
use ryo_language::walk::concepts::syntax_tree::schema::FlowDemand;
use ryo_language::{ByteSpan, FieldCode, Flag, KindBits, NameText, Offset, TokenDemand};
use std::collections::HashMap;
use tree_sitter::{Node as TsNode, Parser, Tree};

/// Zero-copy borrowed handle to one `tree-sitter-bash` AST production.
#[derive(Clone, Copy, Debug)]
pub(crate) struct BashNode<'ast> {
    /// Live `tree-sitter` node handle inside the borrowed `Tree`.
    pub(crate) raw: TsNode<'ast>,
    /// Incoming grammar field role from parent, or `FieldCode::NO_FIELD` at root.
    pub(crate) field_code: FieldCode,
}

impl PartialEq for BashNode<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.raw.id() == other.raw.id()
    }
}

impl Eq for BashNode<'_> {}

/// Classification of one named `tree-sitter-bash` symbol.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum NamedMapping {
    /// Concrete AST production.
    Ast(Node),
    /// Named lexical trivia (`comment`).
    Trivia(Token),
    /// Hidden or unmapped symbol.
    Other,
}

/// Result of direct operator lookup on a Bash production.
#[derive(Clone, Copy)]
pub(super) enum OperatorLookup<'ast> {
    /// Production has no direct operator child.
    Absent,
    /// Production owns this direct operator node with its field code.
    Found(TsNode<'ast>, FieldCode),
}

/// Precomputed O(1) lookup tables mapping `tree-sitter-bash` IDs to Ryo vocabulary codes.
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
    /// `Flag::Raised` when `kind_id()` is comment trivia.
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

/// Worker-local reusable parser storage retained across Bash files.
pub(crate) struct TsTreeStorage {
    /// Reusable `tree-sitter` parser configured for Bash.
    pub(crate) parser: Parser,
    /// Whether `parser` successfully loaded `tree_sitter_bash::LANGUAGE`.
    pub(crate) ready: Flag,
}

impl Debug for TsTreeStorage {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct("TsTreeStorage")
            .field("ready", &self.ready)
            .finish_non_exhaustive()
    }
}

/// Borrowed UTF-8 source text of the parsed Bash file.
#[derive(Clone, Copy, Debug)]
pub(super) struct SourceText<'ast>(pub(super) &'ast str);

/// Category of a Bash binding declaration.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum BindingCategory {
    /// Shell function definition.
    Function,
    /// Script-level or dynamic variable assignment.
    Variable,
    /// Function-local variable declared via `local` / `declare` / `typeset`.
    Local,
    /// Exported environment variable (`export` / `declare -x`).
    Export,
    /// Read-only variable (`readonly` / `declare -r`).
    Readonly,
}

impl From<BindingCategory> for NameText<'static> {
    fn from(category: BindingCategory) -> Self {
        NameText::from(match category {
            BindingCategory::Function => "function",
            BindingCategory::Variable => "variable",
            BindingCategory::Local => "local",
            BindingCategory::Export => "export",
            BindingCategory::Readonly => "readonly",
        })
    }
}

/// Pure data action recorded by `passes::bindings` and replayed into `LexicalScopeServicePort`.
pub(super) enum ScopeAction<'ast> {
    /// Push a child lexical scope frame with `span`.
    PushScope(ByteSpan),
    /// Pop the active lexical scope frame.
    PopScope,
    /// Associate `span` with the active lexical scope.
    RecordNodeScope(ByteSpan),
    /// Declare a variable or function binding and register `anchor` on primary declarations.
    Declare {
        /// Lexical namespace (variable or function).
        namespace: NamespaceId,
        /// Symbol identifier spelling.
        name: &'ast str,
        /// Declaration category.
        category: BindingCategory,
        /// Byte span of the declaring identifier token.
        decl_span: ByteSpan,
        /// Byte span of the enclosing anchor node.
        node_span: ByteSpan,
        /// Scope placement rule.
        placement: DeclPlacement,
        /// Canonical AST anchor node for O(1) `semantic_edge`.
        anchor: BashNode<'ast>,
    },
    /// Record a symbol reference occurrence.
    RecordRef {
        /// Lexical namespace (variable or function).
        namespace: NamespaceId,
        /// Symbol identifier spelling.
        name: &'ast str,
        /// Reference occurrence byte span.
        span: ByteSpan,
        /// Read/write access mode.
        access: BindingAccess,
        /// Whether this symbol is a Bash built-in variable.
        builtin: BuiltinStatus,
    },
    /// Record a reference if already declared in an active scope; otherwise declare the variable.
    RefOrDeclare {
        /// Variable identifier spelling.
        name: &'ast str,
        /// Variable token span.
        decl_span: ByteSpan,
        /// Enclosing statement/expression span.
        node_span: ByteSpan,
        /// Access mode used if already declared (`Read`, `Write`, or `ReadWrite`).
        ref_access: BindingAccess,
        /// Declaration category used if not yet declared.
        category: BindingCategory,
        /// Scope placement rule used if not yet declared.
        placement: DeclPlacement,
        /// Built-in status.
        builtin: BuiltinStatus,
        /// Canonical AST anchor node.
        anchor: BashNode<'ast>,
    },
    /// For bare arithmetic `variable_name`: record a read only if `span` was not declared.
    ArithReadIfUndeclared {
        /// Variable identifier spelling.
        name: &'ast str,
        /// Variable token span.
        span: ByteSpan,
        /// Built-in status.
        builtin: BuiltinStatus,
    },
}

/// Lazily constructed Bash lexical scope service paired with O(1) declaration anchors.
pub(super) struct BashBindings<'ast, S> {
    /// Shared arena-indexed lexical scope service answering `Binding*`, `ScopeId`, and `semantic_anchor`.
    pub(super) scope: S,
    /// O(1) lookup from declaration anchor `ByteSpan` to its canonical `BashNode`.
    pub(super) anchors: HashMap<ByteSpan, BashNode<'ast>>,
}

/// Borrowed parsed Bash tree bundle passed to `SyntaxTreeViewServicePort::view`.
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
    /// Shared lexical scope factory closure.
    pub(super) scope_factory: &'ast F,
    /// Marker tying the concrete `LexicalScopeServicePort` output type.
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

/// Buffer wrapper for constructing canonical `ExpressionKey` strings.
#[derive(Default)]
pub(super) struct KeyBuffer(pub(super) String);
