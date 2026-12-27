//! Traverse only the requested control-flow region for `MatchValue::Path` predicates.

mod selector;

use self::selector::{EndOrderedSpan, SelectorMatcher};
use super::interface::FlowReachabilityServicePort;
use instrumentation::Instruments;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{
    FileFlow, FlowBlock, FlowEdge, FlowEnd, FlowKind,
};
use ryo_language::walk::concepts::syntax_tree::schema::KindMask;
use ryo_language::{ByteSpan, Count, Flag, KindBits};
use ryo_plan::pattern_plan::types::{BoundInstructionSelector, BoundPathQuery};
use ryo_ryoql::pattern::types::OccurrenceTest;
use std::collections::{BTreeMap, BTreeSet};

/// Bitmask indicating zero matching events have occurred along a path.
const ZERO_BIT: u8 = 1;
/// Bitmask indicating exactly one matching event has occurred along a path.
const ONE_BIT: u8 = 2;
/// Bitmask indicating two or more matching events have occurred along a path.
const MANY_BIT: u8 = 4;

/// Bitset of possible event-count states (0, 1, or 2+) reaching a block.
#[derive(Clone, Copy)]
struct VisitBits(u8);

impl VisitBits {
    /// Advance a visit-count bitset by `event_count` observed events in O(1), returning `(after, exc)`.
    #[inline]
    const fn advance_by(self, event_count: usize) -> (Self, Self) {
        match event_count {
            0 => (self, self),
            1 => {
                let after = Self(((self.0 & (ZERO_BIT | ONE_BIT)) << 1) | (self.0 & MANY_BIT));
                (after, Self(self.0 | after.0))
            }
            _ => {
                let step1 = ((self.0 & (ZERO_BIT | ONE_BIT)) << 1) | (self.0 & MANY_BIT);
                let step2 = ((step1 & (ZERO_BIT | ONE_BIT)) << 1) | (step1 & MANY_BIT);
                (Self(step2), Self(self.0 | step1 | step2))
            }
        }
    }
}

/// Flat sorted, deduplicated table of `(block_idx, EndOrderedSpan)` events.
struct BlockEventTable {
    /// Contiguous `(block, span)` entries sorted ascending by `(block, end, start)`.
    entries: Vec<(Count, EndOrderedSpan)>,
}

impl BlockEventTable {
    /// Construct an empty event table.
    const fn empty() -> Self {
        Self {
            entries: Vec::new(),
        }
    }

    /// Return the contiguous slice of deduplicated event spans belonging to `block`.
    #[inline]
    fn block_spans(&self, block: Count) -> &[(Count, EndOrderedSpan)] {
        let lo = self.entries.partition_point(|&(blk, _)| blk < block);
        let hi = self.entries.partition_point(|&(blk, _)| blk <= block);
        match self.entries.get(lo..hi) {
            Some(slice) => slice,
            None => &[],
        }
    }
}

/// Deferred `BoundPathQuery::Before` target reachability check discovered during region traversal.
struct BeforeCheck {
    /// Block containing the matched `(parent_kind, child_kind)` event.
    origin_block: Count,
    /// Block owning `bound` where open-edge reachability starts.
    start_block: Count,
    /// Matched child site index whose subsequent sites are tested.
    bound: Count,
    /// Enclosing parent site byte span bounding the target search.
    extent: ByteSpan,
}

/// Collected events and target blocks discovered during `Before` region traversal.
struct BeforeRegionScan {
    /// Flat sorted deduplicated event spans across the traversed region.
    events: BlockEventTable,
    /// Blocks containing a target site for `Before` queries.
    targets: BTreeSet<Count>,
}

/// Reusable accumulator for scanning blocks during a `BoundPathQuery::Before` pass.
struct BeforeScanner {
    /// Collected `(block, span)` events before final sort/dedup.
    events: Vec<(Count, EndOrderedSpan)>,
    /// Blocks directly containing a target site.
    targets: BTreeSet<Count>,
    /// Deferred target reachability checks evaluated in a single flat worklist after the region scan.
    before_checks: Vec<BeforeCheck>,
}

