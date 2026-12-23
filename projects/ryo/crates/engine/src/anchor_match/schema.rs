//! State scoped to currently open grammar nodes.
use crate::pack_compile::schema::{
    AnchorHit, AnchorProgram, Capture, Continuation, ContinuationId, DispatchWord, Guard,
    SiblingHistory, TokenRoutes,
};
use instrumentation::MeasurementCount;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_visit::schema::SyntaxNode;
use ryo_plan::pattern_plan::types::Wrapper;

use ryo_language::walk::concepts::syntax_stream::schema::{
    ExpressionKey, FloatPrecision, SyntaxValue,
};
use ryo_language::walk::concepts::syntax_visit::schema::SyntaxDemand;
use ryo_language::{NameText, SyntaxProperty};
use ryo_table::table::types::Count;
use std::borrow::Cow;
use std::cell::OnceCell;
use std::ops::Range;
/// A reduction scoped to one edge of a continuation.
#[derive(Default, Debug)]
pub(super) struct Witnesses {
    /// Matched elements, including witnesses without projected slots.
    pub(super) count: usize,
    /// Candidate slots carried through this edge.
    pub(super) slots: Vec<Capture>,
    /// The nearest enclosing production has closed.
    pub(super) phase: ScopePhase,
    /// Id selected by the first or last seal.
    pub(super) selected: WitnessPosition,
}

/// Active continuation and its local counters.
#[derive(Debug)]
pub(super) struct LiveMatch {
    /// Compiled program counter.
    pub(super) state: ContinuationId,
    /// One reduction per nested pattern.
    pub(super) edges: Vec<Witnesses>,
}

/// Sibling evidence is final when the next element starts.
#[derive(PartialEq, Eq)]
pub(super) enum HistoryDecision {
    /// All counter seals and the minimum retained length are satisfied.
    Admit,
    /// At least one required sibling condition is impossible.
    Reject,
}

impl From<(&[AnchorFrame], &SiblingHistory)> for HistoryDecision {
    /// Test the parent counters before allocating any reductions.
    #[inline]
    fn from((stack, demand): (&[AnchorFrame], &SiblingHistory)) -> HistoryDecision {
        let parent = stack.last();
        if demand.retained > parent.map_or(0, |frame| frame.previous.len())
            || demand.counted.iter().any(|test| {
                let count = parent.and_then(|frame| frame.preceding.get(test.slot));
                !test.allowed.contains(count.unwrap_or(&0))
            })
        {
            Self::Reject
        } else {
            Self::Admit
        }
    }
}

/// Stack frame for an open production.
#[derive(Debug)]
pub(super) struct AnchorFrame {
    /// Source position, field and grammar decisions.
    pub(super) node: SyntaxNode,
    /// Line at entry.
    pub(super) line: Count,
    /// Lexical subscriptions before this scope opened.
    pub(super) lexical: u64,
    /// First descendant subscription installed by this scope.
    pub(super) mark: usize,
    /// Depth of unobserved scopes immediately above this frame.
    pub(super) gap: usize,
    /// Available direct kinds supplied by grammar lookahead.
    pub(super) available: u64,
    /// Lexical transitions contributed by active states on this frame.
    pub(super) tokens: TokenRoutes,
    /// Direct child transitions can start here.
    pub(super) children: u64,
    /// Inherited transitions through consecutive wrappers only.
    pub(super) inherited: Vec<Subscription>,

    /// Counts of preceding direct children by compiled kind set.
    pub(super) preceding: Vec<usize>,
    /// One-based head of the selected word chain at entry.
    pub(super) head: usize,
    /// Unique opening event, including across worker reuse.
    pub(super) generation: usize,

