//! Traverse only the requested control-flow region for `MatchValue::Path` predicates.

use super::interface::FlowReachabilityServicePort;
use instrumentation::Instruments;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{
    FileFlow, FlowBlock, FlowEdge, FlowEnd, FlowKind, FlowOperator,
};
use ryo_language::walk::concepts::syntax_tree::schema::KindMask;
use ryo_language::{ByteSpan, Count, Flag, KindBits, Offset};
use ryo_plan::pattern_plan::types::{BoundInstructionSelector, BoundPathQuery};
use ryo_ryoql::pattern::types::{OccurrenceTest, WitnessSelection};
use std::collections::{BTreeMap, BTreeSet};
use std::mem;

/// Bitmask indicating zero matching events have occurred along a path.
const ZERO_BIT: u8 = 1;
/// Bitmask indicating exactly one matching event has occurred along a path.
const ONE_BIT: u8 = 2;
/// Bitmask indicating two or more matching events have occurred along a path.
const MANY_BIT: u8 = 4;

/// Bitset of possible event-count states (0, 1, or 2+) reaching a block.
#[derive(Clone, Copy)]
struct VisitBits(u8);

/// One matched flow-graph event and the block in which it occurs.
struct FlowEvent {
    /// Block index owning the matched event.
    block: Count,
    /// Source byte span of the matched event.
    span: ByteSpan,
}

/// Deduplicated span key ordered by `(end, start)` to avoid per-block sorting passes.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct EndOrderedSpan {
    /// Span end offset (primary sort key).
    end: Offset,
    /// Span start offset (secondary sort key).
    start: Offset,
}

impl EndOrderedSpan {
    /// Wrap a `ByteSpan` in `(end, start)` order.
    #[inline]
    const fn from_span(span: ByteSpan) -> Self {
        Self {
            end: span.end,
            start: span.start,
        }
    }

    /// Recover the original `ByteSpan`.
    #[inline]
    const fn into_span(self) -> ByteSpan {
        ByteSpan {
            start: self.start,
            end: self.end,
        }
    }
}

/// Collected events and target blocks discovered during region traversal.
struct RegionScan {
    /// Deduplicated event spans grouped by block index in `(end, start)` order.
    events: BTreeMap<Count, BTreeSet<EndOrderedSpan>>,
    /// Blocks containing a target site for `Before` or `Void` queries.
    targets: BTreeSet<Count>,
}

/// Reusable scratch buffers and accumulators for one region traversal.
struct RegionScanScratch {
    /// Current instruction-selector step matches.
    matched: Vec<usize>,
    /// Next instruction-selector step matches.
    next_matched: Vec<usize>,
    /// Per-instruction matched events drained into `events`.
    scratch_events: Vec<FlowEvent>,
    /// Deduplicated event spans grouped by block index in `(end, start)` order.
    events: BTreeMap<Count, BTreeSet<EndOrderedSpan>>,
    /// Blocks containing a target site for `Before` or `Void` queries.
    targets: BTreeSet<Count>,
}

impl RegionScanScratch {
    /// Creates an empty reusable region-scan scratch state.
    const fn empty() -> Self {
        Self {
            matched: Vec::new(),
            next_matched: Vec::new(),
            scratch_events: Vec::new(),
            events: BTreeMap::new(),
            targets: BTreeSet::new(),
        }
    }
}

/// Result of scanning one CFG block's sites after `bound` within `extent`.
enum BlockTargetOutcome {
    /// A target kind site was encountered within `extent`.
    Hit,
    /// Sites moved past `extent.end`, so successor blocks need not be traversed.
    PastExtent,
    /// Neither hit nor past extent; continue to successor blocks if the block is open.
    Continue,
}

/// Optional operator filter for one instruction selector step.
#[derive(Clone, Copy)]
enum StepOperatorFilter {
    /// Any operator matches this step.
    Any,
    /// Site operator must match this exact flow operator.
    Exact(FlowOperator),
}

