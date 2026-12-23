//! Immutable shared decision graph. All offsets are local to this program.
use aho_corasick::dfa::DFA;
use regex::bytes::Regex;
use regex_syntax::{
    ParserBuilder,
    hir::{Look, literal::Extractor},
};
use rustc_hash::FxHashMap;
use ryo_language::walk::concepts::syntax_visit::schema::SyntaxDemand;
use ryo_language::{KindBits, SyntaxProperty, TokenDemand};
use ryo_plan::pattern_plan::types::{
    CaptureMode, MatchCondition, MatchExtent, MatchValue, Navigation, PolicyRequest, Seal, Wrapper,
};
use ryo_table::table::types::{Count, Position};
use std::collections::BTreeMap;
use std::ops::{Range, RangeInclusive};

/// Index of a shared continuation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct ContinuationId(pub(crate) usize);

/// Subscribers to one terminal binding, grouped in words of 64 rules.
#[derive(Clone, Debug, Default)]
pub(crate) struct RuleBitset(pub(crate) Vec<u64>);

/// Field and scope transition from the current node to a nested witness.
#[derive(Clone, Debug)]
pub(crate) struct Edge {
    /// Counter for an unconditional, unbound sibling or descendant kind set.
    pub(crate) counter: EdgeCounter,
    /// Intervening productions that mask this descendant subscription.
    pub(crate) stops: Vec<u32>,
    /// Target continuation.
    pub(crate) target: ContinuationId,
    /// Which events can witness this edge.
    pub(crate) axis: Navigation,
    /// Regular wrapper path.
    pub(crate) through: ChildPath,
    /// Number of captures carried by each witness.
    pub(crate) width: usize,
    /// Kind mask of targets and permitted wrappers.
    pub(crate) kinds: u64,
    /// Reduction at leave.
    pub(crate) seal: Seal,
}

/// An exact interval over the completed siblings in a single kind set.
#[derive(Clone, Debug)]
pub(crate) struct PriorCount {
    /// Index into the parent frame's counters.
    pub(crate) slot: usize,
    /// Counts satisfying the original seal.
    pub(crate) allowed: RangeInclusive<usize>,
}

/// Evidence available before opening the current production.
#[derive(Clone, Debug, Default)]
pub(crate) struct SiblingHistory {
    /// A single retained sibling can satisfy more than one edge.
    pub(crate) retained: usize,
    /// Unbound kind sets have exact counts, including for negative seals.
    pub(crate) counted: Vec<PriorCount>,
}

impl From<&[Edge]> for SiblingHistory {
    fn from(edges: &[Edge]) -> Self {
        let mut history = Self::default();
        for edge in edges.iter().filter(|edge| {
            matches!(
                edge.axis,
                Navigation::After | Navigation::Prev | Navigation::Prior | Navigation::Leading
            )
        }) {
            let allowed = match edge.seal {
                Seal::Exists | Seal::First | Seal::Last => 1..=usize::MAX,
                Seal::MoreThan(bound) => usize::from(bound).saturating_add(1)..=usize::MAX,
                Seal::Count(bound) => usize::from(bound)..=usize::from(bound),
                Seal::Absent => 0..=0,
            };
            if let EdgeCounter::Slot(slot) = edge.counter {
                history.counted.push(PriorCount { slot, allowed });
            } else {
                history.retained = history.retained.max(*allowed.start());
            }
        }
        history
    }
}

/// How far to retain a successful witness.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Retention {
    /// Terminal with no subscribers.
    Terminal,
    /// Deliver to the current enclosing scope.
    Scope,
    /// Retain for following siblings as well.
    Siblings,
}

/// First event at which a state can accumulate evidence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ReductionStart {
    /// Entry activates sibling history, wrapper paths or subscriptions.
    Entry,
    /// A direct witness is necessary for the reduction to succeed.
    Child,
}