    /// Local subscription words retained until the complete spelling is known.
    pub(super) words: Vec<(usize, u64, usize)>,
    /// Sparse state directory. Each entry stores its opening event and reduction index.
    pub(super) positions: Vec<(usize, usize)>,
    /// Flat storage for preceding sibling captures at this depth.
    pub(super) history: Vec<Capture>,
    /// Independent reductions materialized by a completed direct witness.
    pub(super) witnessed: Vec<LiveMatch>,
    /// Viable continuations.
    pub(super) live: Vec<LiveMatch>,
    /// Only preceding siblings requested by an after edge.
    pub(super) previous: Vec<MatchedSibling>,
    /// Descendant terminals awaiting this closing event.
    pub(super) pending: Vec<WaitingMatch>,
}

/// Only siblings selected by an explicit backward edge.
#[derive(Debug)]
pub(super) struct MatchedSibling {
    /// Matching continuation.
    pub(super) state: ContinuationId,
    /// Source position.
    pub(super) node: SyntaxNode,
    /// Projected ranges in the owning frame's history.
    pub(super) bindings: Range<usize>,
}

/// A locally successful terminal whose enclosing scope has yet to close.
#[derive(Debug)]
pub(super) struct WaitingMatch {
    /// Original element.
    pub(super) node: SyntaxNode,
    /// Immediate parent identity for following-sibling evidence.
    pub(super) parent: usize,
    /// Deferred edge counters.
    pub(super) active: LiveMatch,
    /// Local captures.
    pub(super) bindings: Vec<Capture>,
}

/// Address of a reduction on the open stack. Live entries stay ordered until leave.
#[derive(Clone, Copy, Debug)]
pub(super) struct Subscription {
    /// Depth of the owning frame.
    pub(super) depth: usize,
    /// Owner's active state slot.
    pub(super) active: usize,
    /// Reduction slot.
    pub(super) edge: usize,
    /// Target kind mask including wrappers.
    pub(super) kinds: u64,
    /// Requested target.
    pub(super) state: ContinuationId,
    /// Repeated wrapper, absent for descendants.
    pub(super) wrapper: SubscriptionPath,
}

/// Mutable state of one traversal.
#[derive(Debug)]
pub(super) struct AnchorTraversal<'a> {
    /// File totals survive arena recycling.
    pub(super) totals: AnchorMatchTotals,
    /// Path and lazy line coordinates.
    pub(super) file: &'a FileCoordinates<'a>,
    /// Immutable machine.
    pub(super) program: &'a AnchorProgram,
    /// Source bytes retained by the caller.
    pub(super) source: ByteSlice<'a>,
    /// Direct kind signature for the next opening production.
    pub(super) available: u64,
    /// Depth of consecutive events with no active transition.
    pub(super) ignored_depth: usize,
    /// Reusable state owned by this visit.
    pub(super) arena: Arena,
    /// Emitted node slots.
    pub(super) emitted: Vec<AnchorHit>,
    /// Number of live frames in the reusable stack.
    pub(super) depth: usize,
    /// Last byte counted for line tests.
    pub(super) scanned: u32,
    /// Running one-based line.
    pub(super) line: Count,
    /// First protocol error. No output can escape a failed visit.
    pub(super) status: Result<(), WalkError>,
}

/// All allocations surviving a completed visit. Only open scopes occupy slots.
#[derive(Default, Debug)]
pub(super) struct Subscriptions {
    /// Admitted continuations can occur strictly below each grammar production.
    pub(super) descend: Vec<SyntaxDemand>,
    /// Unrestricted productions can contain any relevant continuation.
    pub(super) active: SyntaxDemand,
    /// File roots and currently open lexical subscriptions.
    pub(super) lexical: u64,
    /// File-specific scope openings.
    pub(super) scopes: Vec<Vec<(usize, ContinuationId)>>,
    /// Root demand plus the number of active requests for each kind.
    pub(super) demand: Vec<usize>,
    /// Scoped roots and sibling targets indexed by kind.
    pub(super) scoped: Vec<Vec<ContinuationId>>,
    /// Stack of bucket changes for constant time per unsubscription.
    pub(super) registered: Vec<usize>,
    /// Descendant subscriptions indexed by the incoming grammar kind.
    pub(super) descendants: Vec<Vec<Subscription>>,
}
/// Sparse bitset. Each event writes only the words reached by its incoming edges.
#[derive(Debug, Default)]
pub(super) struct Enabled {
    /// Admitted lazy child transitions grouped by required child masks.
    pub(super) demands: Vec<Vec<(u64, u64, TokenRoutes)>>,
    /// States contributing to at least one admitted terminal in this file.
    pub(super) relevant: Vec<u64>,
    /// Current event, advanced even for an event with no incoming edges.
    pub(super) generation: usize,
    /// One-based head of the selected word chain.
    pub(super) head: usize,
    /// Generation, active bits and previous touched word by program word.
    pub(super) words: Vec<(usize, u64, usize)>,
}