/// Result of collecting witness spans for one reachable block.
enum BlockWitnessOutcome {
    /// Continue scanning subsequent reachable blocks.
    Continue,
    /// Terminate immediately with an empty witness set (`OccurrenceTest::Absent` saw an event).
    RejectAbsent,
    /// Terminate immediately with `[owner]` (`OccurrenceTest::Missing` reached an exit at zero events).
    EmitMissingOwner,
}

/// Precompute an O(1) `KindMask` from a slice of `KindBits`.
#[inline]
fn build_kind_mask(kinds: &[KindBits]) -> KindMask {
    let mut mask = KindMask::EMPTY;
    mask.extend(kinds.iter().copied());
    mask
}

/// Test whether `site_kind` is present in O(1) `KindMask`.
#[inline]
fn flow_kind_in_mask(site_kind: FlowKind, mask: KindMask) -> Flag {
    match site_kind {
        FlowKind::Kind(kind) => mask[kind],
        FlowKind::Transparent => Flag::Lowered,
    }
}

/// Scan one block's members after `bound` against `extent` and `target_mask`.
fn scan_block_for_target(
    graph: &FileFlow,
    block: &FlowBlock,
    bound: Count,
    extent: ByteSpan,
    target_mask: KindMask,
) -> Result<BlockTargetOutcome, WalkError> {
    for &site_id in &block.members {
        if site_id.0 <= bound.0 {
            continue;
        }
        let site = graph.sites.get(site_id.0).ok_or(WalkError::Library)?;
        if site.span.start >= extent.end {
            return Ok(BlockTargetOutcome::PastExtent);
        }
        if flow_kind_in_mask(site.kind, target_mask) == Flag::Raised {
            return Ok(BlockTargetOutcome::Hit);
        }
    }
    Ok(BlockTargetOutcome::Continue)
}

/// Expand direct child sites of `parents` whose kind and operator match `kind` and `expected_op`.
fn expand_matching_children(
    graph: &FileFlow,
    parents: &[usize],
    kind: KindBits,
    expected_op: StepOperatorFilter,
    out: &mut Vec<usize>,
) -> Result<(), WalkError> {
    out.clear();
    for &parent_idx in parents {
        let parent = graph.sites.get(parent_idx).ok_or(WalkError::Library)?;
        out.extend(
            graph
                .sites
                .iter()
                .enumerate()
                .skip(parent_idx + 1)
                .take_while(|(_, node)| node.span.start < parent.span.end)
                .filter_map(|(idx, node)| {
                    let op_ok = match expected_op {
                        StepOperatorFilter::Any => true,
                        StepOperatorFilter::Exact(op) => node.operator == op,
                    };
                    (node.parent.0 == parent_idx && node.kind == FlowKind::Kind(kind) && op_ok)
                        .then_some(idx)
                }),
        );
    }
    Ok(())
}

/// Advance a visit-count bitset by `event_count` observed events in O(1), returning `(after, exc)`.
#[inline]
const fn advance_block_state(current: VisitBits, event_count: usize) -> (VisitBits, VisitBits) {
    match event_count {
        0 => (current, current),
        1 => {
            let after = FlowReachabilityService::<()>::advance(current);
            (after, VisitBits(current.0 | after.0))
        }
        _ => {
            let step1 = FlowReachabilityService::<()>::advance(current);
            let step2 = FlowReachabilityService::<()>::advance(step1);
            (step2, VisitBits(current.0 | step1.0 | step2.0))
        }
    }
}

/// Propagate `after` / `exc` visit states across outgoing CFG edges of one block.
fn propagate_block_edges(
    edges: &[(FlowEdge, Count)],
    after: VisitBits,
    exc: VisitBits,
    entries: &mut BTreeMap<Count, VisitBits>,
    work: &mut Vec<Count>,
) {
    for &(edge, target) in edges {
        let incoming = if edge == FlowEdge::Exception {
            exc
        } else {
            after
        };
        let state = entries.entry(target).or_insert(VisitBits(0));
        if incoming.0 & !state.0 != 0 {
            state.0 |= incoming.0;
            work.push(target);
        }
    }
}

