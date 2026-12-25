//! Traverse only the requested control-flow region for `MatchValue::Path` predicates.

use super::interface::FlowReachabilityServicePort;
use instrumentation::Instruments;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{FileFlow, FlowEdge, FlowEnd};
use ryo_language::{ByteSpan, Count, Flag};
use ryo_ryoql::pattern::types::{InstructionSelector, OccurrenceTest, PathQuery, WitnessSelection};
use ryo_ryoql::query_tokens::types::WordText;
use std::collections::{BTreeMap, BTreeSet};

const Z: u8 = 1;
const O: u8 = 2;
const M: u8 = 4;

pub(super) struct FlowReachabilityService<I> {
    instruments: I,
}

impl<I: Instruments> FlowReachabilityService<I> {
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

const fn adv(s: u8) -> u8 {
    ((s & (Z | O)) << 1) | (s & M)
}

impl<I: Instruments> FlowReachabilityServicePort for FlowReachabilityService<I> {
    fn paths(
        &self,
        g: &FileFlow,
        entry: Count,
        query: &PathQuery,
        owner: ByteSpan,
    ) -> Result<Vec<ByteSpan>, WalkError> {
        self.instruments.measure_leaf(module_path!().into(), || {
            let mut events: BTreeMap<usize, Vec<ByteSpan>> = BTreeMap::new();
            let (mut targets, mut pending, mut seen) =
                (BTreeSet::new(), vec![entry.0], BTreeSet::new());
            while let Some(idx) = pending.pop() {
                let blk = g.blocks.get(idx).ok_or(WalkError::Library)?;
                if blk.reachable == Flag::Lowered || !seen.insert(idx) {
                    continue;
                }
                match query {
                    PathQuery::Count(_, sels) => {
                        for r in &blk.instructions {
                            for sel in sels {
                                for (t, sp) in match_inst(g, idx, r.0, sel)? {
                                    events.entry(t).or_default().push(sp);
                                }
                            }
                        }
                    }
                    PathQuery::Before(names, par, ch) => {
                        for &id in &blk.members {
                            let s = g.sites.get(id.0).ok_or(WalkError::Library)?;
                            let enc = g.sites.get(s.parent.0).ok_or(WalkError::Library)?;
                            if s.kind == ch.as_ref() && enc.kind == par.as_ref() {
                                if has_op_target(g, id.0, enc.span, names)? {
                                    let _ = targets.insert(idx);
                                }
                                drop(events.insert(idx, vec![enc.span]));
                                break;
                            }
                            if names.iter().any(|n| n.as_ref() == s.kind) {
                                let _ = targets.insert(idx);
                                break;
                            }
                        }
                    }
                    PathQuery::Void => {
                        if matches!(blk.end, FlowEnd::Implicit | FlowEnd::Empty) {
                            let _ = targets.insert(idx);
                        }
                    }
                }
                pending.extend(blk.edges.iter().map(|(_, to)| to.0));
            }
            for vs in events.values_mut() {
                vs.sort_unstable_by_key(|h| (h.end, h.start));
                vs.dedup();
            }
            let mut entries = BTreeMap::from([(entry.0, Z)]);
            let mut work = vec![entry.0];
            while let Some(idx) = work.pop() {
                let blk = g.blocks.get(idx).ok_or(WalkError::Library)?;
                if blk.reachable == Flag::Lowered {
                    continue;
                }
                let (mut after, mut exc) = (entries[&idx], entries[&idx]);
                for _ in events.get(&idx).into_iter().flatten() {
                    after = adv(after);
                    exc |= after;
                }
                for &(ed, to) in &blk.edges {
                    let inc = if ed == FlowEdge::Exception {
                        exc
                    } else {
                        after
                    };
                    let st = entries.entry(to.0).or_default();
                    if inc & !*st != 0 {
                        *st |= inc;
                        work.push(to.0);
                    }
                }
            }
            let PathQuery::Count(mode, _) = *query else {
                return Ok(targets
                    .into_iter()
                    .find(|i| entries.get(i).is_some_and(|s| s & Z != 0))
                    .map(|_| owner)
                    .into_iter()
                    .collect());
            };
            let mut out = Vec::new();
            for (idx, mut st) in entries {
                let blk = g.blocks.get(idx).ok_or(WalkError::Library)?;
                if blk.reachable == Flag::Lowered {
                    continue;
                }
                for &sp in events.get(&idx).into_iter().flatten() {
                    if mode == OccurrenceTest::Present
                        || (mode == OccurrenceTest::Repeated && st & (O | M) != 0)
                    {
                        out.push(sp);
                    }
                    if mode == OccurrenceTest::Absent {
                        return Ok(Vec::new());
                    }
                    st = adv(st);
                }
                if mode == OccurrenceTest::Missing
                    && st & Z != 0
                    && (matches!(blk.end, FlowEnd::Implicit | FlowEnd::Empty)
                        || (blk.end == FlowEnd::Open && blk.edges.is_empty()))
                {
                    return Ok(vec![owner]);
                }
            }
            if mode == OccurrenceTest::Absent {
                out.push(owner);
            }
            out.sort_unstable();
            out.dedup();
            Ok(out)
        })
    }
}

fn has_op_target(
    g: &FileFlow,
    bound: usize,
    ext: ByteSpan,
    targets: &[WordText],
) -> Result<bool, WalkError> {
    let (mut pend, mut seen) = (
        vec![g.sites.get(bound).ok_or(WalkError::Library)?.block.0],
        BTreeSet::new(),
    );
    while let Some(idx) = pend.pop() {
        if !seen.insert(idx) {
            continue;
        }
        let blk = g.blocks.get(idx).ok_or(WalkError::Library)?;
        if blk.reachable == Flag::Lowered {
            continue;
        }
        let mut done = false;
        for id in blk.members.iter().filter(|id| id.0 > bound) {
            let s = g.sites.get(id.0).ok_or(WalkError::Library)?;
            if s.span.start >= ext.end {
                done = true;
                break;
            }
            if targets.iter().any(|n| n.as_ref() == s.kind) {
                return Ok(true);
            }
        }
        if !done && blk.end == FlowEnd::Open {
            pend.extend(blk.edges.iter().map(|(_, to)| to.0));
        }
    }
    Ok(false)
}

fn match_inst(
    g: &FileFlow,
    blk: usize,
    root: usize,
    sel: &InstructionSelector,
) -> Result<Vec<(usize, ByteSpan)>, WalkError> {
    let mut ms = vec![root];
    for (step, kind) in sel.kinds.iter().enumerate() {
        if step > 0 {
            let mut kids = Vec::new();
            for p in ms {
                let par = g.sites.get(p).ok_or(WalkError::Library)?;
                kids.extend(
                    g.sites
                        .iter()
                        .enumerate()
                        .skip(p + 1)
                        .take_while(|(_, n)| n.span.start < par.span.end)
                        .filter_map(|(i, n)| (n.parent.0 == p).then_some(i)),
                );
            }
            ms = kids;
        }
        ms.retain(|&p| {
            g.sites.get(p).is_some_and(|s| {
                s.kind == kind.as_ref()
                    && sel
                        .operators
                        .get(&step.into())
                        .is_none_or(|op| s.operator == op.as_ref())
            })
        });
        if ms.is_empty() {
            return Ok(Vec::new());
        }
    }
    let mut out = Vec::new();
    for (i, p) in ms.into_iter().enumerate() {
        if let WitnessSelection::At(ord) = sel.selection
            && ord.0 != i
        {
            continue;
        }
        let node = g.sites.get(p).ok_or(WalkError::Library)?;
        let occ = if sel.kinds.len() == 1 {
            node
        } else {
            g.sites.get(node.parent.0).ok_or(WalkError::Library)?
        };
        let orig = g.sites.get(root).ok_or(WalkError::Library)?.block;
        out.push((if orig == occ.block { blk } else { occ.block.0 }, occ.span));
    }
    Ok(out)
}