/// Stack and reduction storage retained by the worker.
#[derive(Default, Debug)]
pub(super) struct Arena {
    /// Sibling and enclosing predicates selected on the current leaf.
    pub(super) relations: Vec<LiveMatch>,
    /// Reusable presence bits indexed by literal id.
    pub(super) present: Vec<SpellingPresence>,
    /// Reachable states for one event, indexed by compiled program counter.
    pub(super) enabled: Enabled,
    /// Live kind subscriptions.
    pub(super) subscriptions: Subscriptions,
    /// Recycled reduction vectors by edge count.
    pub(super) reductions: Vec<Vec<Vec<Witnesses>>>,
    /// Live ancestor stack.
    pub(super) stack: Vec<AnchorFrame>,
    /// Reusable intermediate ranges for the current reduction.
    pub(super) bindings: Vec<Capture>,
    /// Running preorder totals for unbound descendant counts.
    pub(super) nested: Vec<usize>,
    /// Per-file result of invariant predicates by subscriber.
    pub(super) admitted: Vec<GuardVerdict>,
    /// One tuple ordered by operand slot.
    pub(super) ordered: Vec<Capture>,
    /// Product of correlated child choices.
    pub(super) product: Vec<Capture>,
}

/// Completed continuation and its currently subscribed scopes.
#[derive(Debug)]
pub struct WitnessDelivery<'a> {
    /// Counts on the active traversal.
    pub(super) totals: &'a mut AnchorMatchTotals,
    /// Compiled graph.
    pub(super) program: &'a AnchorProgram,
    /// Enclosing scopes.
    pub(super) ancestors: &'a mut [AnchorFrame],
    /// Active descendant requests.
    pub(super) descendants: &'a [Subscription],
    /// Waiting terminals at the current depth.
    pub(super) pending: &'a mut [WaitingMatch],
    /// Available reduction records.
    pub(super) reductions: &'a mut [Vec<Vec<Witnesses>>],
    /// Admitted continuation bits for the current file.
    pub(super) relevant: &'a [u64],
    /// Completed state.
    pub(super) state: ContinuationId,
    /// Completed input.
    pub(super) node: SyntaxNode,
    /// Matched slots.
    pub(super) bindings: &'a [Capture],
}

/// Input for a single grammar transition.
#[derive(Debug)]
pub struct AnchorEntry<'a> {
    /// Counts on the active traversal.
    pub(super) totals: &'a mut AnchorMatchTotals,
    /// Compiled transitions.
    pub(super) program: &'a AnchorProgram,
    /// Open frames including the new node.
    pub(super) path: &'a mut [AnchorFrame],
    /// Live registrations for sibling and descendant requests.
    pub(super) subscriptions: &'a mut Subscriptions,
    /// Available reduction records.
    pub(super) reductions: &'a mut [Vec<Vec<Witnesses>>],
    /// Original source bytes starting at this node.
    pub(super) suffix: &'a [u8],
    /// Running preorder totals at this opening event.
    pub(super) nested: &'a [usize],
    /// Set of enabled states for this node.
    pub(super) enabled: &'a mut Enabled,
}

