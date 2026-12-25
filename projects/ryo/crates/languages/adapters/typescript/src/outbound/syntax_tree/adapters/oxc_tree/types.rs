//! Plain data types for the zero-shadow-tree Oxc syntax-tree adapter.

use crate::domain::nodes::types::Node;
use core::cell::OnceCell;
use oxc_allocator::{Address, Allocator, GetAddress as _};
use oxc_ast::ast::{
    AssignmentTargetPropertyIdentifier, CatchParameter, FormalParameter, FormalParameterRest,
    VariableDeclarator,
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
use ryo_language::walk::concepts::syntax_tree::schema::{FlowDemand, SiblingEdges};
use ryo_language::{ByteSpan, Count, FieldCode, Flag, Offset, TokenDemand};
use std::cell::RefCell;

/// Reusable per-worker Oxc parser arena capped across files.
#[derive(Default)]
pub(crate) struct OxcTreeStorage {
    /// Arena reset and capped after every file parse.
    pub(crate) allocator: Allocator,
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
    /// `ESTree` formal parameter binding carrying decorators and/or a type annotation.
    AnnotatedParam(&'ast FormalParameter<'ast>),
    /// `ESTree` formal parameter binding carrying a type annotation (decorators on wrapper).
    AnnotatedParamBare(&'ast FormalParameter<'ast>),
    /// `ESTree` rest parameter binding carrying decorators and/or a type annotation.
    AnnotatedRest(&'ast FormalParameterRest<'ast>),
    /// `ESTree` catch parameter binding carrying a type annotation.
    AnnotatedCatch(&'ast CatchParameter<'ast>),
    /// `ESTree` variable declarator binding carrying a type annotation.
    AnnotatedVarDecl(&'ast VariableDeclarator<'ast>),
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
            (Self::AnnotatedParam(left), Self::AnnotatedParam(right))
            | (Self::AnnotatedParamBare(left), Self::AnnotatedParamBare(right)) => {
                core::ptr::eq(left, right)
            }
            (Self::AnnotatedRest(left), Self::AnnotatedRest(right)) => core::ptr::eq(left, right),
            (Self::AnnotatedCatch(left), Self::AnnotatedCatch(right)) => {
                core::ptr::eq(left, right)
            }
            (Self::AnnotatedVarDecl(left), Self::AnnotatedVarDecl(right)) => {
                core::ptr::eq(left, right)
            }
            (Self::SyntheticIdentifier(left), Self::SyntheticIdentifier(right)) => left == right,
            _ => false,
        }
    }
}

impl Eq for OxcKind<'_> {}

/// Copyable zero-shadow-tree node handle handed to `DirectWalkService`.
#[derive(Clone, Copy)]
pub(crate) struct OxcNode<'ast> {
    /// Borrowed native or synthetic `ESTree` payload.
    pub(super) kind: OxcKind<'ast>,
    /// `ESTree` byte span in the source file.
    pub(crate) span: ByteSpan,
    /// `ESTree` node kind emitted for this handle.
    pub(crate) node: Node,
    /// `ESTree` field role assigned by the parent.
    pub(crate) field: FieldCode,
    /// Precomputed `OperatorTag` (`u16::MAX` = `Absent`, else `KindBits(tag_raw)`).
    pub(super) tag_raw: u16,
    /// Parent-inherited lexical context override (`JsxName`, `JsxString`, `ImportOptions`).
    pub(super) context: LexicalContext,
    /// `Flag::Raised` when this handle is guaranteed to have zero direct child productions.
    pub(super) leaf: Flag,
    /// Sibling boundary edges within its parent's direct child list (hint, excluded from equality).
    pub(super) sib_edges: SiblingEdges,
}

impl PartialEq for OxcNode<'_> {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        self.span == other.span
            && self.node == other.node
            && self.field == other.field
            && self.tag_raw == other.tag_raw
            && self.context == other.context
            && self.leaf == other.leaf
            && self.kind == other.kind
    }
}

impl Eq for OxcNode<'_> {}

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

/// Per-symbol read/write access totals indexed densely by `SymbolId::index()`.
#[derive(Default)]
pub(super) struct AccessCounts {
    /// Read + type reference counts per symbol (`-1` = uncomputed).
    pub(super) reads: Vec<i64>,
    /// Write reference counts per symbol (`-1` = uncomputed).
    pub(super) writes: Vec<i64>,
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

/// Zero-alloc 128-bit Merkle structural hash state for `ExpressionKey`.
pub(super) struct ExprShapeState<'a> {
    /// Source file text.
    pub(super) source: &'a str,
    /// First 64-bit independent Merkle hash lane.
    pub(super) h0: u64,
    /// Second 64-bit independent Merkle hash lane.
    pub(super) h1: u64,
}

impl<'a> From<&'a str> for ExprShapeState<'a> {
    fn from(source: &'a str) -> Self {
        Self {
            source,
            h0: 0xcbf2_9ce4_8422_2325,
            h1: 0x9e37_79b9_7f4a_7c15,
        }
    }
}

impl ExprShapeState<'_> {
    /// Mix a single byte into both 64-bit Merkle hash lanes.
    #[inline]
    pub(super) fn push_byte(&mut self, byte: u8) {
        self.h0 ^= u64::from(byte);
        self.h0 = self.h0.wrapping_mul(0x0000_0100_0000_01b3);
        self.h1 = self
            .h1
            .rotate_left(13)
            .wrapping_add(u64::from(byte))
            .wrapping_mul(0xff51_afd7_ed55_8ccd);
    }

    /// Mix a byte slice into both 64-bit Merkle hash lanes.
    #[inline]
    pub(super) fn push_bytes(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.push_byte(b);
        }
    }

    /// Mix a 64-bit word into both 64-bit Merkle hash lanes.
    #[inline]
    pub(super) fn push_u64(&mut self, word: u64) {
        self.push_bytes(&word.to_le_bytes());
    }

    /// Finalize both 64-bit lanes into a 22-byte inline UTF-8 base64url digest (zero heap alloc!).
    pub(super) fn finish_inline(&self) -> [u8; 22] {
        const ALPHABET: &[u8; 64] =
            b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
        let mut x0 = self.h0 ^ (self.h0 >> 33);
        x0 = x0.wrapping_mul(0xff51_afd7_ed55_8ccd);
        x0 ^= x0 >> 33;
        let mut x1 = self.h1 ^ (self.h1 >> 30);
        x1 = x1.wrapping_mul(0xbf58_476d_1ce4_e5b9);
        x1 ^= x1 >> 27;
        let bits: u128 = (u128::from(x0) << 64) | u128::from(x1);
        let mut out = [b'A'; 22];
        for (i, slot) in out.iter_mut().enumerate() {
            let shift = i * 6;
            let idx = usize::try_from((bits >> shift) & 63).unwrap_or(0);
            *slot = ALPHABET[idx];
        }
        out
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