impl BeforeScanner {
    /// Construct an empty `Before` region scanner.
    fn new() -> Self {
        Self {
            events: Vec::with_capacity(16),
            targets: BTreeSet::new(),
            before_checks: Vec::with_capacity(16),
        }
    }

    /// Scan members of one block for `BoundPathQuery::Before`.
    fn scan_block(
        &mut self,
        graph: &FileFlow,
        block_idx: Count,
        block: &FlowBlock,
        target_mask: KindMask,
        parent_kind: KindBits,
        child_kind: KindBits,
    ) -> Result<(), WalkError> {
        for &site_id in &block.members {
            let site = graph.sites.get(site_id.0).ok_or(WalkError::Library)?;
            let enclosing = graph.sites.get(site.parent.0).ok_or(WalkError::Library)?;
            if site.kind == FlowKind::Kind(child_kind)
                && enclosing.kind == FlowKind::Kind(parent_kind)
            {
                self.before_checks.push(BeforeCheck {
                    origin_block: block_idx,
                    start_block: site.block,
                    bound: site_id,
                    extent: enclosing.span,
                });
                self.events.push((
                    block_idx,
                    EndOrderedSpan {
                        end: enclosing.span.end,
                        start: enclosing.span.start,
                    },
                ));
                break;
            }
            if matches!(site.kind, FlowKind::Kind(kind) if target_mask[kind] == Flag::Raised) {
                self.targets.extend([block_idx]);
                break;
            }
        }
        Ok(())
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
        if matches!(site.kind, FlowKind::Kind(kind) if target_mask[kind] == Flag::Raised) {
            return Ok(BlockTargetOutcome::Hit);
        }
    }
    Ok(BlockTargetOutcome::Continue)
}

/// Co-mutated visit-state table and worklist for fixed-point CFG propagation.
struct VisitPropagator {
    /// Entry visit-count bitset per reachable block.
    entries: BTreeMap<Count, VisitBits>,
    /// Pending blocks whose outgoing edges must be propagated.
    work: Vec<Count>,
}

impl VisitPropagator {
    /// Initialize propagation seeded at `entry` with `ZERO_BIT`.
    fn new(entry: Count) -> Self {
        Self {
            entries: BTreeMap::from([(entry, VisitBits(ZERO_BIT))]),
            work: vec![entry],
        }
    }

    /// Propagate `after` / `exc` visit states across outgoing CFG edges of one block.
    fn propagate_edges(&mut self, edges: &[(FlowEdge, Count)], after: VisitBits, exc: VisitBits) {
        for &(edge, target) in edges {
            let incoming = if edge == FlowEdge::Exception {
                exc
            } else {
                after
            };
            let state = self.entries.entry(target).or_insert(VisitBits(0));
            if incoming.0 & !state.0 != 0 {
                state.0 |= incoming.0;
                self.work.push(target);
            }
        }
    }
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

/// Stateful accumulator collecting witness spans across reachable CFG blocks.
struct WitnessCollector {
    /// Collected witness byte spans.
    out: Vec<ByteSpan>,
}

impl WitnessCollector {
    /// Construct an empty collector pre-sized for `cap` witnesses.
    fn with_capacity(cap: usize) -> Self {
        Self {
            out: Vec::with_capacity(cap),
        }
    }

