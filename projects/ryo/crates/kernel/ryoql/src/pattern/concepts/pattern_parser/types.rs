//! Pure state and frame types used by the iterative structural RyoQL parser.

use crate::pattern::constants::Terminal;
use crate::pattern::schema::{AffixKind, ClauseOutputSpec, MatchHead, Polarity};
use crate::pattern::types::{
    ConstDefinition, MatchRule, NodeProperty, ParamDefinition, PatternAxis, PatternDefinition,
    PatternError, PatternLibrary, PatternPath, Quantifier, QueryProgram, StepDefinition,
    WrittenCompareBinding, WrittenComparePredicate, WrittenComparison, WrittenDistinctSpec,
    WrittenExtent, WrittenExtractColumn, WrittenOrBranches, WrittenPattern, WrittenValue,
};
use crate::query_tokens::schema::QueryCursor;
use crate::query_tokens::types::{ByteOffset, WordText};
use ryo_relations::table::types::Count;

/// Inputs bundled for one single-rule or full-program parse pass.
pub(in crate::pattern) struct ParseRequest<'a, 'i, T> {
    /// Cursor positioned at the start of the RyoQL source text.
    pub(in crate::pattern) cursor: QueryCursor<'i>,
    /// Shared lexical token reader.
    pub(in crate::pattern) tokens: &'a T,
    /// Imported declaration library.
    pub(in crate::pattern) library: &'a PatternLibrary,
}

/// Completed Stage-1 `MatchRule` parse outcome.
pub(in crate::pattern) struct RuleOutcome(pub(in crate::pattern) Result<MatchRule, PatternError>);

/// Completed multi-stage `QueryProgram` parse outcome.
pub(in crate::pattern) struct ProgramOutcome(
    pub(in crate::pattern) Result<QueryProgram, PatternError>,
);

/// Stateful token stream pairing a source cursor with the injected lexical token service.
pub(super) struct ParseStream<'a, 'i, T> {
    /// Current byte position within the query source.
    pub(super) cursor: QueryCursor<'i>,
    /// Shared lexical token reader.
    pub(super) tokens: &'a T,
}

/// Parsed projection binding and extent (`x`, `first(x)`, `span(x, y).span`).
pub(super) struct ParsedProjection {
    /// Emitted primary binding name.
    pub(super) emit: WordText,
    /// Relative range extent.
    pub(super) extent: WrittenExtent,
}

/// Whether the LHS of `in` / `not in` is a scalar or a tuple expression.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum SetOperandKind {
    /// Scalar LHS (`x.text in @SET`).
    Scalar,
    /// Tuple LHS (`(a, b) in @TABLE`).
    Tuple,
}

/// Outcome of probing a lexical affix property (`starts_with` / `ends_with`).
pub(super) enum AffixMatch {
    /// No affix keyword at the cursor.
    None,
    /// Parsed parameterized affix property awaiting ownership of the property name.
    Param {
        /// Operator spelling (`starts_with`, `not starts_with`, etc.).
        operator: WordText,
        /// Parameter identifier referenced on the RHS.
        param: WordText,
    },
    /// Parsed literal affix property.
    Parsed(NodeProperty),
}

/// Matched affix keyword and polarity before parsing its RHS.
pub(super) enum MatchedAffix {
    /// No affix keyword present.
    None,
    /// Matched keyword, direction, and polarity.
    Hit(Terminal, AffixKind, Polarity),
}

/// Matched compound predicate keyword and polarity before parsing its RHS.
pub(super) enum MatchedCompound {
    /// No compound predicate keyword matched.
    None,
    /// Matched keyword and polarity.
    Hit(Terminal, Polarity),
}

/// Argument grammar for one function call expression on the iterative value stack.
#[derive(Clone, Copy)]
pub(super) enum CallArgGrammar {
    /// General nested `WrittenValue` arguments.
    General,
    /// Bare capture names lowered to `(binding, "text")` (`between`, `leading_gap`, `trailing_gap`).
    BareText,
    /// Bare capture names lowered to `(binding, "span")` (`span`).
    BareSpan,
    /// First argument is bare `(binding, "text")`, subsequent arguments are kind literals (`ancestor_count`, `child_count`).
    KindMetric,
}

