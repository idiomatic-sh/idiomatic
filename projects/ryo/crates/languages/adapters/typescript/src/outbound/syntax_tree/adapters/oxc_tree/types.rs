//! Plain data types for the zero-shadow-tree Oxc syntax-tree adapter.

use crate::domain::nodes::types::Node;
use core::cell::OnceCell;
use oxc_allocator::{Address, Allocator, GetAddress as _};
use oxc_ast::ast::{
    AssignmentTargetPropertyIdentifier, Decorator, FormalParameter, TSTypeAnnotation,
};
use oxc_ast::{AstKind, AstType};
use oxc_cfg::BlockNodeId;
use oxc_parser::ParserReturn;
use oxc_regular_expression::Options;
use oxc_regular_expression::visit::RegExpAstKind;
use oxc_semantic::{Semantic, SymbolId};
use oxc_span::Span;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{
    BindingAccess, PatternStatus, SyntaxItem,
};
use ryo_language::walk::concepts::syntax_tree::schema::FlowDemand;
use ryo_language::{ByteSpan, Count, FieldCode, Flag, Offset, TokenDemand};
use std::cell::RefCell;
use std::collections::HashMap;

/// Reusable per-worker Oxc parser arena capped across files.
#[derive(Default)]
pub(crate) struct OxcTreeStorage {
    /// Arena reset and capped after every file parse.
    pub(crate) allocator: Allocator,
}

/// Optional type annotation attached to a binding in `ESTree`.
#[derive(Clone, Copy)]
pub(super) enum BindingAnnotation<'ast> {
    /// No type annotation is attached.
    Absent,
    /// Type annotation attached directly to the binding.
    Present(&'ast TSTypeAnnotation<'ast>),
}

/// Zero-copy borrowed handle kind into an Oxc AST arena.
#[derive(Clone, Copy)]
pub(super) enum OxcKind<'ast> {
    /// Native Oxc AST node directly in the parser arena.
    Native(AstKind<'ast>),
    /// Synthetic `ESTree` `TSParameterProperty` wrapping a decorated/modifier parameter.
    ParameterProperty(&'ast FormalParameter<'ast>),
    /// Synthetic `ESTree` `AssignmentPattern` wrapping a parameter with a default initializer.
    ParameterDefault(&'ast FormalParameter<'ast>),
    /// Synthetic `ESTree` `AssignmentPattern` for destructured shorthand `({ x = init } = obj)`.
    AssignTargetDefault(&'ast AssignmentTargetPropertyIdentifier<'ast>),
    /// `ESTree` binding carrying decorators and/or a type annotation from its enclosing node.
    AnnotatedBinding {
        /// Underlying native binding pattern or rest element.
        inner: AstKind<'ast>,
        /// Decorators carried by the binding in `ESTree`.
        decorators: &'ast [Decorator<'ast>],
        /// Type annotation carried by the binding in `ESTree`.
        annotation: BindingAnnotation<'ast>,
    },
    /// Synthetic `ESTree` `Identifier` (`import`/`meta`, `new`/`target`, or `global`).
    SyntheticIdentifier(Span),
}

impl PartialEq for OxcKind<'_> {
    fn eq(&self, other: &Self) -> bool {
        match (*self, *other) {
            (Self::Native(left), Self::Native(right)) => {
                left.ty() == right.ty() && left.address() == right.address()
            }
            (Self::ParameterProperty(left), Self::ParameterProperty(right))
            | (Self::ParameterDefault(left), Self::ParameterDefault(right)) => {
                left.span == right.span
            }
            (Self::AssignTargetDefault(left), Self::AssignTargetDefault(right)) => {
                left.span == right.span
            }
            (
                Self::AnnotatedBinding { inner: left, .. },
                Self::AnnotatedBinding { inner: right, .. },
            ) => left.ty() == right.ty() && left.address() == right.address(),
            (Self::SyntheticIdentifier(left), Self::SyntheticIdentifier(right)) => left == right,
            _ => false,
        }
    }
}

impl Eq for OxcKind<'_> {}