/// Collect witness spans from one reachable block's deduplicated event set.
fn collect_block_witnesses(
    block: &FlowBlock,
    block_idx: Count,
    mode: OccurrenceTest,
    mut state: VisitBits,
    events: &BTreeMap<Count, BTreeSet<EndOrderedSpan>>,
    out: &mut Vec<ByteSpan>,
) -> BlockWitnessOutcome {
    if let Some(spans) = events.get(&block_idx) {
        for &ordered in spans {
            if mode == OccurrenceTest::Present
                || (mode == OccurrenceTest::Repeated && state.0 & (ONE_BIT | MANY_BIT) != 0)
            {
                out.push(ordered.into_span());
            }
            if mode == OccurrenceTest::Absent {
                return BlockWitnessOutcome::RejectAbsent;
            }
            state = FlowReachabilityService::<()>::advance(state);
        }
    }
    if mode == OccurrenceTest::Missing
        && state.0 & ZERO_BIT != 0
        && (matches!(block.end, FlowEnd::Implicit | FlowEnd::Empty)
            || (block.end == FlowEnd::Open && block.edges.is_empty()))
    {
        return BlockWitnessOutcome::EmitMissingOwner;
    }
    BlockWitnessOutcome::Continue
}

/// Flow-graph reachability service implementing `FlowReachabilityServicePort`.
pub(super) struct FlowReachabilityService<I> {
    /// Instrumentation handle for leaf timing.
    instruments: I,
}

impl<I> FlowReachabilityService<I> {
    /// Advance a visit-count bitset by one observed event.
    const fn advance(state: VisitBits) -> VisitBits {
        VisitBits(((state.0 & (ZERO_BIT | ONE_BIT)) << 1) | (state.0 & MANY_BIT))
    }
}