/// The residual checks for one sharing class.
#[derive(Clone, Debug)]
pub(crate) struct Continuation {
    /// Can observe lexical events.
    pub(crate) lexical: TokenDemand,
    /// Register shared by states whose kind domains are disjoint.
    pub(crate) register: usize,
    /// Dispatch kinds for determining the nearest enclosing production.
    pub(crate) kinds: Vec<u32>,
    /// Whether this terminal waits for an enclosing or following close.
    pub(crate) delayed: MatchSettlement,
    /// Necessary direct children whose entire kind domain maps to one bit.
    pub(crate) required_kinds: u64,
    /// No reductions are needed until a direct child succeeds.
    pub(crate) reduction: ReductionStart,
    /// Completed sibling requirements at entry.
    pub(crate) history: SiblingHistory,
    /// Required and forbidden patterns over the selected slice.
    pub(crate) required: Vec<Regex>,
    /// Patterns which exclude the node.
    pub(crate) forbidden: Vec<Regex>,
    /// Optional byte projection.
    pub(crate) projection: CaptureRange,
    /// Lexical subset of the direct and sibling routes, independent of node collisions.
    pub(crate) tokens: TokenRoutes,
    /// A direct transition can observe the next child.
    pub(crate) children: u64,
    /// Edge slots that install descendant subscriptions.
    pub(crate) descendant_slots: Vec<usize>,
    /// Child windows.
    pub(crate) edges: Vec<Edge>,
    /// Number of captures in a complete binding.
    pub(crate) width: usize,
    /// Which binding to deliver.
    pub(crate) bind: CaptureMode,
    /// Whether any consumer can start this state outside a child path.
    pub(crate) independent: StartMode,
    /// Lifetime of a completed witness.
    pub(crate) retention: Retention,
    /// Optional start line.
    pub(crate) line: LineFilter,
    /// Match the first non-whitespace element on a line.
    pub(crate) line_head: SyntaxDemand,
    /// Backward sibling demand for direct child transitions.
    pub(crate) peers: Vec<(u64, ContinuationId)>,
    /// Exact spelling for productions that also require child reductions.
    pub(crate) source: SourceFilter,
    /// Terminal subscribers.
    pub(crate) emit: Vec<DispatchWord>,
}

/// Nonempty intersection word in a kind or tag branch.
#[derive(Clone, Debug)]
pub(crate) struct DispatchWord {
    /// Offset in the enabled-state bitset.
    pub(crate) index: usize,
    /// States accepting this kind and operator.
    pub(crate) bits: u64,
}

/// Child transition with its activation dependency. Unconditional routes
/// belong to independent arms deferred until a direct witness arrives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Route {
    /// A state that must be active on the parent.
    pub(crate) owner: RouteOwner,
    /// Incoming field requirement.
    pub(crate) axis: Navigation,
    /// State enabled on this child.
    pub(crate) target: ContinuationId,
    /// Slot to forward when the child is a transparent wrapper.
    pub(crate) wrapper: Forwarding,
}

/// Two independent necessary conditions for a lexical transition.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct TokenRoutes {
    /// Incoming kind modulo the dispatch word size.
    pub(crate) kinds: u64,
    /// Possible complete spellings among the active routes.
    pub(crate) spellings: u64,
}

/// One bit per spelling bucket. Collisions are resolved by the exact switch.
#[derive(Clone, Copy, Debug)]
pub(crate) struct SpellingBucket(pub(crate) u64);
impl From<&[u8]> for SpellingBucket {
    fn from(bytes: &[u8]) -> Self {
        let first = bytes.first().copied().unwrap_or(0);
        Self(1 << ((usize::from(first) ^ bytes.len().wrapping_mul(17)) % 64))
    }
}

impl TryFrom<&Continuation> for SpellingBucket {
    type Error = ScheduleError;

    fn try_from(code: &Continuation) -> Result<Self, Self::Error> {
        if let SourceFilter::Exact(text) = &code.source {
            return Ok(Self::from(text.as_slice()));
        }
        let mut mask = u64::MAX;
        for pattern in &code.required {
            let hir = ParserBuilder::new()
                .utf8(false)
                .build()
                .parse(pattern.as_str())
                .map_err(|_error| ScheduleError::InvalidExpression)?;
            let looks = hir.properties().look_set_prefix();
            if looks.contains(Look::Start) && hir.properties().look_set_suffix().contains(Look::End)
            {
                let literals = Extractor::new().extract(&hir);
                if literals.is_exact()
                    && let Some(words) = literals.literals()
                {
                    mask &= words
                        .iter()
                        .fold(0, |bits, word| bits | Self::from(word.as_bytes()).0);
                }
            }
        }
        Ok(Self(mask))
    }
}