/// Copyable zero-shadow-tree node handle handed to `DirectWalkService`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct OxcNode<'ast> {
    /// Borrowed native or synthetic `ESTree` payload.
    pub(super) kind: OxcKind<'ast>,
    /// `ESTree` node kind emitted for this handle.
    pub(crate) node: Node,
    /// `ESTree` field role assigned by the parent.
    pub(crate) field: FieldCode,
    /// `ESTree` byte span in the source file.
    pub(crate) span: ByteSpan,
    /// Parent-inherited lexical context override (`JsxName`, `JsxString`, `ImportOptions`).
    pub(super) context: LexicalContext,
}

/// Borrowed inputs used to construct a live read-only `OxcTreeReader`.
pub(super) struct OxcTreeInput<'ast, 'a, I, D> {
    /// Parsed Oxc program and optional tokens.
    pub(super) parsed: &'ast ParserReturn<'ast>,
    /// Live Oxc arena (used for regex ASTs when queried).
    pub(super) arena: &'ast Allocator,
    /// Validated UTF-8 source text.
    pub(super) source: &'ast str,
    /// Source byte length.
    pub(super) source_len: Offset,
    /// Caller's lexical token demand.
    pub(super) demand: TokenDemand,
    /// Caller's control-flow demand.
    pub(super) flow_demand: FlowDemand,
    /// Disjoint recorder.
    pub(super) instruments: &'a I,
    /// Numeric literal exactness decoder.
    pub(super) decoder: &'a D,
}

/// Composite lookup key for Oxc's arena-allocated AST nodes.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct NodeKey {
    /// Discriminant of the AST node.
    pub(super) ty: AstType,
    /// Arena pointer address of the AST node.
    pub(super) addr: Address,
}

/// Result of projecting an `OxcKind` to its underlying native `AstKind`.
#[derive(Clone, Copy)]
pub(super) enum NativeLookup<'ast> {
    /// Backed by a native Oxc AST node.
    Native(AstKind<'ast>),
    /// Purely synthetic `ESTree` node with no native Oxc node.
    Synthetic,
}

/// Resolved target of an immutable variable initializer chain.
#[derive(Clone, Copy)]
pub(super) struct OxcResolvedTarget<'ast> {
    /// Final target AST node reached by following immutable bindings.
    pub(super) target: AstKind<'ast>,
    /// Number of hops traversed along the chain.
    pub(super) depth: i64,
}

/// Resolved symbol presence for a reference or declaration identifier.
#[derive(Clone, Copy)]
pub(super) enum SymbolLookup {
    /// Resolved to a declared symbol in the file.
    Bound(SymbolId),
    /// Reference has no local declaration.
    Unbound,
}

/// Resolved symbol and access classification for a binding query.
#[derive(Clone, Copy)]
pub(super) struct SymbolAccess {
    /// Symbol target if bound.
    pub(super) symbol: SymbolLookup,
    /// Read/write/declaration access kind.
    pub(super) access: BindingAccess,
}

/// Per-symbol read/write access totals.
#[derive(Default)]
pub(super) struct AccessCounts {
    /// Read + type reference counts per symbol.
    pub(super) reads: HashMap<SymbolId, i64>,
    /// Write reference counts per symbol.
    pub(super) writes: HashMap<SymbolId, i64>,
}

/// Lazily constructed Oxc semantic model with cached lookup tables.
pub(super) struct LazySemantic<'ast> {
    /// Live Oxc semantic tables built over `program`.
    pub(super) semantic: Semantic<'ast>,
    /// Lazy live-block reachability vector (populated only for CFG semantic builds).
    pub(super) live: OnceCell<Result<Vec<Flag>, WalkError>>,
    /// Memoized per-symbol read/write totals.
    pub(super) counts: RefCell<AccessCounts>,
}

/// Contextual lexical refinement categories for Oxc tokens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LexicalContext {
    /// Ordinary token with no contextual override.
    Normal,
    /// JSX element or attribute identifier.
    JsxName,
    /// JSX attribute string literal.
    JsxString,
    /// Import attribute clause (`with` / `assert`).
    ImportOptions,
    /// Property or label identifier where keywords/booleans/null act as identifiers.
    Identifier,
}

/// Span annotated with its lexical token context.
#[derive(Clone, Copy)]
pub(super) struct ContextRange {
    /// Covered byte span in the source file.
    pub(super) span: Span,
    /// Contextual token refinement rule.
    pub(super) context: LexicalContext,
}