    /// Collect witness spans from one reachable block's sorted deduplicated event slice.
    fn collect_block(
        &mut self,
        block: &FlowBlock,
        mode: OccurrenceTest,
        mut state: VisitBits,
        spans: &[(Count, EndOrderedSpan)],
    ) -> BlockWitnessOutcome {
        for &(_, ordered) in spans {
            if mode == OccurrenceTest::Present
                || (mode == OccurrenceTest::Repeated && state.0 & (ONE_BIT | MANY_BIT) != 0)
            {
                self.out.push(ByteSpan {
                    start: ordered.start,
                    end: ordered.end,
                });
            }
            if mode == OccurrenceTest::Absent {
                return BlockWitnessOutcome::RejectAbsent;
            }
            state = VisitBits(((state.0 & (ZERO_BIT | ONE_BIT)) << 1) | (state.0 & MANY_BIT));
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
}

/// Flow-graph reachability service implementing `FlowReachabilityServicePort`.
pub(super) struct FlowReachabilityService<I> {
    /// Instrumentation handle for leaf timing.
    instruments: I,
}

impl<I> FlowReachabilityService<I>
where
    I: Instruments,
{
    /// Construct a new flow reachability service.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }

    /// Traverse reachable blocks from `entry` and collect deduplicated `Count` events.
    fn scan_count_region(
        graph: &FileFlow,
        entry: Count,
        selectors: &[BoundInstructionSelector],
    ) -> Result<BlockEventTable, WalkError> {
        let mut pending = vec![entry];
        let mut seen = BTreeSet::new();
        let mut roots: Vec<(Count, Count)> = Vec::with_capacity(graph.blocks.len().min(64));
        while let Some(block_idx) = pending.pop() {
            let block = graph.blocks.get(block_idx.0).ok_or(WalkError::Library)?;
            if block.reachable == Flag::Lowered || !seen.insert(block_idx) {
                continue;
            }
            roots.extend(block.instructions.iter().map(|&root| (block_idx, root)));
            pending.extend(block.edges.iter().map(|&(_, target)| target));
        }
        let mut matcher = SelectorMatcher::new();
        for (block_idx, root) in roots {
            matcher.scan_root(graph, block_idx, root, selectors)?;
        }
        Ok(BlockEventTable {
            entries: matcher.finish(),
        })
    }

    /// Traverse reachable blocks from `entry` for `BoundPathQuery::Before` in two flat passes.
    fn scan_before_region(
        graph: &FileFlow,
        entry: Count,
        target_kinds: &[KindBits],
        parent_kind: KindBits,
        child_kind: KindBits,
    ) -> Result<BeforeRegionScan, WalkError> {
        let mut target_mask = KindMask::EMPTY;
        target_mask.extend(target_kinds.iter().copied());
        let mut scanner = BeforeScanner::new();
        let mut pending = vec![entry];
        let mut seen = BTreeSet::new();
        while let Some(block_idx) = pending.pop() {
            let block = graph.blocks.get(block_idx.0).ok_or(WalkError::Library)?;
            if block.reachable == Flag::Lowered || !seen.insert(block_idx) {
                continue;
            }
            scanner.scan_block(
                graph,
                block_idx,
                block,
                target_mask,
                parent_kind,
                child_kind,
            )?;
            pending.extend(block.edges.iter().map(|&(_, target)| target));
        }
        if !scanner.before_checks.is_empty() {
            let check_count = scanner.before_checks.len();
            let mut work: Vec<(usize, Count)> = scanner
                .before_checks
                .iter()
                .enumerate()
                .map(|(idx, check)| (idx, check.start_block))
                .collect();
            let mut check_seen: BTreeSet<(usize, Count)> = BTreeSet::new();
            let mut done: Vec<Flag> = vec![Flag::Lowered; check_count];
            while let Some((check_idx, block_idx)) = work.pop() {
                if done.get(check_idx) == Some(&Flag::Raised)
                    || !check_seen.insert((check_idx, block_idx))
                {
                    continue;
                }
                let Some(check) = scanner.before_checks.get(check_idx) else {
                    continue;
                };
                let block = graph.blocks.get(block_idx.0).ok_or(WalkError::Library)?;
                if block.reachable == Flag::Lowered {
                    continue;
                }
                match scan_block_for_target(graph, block, check.bound, check.extent, target_mask)? {
                    BlockTargetOutcome::Hit => {
                        if let Some(flag) = done.get_mut(check_idx) {
                            *flag = Flag::Raised;
                        }
                        scanner.targets.extend([check.origin_block]);
                    }
                    BlockTargetOutcome::PastExtent => {}
                    BlockTargetOutcome::Continue => {
                        if block.end == FlowEnd::Open {
                            work.extend(block.edges.iter().map(|&(_, target)| (check_idx, target)));
                        }
                    }
                }
            }
        }
        scanner.events.sort_unstable();
        scanner.events.dedup();
        Ok(BeforeRegionScan {
            events: BlockEventTable {
                entries: scanner.events,
            },
            targets: scanner.targets,
        })
    }

    /// Traverse reachable blocks from `entry` and collect `Void` exit blocks.
    fn scan_void_region(graph: &FileFlow, entry: Count) -> Result<BTreeSet<Count>, WalkError> {
        let mut pending = vec![entry];
        let mut seen = BTreeSet::new();
        let mut targets = BTreeSet::new();
        while let Some(block_idx) = pending.pop() {
            let block = graph.blocks.get(block_idx.0).ok_or(WalkError::Library)?;
            if block.reachable == Flag::Lowered || !seen.insert(block_idx) {
                continue;
            }
            if matches!(block.end, FlowEnd::Implicit | FlowEnd::Empty) {
                targets.extend([block_idx]);
            }
            pending.extend(block.edges.iter().map(|&(_, target)| target));
        }
        Ok(targets)
    }

    /// Propagate event-count bitsets across the reachable control-flow graph.
    fn propagate_visits(
        graph: &FileFlow,
        entry: Count,
        events: &BlockEventTable,
    ) -> Result<BTreeMap<Count, VisitBits>, WalkError> {
        let mut propagator = VisitPropagator::new(entry);
        while let Some(block_idx) = propagator.work.pop() {
            let block = graph.blocks.get(block_idx.0).ok_or(WalkError::Library)?;
            if block.reachable == Flag::Lowered {
                continue;
            }
            let current = match propagator.entries.get(&block_idx) {
                Some(&bits) => bits,
                None => VisitBits(0),
            };
            let event_count = events.block_spans(block_idx).len();
            let (after, exc) = current.advance_by(event_count);
            propagator.propagate_edges(&block.edges, after, exc);
        }
        Ok(propagator.entries)
    }

    /// Collect witness spans for `PathQuery::Count` from propagated block entry states.
    fn collect_count_witnesses(
        graph: &FileFlow,
        mode: OccurrenceTest,
        entries: BTreeMap<Count, VisitBits>,
        events: &BlockEventTable,
        owner: ByteSpan,
    ) -> Result<Vec<ByteSpan>, WalkError> {
        let mut collector = WitnessCollector::with_capacity(events.entries.len().max(1));
        for (block_idx, state) in entries {
            let block = graph.blocks.get(block_idx.0).ok_or(WalkError::Library)?;
            if block.reachable == Flag::Lowered {
                continue;
            }
            let spans = events.block_spans(block_idx);
            match collector.collect_block(block, mode, state, spans) {
                BlockWitnessOutcome::Continue => {}
                BlockWitnessOutcome::RejectAbsent => {
                    collector.out.clear();
                    return Ok(collector.out);
                }
                BlockWitnessOutcome::EmitMissingOwner => {
                    collector.out.clear();
                    collector.out.push(owner);
                    return Ok(collector.out);
                }
            }
        }
        if mode == OccurrenceTest::Absent {
            collector.out.push(owner);
        }
        collector.out.sort_unstable();
        collector.out.dedup();
        Ok(collector.out)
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
        self.instruments
            .measure_leaf(module_path!().into(), || match query {
                BoundPathQuery::Count(mode, selectors) => {
                    let events = Self::scan_count_region(graph, entry, selectors)?;
                    let entries = Self::propagate_visits(graph, entry, &events)?;
                    Self::collect_count_witnesses(graph, *mode, entries, &events, owner)
                }
                BoundPathQuery::Before(target_kinds, parent_kind, child_kind) => {
                    let scan = Self::scan_before_region(
                        graph,
                        entry,
                        target_kinds,
                        *parent_kind,
                        *child_kind,
                    )?;
                    let entries = Self::propagate_visits(graph, entry, &scan.events)?;
                    Ok(scan
                        .targets
                        .into_iter()
                        .find(|idx| entries.get(idx).is_some_and(|bits| bits.0 & ZERO_BIT != 0))
                        .map(|_| owner)
                        .into_iter()
                        .collect())
                }
                BoundPathQuery::Void => {
                    let targets = Self::scan_void_region(graph, entry)?;
                    let entries = Self::propagate_visits(graph, entry, &BlockEventTable::empty())?;
                    Ok(targets
                        .into_iter()
                        .find(|idx| entries.get(idx).is_some_and(|bits| bits.0 & ZERO_BIT != 0))
                        .map(|_| owner)
                        .into_iter()
                        .collect())
                }
            })
    }
}
