//! Traverse only the requested control-flow region.
use super::interface::FlowReachabilityServicePort;
use crate::pack_compile::schema::Capture;
use instrumentation::Instruments;
use ryo_language::Flag;
use ryo_language::author::concepts::flow::types::FlowEdgeKind as Edge;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{FileFlow, FlowEnd};
use ryo_language::{ByteSpan, Count};
use ryo_ryoql::pattern::types::{InstructionSelector, OccurrenceTest, PathQuery, WitnessSelection};
use ryo_ryoql::query_tokens::types::WordText;
use std::collections::{BTreeMap, BTreeSet};

/// Dense node or block position.
type SourceIndex = usize;
/// Execution block and extent of an instruction occurrence.
type Occurrence = (SourceIndex, ByteSpan);
/// Graph evaluator bound to the caller's measurements.
pub(super) struct FlowReachabilityService<I> {
    /// Caller-selected recorder.
    instruments: I,
}
impl<I: Instruments> FlowReachabilityService<I> {
    /// Bind once per worker.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}
impl<I: Instruments> FlowReachabilityServicePort for FlowReachabilityService<I> {
    /// Evaluate a reachability query using only the selected region's graph.
    fn paths(
        &self,
        graph: &FileFlow,
        entry: Count,
        query: &PathQuery,
        owner: Capture,
    ) -> Result<Vec<ByteSpan>, WalkError> {
        let _span = self.instruments.span(module_path!().into());
        let entry = entry.0;
        let span = ByteSpan {
            start: owner.start.into(),
            end: owner.end.into(),
        };
        if let PathQuery::Count(mode, selectors) = query {
            return count_paths(graph, entry, *mode, selectors, span);
        }
        let mut pending = vec![(entry, false)];
        let mut seen = BTreeSet::new();
        while let Some((index, join)) = pending.pop() {
            if !seen.insert((index, join)) {
                continue;
            }
            let block = graph.blocks.get(index).ok_or(WalkError::Library)?;
            let mut stopped = false;
            if let PathQuery::Before(targets, parent, child, excluded) = query {
                for &id in &block.members {
                    let site = graph.sites.get(id.0).ok_or(WalkError::Library)?;
                    let enclosing = graph.sites.get(site.parent.0).ok_or(WalkError::Library)?;
                    if site.kind == child.as_ref() && enclosing.kind == parent.as_ref() {
                        if operand_target(graph, id.0, enclosing.span, targets, excluded)?
                            == Flag::Raised
                        {
                            return Ok(vec![span]);
                        }
                        stopped = true;
                        break;
                    }
                    if targets.iter().any(|name| name.as_ref() == site.kind) {
                        return Ok(vec![span]);
                    }
                }
            }
            let terminal = !block.edges.iter().any(|(edge, _)| {
                matches!(
                    edge,
                    Edge::Normal | Edge::Jump | Edge::ErrorExplicit | Edge::Backedge
                )
            });
            if matches!(query, PathQuery::Void)
                && terminal
                && !matches!(block.end, FlowEnd::Value | FlowEnd::Throw)
            {
                return Ok(vec![span]);
            }
            for &(edge, to) in &block.edges {
                let follow = match edge {
                    Edge::Normal | Edge::Jump | Edge::Backedge => !stopped,
                    Edge::Join => !stopped && join,
                    Edge::ErrorExplicit => matches!(query, PathQuery::Void) || stopped || terminal,
                    Edge::Finalize => {
                        matches!(query, PathQuery::Before(..)) && (stopped || terminal)
                    }
                    Edge::Unreachable | Edge::NewFunction | Edge::ErrorImplicit => false,
                };
                if follow {
                    pending.push((
                        to.0,
                        edge == Edge::ErrorExplicit || join && edge != Edge::Finalize,
                    ));
                }
            }
        }
        Ok(Vec::new())
    }
}
/// Operands can branch before the enclosing operation completes. Stay inside
/// its extent and follow evaluation edges only, excluding deferred bodies.
fn operand_target(
    graph: &FileFlow,
    boundary: SourceIndex,
    extent: ByteSpan,
    targets: &[WordText],
    excluded: &[WordText],
) -> Result<Flag, WalkError> {
    let start = graph.sites.get(boundary).ok_or(WalkError::Library)?;
    let mut pending = vec![start.block.0];
    let mut seen = BTreeSet::new();
    while let Some(index) = pending.pop() {
        if !seen.insert(index) {
            continue;
        }
        let block = graph.blocks.get(index).ok_or(WalkError::Library)?;
        if block.reachable == Flag::Lowered {
            continue;
        }
        let mut completed = false;
        for id in block.members.iter().filter(|id| id.0 > boundary) {
            let site = graph.sites.get(id.0).ok_or(WalkError::Library)?;
            if site.span.start >= extent.end {
                completed = true;
                break;
            }
            if targets.iter().any(|name| name.as_ref() == site.kind) {
                let parent = graph.sites.get(site.parent.0).ok_or(WalkError::Library)?;
                if !excluded.iter().any(|op| op.as_ref() == parent.operator) {
                    return Ok(Flag::Raised);
                }
            }
        }
        if !completed && block.end == FlowEnd::Open {
            pending.extend(block.edges.iter().filter_map(|(edge, to)| {
                matches!(edge, Edge::Normal | Edge::Jump).then_some(to.0)
            }));
        }
    }
    Ok(Flag::Lowered)
}

/// A selector can descend into a conditionally evaluated operand. Attribute
/// its occurrence to the operand's own block, even when the enclosing
/// instruction belongs to an earlier block.
fn witnesses(
    graph: &FileFlow,
    entry: SourceIndex,
    selectors: &[InstructionSelector],
) -> Result<BTreeMap<SourceIndex, Vec<ByteSpan>>, WalkError> {
    let mut events = BTreeMap::new();
    let mut seen = BTreeSet::new();
    let mut pending = vec![entry];
    while let Some(index) = pending.pop() {
        if !seen.insert(index) {
            continue;
        }
        let block = graph.blocks.get(index).ok_or(WalkError::Library)?;
        if block.reachable == Flag::Lowered {
            continue;
        }
        for root in &block.instructions {
            for selector in selectors {
                for (target, span) in instruction(graph, root.0, selector)? {
                    events.entry(target).or_insert_with(Vec::new).push(span);
                }
            }
        }
        for &(edge, to) in &block.edges {
            if !matches!(
                edge,
                Edge::NewFunction | Edge::Unreachable | Edge::ErrorImplicit
            ) {
                pending.push(to.0);
            }
        }
    }
    for sites in events.values_mut() {
        // An enclosing operation completes after its nested operands.
        sites.sort_unstable_by_key(|span| (span.end, span.start));
        sites.dedup();
    }
    Ok(events)
}

/// Each step descends exactly one edge, preserving sibling order.
fn instruction(
    graph: &FileFlow,
    root: SourceIndex,
    selector: &InstructionSelector,
) -> Result<Vec<Occurrence>, WalkError> {
    let mut matches = vec![root];
    for (step, kind) in selector.kinds.iter().enumerate() {
        if step > 0 {
            let mut children = Vec::new();
            for pos in matches {
                let parent = graph.sites.get(pos).ok_or(WalkError::Library)?;
                children.extend(
                    graph
                        .sites
                        .iter()
                        .enumerate()
                        .skip(pos + 1)
                        .take_while(|(_, node)| node.span.start < parent.span.end)
                        .filter_map(|(i, node)| (node.parent.0 == pos).then_some(i)),
                );
            }
            matches = children;
        }
        matches.retain(|pos| {
            graph.sites.get(*pos).is_some_and(|site| {
                site.kind == kind.as_ref()
                    && selector
                        .operators
                        .get(&step.into())
                        .is_none_or(|op| site.operator == op.as_ref())
            })
        });
        if matches.is_empty() {
            return Ok(Vec::new());
        }
    }
    let mut events = Vec::new();
    for (index, pos) in matches.into_iter().enumerate() {
        if let WitnessSelection::At(ordinal) = selector.selection
            && ordinal.0 != index
        {
            continue;
        }
        let node = graph.sites.get(pos).ok_or(WalkError::Library)?;
        let occurrence = if selector.kinds.len() == 1 {
            node
        } else {
            graph.sites.get(node.parent.0).ok_or(WalkError::Library)?
        };
        events.push((occurrence.block.0, occurrence.span));
    }
    Ok(events)
}

/// Subset of the three possible saturated occurrence counts.
type Counts = u8;
/// No occurrence yet.
const HAS_ZERO: Counts = 1;
/// Exactly one occurrence.
const HAS_ONE: Counts = 2;
/// At least two occurrences.
const HAS_MANY: Counts = 4;

/// Image of the set under increment, saturating at two.
fn advance(state: Counts) -> Counts {
    ((state & (HAS_ZERO | HAS_ONE)) << 1) | (state & HAS_MANY)
}

/// Forward may analysis. Each entry gains at most three bits. Exceptional
/// control can leave before the instruction completes.
fn count_paths(
    graph: &FileFlow,
    entry: SourceIndex,
    mode: OccurrenceTest,
    selectors: &[InstructionSelector],
    owner: ByteSpan,
) -> Result<Vec<ByteSpan>, WalkError> {
    let mut entries = BTreeMap::from([(entry, HAS_ZERO)]);
    let mut pending = vec![entry];
    let events = witnesses(graph, entry, selectors)?;
    while let Some(index) = pending.pop() {
        let block = graph.blocks.get(index).ok_or(WalkError::Library)?;
        if block.reachable == Flag::Lowered {
            continue;
        }
        let before = *entries.get(&index).ok_or(WalkError::Library)?;
        // A handler may run before the first completion, between any
        // two completions, or after the last one (including a later throw).
        let mut after = before;
        let mut exceptional = before;
        for _ in events.get(&index).into_iter().flatten() {
            after = advance(after);
            exceptional |= after;
        }
        for &(edge, to) in &block.edges {
            let incoming = match edge {
                Edge::ErrorExplicit => exceptional,
                Edge::Finalize => after,
                Edge::Normal | Edge::Jump | Edge::Join | Edge::Backedge
                    if block.end == FlowEnd::Open =>
                {
                    after
                }
                Edge::Normal
                | Edge::Jump
                | Edge::Join
                | Edge::Backedge
                | Edge::Unreachable
                | Edge::NewFunction
                | Edge::ErrorImplicit => continue,
            };
            let state = entries.entry(to.0).or_default();
            if incoming & !*state != 0 {
                *state |= incoming;
                pending.push(to.0);
            }
        }
    }

    let mut result = Vec::new();
    for (index, mut state) in entries {
        let block = graph.blocks.get(index).ok_or(WalkError::Library)?;
        if block.reachable == Flag::Lowered {
            continue;
        }
        for &site in events.get(&index).into_iter().flatten() {
            if mode == OccurrenceTest::Present
                || mode == OccurrenceTest::Repeated && state & (HAS_ONE | HAS_MANY) != 0
            {
                result.push(site);
            }
            if mode == OccurrenceTest::Absent {
                return Ok(Vec::new());
            }
            state = advance(state);
        }
        if mode == OccurrenceTest::Missing
            && state & HAS_ZERO != 0
            && matches!(block.end, FlowEnd::Implicit | FlowEnd::Empty)
        {
            return Ok(vec![owner]);
        }
    }
    if mode == OccurrenceTest::Absent {
        result.push(owner);
    }
    result.sort_unstable();
    Ok(result)
}