/// Native source index.
type SourceIndex = usize;
/// Source bytes.
type SourceBytes = [u8];
/// Signed scalar domain.
type SignedValue = i64;
/// One capture tuple and the operands available at this evaluation stage.
#[derive(Debug)]
pub struct GuardTest<'a> {
    /// Compiled condition.
    pub(crate) guard: &'a Guard,
    /// Capture tuple.
    pub(crate) bindings: &'a [Capture],
    /// Original file bytes.
    pub(crate) source: &'a SourceBytes,
    /// File path and shared coordinate index.
    pub(crate) file: &'a FileCoordinates<'a>,
    /// Materialized properties.
    pub(crate) values: &'a [(Count, SyntaxProperty, SyntaxValue)],
    /// Result of a grouped expression when present.
    pub(crate) maximum: Result<SignedValue, GuardFailure>,
}
/// File identity and shared lazy newline index.
#[derive(Debug)]
pub struct FileCoordinates<'a> {
    /// Relative path.
    pub(crate) file: NameText<'a>,
    /// Verbatim binding bytes indexed by the high two bits.
    pub(super) alphabet: [u64; 4],
    /// Offsets of line starts.
    pub(crate) starts: OnceCell<SourceLineOffsets>,
}
impl<'a> From<(NameText<'a>, &[u8])> for FileCoordinates<'a> {
    fn from((file, bytes): (NameText<'a>, &[u8])) -> Self {
        let mut alphabet = [0_u64; 4];
        for &byte in bytes {
            if let Some(word) = alphabet.get_mut(usize::from(byte / 64)) {
                *word |= 1 << (byte % 64);
            }
        }
        Self {
            file,
            alphabet,
            starts: OnceCell::new(),
        }
    }
}

/// Verbatim portion of a binding spelling, up to a possible escape or annotation.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct BindingPrefix<'a>(pub(super) &'a [u8]);

impl<'a> From<(&FileCoordinates<'_>, &'a [u8])> for BindingPrefix<'a> {
    fn from((file, text): (&FileCoordinates<'_>, &'a [u8])) -> Self {
        let length = text
            .iter()
            .take_while(|&&byte| {
                file.alphabet
                    .get(usize::from(byte / 64))
                    .is_some_and(|word| word & (1 << (byte % 64)) != 0)
            })
            .count();
        Self(text.split_at(length).0)
    }
}

/// Start of each source line, including the first.
#[derive(Debug)]
pub(crate) struct SourceLineOffsets(pub(crate) Vec<SourceIndex>);
impl From<&SourceBytes> for SourceLineOffsets {
    fn from(source: &SourceBytes) -> Self {
        Self(
            std::iter::once(0)
                .chain(
                    source
                        .iter()
                        .enumerate()
                        .filter_map(|(index, byte)| (*byte == b'\n').then_some(index + 1)),
                )
                .collect(),
        )
    }
}

/// Canonical ordered bytes.
type OrderKey = str;
/// Borrowed scalar values never enter a symbol dictionary.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum GuardValue<'a> {
    /// Byte slice in the rule or source.
    Bytes(Cow<'a, SourceBytes>),
    /// Coordinate or arithmetic result.
    Number(SignedValue),
    /// Contextual expression comparison.
    Expression(&'a ExpressionKey),
    /// Compare inferred floating literals at the precision of their peer.
    Float(&'a OrderKey, &'a FloatPrecision),
}

/// One terminal's rows and output storage borrowed only until delivery.
#[derive(Debug)]
pub struct AnchorEmission<'a> {
    /// Compiled subscribers.
    pub(super) program: &'a AnchorProgram,
    /// Complete structural match.
    pub(super) code: &'a Continuation,
    /// Candidate capture rows.
    pub(super) bindings: &'a [Capture],
    /// File-invariant predicate results.
    pub(super) admitted: &'a [GuardVerdict],
    /// File being examined.
    pub(super) file: &'a FileCoordinates<'a>,
    /// Source coordinates addressed by the captures.
    pub(super) source: &'a [u8],
    /// Reusable ordering scratch.
    pub(super) ordered: &'a mut Vec<Capture>,
    /// Accepted rows.
    pub(super) out: &'a mut Vec<AnchorHit>,
}
/// Inputs available before a production closes.
#[derive(Debug)]
pub(super) struct AnchorOpening<'a> {
    /// Counts on the active traversal.
    pub(super) totals: &'a mut AnchorMatchTotals,
    /// Source starting at the node.
    pub(super) suffix: &'a [u8],
    /// Descendant counters at entry.
    pub(super) nested: &'a [usize],
}

