//! Domain-neutral typed wrappers for the `tree-sitter-elixir` adapter.

use crate::domain::labels::types::Field;
use core::fmt::{Debug, Formatter, Result as FmtResult};
use core::marker::PhantomData;
use rustc_hash::FxHashMap;
use ryo_language::walk::concepts::syntax_stream::schema::RawComment;
use ryo_language::walk::concepts::syntax_tree::schema::SiblingEdges;
use ryo_language::{ByteSpan, FieldCode, Flag, KindBits, Offset};
use tree_sitter::{Node as TsNode, Parser, Tree};

/// O(1) root node identity avoiding `TsNode::parent()` C-FFI walks during span projection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct ExRootNodeId(pub(super) usize);

/// Zero-copy borrowed handle to one `tree-sitter-elixir` AST production.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ExNode<'ast> {
    /// Live `tree-sitter` node handle inside the borrowed `Tree`.
    pub(super) raw: TsNode<'ast>,
    /// Incoming grammar field role from parent, or `FieldCode::NO_FIELD` at root.
    pub(super) field_code: FieldCode,
    /// O(1) sibling boundary edges resolved at child-enumeration time.
    pub(super) edges: SiblingEdges,
}

impl PartialEq for ExNode<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.raw.id() == other.raw.id()
    }
}

impl Eq for ExNode<'_> {}

/// Precomputed O(1) lookup tables mapping `tree-sitter-elixir` IDs to Ryo vocabulary codes.
#[derive(Clone, Debug)]
pub(super) struct ExGrammarTables {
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

impl ExGrammarTables {
    /// Lookup `KindBits` for a `tree-sitter` `kind_id` in O(1).
    pub(super) fn kind_bits(&self, kind_id: u16) -> KindBits {
        if let Some(&bits) = self.kinds.get(usize::from(kind_id)) {
            return bits;
        }
        self.unknown_kind
    }

    /// Whether `kind_id` represents a concrete AST `Node` production.
    pub(super) fn is_ast(&self, kind_id: u16) -> Flag {
        if let Some(&flag) = self.is_ast_node.get(usize::from(kind_id)) {
            return flag;
        }
        Flag::Lowered
    }

    /// Whether `kind_id` is a pure leaf AST production with zero child AST nodes.
    pub(super) fn is_leaf(&self, kind_id: u16) -> Flag {
        if let Some(&flag) = self.is_leaf_node.get(usize::from(kind_id)) {
            return flag;
        }
        Flag::Lowered
    }

    /// Optional lexical `Token` kind representing a leaf AST production's own span.
    pub(super) fn leaf_token(&self, kind_id: u16) -> ExLeafToken {
        if let Some(&bits) = self.leaf_token_kind.get(usize::from(kind_id))
            && bits != self.unknown_kind
        {
            return ExLeafToken::Present(bits);
        }
        ExLeafToken::Absent
    }

    /// Whether `kind_id` is lexical trivia (`comment`).
    pub(super) fn is_trivia(&self, kind_id: u16) -> Flag {
        if let Some(&flag) = self.is_trivia.get(usize::from(kind_id)) {
            return flag;
        }
        Flag::Lowered
    }

    /// Lookup `FieldCode` for a `tree-sitter` `field_id` in O(1).
    pub(super) fn field_code(&self, ts_field_id: u16) -> FieldCode {
        if let Some(&code) = self.fields.get(usize::from(ts_field_id)) {
            return code;
        }
        FieldCode::NO_FIELD
    }

    /// Lookup `tree-sitter` `field_id` for a `FieldCode` in O(1).
    pub(super) fn ts_field_id(&self, field: FieldCode) -> u16 {
        if let Some(&id) = self.ts_field_ids.get(usize::from(field.0)) {
            return id;
        }
        0_u16
    }

    /// Lookup `tree-sitter` `field_id` for a typed `Field` in O(1).
    pub(super) fn ts_field_id_for(&self, field: Field) -> u16 {
        self.ts_field_id(FieldCode::from(field))
    }
}

/// Whether a leaf AST node also emits a direct lexical token for its own span.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ExLeafToken {
    /// No synthetic leaf token.
    Absent,
    /// Emit a direct significant token with this vocabulary kind.
    Present(KindBits),
}

/// Reusable worker-local `tree_sitter::Parser` slot.
pub(crate) enum ParserSlot {
    /// Parser has not been initialized yet (or was released after an oversized file).
    Uninitialized,
    /// Configured `tree-sitter-elixir` parser ready for reuse.
    Ready(Parser),
}

