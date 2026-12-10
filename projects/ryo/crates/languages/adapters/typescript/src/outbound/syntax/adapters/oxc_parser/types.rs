//! The standard tree while Oxc's typed visitor projects its nodes.

use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use oxc_allocator::{Allocator, Vec as ArenaVec};
use oxc_semantic::Scoping;
use oxc_span::Span;
use ryo_language::{NameText, PropertyId};

/// The text attached to a leaf.
#[derive(Clone, Copy, Debug)]
pub(super) enum Text<'a> {
    /// The spelling in the source.
    Source,
    /// The value the parser decoded.
    Decoded(NameText<'a>),
}

/// One node or token in the standard tree.
#[derive(Debug)]
pub(super) struct OxcPiece<'a> {
    /// Its standard kind.
    pub kind: Kind,
    /// Its byte range.
    pub span: Span,
    /// Its source-ordered children.
    pub children: ArenaVec<'a, OxcPiece<'a>>,
    /// Its decoded value, when the parser provides one.
    pub text: Text<'a>,
    /// First child that can contain the next source-ordered token.
    pub cursor: ChildCursor,
    /// The scalar properties the parser gives the node, written on it with the node.
    pub properties: ArenaVec<'a, NodeProperty<'a>>,
    /// Whether it carries a regular-expression pattern, and which.
    pub carries: Carries,
    /// The parser's id of the node it projects, for the node's control flow; none for a token or a gap.
    pub node: Option<oxc_semantic::NodeId>,
}

/// A visitor's stack and completed root nodes.
pub(super) struct VisitorStack<'a> {
    /// Arena holding the temporary projection tree and strings for this file.
    pub allocator: &'a Allocator,
    /// Nodes currently being visited.
    pub open: ArenaVec<'a, OxcPiece<'a>>,
    /// Completed root nodes.
    pub roots: ArenaVec<'a, OxcPiece<'a>>,
    /// Parser-decoded values indexed by their source ranges.
    pub decoded: ArenaVec<'a, OxcDecoded<'a>>,
    /// Native node whose typed callback finishes its projection after the upstream walk.
    pub deferred: Option<VisitDepth>,
    /// The symbols and references of the parser's semantic pass, which the references and bindings of the tree are resolved by.
    pub scoping: Scoping,
    /// The elements that may carry a regular-expression pattern, in the order the walk met them.
    pub carriers: ArenaVec<'a, Carrier<'a>>,
    /// The carriers a call noted whose string the walk has not reached yet, innermost last.
    pub pending: ArenaVec<'a, CarrierIndex>,
}

/// A scalar property the parser gives a node: its id and the text of its value.
#[derive(Clone, Copy, Debug)]
pub(super) struct NodeProperty<'a> {
    /// The property, among the language's ids.
    pub id: PropertyId,
    /// Its value, as the parser decoded it.
    pub value: NameText<'a>,
}

/// The decoded value at an exact parser source range.
#[derive(Debug)]
pub(super) struct OxcDecoded<'a> {
    /// The source range the value was decoded from.
    pub span: Span,
    /// The value borrowed from the parser arena.
    pub value: NameText<'a>,
    /// The token the range is, in the standard's names.
    pub token_kind: Token,
}

/// Position within one projected node’s children.
#[derive(Debug)]
pub(super) struct ChildCursor(pub usize);

/// Stack depth before entering a node with a typed normalization callback.
#[derive(Debug)]
pub(super) struct VisitDepth(pub usize);

/// Whether a node carries a regular-expression pattern.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Carries {
    /// It carries none.
    Nothing,
    /// It carries the pattern of the carrier at this place of the walk's list.
    Pattern(CarrierIndex),
}

/// A place in the walk's list of carriers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct CarrierIndex(pub usize);

/// An element that may carry a regular-expression pattern: a pattern literal, or the string a call of `RegExp` takes first.
#[derive(Debug)]
pub(super) struct Carrier<'a> {
    /// The carrier's extent.
    pub span: Span,
    /// How the source writes the pattern.
    pub form: PatternForm<'a>,
    /// How the source writes the flags.
    pub flags: PatternFlags<'a>,
    /// Where the carrier was written in the element table.
    pub host: Hosting,
}

/// How the source writes a pattern.
#[derive(Clone, Copy, Debug)]
pub(super) enum PatternForm<'a> {
    /// Between the slashes of a pattern literal, at this extent.
    Literal(Span),
    /// As a string literal, the first argument of a call of `RegExp` by this name.
    Constructor(&'a oxc_ast::ast::IdentifierReference<'a>),
    /// Not at all: the first argument of a call of `RegExp` is no string, and the carrier is the string its second argument is.
    Flags,
}

/// How far a carrier is read: a pattern the global constructor or a literal reads is written whole; any other is only checked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PatternReach {
    /// Written whole: the flags, then the pattern's elements or the place and message of what the library refused.
    Read,
    /// Written only when the library refuses it: the flags, and the place and message of what it refused; never any element.
    Checked,
}

/// How the source writes the flags of a pattern.
#[derive(Clone, Copy, Debug)]
pub(super) enum PatternFlags<'a> {
    /// After the closing slash of a literal, at this extent.
    Bare(Span),
    /// As a string literal at this extent, which stands for this text.
    Quoted(Span, NameText<'a>),
    /// Not at all: the call takes no second argument.
    Absent,
    /// As an argument the source does not settle.
    Unknown,
}

/// Where a carrier stands in the element table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Hosting {
    /// Not written: the projection dropped it.
    Unwritten,
    /// Written at this position.
    At(ryo_language::Position),
}

/// The graphs of a file's functions as the semantic pass built them, by the parser's node and block ids.
#[derive(Debug, Default)]
pub(super) struct FlowDraft {
    /// Every block's marks, by block id.
    pub cfg_blocks: Vec<ryo_language::FlowBlockFact>,
    /// Every edge, by block ids.
    pub cfg_edges: Vec<ryo_language::FlowEdgeFact>,
    /// Every step with a node: its block, place and kind, and the node's id.
    pub cfg_steps: Vec<DraftStep>,
    /// Every node's block, by node id.
    pub node_blocks: Vec<ryo_language::BlockNumber>,
}

/// A step with a node, by the node's id.
#[derive(Clone, Copy, Debug)]
pub(super) struct DraftStep {
    /// The step, its node not yet placed.
    pub step: ryo_language::FlowStepFact,
    /// The parser's id of its node.
    pub node: oxc_semantic::NodeId,
}

/// The position the projection wrote each parser node's element at, by node id; none for a node with no element of its own.
#[derive(Debug, Default)]
pub(super) struct NodePositions(pub Vec<Option<ryo_language::Position>>);