/// Pending enclosing construct on the iterative scalar expression parser stack.
pub(super) enum ValueFrame {
    /// Inside `(` before deciding between a grouped value `(e)` and a tuple `(e1, e2, ...)`.
    Paren,
    /// Accumulating tuple elements in the shared `arg_pool` starting at `start`.
    Tuple(Count),
    /// Accumulating arguments of a function call `name(args...)` in `arg_pool` starting at `start`.
    Call {
        /// Function name.
        name: WordText,
        /// Start index in `arg_pool` for this call's arguments.
        start: Count,
        /// Special bare-binding argument grammar for this call.
        grammar: CallArgGrammar,
    },
    /// Left-hand side of a `+` expression waiting for the next atom.
    Add(WrittenValue),
    /// Left-hand side of a `-` expression waiting for the next atom.
    Subtract(WrittenValue),
}

/// Next step in the iterative scalar expression parser.
pub(super) enum ValueStep {
    /// Parse the next atom or enter a grouped/tuple/call frame.
    Enter,
    /// Parse the next argument of the active `ValueFrame::Call` at stack top.
    EnterCallArg,
    /// Fold an atom into pending `+`/`-` operators or deliver a completed subexpression.
    AfterAtom(WrittenValue),
    /// Complete parsed scalar expression.
    Done(WrittenValue),
}

/// Explicit-stack scalar expression machine (zero call-stack recursion).
pub(super) struct ValueMachine<'r, 't, 'i, T> {
    /// Borrowed cursor and token stream.
    pub(super) stream: &'r mut ParseStream<'t, 'i, T>,
    /// Pending parent frames.
    pub(super) stack: Vec<ValueFrame>,
    /// Flat argument/tuple element pool indexed by frame start offsets.
    pub(super) arg_pool: Vec<WrittenValue>,
}

/// Parsed `<relation> (col1 = expr1, col2 = expr2, ...)` payload of an `extract` clause.
pub(super) struct ParsedExtractBody {
    /// Target relation name.
    pub(super) relation: WordText,
    /// Ordered projected columns.
    pub(super) columns: Vec<WrittenExtractColumn>,
}

/// Whether the active branch inside `(branch1 or branch2)` opened with `(`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum BranchParen {
    /// Plain conjunction branch.
    Open,
    /// Parenthesized conjunction branch `(c1 and c2)`.
    Wrapped,
}

/// Pending enclosing construct on the iterative Stage-2 `compare` predicate parser stack.
pub(super) enum PredFrame<'i> {
    /// Pending `and` left-hand side.
    And(WrittenComparePredicate),
    /// Pending `or` left-hand side.
    Or(WrittenComparePredicate),
    /// Inside `not exists (binding where <pred>)`.
    NotExists(WrittenCompareBinding),
    /// Inside `exists (binding where <pred>)`.
    Exists(WrittenCompareBinding),
    /// Inside `count (binding [distinct col] where <pred>) <op> <rhs>`.
    Count {
        /// Inner relation binding.
        binding: WrittenCompareBinding,
        /// All rows vs distinct column.
        distinct: WrittenDistinctSpec,
    },
    /// Speculative parenthesized predicate `(<pred>)` with backtrack cursor for tuple comparisons.
    Paren {
        /// Cursor positioned at the opening `(` in case this is a tuple comparison `(a, b) = ...`.
        saved: QueryCursor<'i>,
    },
}

/// Next transition in the iterative Stage-2 boolean predicate parser.
pub(super) enum PredStep {
    /// Parse the next predicate atom or open a nested quantifier/paren frame.
    Enter,
    /// Unwind stack frames to the nearest speculative `Paren` frame after an atom parse failure.
    UnwindToParen(ByteOffset),
    /// Fold a completed predicate into pending `and`/`or` or close an enclosing frame.
    AfterAtom(WrittenComparePredicate),
    /// Completed top-level predicate.
    Done(WrittenComparePredicate),
}

/// Whether a specialized predicate atom (`count` or `cyclic`) matched at the cursor.
pub(super) enum SpecialAtom {
    /// Matched and produced the next parser transition.
    Matched(PredStep),
    /// Neither `count(` nor `cyclic(` was present.
    Absent,
}

/// Explicit-stack Stage-2 boolean predicate machine (zero recursion).
pub(super) struct PredMachine<'r, 't, 'i, T> {
    /// Borrowed cursor and token stream.
    pub(super) stream: &'r mut ParseStream<'t, 'i, T>,
    /// Pending quantifier, paren, and boolean operator frames.
    pub(super) stack: Vec<PredFrame<'i>>,
}

/// Whether an edge was opened with `count(...)`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum EdgeCounting {
    /// Plain edge without `count(...)`.
    Plain,
    /// `count(...)` edge expecting a closing `)` and `> N` or `= N` suffix.
    Counted,
}