/// Operator dispatch at entry.
#[derive(Clone, Debug, Default)]
pub(crate) struct TagSwitch {
    /// Kinds reachable independently of the parent.
    pub(crate) starts: Vec<ContinuationId>,
    /// Kind and state pairs enabled only inside a particular scope.
    pub(crate) scopes: Vec<(usize, ContinuationId)>,
    /// Productions requiring direct-child lookahead.
    pub(crate) lookahead: SyntaxDemand,
    /// Kinds whose children carry field constraints.
    pub(crate) fields: SyntaxDemand,
    /// Can this grammar kind denote a token or trivia?
    pub(crate) token: SyntaxDemand,
    /// Local tests reached without an incoming path.
    pub(crate) standalone: Vec<ContinuationId>,
    /// Local tests reached only through incoming transitions.
    pub(crate) local: RuleBitset,
    /// Exact local states keyed by their entire spelling.
    pub(crate) spelling: FxHashMap<Vec<u8>, Vec<ContinuationId>>,
    /// Possible spelling lengths modulo 64.
    pub(crate) lengths: u64,
    /// Sibling counters advanced at close.
    pub(crate) preceding: Vec<usize>,
    /// Preorder counters advanced at entry.
    pub(crate) nested: Vec<usize>,
    /// Smallest sibling history necessary to observe this leaf kind.
    pub(crate) minimum_history: usize,
    /// Exact incoming child transitions independent of local reductions.
    pub(crate) triggered: Vec<usize>,
    /// Admissible spelling buckets by direct transition group.
    pub(crate) spellings: Vec<u64>,
    /// Interned child routes. Group zero is empty.
    pub(crate) routes: Vec<Route>,
    /// Bounds of each unique child route list in the flat store.
    pub(crate) ranges: Vec<Range<usize>>,
    /// Direct reductions receiving their first and subsequent successful witnesses.
    pub(crate) receivers: Vec<Vec<(ContinuationId, usize, RouteOwner)>>,
    /// One-based receiver group number by completed state.
    pub(crate) groups: Vec<u32>,
    /// Child transitions grouped by mandatory child kinds.
    pub(crate) demands: Vec<ContinuationId>,
    /// Union of child transitions of these roots.
    pub(crate) triggers: u64,
    /// Unconstrained independent arms, intersected once at compile time.
    pub(crate) roots: Vec<DispatchWord>,
    /// Unconstrained arms.
    pub(crate) any: Vec<DispatchWord>,
    /// Provider tags.
    pub(crate) exact: BTreeMap<u16, Vec<DispatchWord>>,
}

/// Dense provider kind dispatch.
#[derive(Clone, Debug, Default)]
pub(crate) struct KindSwitch(pub(crate) Vec<TagSwitch>);

/// Direct lookahead and continuations reachable strictly below one production.
#[derive(Clone, Debug)]
pub(crate) struct Subtree {
    /// Direct grammar bounds, including lexical events.
    pub(crate) children: u64,
    /// Indexed demands that could start at a descendant.
    pub(crate) states: Vec<DispatchWord>,
}

/// Shared pack, executable without a relational plan or syntax tree.
#[derive(Clone, Debug, Default)]
pub struct AnchorProgram {
    /// Missing entries have unrestricted grammar reachability.
    pub(crate) subtrees: Vec<GrammarBounds>,
    /// Lexical kinds modulo the transition word size.
    pub(crate) tokens: u64,
    /// State closure of each terminal subscriber.
    pub(crate) dependencies: Vec<Vec<DispatchWord>>,
    /// States demanding lexical coordinates.
    pub(crate) lexical: RuleBitset,
    /// Counters shared by edges observing the same kinds.
    pub(crate) counters: Vec<(Navigation, ContinuationId)>,
    /// Maximum reduction count of one state.
    pub(crate) reduction_width: usize,
    /// States that need no parent subscription.
    pub(crate) independent: RuleBitset,
    /// A single overlapping search for every arm's literal clauses.
    pub(crate) search: LiteralSearch,
    /// Unique spellings in pattern id order during compilation.
    pub(crate) literals: Vec<Vec<u8>>,
    /// Number of indexed kinds with descendant requests.
    pub(crate) descendant_limit: usize,
    /// Number of indexed kinds with scoped targets.
    pub(crate) scoped_limit: usize,
    /// Upper bound of scope opener indices.
    pub(crate) scope_limit: usize,
    /// Upper bound of deferred branch indices.
    pub(crate) demand_limit: usize,
    /// Entry decisions.
    pub(crate) enter: KindSwitch,
    /// Continuations indexed by their canonical state.
    pub(crate) code: Vec<Continuation>,
    /// Suppression requests in rule order.
    pub(crate) flows: Vec<CandidateFlow>,
    /// Shared grammar for all comment policies in this pack.
    pub(crate) comments: CommentSyntax,
    /// Whether start-line tests require a line counter.
    pub(crate) lines: SyntaxDemand,
}