/// Worker-local reusable parser and bounded analysis scratch retained across Elixir files.
pub(crate) struct ExTreeStorage {
    /// Lazily initialized `tree-sitter` parser reset on reuse and dropped above `PARSER_RETAIN_BYTES`.
    pub(crate) parser: ParserSlot,
    /// Reusable bounded raw comments buffer populated lazily on demand.
    pub(crate) comments: Vec<RawComment>,
    /// Reusable bounded syntax-error span buffer used during parse validation.
    pub(crate) diagnostics: Vec<ByteSpan>,
}

impl Debug for ExTreeStorage {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        let ready = matches!(self.parser, ParserSlot::Ready(_));
        f.debug_struct("ExTreeStorage")
            .field("ready", &ready)
            .field("comments_cap", &self.comments.capacity())
            .field("diagnostics_cap", &self.diagnostics.capacity())
            .finish_non_exhaustive()
    }
}

/// Borrowed worker-local mutable comments scratch slot consumed at most once per file.
pub(super) enum CommentScratch<'ast> {
    /// Reusable worker buffer available to populate on first `comments()` query.
    Available(&'ast mut Vec<RawComment>),
    /// Buffer has been populated and frozen into `ExTreeReader::comments`.
    Taken,
}

/// Borrowed UTF-8 source text of the parsed Elixir file.
#[derive(Clone, Copy, Debug)]
pub(super) struct ExSourceText<'ast>(pub(super) &'ast str);

/// Closure-backed zero-sized service constructing a per-file `LexicalScopeServicePort`.
pub(super) struct ExScopeBuilderService<F, S>(pub(super) F, pub(super) PhantomData<fn() -> S>);

impl<F, S> Copy for ExScopeBuilderService<F, S> where F: Copy {}

impl<F, S> Clone for ExScopeBuilderService<F, S>
where
    F: Clone,
{
    fn clone(&self) -> Self {
        Self(self.0.clone(), PhantomData)
    }
}

/// Lazily constructed Elixir lexical scope service paired with O(1) declaration anchors.
pub(super) struct ExBindings<'ast, S> {
    /// Shared arena-indexed lexical scope service answering `Binding*`, `ScopeId`, and `semantic_anchor`.
    pub(super) scope: S,
    /// O(1) lookup from declaration anchor `ByteSpan` to its canonical `TsNode`.
    pub(super) anchors: FxHashMap<ByteSpan, TsNode<'ast>>,
}

/// Input bundle for constructing an `ExTreeReader` via `From`.
pub(super) struct ExTreeInput<'ast, 'a, I, G, F> {
    /// Parsed `tree-sitter` syntax tree.
    pub(super) tree: &'ast Tree,
    /// Validated UTF-8 source text.
    pub(super) source: ExSourceText<'ast>,
    /// Source byte length.
    pub(super) source_len: Offset,
    /// Precomputed O(1) grammar lookup tables.
    pub(super) tables: &'a ExGrammarTables,
    /// Field-code service.
    pub(super) nodes: &'a G,
    /// Exclusive measurement instruments.
    pub(super) instruments: &'a I,
    /// Shared lexical scope service factory.
    pub(super) scope_factory: &'a F,
    /// Borrowed worker-local comments buffer populated lazily on demand.
    pub(super) comments: &'ast mut Vec<RawComment>,
}

/// Internal reason a node-local language fact does not apply to a given node.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ExFactMiss {
    /// This node kind does not carry the requested property.
    Inapplicable,
    /// Numeric value exceeds the signed 64-bit integer range.
    Overflow,
}

/// Compact byte-span key indexing lazily computed per-file semantic tables.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(super) struct ExSpanKey {
    /// Inclusive UTF-8 start byte offset.
    pub(super) start: u32,
    /// Exclusive UTF-8 end byte offset.
    pub(super) end: u32,
}

impl From<ByteSpan> for ExSpanKey {
    fn from(span: ByteSpan) -> Self {
        Self {
            start: u32::from(span.start),
            end: u32::from(span.end),
        }
    }
}

/// Buffer wrapper for constructing canonical `ExpressionKey` strings.
pub(super) struct ExKeyBuffer(pub(super) String);

/// Resolved qualified name text stored in the lazy per-file table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ExQualifiedText(pub(super) Box<str>);
