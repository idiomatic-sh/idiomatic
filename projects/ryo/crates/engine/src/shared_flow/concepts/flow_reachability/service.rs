//! Traverse only the requested control-flow region.
use super::interface::FlowReachabilityServicePort;
use crate::pack_compile::schema::Capture;
use instrumentation::Instruments;
use ryo_language::Flag;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::FlowEdge;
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
        self.instruments.measure_leaf(module_path!().into(), || {
            let entry = entry.0;
            let span = ByteSpan {
                start: owner.start.into(),
                end: owner.end.into(),
            };
            let mut events = BTreeMap::new();
            let mut targets = BTreeSet::new();
            let mut pending = vec![entry];
            let mut seen = BTreeSet::new();
            while let Some(index) = pending.pop() {
                let block = graph.blocks.get(index).ok_or(WalkError::Library)?;
                if block.reachable == Flag::Lowered || !seen.insert(index) {
                    continue;
                }
                match query {
                    PathQuery::Count(_, selectors) => {
                        for root in &block.instructions {
                            for selector in selectors {
                                for (target, hit) in instruction(graph, index, root.0, selector)? {
                                    events.entry(target).or_insert_with(Vec::new).push(hit);
                                }
                            }
                        }
                    }
                    PathQuery::Before(names, parent, child) => {
                        for &id in &block.members {
                            let site = graph.sites.get(id.0).ok_or(WalkError::Library)?;
                            let enclosing =
                                graph.sites.get(site.parent.0).ok_or(WalkError::Library)?;
                            if site.kind == child.as_ref() && enclosing.kind == parent.as_ref() {
                                if operand_target(graph, id.0, enclosing.span, names)?
                                    == Flag::Raised
                                {
                                    let _found = targets.insert(index);
                                }
                                let _previous = events.insert(index, vec![enclosing.span]);
                                break;
                            }
                            if names.iter().any(|name| name.as_ref() == site.kind) {
                                let _found = targets.insert(index);
                                break;
                            }
                        }
                    }
                    PathQuery::Void => {
                        if matches!(block.end, FlowEnd::Implicit | FlowEnd::Empty) {
                            let _found = targets.insert(index);
                        }
                    }
                }
                pending.extend(block.edges.iter().map(|(_, to)| to.0));
            }
            for sites in events.values_mut() {
                sites.sort_unstable_by_key(|hit| (hit.end, hit.start));
                sites.dedup();
            }
            let entries = propagate(graph, entry, &events)?;
            if let PathQuery::Count(mode, _) = query {
                return occurrences(graph, entries, &events, *mode, span);
            }
            Ok(targets
                .into_iter()
                .find(|index| {
                    entries
                        .get(index)
                        .is_some_and(|state| state & HAS_ZERO != 0)
                })
                .map(|_| span)
                .into_iter()
                .collect())
        })
    }
}
/// Operands can branch before the enclosing operation completes. Stay inside
/// its extent and follow evaluation edges only, excluding deferred bodies.
fn operand_target(
    graph: &FileFlow,
    boundary: SourceIndex,
    extent: ByteSpan,
    targets: &[WordText],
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
                return Ok(Flag::Raised);
            }
        }
        if !completed && block.end == FlowEnd::Open {
            pending.extend(block.edges.iter().map(|(_, to)| to.0));
        }
    }
    Ok(Flag::Lowered)
}

/// Each step descends exactly one edge, preserving sibling order.
fn instruction(
    graph: &FileFlow,
    block: SourceIndex,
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
        let origin = graph.sites.get(root).ok_or(WalkError::Library)?.block;
        let target = if origin == occurrence.block {
            block
        } else {
            occurrence.block.0
        };
        events.push((target, occurrence.span));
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
fn propagate(
    graph: &FileFlow,
    entry: SourceIndex,
    events: &BTreeMap<SourceIndex, Vec<ByteSpan>>,
) -> Result<BTreeMap<SourceIndex, Counts>, WalkError> {
    let mut entries = BTreeMap::from([(entry, HAS_ZERO)]);
    let mut pending = vec![entry];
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
                FlowEdge::Exception => exceptional,
                FlowEdge::Control => after,
            };
            let state = entries.entry(to.0).or_default();
            if incoming & !*state != 0 {
                *state |= incoming;
                pending.push(to.0);
            }
        }
    }

    Ok(entries)
}

/// Select completed witnesses after the fixed point, independently of discovery order.
fn occurrences(
    graph: &FileFlow,
    entries: BTreeMap<SourceIndex, Counts>,
    events: &BTreeMap<SourceIndex, Vec<ByteSpan>>,
    mode: OccurrenceTest,
    owner: ByteSpan,
) -> Result<Vec<ByteSpan>, WalkError> {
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
        // A cleanup can finish a path without returning from its enclosing function.
        let completed = matches!(block.end, FlowEnd::Implicit | FlowEnd::Empty)
            || (block.end == FlowEnd::Open && block.edges.is_empty());
        if mode == OccurrenceTest::Missing && state & HAS_ZERO != 0 && completed {
            return Ok(vec![owner]);
        }
    }
    if mode == OccurrenceTest::Absent {
        result.push(owner);
    }
    result.sort_unstable();
    result.dedup();
    Ok(result)
}
