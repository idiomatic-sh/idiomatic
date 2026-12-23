//! Worker storage and visit-local Oxc coordinates.
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use core::fmt::{Debug, Formatter, Result as FmtResult};
use oxc_allocator::Allocator;

use oxc_ast::AstKind;
use oxc_ast::ast::Program;
use oxc_span::Span;
use ryo_language::{ChildOrdinal, NameText, Offset, Position};

/// Unlexed source between parser tokens.
#[derive(Clone, Copy, Debug)]
pub(super) struct OxcGap {
    /// Consecutive whitespace or recovery bytes.
    pub(super) span: Span,
    /// The category assigned to the whole gap.
    pub(super) extra: Extra,
}

/// Lexical interpretation of the bytes between a node's children.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Context {
    /// Use the parser category.
    Ordinary,
    /// A name may use a reserved word.
    Identifier,
    /// Element and attribute names.
    JsxName,
    /// Quoted attribute contents.
    JsxString,
    /// The import options keyword.
    ImportOptions,
}

/// A contiguous interval of source owned by one node, independent of the token count.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Ownership {
    /// Exclusive byte boundary.
    pub(crate) end: Offset,
    /// Absolute position assigned on entry.
    pub(crate) parent: Position,
    /// Node siblings preceding this interval.
    pub(crate) preceding_nodes: ChildOrdinal,
    /// Grammar treatment of contained tokens.
    pub(crate) context: Context,
}

/// Active ancestor during the visitor callbacks.
#[derive(Clone, Copy, Debug)]
pub(crate) struct OxcAncestor {
    /// Normalized grammar node.
    pub(crate) kind: Node,
    /// Open interval and sibling count.
    pub(crate) owner: Ownership,
}

/// Borrowed identities in writer order. Oxc assigns their IDs only when analysis starts.
pub(super) struct LiveProgram<'ast> {
    /// Original syntax and source allocated for this visit.
    pub(super) program: &'ast Program<'ast>,
    /// Synthetic `ESTree` nodes have no Oxc identity.
    pub(super) native: Vec<Production<'ast>>,
    /// Worker storage for the inverse mapping from semantic ID to writer position.
    pub(super) positions: &'ast mut Vec<NodeProjection>,
}

/// Parser allocations retained by one worker.
#[derive(Default)]
pub(crate) struct OxcBuffers {
    /// Parser storage retained between normal files.
    pub(crate) allocator: Allocator,
    /// Unclosed ancestors, in root order.
    pub(crate) open: Vec<OxcAncestor>,
    /// Consecutive ranges between child nodes in source order.
    pub(crate) owners: Vec<Ownership>,
    /// Numbered position of each visible Oxc semantic node.
    pub(crate) positions: Vec<NodeProjection>,
    /// Token siblings already projected for each parent.
    pub(crate) token_counts: Vec<ChildOrdinal>,
}

impl Debug for OxcBuffers {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(OxcBuffers))
            .field(
                super::constants::DEBUG_FIELD_ALLOCATOR_CAPACITY,
                &self.allocator.capacity(),
            )
            .finish_non_exhaustive()
    }
}

/// Whether a `RegExp(...)` constructor call resolves to the global binding or a shadowed local.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PatternOrigin {
    /// Unbound in file scope: refers to the global `RegExp` constructor.
    Global,
    /// Bound locally in file scope: checked only when refused.
    Local,
}

/// An element that may carry a regular-expression pattern: a pattern literal, or the string a call of `RegExp` takes first.
#[derive(Clone, Debug)]
pub(super) struct Carrier<'a> {
    /// The carrier's position in `FileColumns`.
    pub host: Position,
    /// The carrier's extent.
    pub span: Span,
    /// How the source writes the pattern.
    pub form: PatternForm<'a>,
}

/// How the source writes a pattern.
#[derive(Clone, Copy, Debug)]
pub(super) enum PatternForm<'a> {
    /// Between the slashes of a pattern literal, at this extent.
    Literal(Span, Span),
    /// As a string literal, the first argument of a call of `RegExp` with resolved global/local origin.
    Constructor(PatternOrigin, PatternFlags<'a>),
    /// Not at all: the first argument of a call of `RegExp` is no string, and the carrier is the string its second argument is.
    Flags(PatternFlags<'a>),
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
    /// As a string literal at this extent, with decoded text borrowed from `FileColumns`.
    Quoted(Span, NameText<'a>),
    /// Not at all: the call takes no second argument.
    Absent,
    /// As an argument the source does not settle.
    Unknown,
}

/// Origin of a production in the grammar traversal.
#[derive(Clone, Copy)]
pub(super) enum Production<'a> {
    /// A synthesized wrapper or identifier with no Oxc node.
    Synthetic,
    /// A source production with native identity.
    Native(AstKind<'a>),
}

/// Projection of a semantic node into the emitted syntax.
#[derive(Clone, Copy)]
pub(crate) enum NodeProjection {
    /// No syntax node was emitted.
    Omitted,
    /// Position in the file projection.
    Written(Position),
}
/// A different semantic node with the same span can still satisfy a read.
pub(super) enum FactMiss {
    /// This property does not apply to the node.
    Property,
    /// No stable declaration or initializer exists.
    Binding,
    /// The expression is not a static string.
    Dynamic,
    /// No valid regular expression carrier exists.
    Pattern,
    /// The block has no requested fact.
    Block,
}

/// A transparent parser wrapper emits no grammar event of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum NodeMapping {
    /// Only the children are observable.
    Transparent,
    /// Emit this grammar node.
    Emit(Node),
}

/// Source coordinates for a pattern, flags or diagnostic.
#[derive(Clone, Copy, Debug)]
pub(super) enum PatternLocation {
    /// The source spells this part.
    Written(Span),
    /// No source range is available.
    Unwritten,
}