/// Whether a `field: contains <target>` shorthand wraps the target in a wildcard `Contains` step.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum FieldContainsWrap {
    /// Direct edge target.
    Direct,
    /// Wrap target inside an anonymous `_ { contains <target> }` node.
    Wrapped,
}

/// Which container on a parent `ShapeFrame` receives the next completed `PatternEdge`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum EdgeDestination {
    /// Primary `{ ... }` edge list.
    Primary,
    /// Disjunctive `| { ... }` alternative block at the given index in `edge_alternatives`.
    Alternative(Count),
    /// Trailing `within nearest <target>` edge (no block delimiter or `,` follows).
    WithinNearest,
}

/// Pending edge prefix awaiting its parsed `target` child shape.
pub(super) struct PendingEdge {
    /// Parsed edge axis.
    pub(super) axis: PatternAxis,
    /// Parsed edge path modifier.
    pub(super) through: PatternPath,
    /// Initial quantifier before any `count(...)` suffix update.
    pub(super) seal: Quantifier,
    /// Whether `count(...)` suffix parsing is required after `target`.
    pub(super) counting: EdgeCounting,
    /// Whether `field: contains` wrapping applies after `target`.
    pub(super) field_contains: FieldContainsWrap,
    /// Where on the owning `ShapeFrame` to append the finished edge.
    pub(super) destination: EdgeDestination,
}

/// Whether a `ShapeFrame` is waiting on a child target shape for an in-progress edge.
pub(super) enum PendingSlot {
    /// No child frame is currently active above this frame.
    Idle,
    /// Waiting for the child frame to yield the target of this edge.
    Edge(PendingEdge),
}

/// Open `WrittenPattern` frame on the explicit heap parse stack.
pub(super) struct ShapeFrame {
    /// Partially built pattern node.
    pub(super) pattern: WrittenPattern,
    /// Pending edge waiting for the child frame above this frame to finish.
    pub(super) pending: PendingSlot,
}

/// Next transition for the iterative pattern-shape parser state machine.
pub(super) enum ShapeStep {
    /// Parse the header of a new shape and push its frame onto the stack.
    EnterShape,
    /// Inspect `{ ... }` after the top frame's header.
    AfterHeader,
    /// Continue parsing inside an open `{ ... }` block after finishing one edge (`}` or `,`).
    AfterBlockEdge(EdgeDestination),
    /// After closing a `{ ... }` block, check for `| { ... }` alternatives.
    AfterBlockClose,
    /// Check for an optional `within nearest <target>` suffix.
    CheckWithin,
    /// Parse optional `where`, pop the completed frame, and deliver it to its parent (or return).
    FinishFrame,
}

/// Clause-level `where` comparisons and disjunctions produced alongside inline properties.
pub(super) struct WhereTail {
    /// Clause-level `where` conjunctions.
    pub(super) conditions: Vec<WrittenComparison>,
    /// Clause-level parenthesized `where (... or ...)` groups.
    pub(super) or_groups: Vec<WrittenOrBranches>,
}

/// Complete parsed shape together with any clause-level `where` conditions and disjunctions.
pub(super) struct ParsedShape {
    /// Root structural pattern.
    pub(super) pattern: WrittenPattern,
    /// Clause-level `where` conjunctions.
    pub(super) conditions: Vec<WrittenComparison>,
    /// Clause-level parenthesized `where (... or ...)` groups.
    pub(super) or_groups: Vec<WrittenOrBranches>,
}

/// Accumulated top-level `param`, `pattern`, `step`, and `const` declarations.
pub(super) struct ParsedDeclarations {
    /// Declared static query parameters.
    pub(super) params: Vec<ParamDefinition>,
    /// Lexically scoped pattern definitions.
    pub(super) patterns: Vec<PatternDefinition>,
    /// Lexically scoped wrapper steps.
    pub(super) steps: Vec<StepDefinition>,
    /// Lexically scoped constant string-set or tuple-table aliases.
    pub(super) consts: Vec<ConstDefinition>,
}

/// Parsed body of one `pattern`, `step`, or `const` declaration.
pub(super) enum ParsedDeclarationBody {
    /// Structural pattern definition.
    Pattern(PatternDefinition),
    /// Wrapper step definition.
    Step(StepDefinition),
    /// Constant value definition.
    Const(ConstDefinition),
}

/// Parsed Stage-1 `match` head together with its trailing `emit`, `exclude`, or `extract` specs.
pub(super) struct ParsedMatchOrExtract {
    /// Shared structural head.
    pub(super) head: MatchHead,
    /// One or more trailing outputs.
    pub(super) specs: Vec<ClauseOutputSpec>,
}