/// Per-file workspace initialized by the guard evaluator.
#[derive(Debug)]
pub struct AnchorPreparation<'a> {
    /// Reused worker arrays.
    pub(super) arena: &'a mut Arena,
}

/// Witnesses supplied to a local predicate.
#[derive(Debug)]
pub(super) enum Reduction {
    /// The continuation has no edges.
    Local,
    /// The scope has accumulated witness counts and bindings.
    Active(LiveMatch),
}

/// Complete source bounds and result buffer for one local test.
#[derive(Debug)]
pub struct AnchorProjection<'a> {
    /// Local witnesses if this continuation has edges.
    pub(super) reduction: Reduction,
    /// Preorder totals at the close of the current scope.
    pub(super) nested: &'a [usize],
    /// Enclosing scopes that can still contribute witnesses.
    pub(super) ancestors: &'a mut [AnchorFrame],
    /// Reduction slots available for reuse.
    pub(super) reductions: &'a mut [Vec<Vec<Witnesses>>],
    /// Scratch for the product of child captures.
    pub(super) product: &'a mut Vec<Capture>,
    /// Source tests.
    pub(super) code: &'a Continuation,
    /// Current element.
    pub(super) node: SyntaxNode,
    /// Original source.
    pub(super) source: &'a [u8],
    /// Complete spelling.
    pub(super) bytes: &'a [u8],
    /// First line.
    pub(super) line: Count,
    /// Exclusive end.
    pub(super) end: u32,
    /// Captured ranges.
    pub(super) rows: &'a mut Vec<Capture>,
}

/// Enclosing evidence available at the close of one scope.
#[derive(Debug)]
pub struct AnchorSettlement<'a> {
    /// File-invariant predicate results.
    pub(super) admitted: &'a [GuardVerdict],
    /// File being examined.
    pub(super) file: &'a FileCoordinates<'a>,
    /// Source coordinates addressed by the captures.
    pub(super) source: &'a [u8],
    /// Reusable ordering scratch.
    pub(super) ordered: &'a mut Vec<Capture>,
    /// Accepted rows.
    pub(super) out: &'a mut Vec<AnchorHit>,
    /// Indexed program.
    pub(super) program: &'a AnchorProgram,
    /// Remaining path.
    pub(super) ancestors: &'a mut [AnchorFrame],
    /// Scope being closed.
    pub(super) frame: &'a mut AnchorFrame,
    /// Row expansion.
    pub(super) product: &'a mut Vec<Capture>,
    /// Reusable edge slots.
    pub(super) reductions: &'a mut [Vec<Vec<Witnesses>>],
}

/// A complete grammar element whose only possible witnesses are external.
#[derive(Debug)]
pub struct LeafEntry<'a, 'file> {
    /// Active traversal.
    pub(super) traversal: &'a mut AnchorTraversal<'file>,
    /// Incoming position.
    pub(super) node: SyntaxNode,
    /// Complete text.
    pub(super) bytes: &'a [u8],
}

/// Complete coordinates of a selected syntax event.
#[derive(Clone, Copy, Debug)]
pub(super) struct Completed<'a> {
    /// Position at entry.
    pub(super) node: SyntaxNode,
    /// Position at exit.
    pub(super) end: u32,
    /// Original spelling.
    pub(super) bytes: &'a [u8],
    /// One-based line at entry.
    pub(super) line: Count,
    /// There is no owner frame for a leaf.
    pub(super) leaf: EventKind,
}

/// One close event with exclusive access to the active path.
pub(super) struct AnchorClosing<'a, 'file> {
    /// Open frames and output for this file.
    pub(super) path: &'a mut AnchorTraversal<'file>,
    /// Position, spelling and coordinates of the closing element.
    pub(super) event: Completed<'file>,
}

