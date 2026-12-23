//! Data borrowed or owned by a single rust-analyzer visit.
use crate::domain::labels::types::Precedence;
use crate::domain::syntax::types::Kind;
use ra_ap_syntax::SyntaxKind;
use ryo_language::SyntaxAcceptance;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::StreamTotals;
use ryo_language::walk::concepts::syntax_visit::schema::ChildKinds;
use ryo_language::{ChildOrdinal, KindBits};
use ryo_language::{Offset, Position};

/// A parser event and its segment-relative byte position.
#[derive(Clone, Copy)]
pub(super) struct Event {
    /// Enter and token events start here, exit events end here.
    pub(super) offset: Offset,
    /// The parser action.
    pub(super) step: Step,
}

/// Text and diagnostics stay in the input and writer respectively.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Step {
    /// Begin a node.
    Enter(SyntaxKind),
    /// A token, ending at the following event's offset.
    Token(SyntaxKind),
    /// Finish the current node.
    Exit,
}

/// One clean matches! argument and its offset in the file.
pub(super) struct MacroArgument {
    /// Original file offset.
    pub(super) base: Offset,
    /// Complete argument events.
    pub(super) events: Vec<Event>,
}

/// Syntax tree and the result of syntax recovery.
pub(super) struct ParsedRust {
    /// Live root.
    pub(super) events: Vec<Event>,
    /// A recovered tree is valid for the file but cannot supply a macro argument.
    pub(super) status: ParseStatus,
}

/// Whether an entry point needed diagnostics.
#[derive(PartialEq, Eq)]
pub(super) enum ParseStatus {
    /// Parsed without diagnostics.
    Clean,
    /// One or more diagnostics.
    Recovered,
}

/// Lookahead for constructs whose role or operator depends on a later token.
#[derive(Clone, Copy, Debug)]
pub(super) struct GrammarHeader {
    /// Direct child kind bits for structural edge selection.
    pub(super) kinds: ChildKinds,
    /// Operator kind, zero for a construct without one.
    pub(super) tag: KindBits,
    /// Total direct grammar children for last-child roles.
    pub(super) children: ChildOrdinal,
    /// Child count before a grammar separator, if present.
    pub(super) boundary: GrammarSeparator,
}

/// Resolve incoming roles on direct children.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum FieldDemand {
    /// No field tests.
    Ignore,
    /// Classify incoming edges.
    Resolve,
}

/// Open parent. Only active ancestors retain sibling state.
#[derive(Debug)]
pub(super) struct GrammarParent {
    /// Opening byte offset for annotation ownership.
    pub(super) start: Offset,
    /// Resolve child roles only when the consumer observes them.
    pub(super) fields: FieldDemand,
    /// Provider kind of the parent.
    pub(super) kind: Kind,
    /// Ordinal of the next delivered element, including requested token leaves.
    pub(super) ordinal: ChildOrdinal,
    /// Next non-trivia ordinal.
    pub(super) significant: ChildOrdinal,
    /// Sibling index of the next node.
    pub(super) next: ChildOrdinal,
    /// Whether an earlier child was a non-attribute node.
    pub(super) prior: Precedence,
    /// Whether an earlier child was a token tree.
    pub(super) trees: Precedence,
    /// Sparse lookahead for positional fields.
    pub(super) header: GrammarHeader,
}

/// Index into the file lookahead.
#[derive(Clone, Copy)]
pub(super) struct HeaderIndex(pub(super) usize);
/// Header index for one open contextual production.
#[derive(Clone, Copy)]
pub(super) struct GrammarPosition {
    /// Depth of this contextual production on the grammar stack.
    pub(super) depth: ChildOrdinal,
    /// Parser kind.
    pub(super) production: SyntaxKind,
    /// Position in the sparse lookahead.
    pub(super) index: HeaderIndex,
}
/// File-local parser buffers.
#[derive(Default)]
pub(super) struct GrammarScratch {
    /// Headers in source preorder.
    pub(super) heads: Vec<GrammarHeader>,
    /// Open contextual productions.
    pub(super) trace: Vec<GrammarPosition>,
    /// Open parents in delivery order.
    pub(super) stack: Vec<GrammarParent>,
}

/// Events observed before acceptance or a stream error.
pub(super) struct GrammarDelivery {
    /// Completion of the grammar.
    pub(super) result: Result<SyntaxAcceptance, WalkError>,
    /// Events consumed so far.
    pub(super) totals: StreamTotals,
}

/// Separator observed during lookahead for a grammar production.
#[derive(Clone, Copy, Debug)]
pub(super) enum GrammarSeparator {
    /// This production has no separator.
    Unseparated,
    /// First ordinal following the separator.
    At(ChildOrdinal),
}

/// Where a segment will be written.
#[derive(Clone, Copy)]
pub(super) enum SegmentHost {
    /// The source file.
    File,
    /// A macro invocation in the source.
    Macro(Position),
}
/// Rejected inputs to the macro argument parser.
#[derive(Debug)]
pub(super) enum MacroFailure {
    /// A missing event or invalid offset.
    Range,
    /// Invalid or incomplete argument syntax.
    Syntax,
}

/// Why a capture has no value for a requested property.
#[derive(Debug)]
pub(super) enum PropertyFailure {
    /// Malformed syntax or missing delimiters.
    Syntax,
    /// The requested property does not apply.
    Inapplicable,
    /// Value outside the numeric property domain.
    Number,
}
/// Numeric family of the captured literal.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum NumericForm {
    /// Integral literal.
    Integer,
    /// Floating-point literal or suffix.
    Float,
}