/// Evaluation effect classification for `ExpressionPure`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum OxcExpressionEffect {
    /// Evaluation has no observable side effects.
    Pure,
    /// Evaluation can trigger observable side effects.
    Observable,
}

/// Live-AST purity checker state.
pub(super) struct PurityState {
    /// Accumulated evaluation effect.
    pub(super) effect: OxcExpressionEffect,
}

impl Default for PurityState {
    fn default() -> Self {
        Self {
            effect: OxcExpressionEffect::Pure,
        }
    }
}

/// Live-AST canonical shape state for `ExpressionKey`.
pub(super) struct ExprShapeState<'a> {
    /// Source file text.
    pub(super) source: &'a str,
    /// Canonical parenthesized expression key.
    pub(super) shape: String,
}

impl<'a> From<&'a str> for ExprShapeState<'a> {
    fn from(source: &'a str) -> Self {
        Self {
            source,
            shape: String::new(),
        }
    }
}

/// Collector state for parsed regular-expression AST nodes.
#[derive(Default)]
pub(super) struct RegExpNodes<'a>(pub(super) Vec<RegExpAstKind<'a>>);

/// Regular-expression carrier form before pattern parsing.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum OxcPatternCarrier<'a> {
    /// Regex literal `/body/flags`.
    Literal,
    /// `RegExp(body)` without explicit flags.
    Constructor,
    /// `RegExp(body, flags)` with raw source flags text.
    WithFlags(&'a str),
}

/// Whether a regex constructor body is statically known.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum OxcPatternBody {
    /// Body text is statically known.
    Static,
    /// Body expression is dynamic.
    Dynamic,
}

/// Prepared regex carrier input for `oxc_regular_expression`.
pub(super) struct OxcPatternInput<'a> {
    /// Pattern body text.
    pub(super) body: &'a str,
    /// Decoded flags text.
    pub(super) flags: &'a str,
    /// Carrier form.
    pub(super) carrier: OxcPatternCarrier<'a>,
    /// Static vs dynamic body marker.
    pub(super) body_kind: OxcPatternBody,
    /// Span offset options for `oxc_regular_expression`.
    pub(super) options: Options,
}

/// Cached regex parse outcome per carrier node.
pub(super) struct CachedPattern {
    /// Static vs dynamic body marker so dynamic bodies never fabricate `PatternStatus::Valid`.
    pub(super) body_kind: OxcPatternBody,
    /// Parsed pattern validity status.
    pub(super) status: PatternStatus,
    /// Decoded flags text.
    pub(super) flags: String,
    /// Parsed character items.
    pub(super) characters: Box<[SyntaxItem]>,
    /// Parsed character-class items.
    pub(super) classes: Box<[SyntaxItem]>,
    /// Parsed backreference items.
    pub(super) references: Box<[SyntaxItem]>,
    /// Parsed character-sequence items.
    pub(super) sequences: Box<[SyntaxItem]>,
    /// Parse error issue items.
    pub(super) issues: Box<[SyntaxItem]>,
}

/// Transfer mode for cloned `try ... finally` CFG regions.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum CopyMode {
    /// Bare `return;` transfer through `finally`.
    ReturnEmpty,
    /// Valued `return expr;` transfer through `finally`.
    ReturnValue,
    /// `break`/`continue` jump transfer through `finally` targeting `Count`.
    Jump(Count),
    /// Explicit catch-handled exception transfer through `finally`.
    CaughtThrow,
    /// Uncaught throw transfer through `finally`.
    UncaughtThrow,
    /// Interrupted fallthrough exception transfer through `finally`.
    Interrupted,
}

/// Map key for cloned `finally` regions.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct CopyKey {
    /// Transfer mode for the cloned region.
    pub(super) mode: CopyMode,
    /// Entry block of the original `finally` body.
    pub(super) body: BlockNodeId,
}

/// Internal lookup miss converted to `SyntaxValue::Absent`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum OxcFactMiss {
    /// Value is not statically known.
    Dynamic,
    /// Node does not resolve to a binding.
    Binding,
    /// Node is not a regular-expression carrier.
    Pattern,
}
