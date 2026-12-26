//! Extent span projection, line-index, and hit-recording helpers for `evaluator`.

use super::super::types::{
    AuditRequest, EvalSpanKey, ExcludedKey, GovernedHit, HitKey, OutState, PolicyCache,
    ProjectedHit, PublishedHit, RecordAction,
};
use crate::direct_match::schema::{
    BoundSlot, ClauseId, CompiledClause, CompiledPolicy, DirectHit, SourceBytes,
};
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_language::Offset;
use ryo_plan::pattern_plan::types::{MatchExtent, SpanBound};
use ryo_table::table::types::Count;

#[inline]
pub(super) fn ensure_lines<'s>(src: SourceBytes<'_>, ls: &'s mut Vec<Count>) -> &'s [Count] {
    if ls.is_empty() {
        ls.push(Count(0));
        let mut next_allowed = 0_usize;
        for i in memchr::memchr2_iter(b'\n', b'\r', src.0) {
            if i < next_allowed {
                continue;
            }
            next_allowed = if src.0[i] == b'\r' && src.0.get(i + 1) == Some(&b'\n') {
                i + 2
            } else {
                i + 1
            };
            ls.push(Count(next_allowed));
        }
    }
    ls
}

pub(super) fn empty_out<N, F>() -> OutState<N, F> {
    OutState {
        published: Vec::new(),
        governed: Vec::new(),
        audits: Vec::new(),
        excluded: FxHashSet::default(),
        earliest: FxHashMap::default(),
        line_starts: Vec::new(),
        policy_facts: PolicyCache::Empty,
    }
}

pub(super) fn record_projected<'a, N: Copy, F>(
    clause: &'a CompiledClause,
    cid: ClauseId,
    bindings: &[BoundSlot<N>],
    src: SourceBytes<'_>,
    out: &mut OutState<N, F>,
) -> RecordAction<'a, N> {
    let ProjectedHit::Hit(cand) = project(clause, bindings, src, &mut out.line_starts) else {
        return RecordAction::Done;
    };
    let hit = cand.hit;
    let hk = HitKey {
        rule: hit.rule,
        id: hit.id,
    };
    let sk = EvalSpanKey {
        start: hit.start,
        end: hit.end,
    };
    if matches!(
        clause.extent,
        MatchExtent::Exclude(_) | MatchExtent::ExcludeSpan(_)
    ) {
        out.excluded.extend([ExcludedKey { hit: hk, span: sk }]);
        return RecordAction::Done;
    }
    if clause.extent == MatchExtent::First {
        let e = out.earliest.entry(hk).or_insert(sk);
        if sk < *e {
            *e = sk;
        }
    }
    match &clause.policy {
        CompiledPolicy::Unconditional => {
            out.published.push(cand);
            RecordAction::Done
        }
        CompiledPolicy::Comments(_) => {
            out.governed.push(GovernedHit {
                published: cand,
                clause: cid,
            });
            RecordAction::Done
        }
        CompiledPolicy::AuditComments(_) => {
            out.audits.push(AuditRequest {
                rule: hit.rule,
                clause: cid,
            });
            RecordAction::Done
        }
        CompiledPolicy::Suppress(req) => RecordAction::CheckSuppress { req, cand },
    }
}

pub(super) fn record_excluded<N: Copy, F>(
    clause: &CompiledClause,
    bindings: &[BoundSlot<N>],
    src: SourceBytes<'_>,
    out: &mut OutState<N, F>,
) {
    let ProjectedHit::Hit(cand) = project(clause, bindings, src, &mut out.line_starts) else {
        return;
    };
    let hit = cand.hit;
    out.excluded.extend([ExcludedKey {
        hit: HitKey {
            rule: hit.rule,
            id: hit.id,
        },
        span: EvalSpanKey {
            start: hit.start,
            end: hit.end,
        },
    }]);
}