impl From<SyntaxNode> for AnchorFrame {
    fn from(node: SyntaxNode) -> Self {
        Self {
            node,
            line: Count(1),
            inherited: Vec::new(),
            available: u64::MAX,
            children: 0,
            tokens: TokenRoutes::default(),
            gap: 0,
            mark: 0,
            lexical: 0,
            preceding: Vec::new(),
            head: 0,
            generation: 0,
            positions: Vec::new(),
            words: Vec::new(),
            history: Vec::new(),
            live: Vec::new(),
            witnessed: Vec::new(),
            previous: Vec::new(),
            pending: Vec::new(),
        }
    }
}

/// Per-file observations for structural matching.
#[derive(Debug, Default)]
pub(super) struct AnchorMatchTotals {
    /// Rules surviving the file guards.
    pub(super) rules_admitted: u64,
    /// Roots pruned by the visitor.
    pub(super) subtrees_skipped: u64,
    /// Opening events received.
    pub(super) nodes_entered: u64,
    /// Leaf callbacks received.
    pub(super) leaves_visited: u64,
    /// Live reduction records opened.
    pub(super) matches_opened: u64,
    /// Indexed child routes examined.
    pub(super) routes_checked: u64,
    /// Completed states submitted for projection.
    pub(super) accepts: u64,
    /// Structural hits transferred to the caller.
    pub(super) hits_emitted: u64,
}

/// Individual events recorded at the end of each file.
#[derive(Debug)]
pub(super) enum AnchorMatchCount {
    /// Total rules admitted.
    RulesAdmitted(u64),
    /// Total subtrees skipped.
    SubtreesSkipped(u64),
    /// Total nodes entered.
    NodesEntered(u64),
    /// Total leaves visited.
    LeavesVisited(u64),
    /// Total matches opened.
    MatchesOpened(u64),
    /// Total routes checked.
    RoutesChecked(u64),
    /// Total accepts.
    Accepts(u64),
    /// Total hits emitted.
    HitsEmitted(u64),
}

impl From<AnchorMatchCount> for MeasurementCount {
    fn from(event: AnchorMatchCount) -> Self {
        let (name, amount) = match event {
            AnchorMatchCount::RulesAdmitted(value) => (stringify!(rules_admitted), value),
            AnchorMatchCount::SubtreesSkipped(value) => (stringify!(subtrees_skipped), value),
            AnchorMatchCount::NodesEntered(value) => (stringify!(nodes_entered), value),
            AnchorMatchCount::LeavesVisited(value) => (stringify!(leaves_visited), value),
            AnchorMatchCount::MatchesOpened(value) => (stringify!(matches_opened), value),
            AnchorMatchCount::RoutesChecked(value) => (stringify!(routes_checked), value),
            AnchorMatchCount::Accepts(value) => (stringify!(accepts), value),
            AnchorMatchCount::HitsEmitted(value) => (stringify!(hits_emitted), value),
        };
        Self {
            name: name.into(),
            value: amount.into(),
        }
    }
}

/// The recorder owns the start until the traversal is dropped.
pub(super) enum Measurement<S> {
    /// Open for this file.
    Active(S),
    /// The start has been consumed.
    Closed,
}
/// Only a completed request pass can release candidates.
pub(super) enum RequestPhase {
    /// Collecting structural matches.
    Visiting,
    /// Early guards ran and the provider received all demands.
    Requested,
}

/// Dispatch state selected for an opening production or a leaf.
pub(super) struct SelectedWords<'a> {
    /// Head of the linked selection.
    pub(super) head: usize,
    /// Generation of the active register set.
    pub(super) generation: usize,
    /// Indexed dispatch words.
    pub(super) words: &'a [(usize, u64, usize)],
}
impl<'a> TryFrom<&'a AnchorClosing<'_, '_>> for SelectedWords<'a> {
    type Error = WalkError;
    fn try_from(closing: &'a AnchorClosing<'_, '_>) -> Result<Self, Self::Error> {
        let arena = &closing.path.arena;
        if closing.event.leaf == EventKind::Leaf {
            let enabled = &arena.enabled;
            Ok(Self {
                head: enabled.head,
                generation: enabled.generation,
                words: &enabled.words,
            })
        } else {
            let frame = arena
                .stack
                .get(closing.path.depth)
                .ok_or(WalkError::Library)?;
            Ok(Self {
                head: frame.head,
                generation: frame.generation,
                words: &frame.words,
            })
        }
    }
}

