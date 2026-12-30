//! Passive data structures for region-local CFG reachability evaluation.

use ryo_language::FlowOperator;
use ryo_language::{ByteSpan, Count, Offset};
use std::collections::{BTreeMap, BTreeSet};

/// Bitset of possible event-count states (0, 1, or 2+) reaching a block.
#[repr(transparent)]
#[derive(Clone, Copy)]
pub(super) struct VisitBits(pub(super) u8);

/// Visit-count bitsets exiting a block along normal and exception edges.
#[derive(Clone, Copy)]
pub(super) struct FlowVisitStep {
    /// Event-count states after completing all events in the block.
    pub(super) after: VisitBits,
    /// Event-count states possible on an exception edge exiting the block.
    pub(super) exc: VisitBits,
}

/// Deduplicated span key ordered by `(end, start)` to match canonical witness ordering.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct EndOrderedSpan {
    /// Span end offset (primary sort key).
    pub(super) end: Offset,
    /// Span start offset (secondary sort key).
    pub(super) start: Offset,
}

/// One deduplicated `(block, span)` event ordered by `(block, end, start)`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct BlockEvent {
    /// CFG block index owning the event.
    pub(super) block: Count,
    /// End-ordered witness span of the event.
    pub(super) span: EndOrderedSpan,
}

/// Flat sorted, deduplicated table of `BlockEvent` entries.
pub(super) struct BlockEventTable {
    /// Contiguous event entries sorted ascending by `(block, end, start)`.
    pub(super) entries: Vec<BlockEvent>,
}

/// Deferred `BoundPathQuery::Before` target reachability check discovered during region traversal.
pub(super) struct BeforeCheck {
    /// Block containing the matched `(parent_kind, child_kind)` event.
    pub(super) origin_block: Count,
    /// Block owning `bound` where open-edge reachability starts.
    pub(super) start_block: Count,
    /// Matched child site index whose subsequent sites are tested.
    pub(super) bound: Count,
    /// Enclosing parent site byte span bounding the target search.
    pub(super) extent: ByteSpan,
}

/// Worklist and visited-set key for deferred `Before` target reachability checks.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct BeforeCheckVisit {
    /// Index into `BeforeScanner::before_checks`.
    pub(super) check_idx: Count,
    /// Reachable CFG block index being inspected.
    pub(super) block_idx: Count,
}

/// Collected events and target blocks discovered during `Before` region traversal.
pub(super) struct BeforeRegionScan {
    /// Flat sorted deduplicated event spans across the traversed region.
    pub(super) events: BlockEventTable,
    /// Blocks containing a target site for `Before` queries.
    pub(super) targets: BTreeSet<Count>,
}

/// Reusable accumulator for scanning blocks during a `BoundPathQuery::Before` pass.
pub(super) struct BeforeScanner {
    /// Collected block events before final sort/dedup.
    pub(super) events: Vec<BlockEvent>,
    /// Blocks directly containing a target site.
    pub(super) targets: BTreeSet<Count>,
    /// Deferred target reachability checks evaluated in a single flat worklist after the region scan.
    pub(super) before_checks: Vec<BeforeCheck>,
}

/// Result of scanning one CFG block's sites after `bound` within `extent`.
pub(super) enum BlockTargetOutcome {
    /// A target kind site was encountered within `extent`.
    Hit,
    /// Sites moved past `extent.end`, so successor blocks need not be traversed.
    PastExtent,
    /// Neither hit nor past extent; continue to successor blocks if the block is open.
    Continue,
}

/// Co-mutated visit-state table and worklist for fixed-point CFG propagation.
pub(super) struct VisitPropagator {
    /// Entry visit-count bitset per reachable block.
    pub(super) entries: BTreeMap<Count, VisitBits>,
    /// Pending blocks whose outgoing edges must be propagated.
    pub(super) work: Vec<Count>,
}

/// Result of collecting witness spans for one reachable block.
pub(super) enum BlockWitnessOutcome {
    /// Continue scanning subsequent reachable blocks.
    Continue,
    /// Terminate immediately with an empty witness set (`OccurrenceTest::Absent` saw an event).
    RejectAbsent,
    /// Terminate immediately with `[owner]` (`OccurrenceTest::Missing` reached an exit at zero events).
    EmitMissingOwner,
}

/// Stateful accumulator collecting witness spans across reachable CFG blocks.
pub(super) struct WitnessCollector {
    /// Collected witness byte spans.
    pub(super) out: Vec<ByteSpan>,
}

/// Instruction root site paired with its owning CFG block.
#[derive(Clone, Copy)]
pub(super) struct BlockRoot {
    /// Owning CFG block index.
    pub(super) block_idx: Count,
    /// Instruction root site index inside `FileFlow::sites`.
    pub(super) root: Count,
}

/// Zero-based site index inside `FileFlow::sites`.
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct SiteIndex(pub(super) usize);

/// Optional operator filter for one instruction selector step.
#[derive(Clone, Copy)]
pub(super) enum StepOperatorFilter {
    /// Any operator matches this step.
    Any,
    /// Site operator must match this exact flow operator.
    Exact(FlowOperator),
}

/// Reusable scratch matcher collecting deduplicated `BlockEvent` events.
pub(super) struct SelectorMatcher {
    /// Current instruction-selector step matches.
    pub(super) matched: Vec<SiteIndex>,
    /// Next instruction-selector step matches.
    pub(super) next_matched: Vec<SiteIndex>,
    /// Flat list of matched block events before final sort/dedup.
    pub(super) events: Vec<BlockEvent>,
}