impl<I> FlowReachabilityService<I>
where
    I: Instruments,
{
    /// Construct a new flow reachability service.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }

    /// Return whether any target site kind is reachable after `bound` within `extent`.
    fn has_op_target(
        graph: &FileFlow,
        bound: Count,
        extent: ByteSpan,
        target_mask: KindMask,
    ) -> Result<Flag, WalkError> {
        let start_block = graph.sites.get(bound.0).ok_or(WalkError::Library)?.block;
        let (mut pending, mut seen) = (vec![start_block], BTreeSet::new());
        while let Some(block_idx) = pending.pop() {
            if !seen.insert(block_idx) {
                continue;
            }
            let block = graph.blocks.get(block_idx.0).ok_or(WalkError::Library)?;
            if block.reachable == Flag::Lowered {
                continue;
            }
            match scan_block_for_target(graph, block, bound, extent, target_mask)? {
                BlockTargetOutcome::Hit => return Ok(Flag::Raised),
                BlockTargetOutcome::PastExtent => {}
                BlockTargetOutcome::Continue => {
                    if block.end == FlowEnd::Open {
                        pending.extend(block.edges.iter().map(|(_, target)| *target));
                    }
                }
            }
        }
        Ok(Flag::Lowered)
    }

    /// Match one instruction selector rooted at `root` inside `block_idx`, appending to `out`.
    fn match_inst_into(
        graph: &FileFlow,
        block_idx: Count,
        root: Count,
        selector: &BoundInstructionSelector,
        matched: &mut Vec<usize>,
        next_matched: &mut Vec<usize>,
        out: &mut Vec<FlowEvent>,
    ) -> Result<(), WalkError> {
        matched.clear();
        let Some(&first_kind) = selector.kinds.first() else {
            return Ok(());
        };
        let first_op = selector
            .operators
            .get(&Count(0))
            .copied()
            .map_or(StepOperatorFilter::Any, StepOperatorFilter::Exact);
        let root_site = graph.sites.get(root.0).ok_or(WalkError::Library)?;
        let first_op_ok = match first_op {
            StepOperatorFilter::Any => true,
            StepOperatorFilter::Exact(op) => root_site.operator == op,
        };
        if root_site.kind != FlowKind::Kind(first_kind) || !first_op_ok {
            return Ok(());
        }
        matched.push(root.0);
        for (offset, &kind) in selector.kinds.iter().skip(1).enumerate() {
            let step = offset + 1;
            let expected_op = selector
                .operators
                .get(&step.into())
                .copied()
                .map_or(StepOperatorFilter::Any, StepOperatorFilter::Exact);
            expand_matching_children(graph, matched, kind, expected_op, next_matched)?;
            mem::swap(matched, next_matched);
            if matched.is_empty() {
                return Ok(());
            }
        }
        let origin_block = root_site.block;
        for (ord_idx, &site_idx) in matched.iter().enumerate() {
            if let WitnessSelection::At(ord) = selector.selection
                && ord.0 != ord_idx
            {
                continue;
            }
            let node = graph.sites.get(site_idx).ok_or(WalkError::Library)?;
            let occurrence = if selector.kinds.len() == 1 {
                node
            } else {
                graph.sites.get(node.parent.0).ok_or(WalkError::Library)?
            };
            out.push(FlowEvent {
                block: if origin_block == occurrence.block {
                    block_idx
                } else {
                    occurrence.block
                },
                span: occurrence.span,
            });
        }
        Ok(())
    }

    /// Match all `selectors` against one instruction `root` inside `block_idx`.
    fn scan_instruction_selectors(
        graph: &FileFlow,
        block_idx: Count,
        root: Count,
        selectors: &[BoundInstructionSelector],
        scratch: &mut RegionScanScratch,
    ) -> Result<(), WalkError> {
        scratch.scratch_events.clear();
        for selector in selectors {
            Self::match_inst_into(
                graph,
                block_idx,
                root,
                selector,
                &mut scratch.matched,
                &mut scratch.next_matched,
                &mut scratch.scratch_events,
            )?;
        }
        for event in scratch.scratch_events.drain(..) {
            scratch
                .events
                .entry(event.block)
                .or_default()
                .extend([EndOrderedSpan::from_span(event.span)]);
        }
        Ok(())
    }

    /// Scan all root instructions in `block` for `BoundPathQuery::Count`.
    fn scan_block_count(
        graph: &FileFlow,
        block_idx: Count,
        block: &FlowBlock,
        selectors: &[BoundInstructionSelector],
        scratch: &mut RegionScanScratch,
    ) -> Result<(), WalkError> {
        for &root in &block.instructions {
            Self::scan_instruction_selectors(graph, block_idx, root, selectors, scratch)?;
        }
        Ok(())
    }

    /// Scan members of `block` for `BoundPathQuery::Before`.
    fn scan_block_before(
        graph: &FileFlow,
        block_idx: Count,
        block: &FlowBlock,
        target_mask: KindMask,
        parent_kind: KindBits,
        child_kind: KindBits,
        scratch: &mut RegionScanScratch,
    ) -> Result<(), WalkError> {
        for &site_id in &block.members {
            let site = graph.sites.get(site_id.0).ok_or(WalkError::Library)?;
            let enclosing = graph.sites.get(site.parent.0).ok_or(WalkError::Library)?;
            if site.kind == FlowKind::Kind(child_kind)
                && enclosing.kind == FlowKind::Kind(parent_kind)
            {
                if Self::has_op_target(graph, site_id, enclosing.span, target_mask)? == Flag::Raised
                {
                    scratch.targets.extend([block_idx]);
                }
                let span = EndOrderedSpan::from_span(enclosing.span);
                let set = scratch.events.entry(block_idx).or_default();
                set.clear();
                set.extend([span]);
                break;
            }
            if flow_kind_in_mask(site.kind, target_mask) == Flag::Raised {
                scratch.targets.extend([block_idx]);
                break;
            }
        }
        Ok(())
    }

    /// Traverse reachable blocks from `entry` and collect events and targets for `query`.
    fn scan_region(
        graph: &FileFlow,
        entry: Count,
        query: &BoundPathQuery,
    ) -> Result<RegionScan, WalkError> {
        let mut scratch = RegionScanScratch::empty();
        let (mut pending, mut seen) = (vec![entry], BTreeSet::new());
        let before_mask = match query {
            BoundPathQuery::Before(target_kinds, _, _) => build_kind_mask(target_kinds),
            BoundPathQuery::Count(..) | BoundPathQuery::Void => KindMask::EMPTY,
        };
        while let Some(block_idx) = pending.pop() {
            let block = graph.blocks.get(block_idx.0).ok_or(WalkError::Library)?;
            if block.reachable == Flag::Lowered || !seen.insert(block_idx) {
                continue;
            }
            match query {
                BoundPathQuery::Count(_, selectors) => {
                    Self::scan_block_count(graph, block_idx, block, selectors, &mut scratch)?;
                }
                BoundPathQuery::Before(_, parent_kind, child_kind) => {
                    Self::scan_block_before(
                        graph,
                        block_idx,
                        block,
                        before_mask,
                        *parent_kind,
                        *child_kind,
                        &mut scratch,
                    )?;
                }
                BoundPathQuery::Void => {
                    if matches!(block.end, FlowEnd::Implicit | FlowEnd::Empty) {
                        scratch.targets.extend([block_idx]);
                    }
                }
            }
            pending.extend(block.edges.iter().map(|(_, target)| *target));
        }
        Ok(RegionScan {
            events: scratch.events,
            targets: scratch.targets,
        })
    }

    /// Propagate event-count bitsets across the reachable control-flow graph.
    fn propagate_visits(
        graph: &FileFlow,
        entry: Count,
        events: &BTreeMap<Count, BTreeSet<EndOrderedSpan>>,
    ) -> Result<BTreeMap<Count, VisitBits>, WalkError> {
        let mut entries = BTreeMap::from([(entry, VisitBits(ZERO_BIT))]);
        let mut work = vec![entry];
        while let Some(block_idx) = work.pop() {
            let block = graph.blocks.get(block_idx.0).ok_or(WalkError::Library)?;
            if block.reachable == Flag::Lowered {
                continue;
            }
            let current = entries.get(&block_idx).copied().unwrap_or(VisitBits(0));
            let event_count = events.get(&block_idx).map_or(0, BTreeSet::len);
            let (after, exc) = advance_block_state(current, event_count);
            propagate_block_edges(&block.edges, after, exc, &mut entries, &mut work);
        }
        Ok(entries)
    }

    /// Collect witness spans for `PathQuery::Count` from propagated block entry states.
    fn collect_count_witnesses(
        graph: &FileFlow,
        mode: OccurrenceTest,
        entries: BTreeMap<Count, VisitBits>,
        events: &BTreeMap<Count, BTreeSet<EndOrderedSpan>>,
        owner: ByteSpan,
    ) -> Result<Vec<ByteSpan>, WalkError> {
        let mut out = Vec::new();
        for (block_idx, state) in entries {
            let block = graph.blocks.get(block_idx.0).ok_or(WalkError::Library)?;
            if block.reachable == Flag::Lowered {
                continue;
            }
            match collect_block_witnesses(block, block_idx, mode, state, events, &mut out) {
                BlockWitnessOutcome::Continue => {}
                BlockWitnessOutcome::RejectAbsent => {
                    out.clear();
                    return Ok(out);
                }
                BlockWitnessOutcome::EmitMissingOwner => {
                    out.clear();
                    out.push(owner);
                    return Ok(out);
                }
            }
        }
        if mode == OccurrenceTest::Absent {
            out.push(owner);
        }
        out.sort_unstable();
        out.dedup();
        Ok(out)
    }
}

impl<I> FlowReachabilityServicePort for FlowReachabilityService<I>
where
    I: Instruments,
{
    fn paths(
        &self,
        graph: &FileFlow,
        entry: Count,
        query: &BoundPathQuery,
        owner: ByteSpan,
    ) -> Result<Vec<ByteSpan>, WalkError> {
        self.instruments.measure_leaf(module_path!().into(), || {
            let scan = Self::scan_region(graph, entry, query)?;
            let entries = Self::propagate_visits(graph, entry, &scan.events)?;
            let BoundPathQuery::Count(mode, _) = *query else {
                return Ok(scan
                    .targets
                    .into_iter()
                    .find(|idx| entries.get(idx).is_some_and(|bits| bits.0 & ZERO_BIT != 0))
                    .map(|_| owner)
                    .into_iter()
                    .collect());
            };
            Self::collect_count_witnesses(graph, mode, entries, &scan.events, owner)
        })
    }
}