pub(super) fn project<N: Copy>(
    clause: &CompiledClause,
    bindings: &[BoundSlot<N>],
    src: SourceBytes<'_>,
    ls: &mut Vec<Count>,
) -> ProjectedHit<N> {
    match project_inner(clause, bindings, src, ls) {
        Ok(hit) => ProjectedHit::Hit(hit),
        Err(()) => ProjectedHit::Skip,
    }
}

fn resolve_bound<N: Copy>(
    bound: SpanBound,
    bindings: &[BoundSlot<N>],
    src: SourceBytes<'_>,
    ls: &mut Vec<Count>,
) -> Result<Offset, ()> {
    let get = |s: Count| bindings.iter().find(|b| b.slot == s).copied().ok_or(());
    match bound {
        SpanBound::Start(s) => Ok(get(s)?.start),
        SpanBound::End(s) => Ok(get(s)?.end),
        SpanBound::LineStart(s) => {
            let b = get(s)?;
            let starts = ensure_lines(src, ls);
            let line = starts
                .partition_point(|st| st.0 <= usize::try_from(b.start.0).unwrap_or(usize::MAX));
            let off = starts.get(line.checked_sub(1).ok_or(())?).ok_or(())?.0;
            Ok(Offset(u32::try_from(off).map_err(|_| ())?))
        }
        SpanBound::NextLine(s) => {
            let b = get(s)?;
            let starts = ensure_lines(src, ls);
            let line = starts.partition_point(|st| {
                st.0 <= usize::try_from(b.end.0.saturating_sub(1).max(b.start.0))
                    .unwrap_or(usize::MAX)
            });
            let off = starts.get(line).map_or(src.0.len(), |c| c.0);
            Ok(Offset(u32::try_from(off).map_err(|_| ())?))
        }
    }
}

fn project_inner<N: Copy>(
    clause: &CompiledClause,
    bindings: &[BoundSlot<N>],
    src: SourceBytes<'_>,
    ls: &mut Vec<Count>,
) -> Result<PublishedHit<N>, ()> {
    let first = bindings
        .iter()
        .find(|s| s.slot == Count(0))
        .copied()
        .ok_or(())?;
    let get = |s: Count| bindings.iter().find(|b| b.slot == s).copied().ok_or(());
    let (start, end) = match clause.extent {
        MatchExtent::Exclude(_)
        | MatchExtent::First
        | MatchExtent::Single
        | MatchExtent::Keyed(_) => (first.start, first.end),
        MatchExtent::Line => {
            let starts = ensure_lines(src, ls);
            let line = starts.partition_point(|st| {
                st.0 <= usize::try_from(first.start.0).unwrap_or(usize::MAX)
            });
            let line_start = starts.get(line.checked_sub(1).ok_or(())?).ok_or(())?.0;
            let mut line_end = starts.get(line).map_or(src.0.len(), |c| c.0);
            if line_end > line_start && src.0.get(line_end - 1) == Some(&b'\n') {
                line_end -= 1;
            }
            if line_end > line_start && src.0.get(line_end - 1) == Some(&b'\r') {
                line_end -= 1;
            }
            (
                Offset(u32::try_from(line_start).map_err(|_| ())?),
                Offset(u32::try_from(line_end).map_err(|_| ())?),
            )
        }
        MatchExtent::Span(s) | MatchExtent::ExcludeSpan(s) => {
            let l = get(s)?;
            (first.start.min(l.start), first.end.max(l.end))
        }
        MatchExtent::Bounds(lo, hi) => (
            resolve_bound(lo, bindings, src, ls)?,
            resolve_bound(hi, bindings, src, ls)?,
        ),
    };
    if start > end {
        return Err(());
    }
    let id_slot = match clause.extent {
        MatchExtent::Keyed(s) | MatchExtent::Exclude(s) => s,
        _ => Count(0),
    };
    let anchor_slot = get(id_slot)?;
    Ok(PublishedHit {
        hit: DirectHit {
            rule: clause.rule,
            id: anchor_slot.id,
            start,
            end,
        },
        anchor: anchor_slot.node,
    })
}