/// Bits selected from one dispatch word.
pub(super) struct DispatchBits(pub(super) u64);
impl TryFrom<(&Enabled, &AnchorProgram, &DispatchWord)> for DispatchBits {
    type Error = WalkError;
    #[inline]
    fn try_from(
        (enabled, program, word): (&Enabled, &AnchorProgram, &DispatchWord),
    ) -> Result<Self, Self::Error> {
        let &(generation, bits, _) = enabled.words.get(word.index).ok_or(WalkError::Library)?;
        let selected = if generation == enabled.generation {
            bits
        } else {
            *program
                .independent
                .0
                .get(word.index)
                .ok_or(WalkError::Library)?
        };
        Ok(Self(
            word.bits & enabled.relevant.get(word.index).ok_or(WalkError::Library)? & selected,
        ))
    }
}

/// Source byte position.
type Coordinate = u32;
/// Storage available at event completion.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum EventKind {
    /// No stack frame.
    Leaf,
    /// Open subtree.
    Branch,
}
impl<'file> TryFrom<(ByteSlice<'file>, SyntaxNode, Count, Coordinate, EventKind)>
    for Completed<'file>
{
    type Error = WalkError;
    /// Validate bounds for every delivery, even an unwitnessed production.
    fn try_from(
        (source, node, line, end, leaf): (
            ByteSlice<'file>,
            SyntaxNode,
            Count,
            Coordinate,
            EventKind,
        ),
    ) -> Result<Self, Self::Error> {
        let source = <&[u8]>::from(source);
        let start = usize::try_from(node.start).map_err(|_e| WalkError::Library)?;
        let finish = usize::try_from(end).map_err(|_e| WalkError::Library)?;
        let bytes = source.get(start..finish).ok_or(WalkError::Library)?;
        Ok(Completed {
            node,
            end,
            bytes,
            line,
            leaf,
        })
    }
}

/// Outcome of a correlated guard or file admission.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GuardVerdict {
    /// The row can advance.
    Admit,
    /// At least one required predicate failed.
    Reject,
}
/// Reason a guard cannot match.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GuardFailure {
    /// The original source range cannot be read.
    Range,
    /// The expression has no value on this tuple.
    Undefined,
    /// The comparison failed.
    Mismatch,
}
/// Availability of enclosing witnesses.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum ScopePhase {
    /// Enclosing scopes can still contribute.
    #[default]
    Local,
    /// No more witnesses are possible.
    Closed,
}
/// A witness selected by its preorder id.
#[derive(Default, Debug)]
pub(super) enum WitnessPosition {
    /// No witness selected yet.
    #[default]
    Empty,
    /// Preorder id for the current selection.
    Selected(u32),
}
/// How a subscription follows a child.
#[derive(Clone, Copy, Debug)]
pub(super) enum SubscriptionPath {
    /// All descendants qualify.
    Descendant,
    /// Only the designated field qualifies.
    Wrapped(Wrapper),
}
/// Literal match in the file admission scan.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SpellingPresence {
    /// No occurrence so far.
    Missing,
    /// At least one match.
    Found,
}

impl From<&[GuardVerdict]> for AnchorMatchTotals {
    fn from(admitted: &[GuardVerdict]) -> Self {
        Self {
            rules_admitted: admitted
                .iter()
                .map(|value| u64::from(*value == GuardVerdict::Admit))
                .sum(),
            ..Self::default()
        }
    }
}

/// Only grammar nodes propagate subscriptions to a later child.
pub(super) enum SubscriptionTarget<'a> {
    /// The event cannot have children.
    Leaf,
    /// Append qualifying subscriptions to the open frame.
    Children(&'a mut Vec<Subscription>),
}
