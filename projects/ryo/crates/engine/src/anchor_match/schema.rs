//! State scoped to currently open grammar nodes.
use crate::pack_compile::schema::{
    AnchorHit, AnchorProgram, Capture, Continuation, ContinuationId, Guard, SiblingHistory,
    TokenRoutes,
};
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_visit::schema::SyntaxNode;
use ryo_plan::pattern_plan::types::Wrapper;

use ryo_language::walk::concepts::syntax_stream::schema::{
    ExpressionKey, FloatPrecision, SyntaxValue,
};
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
    pub(super) closed: bool,
    /// Earliest matched preorder id.
    pub(super) first: Option<u32>,
    /// Latest matched preorder id.
    pub(super) last: Option<u32>,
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
    pub(super) wrapper: Option<Wrapper>,
}

/// Mutable state of one traversal.
#[derive(Debug)]
pub(super) struct AnchorTraversal<'a> {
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
    pub(super) descend: Vec<bool>,
    /// Unrestricted productions can contain any relevant continuation.
    pub(super) active: bool,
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
    pub(super) present: Vec<bool>,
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
    pub(super) admitted: Vec<bool>,
    /// One tuple ordered by operand slot.
    pub(super) ordered: Vec<Capture>,
    /// Product of correlated child choices.
    pub(super) product: Vec<Capture>,
}

/// Completed continuation and its currently subscribed scopes.
#[derive(Debug)]
pub struct WitnessDelivery<'a> {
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
    pub(crate) maximum: Option<SignedValue>,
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
    pub(super) admitted: &'a [bool],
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
#[derive(Clone, Copy, Debug)]
pub(super) struct AnchorOpening<'a> {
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
    pub(super) admitted: &'a [bool],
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
    pub(super) leaf: bool,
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