/// A projected node in the caller's borrowed file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BoundCandidate {
    /// Output rule ordinal.
    pub rule: usize,
    /// Preorder identity.
    pub id: u32,
    /// First byte.
    pub start: u32,
    /// Exclusive end.
    pub end: u32,
}

/// A condition which cannot be scheduled on a balanced source.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScheduleError {
    /// Malformed expression or missing capture group.
    InvalidExpression,
    /// The selected grammar cannot supply this contextual column.
    UnsupportedProperty(SyntaxProperty),
    /// Conflicting source tests.
    ConflictingTests,
    /// An ancestor test requires information only available after it closes.
    OpenAncestor,
    /// A wrapper or scope combination has no valid bound transition.
    InvalidPath,
}

/// Compiled once for the entire pack.
#[derive(Clone, Debug)]
pub(crate) struct CommentGrammar {
    /// Named action and list captures.
    pub(crate) directive: Regex,
    /// Named entry capture.
    pub(crate) entry: Regex,
}

/// Two capture slots related by binding identity.
#[derive(Clone, Copy, Debug)]
pub(crate) struct BindingPair {
    /// Left operand.
    pub(crate) left: Count,
    /// Right operand.
    pub(crate) right: Count,
}

/// One subscriber's operations on a surviving match.
#[derive(Clone, Debug)]
pub(crate) struct CandidateFlow {
    /// Conjunction of disjunctions of necessary source pattern ids.
    pub(crate) clauses: Vec<Vec<usize>>,
    /// Rule owning this projection.
    pub(crate) rule: usize,
    /// Output interval.
    pub(crate) extent: MatchExtent,
    /// Tests independent of all captures.
    pub(crate) file: Vec<Guard>,
    /// Pairs whose unexpanded captures must denote the same binding.
    pub(crate) same_binding: Vec<BindingPair>,
    /// Tests independent of catalog facts and expansion.
    pub(crate) early: Vec<Guard>,
    /// A collection can project subranges of an original capture.
    pub(crate) collection: RowExpansion,
    /// This flow needs grouped witnesses.
    pub(crate) aggregate: WindowGrouping,
    /// Typed tests over captured inputs.
    pub(crate) conditions: Vec<Guard>,
    /// Optional suppression demand.
    pub(crate) suppression: PublicationPolicy,

    /// Reads that require the original parser context.
    pub(crate) contextual: Vec<CatalogRead>,
}

/// A catalog property requested for one operand.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CatalogRead {
    /// Binding in the candidate tuple.
    pub(crate) slot: Count,
    /// Closed provider property.
    pub(crate) property: SyntaxProperty,
}

/// Pattern compilation is independent of the number of input files.
#[derive(Clone, Debug)]
pub(crate) struct Guard {
    /// Unique reads required by this test.
    pub(crate) reads: Vec<CatalogRead>,
    /// Typed comparison.
    pub(crate) condition: MatchCondition,
    /// Compiled expression for regex comparisons.
    pub(crate) pattern: GuardPattern,
}

/// A captured range in source coordinates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Capture {
    /// Position among the witnesses for this field.
    pub field_index: Position,
    /// Slot in the compiled terminal.
    pub slot: Count,
    /// Preorder identity.
    pub id: u32,
    /// Inclusive start.
    pub start: u32,
    /// Exclusive end.
    pub end: u32,
}

/// A complete set of correlated ranges, prior to candidate evaluation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AnchorHit {
    /// Terminal subscriber.
    pub rule: usize,
    /// Captures in dense slot order.
    pub bindings: Vec<Capture>,
}

