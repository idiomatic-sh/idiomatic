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

#[derive(Clone, Copy, Default)]
struct VisitBits(u8);

struct FlowEvent {
    block: Count,
    span: ByteSpan,
}

pub(super) struct FlowReachabilityService<I> {
    instruments: I,
}

impl<I: Instruments> FlowReachabilityService<I> {
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }

    const fn advance(state: VisitBits) -> VisitBits {
        VisitBits(((state.0 & (Z | O)) << 1) | (state.0 & M))
    }

    fn has_op_target(
        g: &FileFlow,
        bound: Count,
        ext: ByteSpan,
        targets: &[WordText],
    ) -> Result<Flag, WalkError> {
        let (mut pend, mut seen) = (
            vec![g.sites.get(bound.0).ok_or(WalkError::Library)?.block],
            BTreeSet::new(),
        );
        while let Some(idx) = pend.pop() {
            if !seen.insert(idx) {
                continue;
            }
            let blk = g.blocks.get(idx.0).ok_or(WalkError::Library)?;
            if blk.reachable == Flag::Lowered {
                continue;
            }
            let mut done = false;
            for id in blk.members.iter().filter(|id| id.0 > bound.0) {
                let s = g.sites.get(id.0).ok_or(WalkError::Library)?;
                if s.span.start >= ext.end {
                    done = true;
                    break;
                }
                if targets.iter().any(|n| n.as_ref() == s.kind) {
                    return Ok(Flag::Raised);
                }
            }
            if !done && blk.end == FlowEnd::Open {
                pend.extend(blk.edges.iter().map(|(_, to)| *to));
            }
        }
        Ok(Flag::Lowered)
    }

    fn match_inst(
        g: &FileFlow,
        blk: Count,
        root: Count,
        sel: &InstructionSelector,
    ) -> Result<Vec<FlowEvent>, WalkError> {
        let mut ms = vec![root.0];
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
            let orig = g.sites.get(root.0).ok_or(WalkError::Library)?.block;
            out.push(FlowEvent {
                block: if orig == occ.block { blk } else { occ.block },
                span: occ.span,
            });
        }
        Ok(out)
    }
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
            let mut events: BTreeMap<Count, Vec<ByteSpan>> = BTreeMap::new();
            let (mut targets, mut pending, mut seen) =
                (BTreeSet::new(), vec![entry], BTreeSet::new());
            while let Some(idx) = pending.pop() {
                let blk = g.blocks.get(idx.0).ok_or(WalkError::Library)?;
                if blk.reachable == Flag::Lowered || !seen.insert(idx) {
                    continue;
                }
                match query {
                    PathQuery::Count(_, sels) => {
                        for &r in &blk.instructions {
                            for sel in sels {
                                for ev in Self::match_inst(g, idx, r, sel)? {
                                    events.entry(ev.block).or_default().push(ev.span);
                                }
                            }
                        }
                    }
                    PathQuery::Before(names, par, ch) => {
                        for &id in &blk.members {
                            let s = g.sites.get(id.0).ok_or(WalkError::Library)?;
                            let enc = g.sites.get(s.parent.0).ok_or(WalkError::Library)?;
                            if s.kind == ch.as_ref() && enc.kind == par.as_ref() {
                                if Self::has_op_target(g, id, enc.span, names)? == Flag::Raised {
                                    targets.extend([idx]);
                                }
                                drop(events.insert(idx, vec![enc.span]));
                                break;
                            }
                            if names.iter().any(|n| n.as_ref() == s.kind) {
                                targets.extend([idx]);
                                break;
                            }
                        }
                    }
                    PathQuery::Void => {
                        if matches!(blk.end, FlowEnd::Implicit | FlowEnd::Empty) {
                            targets.extend([idx]);
                        }
                    }
                }
                pending.extend(blk.edges.iter().map(|(_, to)| *to));
            }
            for vs in events.values_mut() {
                vs.sort_unstable_by_key(|h| (h.end, h.start));
                vs.dedup();
            }
            let mut entries = BTreeMap::from([(entry, VisitBits(Z))]);
            let mut work = vec![entry];
            while let Some(idx) = work.pop() {
                let blk = g.blocks.get(idx.0).ok_or(WalkError::Library)?;
                if blk.reachable == Flag::Lowered {
                    continue;
                }
                let (mut after, mut exc) = (entries[&idx], entries[&idx]);
                for _ in events.get(&idx).into_iter().flatten() {
                    after = Self::advance(after);
                    exc.0 |= after.0;
                }
                for &(ed, to) in &blk.edges {
                    let inc = if ed == FlowEdge::Exception {
                        exc
                    } else {
                        after
                    };
                    let st = entries.entry(to).or_default();
                    if inc.0 & !st.0 != 0 {
                        st.0 |= inc.0;
                        work.push(to);
                    }
                }
            }
            let PathQuery::Count(mode, _) = *query else {
                return Ok(targets
                    .into_iter()
                    .find(|i| entries.get(i).is_some_and(|s| s.0 & Z != 0))
                    .map(|_| owner)
                    .into_iter()
                    .collect());
            };
            let mut out = Vec::new();
            for (idx, mut st) in entries {
                let blk = g.blocks.get(idx.0).ok_or(WalkError::Library)?;
                if blk.reachable == Flag::Lowered {
                    continue;
                }
                for &sp in events.get(&idx).into_iter().flatten() {
                    if mode == OccurrenceTest::Present
                        || (mode == OccurrenceTest::Repeated && st.0 & (O | M) != 0)
                    {
                        out.push(sp);
                    }
                    if mode == OccurrenceTest::Absent {
                        return Ok(Vec::new());
                    }
                    st = Self::advance(st);
                }
                if mode == OccurrenceTest::Missing
                    && st.0 & Z != 0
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