/// Canonical pack spelling in a comment list.
type DirectiveName = Box<str>;

/// Compiled evidence consumed by an edge.
#[derive(Clone, Copy, Debug)]
pub(crate) enum EdgeCounter {
    /// Inspect each qualifying child.
    Witnesses,
    /// Read the shared count.
    Slot(usize),
}
/// Grammar path to a subscribed child.
#[derive(Clone, Copy, Debug)]
pub(crate) enum ChildPath {
    /// Match immediate children.
    Direct,
    /// Repeat this wrapper before matching.
    Through(Wrapper),
}
/// Earliest phase at which a match can be reported.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MatchSettlement {
    /// Complete at this node.
    Local,
    /// Wait for adjacent or enclosing evidence.
    Enclosing,
}
/// Byte range contributed by a capture.
#[derive(Clone, Debug)]
pub(crate) enum CaptureRange {
    /// Use the entire node.
    Whole,
    /// Keep the single required group.
    Group(Regex),
}
/// Source of activation for a continuation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StartMode {
    /// An incoming edge is required.
    Dependent,
    /// A root or ancestor subscriber also uses the state.
    Independent,
}
/// Start line constraint.
#[derive(Clone, Copy, Debug)]
pub(crate) enum LineFilter {
    /// Admit any line.
    Any,
    /// Require this one-based line number.
    Exact(Count),
}
/// Byte comparison at a node boundary.
#[derive(Clone, Debug)]
pub(crate) enum SourceFilter {
    /// No spelling constraint.
    Any,
    /// Only the specified bytes qualify.
    Exact(Vec<u8>),
}
/// Activation required on the parent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RouteOwner {
    /// Activate on first qualifying witness.
    Child,
    /// The parent already opened this register.
    Register(usize),
}
/// Subscription installed by a route.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Forwarding {
    /// No repeated wrapper.
    Direct,
    /// Repeat this edge through its designated field.
    Repeat(usize, Wrapper),
}
/// Static grammar information for one kind.
#[derive(Clone, Debug)]
pub(crate) enum GrammarBounds {
    /// Descendant kinds are unrestricted.
    Unrestricted,
    /// A closed set of descendant kinds.
    Known(Subtree),
}
/// Pack-wide search for required literals.
#[derive(Clone, Debug, Default)]
pub(crate) enum LiteralSearch {
    /// No clauses require a spelling.
    #[default]
    Unconstrained,
    /// Scan all spellings together.
    Scan(Box<DFA>),
}
/// Grammar shared by subscribers to comment directives.
#[derive(Clone, Debug, Default)]
pub(crate) enum CommentSyntax {
    /// No comment directives are consulted.
    #[default]
    Unused,
    /// Parse directives with these compiled expressions.
    Parse(CommentGrammar),
}
/// Number of output rows per input tuple.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RowExpansion {
    /// Preserve one correlated input.
    Single,
    /// Expand projected elements.
    Collection,
}
/// Scope for aggregate evaluation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WindowGrouping {
    /// Test each row independently.
    Row,
    /// Partition rows by projection identity.
    Window,
}
/// Exactly one policy governs each emitted row.
#[derive(Clone, Debug)]
pub(crate) enum PublicationPolicy {
    /// Publish without consulting policy data.
    Unconditional,
    /// Test the declared language policy.
    Suppress(PolicyRequest),
    /// Process directives for the named rule.
    Comments(DirectiveName),
}
/// Operation for a compiled comparison.
#[derive(Clone, Debug)]
pub(crate) enum GuardPattern {
    /// Compare typed operands.
    Scalar,
    /// Compare bytes against a compiled pattern.
    Regex(Regex),
}
/// Operator dispatch for one production.
#[derive(Clone, Copy)]
pub(super) enum TagSelection<'a> {
    /// No operator qualifier.
    Any,
    /// Install only the selected operators.
    Exact(&'a [KindBits]),
}
/// Where a positive parent predicate can start.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ParentScope {
    /// No positive direct parent condition.
    Unrestricted,
    /// Start under this parent.
    Required(ContinuationId),
}
/// Root subscription and its enclosing scope.
pub(super) enum RootSchedule<'a> {
    /// Start at any matching kind.
    Global,
    /// Start the state and its preceding siblings under this scope.
    Scoped(&'a Continuation),
    /// Only preceding siblings are needed in this scope.
    Peers(&'a Continuation),
}

/// Source of the necessary literal constraint.
#[derive(PartialEq, Eq, Copy, Clone)]
pub(super) enum LiteralOrigin {
    /// A single-node match already indexes this spelling.
    Local,
    /// The enclosing match also requires this spelling.
    Nested,
}

/// All relevant evidence can be acquired starting at the first matching child.
impl From<&[Edge]> for ReductionStart {
    fn from(edges: &[Edge]) -> Self {
        if edges.iter().all(|edge| {
            matches!(edge.through, ChildPath::Direct)
                && matches!(
                    edge.axis,
                    Navigation::Child
                        | Navigation::Field(_)
                        | Navigation::Parent
                        | Navigation::Ancestor
                        | Navigation::Nearest
                )
        }) && edges.iter().any(|edge| {
            matches!(edge.axis, Navigation::Child | Navigation::Field(_))
                && matches!(
                    edge.seal,
                    Seal::Exists | Seal::First | Seal::Last | Seal::MoreThan(_)
                )
        }) {
            ReductionStart::Child
        } else {
            ReductionStart::Entry
        }
    }
}

/// A positive parent edge starts only on direct children of a live owner.
impl From<&Continuation> for ParentScope {
    fn from(state: &Continuation) -> Self {
        state
            .edges
            .iter()
            .find(|edge| {
                edge.axis == Navigation::Parent
                    && matches!(
                        edge.seal,
                        Seal::Exists | Seal::First | Seal::Last | Seal::MoreThan(_)
                    )
            })
            .map_or(ParentScope::Unrestricted, |edge| {
                ParentScope::Required(edge.target)
            })
    }
}

/// A collection replaces its owner with a sequence of projected coordinates.
impl From<&CatalogRead> for RowExpansion {
    fn from(read: &CatalogRead) -> Self {
        if matches!(
            read.property,
            SyntaxProperty::FlowPath
                | SyntaxProperty::BindingTarget
                | SyntaxProperty::DecorationItem
                | SyntaxProperty::PatternCharacter
                | SyntaxProperty::PatternReference
                | SyntaxProperty::PatternIssue
                | SyntaxProperty::PatternSequence
                | SyntaxProperty::BindingDeclaration
                | SyntaxProperty::PatternClass
        ) {
            RowExpansion::Collection
        } else {
            RowExpansion::Single
        }
    }
}

/// Delay only reductions guaranteed to need a direct witness.
impl From<(&AnchorProgram, &Continuation, ContinuationId)> for ReductionStart {
    fn from(
        (program, state, ContinuationId(id)): (&AnchorProgram, &Continuation, ContinuationId),
    ) -> Self {
        // A required direct edge cannot succeed on an empty child stream.
        // Sibling and descendant listeners must already exist at entry.
        if program
            .independent
            .0
            .get(id / 64)
            .is_some_and(|word| word & (1 << (id % 64)) != 0)
            && state.retention == Retention::Terminal
            && state.reduction == ReductionStart::Child
        {
            ReductionStart::Child
        } else {
            ReductionStart::Entry
        }
    }
}
impl From<&[Edge]> for MatchSettlement {
    fn from(edges: &[Edge]) -> Self {
        if edges.iter().any(|edge| {
            matches!(
                edge.axis,
                Navigation::Parent
                    | Navigation::Nearest
                    | Navigation::Ancestor
                    | Navigation::Before
                    | Navigation::Next
            )
        }) {
            Self::Enclosing
        } else {
            Self::Local
        }
    }
}
impl From<&[Guard]> for WindowGrouping {
    fn from(conditions: &[Guard]) -> Self {
        if conditions.iter().any(|guard| {
            matches!(
                guard.condition.left,
                MatchValue::Maximum(_) | MatchValue::DistinctCount(_) | MatchValue::SameSet(..)
            )
        }) {
            Self::Window
        } else {
            Self::Row
        }
    }
}
impl From<(usize, ChildPath)> for Forwarding {
    fn from((slot, path): (usize, ChildPath)) -> Self {
        match path {
            ChildPath::Direct => Forwarding::Direct,
            ChildPath::Through(step) => Forwarding::Repeat(slot, step),
        }
    }
}
